//! Host-owned media references for native nodes. Raw pointers are local to this
//! media execution group; OS handles/fences describe hardware storage explicitly.
use miaobb_plugin_contracts::*;
use miaobb_plugin_host::media_node::MediaLease;
use miaobb_media_platform::{decoder::OwnedVideoFrame,fence,retire};
use std::{cell::UnsafeCell,ffi::c_void,os::fd::{AsRawFd,FromRawFd,OwnedFd},sync::{Arc,Mutex,atomic::{AtomicUsize,Ordering}},thread::Thread};

const INITIAL_LIMIT:usize=64*1024*1024;
const MAX_LIMIT:usize=2*1024*1024*1024;
pub struct Services {api:MediaHostApi,used:AtomicUsize,limit:AtomicUsize,video_retained:AtomicUsize,video_queue_us:AtomicUsize,copy_bytes:AtomicUsize,uploads:AtomicUsize,readbacks:AtomicUsize,wake:Thread}
unsafe impl Send for Services {}
unsafe impl Sync for Services {}
impl Services {
    pub fn new()->Arc<Self> {
        Arc::new_cyclic(|owner: &std::sync::Weak<Self>|Self {
            api:MediaHostApi {abi_version:ABI_VERSION,struct_size:std::mem::size_of::<MediaHostApi>() as u32,context:owner.as_ptr().cast_mut().cast(),retain,release,release_after,describe,allocate,make_writable,convert,set_ready_fence,gpu_context,gpu_compose},
            used:AtomicUsize::new(0),limit:AtomicUsize::new(INITIAL_LIMIT),video_retained:AtomicUsize::new(0),video_queue_us:AtomicUsize::new(0),copy_bytes:AtomicUsize::new(0),uploads:AtomicUsize::new(0),readbacks:AtomicUsize::new(0),wake:std::thread::current(),
        })
    }
    pub fn video_budget(&self,retained:usize,queue_us:u64) {self.video_retained.store(retained,Ordering::Relaxed);self.video_queue_us.store(queue_us.min(usize::MAX as u64) as usize,Ordering::Relaxed);}
    pub fn diagnostics(&self)->serde_json::Value {serde_json::json!({"allocatedBytes":self.used.load(Ordering::Relaxed),"allocationLimit":self.limit.load(Ordering::Relaxed),"copiedBytes":self.copy_bytes.load(Ordering::Relaxed),"uploads":self.uploads.load(Ordering::Relaxed),"readbacks":self.readbacks.load(Ordering::Relaxed)})}
    pub fn api(&self)->*const MediaHostApi {&self.api}
    fn reserve(self:&Arc<Self>,bytes:usize)->Result<Ticket,i32> {
        self.used.fetch_update(Ordering::AcqRel,Ordering::Relaxed,|used|used.checked_add(bytes).filter(|next|*next<=self.limit.load(Ordering::Relaxed))).map_err(|_|AGAIN)?;
        Ok(Ticket {services:self.clone(),bytes})
    }
    pub fn audio(self:&Arc<Self>,mut values:Vec<f32>,pts:i64,epoch:u64,sample_rate:u32,channels:u32)->Result<MediaLease,String> {
        if channels==0 || sample_rate==0 || values.is_empty() || !values.len().is_multiple_of(channels as usize) {return Err("INVALID_PCM_FORMAT".into());}
        let frames=values.len()/channels as usize;if frames>u32::MAX as usize {return Err("INVALID_PCM_SIZE".into());}
        let mut info=MediaInfo {struct_size:std::mem::size_of::<MediaInfo>() as u32,kind:MEDIA_AUDIO,memory:MEMORY_CPU,format:FORMAT_F32_INTERLEAVED,channels,sample_rate,frames:frames as u32,epoch,pts,duration:frames as i64,time_base_num:1,time_base_den:sample_rate as i32,plane_count:1,ready_fence_fd:-1,..MediaInfo::default()};
        info.planes[0]=MediaPlane {data:values.as_mut_ptr().cast(),length:values.len()*4,stride:(channels*4) as i64,fd:-1,..MediaPlane::default()};
        Frame::publish(self.clone(),info,Backing::OwnedAudio(values),None)
    }
    pub fn slice_audio(self:&Arc<Self>,parent:MediaLease,skip:usize,count:usize)->Result<MediaLease,String> {
        let mut info=parent.info().map_err(|e|format!("{e:?}"))?;
        if info.kind!=MEDIA_AUDIO || skip.checked_add(count).is_none_or(|end|end>info.frames as usize) {return Err("INVALID_PCM_SLICE".into());}
        info.planes[0].offset+=skip as u64*info.channels as u64*4;info.planes[0].length=info.planes[0].offset as usize+count*info.channels as usize*4;
        info.pts+=((skip as i128*info.time_base_den as i128)/(info.sample_rate as i128*info.time_base_num as i128)) as i64;
        info.frames=count as u32;info.duration=((count as i128*info.time_base_den as i128)/(info.sample_rate as i128*info.time_base_num as i128)) as i64;
        Frame::publish(self.clone(),info,Backing::Slice(parent),None)
    }
    pub fn video(self:&Arc<Self>,frame:OwnedVideoFrame,epoch:u64)->Result<MediaLease,String> {
        let info=frame.describe(epoch).map_err(|e|format!("VIDEO_FORMAT:{e:?}"))?;
        let pixels=(info.width as usize).saturating_mul(info.height as usize);let bytes=pixels.saturating_mul(if info.format==FORMAT_RGBA_F16 {8}else{4});
        let duration=miaobb_plugin_host::media_graph::duration_us(&info).max(1000) as usize;
        let queued=self.video_queue_us.load(Ordering::Relaxed).div_ceil(duration);let credits=8usize.saturating_add(self.video_retained.load(Ordering::Relaxed)).saturating_add(queued);
        let limit=INITIAL_LIMIT.saturating_add(bytes.saturating_mul(credits)).min(MAX_LIMIT);
        if self.limit.load(Ordering::Relaxed)!=limit {self.limit.store(limit,Ordering::Relaxed);}
        Frame::publish(self.clone(),info,Backing::Video(frame),None)
    }
    fn allocate(self:&Arc<Self>,info:&MediaInfo)->Result<MediaLease,i32> {
        if info.time_base_num<=0 || info.time_base_den<=0 {return Err(INVALID_ARGUMENT);}
        match info.kind {
            MEDIA_AUDIO=>{
                if info.memory!=MEMORY_CPU || info.format!=FORMAT_F32_INTERLEAVED || info.channels==0 || info.sample_rate==0 || info.frames==0 {return Err(UNSUPPORTED);}
                let samples=(info.frames as usize).checked_mul(info.channels as usize).ok_or(INVALID_ARGUMENT)?;let bytes=samples.checked_mul(4).ok_or(INVALID_ARGUMENT)?;
                if bytes>self.limit.load(Ordering::Relaxed) {return Err(INVALID_ARGUMENT);}
                let ticket=self.reserve(bytes)?;let mut values=vec![0.0f32;samples];let mut actual=*info;actual.struct_size=std::mem::size_of::<MediaInfo>() as u32;actual.plane_count=1;actual.ready_fence_fd=-1;
                actual.planes[0]=MediaPlane {data:values.as_mut_ptr().cast(),length:bytes,stride:(info.channels*4) as i64,fd:-1,..MediaPlane::default()};
                return Frame::publish(self.clone(),actual,Backing::OwnedAudio(values),Some(ticket)).map_err(|_|INTERNAL_ERROR);
            },
            MEDIA_VIDEO=>{
                if info.width==0 || info.height==0 {return Err(INVALID_ARGUMENT);}
                let bytes=(info.width as usize).checked_mul(info.height as usize).and_then(|pixels|pixels.checked_mul(if info.format==FORMAT_RGBA_F16 {8}else{4})).ok_or(INVALID_ARGUMENT)?;
                if bytes>self.limit.load(Ordering::Relaxed) {return Err(INVALID_ARGUMENT);}
                let ticket=self.reserve(bytes)?;
                let frame=if info.memory==MEMORY_CPU {OwnedVideoFrame::allocate(info).map_err(|_|UNSUPPORTED)?}
                    else {
                        #[cfg(target_os="android")] {if info.memory!=MEMORY_ANDROID {return Err(UNSUPPORTED);}OwnedVideoFrame::allocate_gpu(info).map_err(|_|UNSUPPORTED)?}
                        #[cfg(target_os="linux")] {if info.memory!=MEMORY_DRM {return Err(UNSUPPORTED);}OwnedVideoFrame::allocate_gpu(info).map_err(|_|UNSUPPORTED)?}
                    };
                let mut actual=frame.describe(info.epoch).map_err(|_|UNSUPPORTED)?;actual.pts=info.pts;actual.duration=info.duration;actual.time_base_num=info.time_base_num;actual.time_base_den=info.time_base_den;
                return Frame::publish(self.clone(),actual,Backing::Video(frame),Some(ticket)).map_err(|_|INTERNAL_ERROR);
            },
            MEDIA_METADATA=>{
                let bytes=info.planes[0].length;if bytes>self.limit.load(Ordering::Relaxed) {return Err(INVALID_ARGUMENT);}
                let ticket=self.reserve(bytes)?;let mut data=vec![0u8;bytes];let mut actual=*info;actual.memory=MEMORY_CPU;actual.plane_count=1;actual.ready_fence_fd=-1;actual.planes[0].data=data.as_mut_ptr();actual.planes[0].offset=0;
                return Frame::publish(self.clone(),actual,Backing::Metadata(data),Some(ticket)).map_err(|_|INTERNAL_ERROR);
            },_=>return Err(UNSUPPORTED),
        }
    }
}
struct Ticket {services:Arc<Services>,bytes:usize}
impl Drop for Ticket {fn drop(&mut self) {self.services.used.fetch_sub(self.bytes,Ordering::Release);self.services.wake.unpark();}}
enum Backing {OwnedAudio(Vec<f32>),Video(OwnedVideoFrame),Metadata(Vec<u8>),Slice(MediaLease)}
struct Frame {
    services:Arc<Services>,info:UnsafeCell<MediaInfo>,backing:Option<Backing>,ticket:Option<Ticket>,
    ready:Mutex<Option<OwnedFd>>,uses:Mutex<Vec<OwnedFd>>,
}
// ABI writes require an exclusively owned reference. Published/read-only media
// can cross worker threads; borrowed views remain alive through their handle.
unsafe impl Send for Frame {}
unsafe impl Sync for Frame {}
impl Frame {
    fn publish(services:Arc<Services>,info:MediaInfo,backing:Backing,ticket:Option<Ticket>)->Result<MediaLease,String> {
        let api=services.api();let frame=Arc::new(Self {services,info:UnsafeCell::new(info),backing:Some(backing),ticket,ready:Mutex::new(None),uses:Mutex::new(Vec::new())});
        unsafe {MediaLease::adopt(Arc::into_raw(frame) as u64,api)}.map_err(|e|format!("{e:?}"))
    }
    fn description(&self)->MediaInfo {let mut info=unsafe {*self.info.get()};if let Some(fence)=self.ready.lock().unwrap().as_ref() {info.ready_fence_fd=fence.as_raw_fd();}info}
}
impl Drop for Frame {
    fn drop(&mut self) {
        let backing=self.backing.take();let ticket=self.ticket.take();let mut fences=std::mem::take(self.uses.get_mut().unwrap());
        if let Some(ready)=self.ready.get_mut().unwrap().take() {fences.push(ready);}
        // Source hardware images know their own acquire fence. Extra GPU uses
        // keep both backing memory and allocation credits until they finish.
        retire::after(fences,move ||{drop(backing);drop(ticket);});
    }
}
unsafe fn frame<'a>(handle:MediaHandle)->&'a Frame {unsafe {&*(handle as *const Frame)}}
unsafe fn services(context:*mut c_void)->Arc<Services> {
    let pointer=context.cast::<Services>();unsafe {Arc::increment_strong_count(pointer);Arc::from_raw(pointer)}
}
unsafe extern "C" fn retain(_context:*mut c_void,handle:MediaHandle) {unsafe {Arc::increment_strong_count(handle as *const Frame);}}
unsafe extern "C" fn release(_context:*mut c_void,handle:MediaHandle) {if handle!=0 {unsafe {drop(Arc::from_raw(handle as *const Frame));}}}
unsafe extern "C" fn release_after(context:*mut c_void,handle:MediaHandle,fd:i32) {
    if handle!=0 && fd>=0 {unsafe {frame(handle)}.uses.lock().unwrap().push(unsafe {OwnedFd::from_raw_fd(fd)});}
    else if fd>=0 {drop(unsafe {OwnedFd::from_raw_fd(fd)});}
    unsafe {release(context,handle);}
}
unsafe extern "C" fn describe(_context:*mut c_void,handle:MediaHandle,out:*mut MediaInfo)->i32 {
    if handle==0 || out.is_null() {return INVALID_ARGUMENT;}unsafe {*out=frame(handle).description();}OK
}
unsafe extern "C" fn allocate(context:*mut c_void,info:*const MediaInfo,out:*mut MediaHandle)->i32 {
    if info.is_null() || out.is_null() {return INVALID_ARGUMENT;}
    match unsafe {services(context)}.allocate(unsafe {&*info}) {Ok(frame)=>{unsafe {*out=frame.into_raw();}OK},Err(code)=>code}
}
unsafe extern "C" fn make_writable(context:*mut c_void,handle:*mut MediaHandle)->i32 {
    if handle.is_null() || unsafe {*handle}==0 {return INVALID_ARGUMENT;}
    let mut owned=unsafe {Arc::from_raw(*handle as *const Frame)};
    let result=(||->Result<(),i32> {
        let info=owned.description();owned.uses.lock().unwrap().retain(|dependency|!fence::ready(dependency));
        if Arc::strong_count(&owned)>1 || !owned.uses.lock().unwrap().is_empty() || info.flags&MEDIA_PRODUCER_POOL!=0 || matches!(&owned.backing,Some(Backing::Slice(_))) {
            let mut target=info;
            if target.memory!=MEMORY_CPU && target.format==FORMAT_NATIVE {target.format=if [16,18].contains(&target.color_transfer) {FORMAT_RGBA_F16}else{FORMAT_RGBA};}
            let mut output=0;let code=unsafe {convert(context,Arc::as_ptr(&owned) as u64,&target,&mut output)};
            if code!=OK {return Err(code);}owned=unsafe {Arc::from_raw(output as *const Frame)};
        }
        let record=Arc::get_mut(&mut owned).ok_or(INTERNAL_ERROR)?;
        match record.backing.as_mut().unwrap() {
            Backing::OwnedAudio(_)|Backing::Metadata(_)=>{},
            Backing::Slice(_)=>return Err(INTERNAL_ERROR),
            Backing::Video(video)=>{if info.memory==MEMORY_CPU {video.make_writable().map_err(|_|UNSUPPORTED)?;let actual=video.describe(info.epoch).map_err(|_|UNSUPPORTED)?;unsafe {(*record.info.get()).planes=actual.planes;}}},
        }Ok(())
    })();
    unsafe {*handle=Arc::into_raw(owned) as u64;}result.map_or_else(|code|code,|_|OK)
}
unsafe extern "C" fn convert(context:*mut c_void,handle:MediaHandle,requested:*const MediaInfo,out:*mut MediaHandle)->i32 {
    if handle==0 || requested.is_null() || out.is_null() {return INVALID_ARGUMENT;}
    let source=unsafe {frame(handle)};let original=source.description();let target=unsafe {&*requested};let owner=unsafe {services(context)};
    let result=(||->Result<MediaLease,i32> {
        if original.kind==MEDIA_VIDEO {
            let Some(Backing::Video(video))=source.backing.as_ref() else {return Err(UNSUPPORTED);};
            let bytes=(target.width as usize).checked_mul(target.height as usize).and_then(|pixels|pixels.checked_mul(if target.format==FORMAT_RGBA_F16 {8}else{4})).ok_or(INVALID_ARGUMENT)?;
            let ticket=owner.reserve(bytes)?;owner.copy_bytes.fetch_add(bytes,Ordering::Relaxed);
            if original.memory==MEMORY_CPU && target.memory!=MEMORY_CPU {owner.uploads.fetch_add(1,Ordering::Relaxed);}if original.memory!=MEMORY_CPU && target.memory==MEMORY_CPU {owner.readbacks.fetch_add(1,Ordering::Relaxed);}
            let video=if target.memory==MEMORY_CPU {
                if original.ready_fence_fd>=0 {let ready=fence::duplicate(original.ready_fence_fd).map_err(|_|INVALID_ARGUMENT)?;fence::wait(&ready).map_err(|_|INTERNAL_ERROR)?;}
                video.convert_frame(target.format,target.width,target.height).map_err(|_|UNSUPPORTED)?}
                else {
                    #[cfg(target_os="android")] {if target.memory!=MEMORY_ANDROID {return Err(UNSUPPORTED);}video.convert_gpu_info(&original,target.format,target.width,target.height).map_err(|_|UNSUPPORTED)?}
                    #[cfg(target_os="linux")] {if target.memory!=MEMORY_DRM {return Err(UNSUPPORTED);}video.convert_gpu_info(&original,target.format,target.width,target.height).map_err(|_|UNSUPPORTED)?}
                };
            let mut info=video.describe(original.epoch).map_err(|_|UNSUPPORTED)?;
            if info.ready_fence_fd>=0 {source.uses.lock().unwrap().push(fence::duplicate(info.ready_fence_fd).map_err(|_|INTERNAL_ERROR)?);}
            info.flags&=!MEDIA_PRODUCER_POOL;info.pts=original.pts;info.duration=original.duration;info.time_base_num=original.time_base_num;info.time_base_den=original.time_base_den;
            return Frame::publish(owner,info,Backing::Video(video),Some(ticket)).map_err(|_|INTERNAL_ERROR);
        }
        if original.kind!=target.kind || original.memory!=MEMORY_CPU || target.memory!=MEMORY_CPU || original.format!=target.format || original.channels!=target.channels || original.sample_rate!=target.sample_rate {return Err(UNSUPPORTED);}
        if original.ready_fence_fd>=0 {let ready=fence::duplicate(original.ready_fence_fd).map_err(|_|INVALID_ARGUMENT)?;fence::wait(&ready).map_err(|_|INTERNAL_ERROR)?;}
        let output=owner.allocate(&original)?;let destination=output.info().map_err(|_|INTERNAL_ERROR)?;
        owner.copy_bytes.fetch_add(if original.kind==MEDIA_AUDIO {original.frames as usize*original.channels as usize*4}else{original.planes[0].length-original.planes[0].offset as usize},Ordering::Relaxed);
        unsafe {std::ptr::copy_nonoverlapping(original.planes[0].data.add(original.planes[0].offset as usize),destination.planes[0].data.add(destination.planes[0].offset as usize),if original.kind==MEDIA_AUDIO {original.frames as usize*original.channels as usize*4}else{original.planes[0].length-original.planes[0].offset as usize});}
        Ok(output)
    })();
    match result {Ok(frame)=>{unsafe {*out=frame.into_raw();}OK},Err(code)=>code}
}
unsafe extern "C" fn set_ready_fence(_context:*mut c_void,handle:MediaHandle,fd:i32)->i32 {
    let fence=if fd>=0 {Some(unsafe {OwnedFd::from_raw_fd(fd)})}else{None};
    if handle==0 || fence.is_none() {return INVALID_ARGUMENT;}
    let owner=unsafe {Arc::from_raw(handle as *const Frame)};
    let unique=Arc::strong_count(&owner)==1;let pointer=Arc::into_raw(owner);
    if !unique {return INVALID_ARGUMENT;}
    let record=unsafe {&*pointer};*record.ready.lock().unwrap()=fence;OK
}
unsafe extern "C" fn gpu_context(_context:*mut c_void,out:*mut NativeGpuContext)->i32 {
    if out.is_null() {return INVALID_ARGUMENT;}
    #[cfg(any(target_os="android",target_os="linux"))]
    {return match miaobb_media_platform::native_gpu::with_gpu(|gpu|gpu.context()) {Ok(info)=>{unsafe {*out=info;}OK},Err(_)=>UNSUPPORTED};}
    #[cfg(not(any(target_os="android",target_os="linux")))] {UNSUPPORTED}
}

unsafe extern "C" fn gpu_compose(context:*mut c_void,handles:*const MediaHandle,gains:*const f64,count:u32,output:MediaHandle)->i32 {
    if handles.is_null() || gains.is_null() || count==0 || count>32 || output==0 {return INVALID_ARGUMENT;}
    let handles=unsafe {std::slice::from_raw_parts(handles,count as usize)};let gains=unsafe {std::slice::from_raw_parts(gains,count as usize)};
    if handles.contains(&0) || handles.contains(&output) || gains.iter().any(|gain|!gain.is_finite()) {return INVALID_ARGUMENT;}
    let owner=unsafe {Arc::from_raw(output as *const Frame)};let unique=Arc::strong_count(&owner)==1;let destination=owner.description();let _=Arc::into_raw(owner);if !unique {return INVALID_ARGUMENT;}
    let inputs=handles.iter().map(|handle|unsafe {frame(*handle)}.description()).collect::<Vec<_>>();
    let result=miaobb_media_platform::native_gpu::with_gpu(|gpu|gpu.compose(&inputs,gains,&destination));
    let fence=match result {Ok(fence)=>fence,Err(_)=>return UNSUPPORTED};
    // One retirement entry retains all borrowed inputs until GPU completion.
    let mut retained=Vec::with_capacity(handles.len());for handle in handles {unsafe {retain(context,*handle);retained.push(MediaLease::adopt(*handle,&services(context).api).unwrap());}}
    let dependency=match fence::duplicate(fence.as_raw_fd()) {Ok(fd)=>fd,Err(_)=>{let _=fence::wait(&fence);return INTERNAL_ERROR;}};
    retire::after(vec![dependency],move ||drop(retained));
    use std::os::fd::IntoRawFd;unsafe {set_ready_fence(context,output,fence.into_raw_fd())}
}

pub fn take_audio(frame:MediaLease)->Result<(Vec<f32>,MediaInfo),String> {
    let info=frame.info().map_err(|e|format!("{e:?}"))?;if info.kind!=MEDIA_AUDIO || info.memory!=MEMORY_CPU || info.format!=FORMAT_F32_INTERLEAVED {return Err("AUDIO_SINK_FORMAT".into());}
    let raw=frame.into_raw();let owner=unsafe {Arc::from_raw(raw as *const Frame)};
    match Arc::try_unwrap(owner) {
        Ok(mut record)=>match record.backing.take().unwrap() {Backing::OwnedAudio(values)=>Ok((values,info)),Backing::Slice(parent)=>{let values=unsafe {std::slice::from_raw_parts(info.planes[0].data.add(info.planes[0].offset as usize).cast::<f32>(),info.frames as usize*info.channels as usize)}.to_vec();drop(parent);Ok((values,info))},_=>Err("AUDIO_SINK_FORMAT".into())},
        Err(owner)=>{let source=unsafe {std::slice::from_raw_parts(info.planes[0].data.add(info.planes[0].offset as usize).cast::<f32>(),info.frames as usize*info.channels as usize)};let result=source.to_vec();drop(owner);Ok((result,info))},
    }
}
pub fn video(lease:&MediaLease)->Result<&OwnedVideoFrame,String> {
    match unsafe {frame(lease.handle())}.backing.as_ref() {Some(Backing::Video(video))=>Ok(video),_=>Err("VIDEO_SINK_FORMAT".into())}
}

pub fn allocate_owned(services:&Arc<Services>,info:&MediaInfo)->Result<MediaLease,i32> {services.allocate(info)}
pub fn ready(lease:&MediaLease)->bool {lease.info().is_ok_and(|info|info.ready_fence_fd<0 || fence::ready_raw(info.ready_fence_fd))}
