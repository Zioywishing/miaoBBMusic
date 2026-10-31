use miaobb_plugin_contracts::MediaInfo;
use std::{
    ffi::{CString, c_char, c_void},
    marker::PhantomData,
    ptr::NonNull,
    sync::{Arc,atomic::{AtomicI32,AtomicU64,Ordering}},
};

#[repr(C)]
#[derive(Clone, Copy)]
struct FrameView {
    planes: [*mut u8; 8],
    strides: [i32; 8],
    kind: i32,
    format: i32,
    width: i32,
    height: i32,
    channels: i32,
    sample_rate: i32,
    frames: i32,
    pts_us: i64,
    duration_us: i64,
    color_space: i32,
    color_range: i32,
}
unsafe extern "C" {
    fn mbb_error_stream_absent(code:i32)->i32;
    fn mbb_tempo_create(factor:f64,rate:i32,channels:i32,result:*mut *mut c_void)->i32;
    fn mbb_tempo_free(tempo:*mut c_void);
    fn mbb_tempo_submit(tempo:*mut c_void,data:*const f32,frames:i32)->i32;
    fn mbb_tempo_receive(tempo:*mut c_void,data:*mut *const f32,frames:*mut i32)->i32;
    fn mbb_decoder_open_native(url:*const c_char,kind:i32,rate:i32,channels:i32,control:*const Control,epoch:u64,window:*mut c_void,wake:unsafe extern "C" fn(*mut c_void),wake_context:*mut c_void,result:*mut *mut c_void)->i32;
    fn mbb_decoder_has_images(decoder:*mut c_void)->i32;
    fn mbb_decoder_acquire_image(decoder:*mut c_void,image:*mut *mut c_void,fence:*mut i32,info:*mut MediaInfo,pts_us:i64)->i32;
    fn mbb_video_has_hardware(frame:*mut c_void)->i32;
    fn mbb_video_wait_hardware(frame:*mut c_void)->i32;
    fn mbb_video_is_surface(frame:*mut c_void)->i32;
    fn mbb_video_present_surface(frame:*mut c_void)->i32;
    fn mbb_video_to_image(frame:*mut c_void,pts_us:i64)->i32;
    fn mbb_decoder_open_control(url:*const c_char,kind:i32,rate:i32,channels:i32,control:*const Control,epoch:u64,result:*mut *mut c_void)->i32;
    fn mbb_decoder_set_epoch(decoder:*mut c_void,epoch:u64);
    fn mbb_decoder_retain_video(decoder:*mut c_void)->*mut c_void;
    fn mbb_video_release(frame:*mut c_void);
    fn mbb_video_metadata_frame(width:i32,height:i32)->*mut c_void;
    fn mbb_video_clone(frame:*mut c_void,writable:i32)->*mut c_void;
    fn mbb_video_writable(frame:*mut c_void)->i32;
    fn mbb_video_hw_fourcc(frame:*mut c_void)->u32;
    fn mbb_video_describe(frame:*mut c_void,info:*mut MediaInfo)->i32;
    fn mbb_video_allocate(format:u32,width:i32,height:i32)->*mut c_void;
    fn mbb_video_set_info(frame:*mut c_void,info:*const MediaInfo);
    fn mbb_video_map_drm(frame:*mut c_void)->*mut c_void;
    fn mbb_video_transfer_cpu(frame:*mut c_void)->*mut c_void;
    fn mbb_video_convert_frame(frame:*mut c_void,format:u32,width:i32,height:i32)->*mut c_void;
    fn mbb_converter_create()->*mut c_void;
    fn mbb_converter_free(converter:*mut c_void);
    fn mbb_video_convert(converter:*mut c_void,frame:*mut c_void,destination:*mut u8,capacity:usize,stride:i32,width:i32,height:i32,rgba:i32)->i32;
    fn mbb_decoder_open(
        url: *const c_char,
        kind: i32,
        rate: i32,
        channels: i32,
        result: *mut *mut c_void,
    ) -> i32;
    fn mbb_decoder_close(decoder: *mut c_void);
    fn mbb_decoder_next(decoder: *mut c_void, view: *mut FrameView) -> i32;
    fn mbb_decoder_seek(decoder: *mut c_void, position_us: i64) -> i32;
}

#[derive(Debug)]
pub struct DecodeError(pub i32);
impl DecodeError {pub fn stream_absent(&self)->bool {unsafe {mbb_error_stream_absent(self.0)!=0}}pub fn temporary_io(&self)->bool {matches!(self.0,-11|-110|-104|-101|-100|-113|-32|-5)}}
pub struct Decoder {
    handle: NonNull<c_void>,
    _control:Option<CancelToken>,
    _surface:Option<Surface>,
    _wake:Box<std::thread::Thread>,_epoch:u64,
}
#[derive(Clone)]
pub struct Surface {#[cfg(target_os="android")]pub window:crate::android_video::Window}
#[repr(C)]
struct Control { epoch:AtomicU64, stop:AtomicI32 }
#[derive(Clone)]
pub struct CancelToken(Arc<Control>);
impl CancelToken {
    pub fn new(epoch:u64)->Self {Self(Arc::new(Control {epoch:AtomicU64::new(epoch),stop:AtomicI32::new(0)}))}
    pub fn epoch(&self)->u64 {self.0.epoch.load(Ordering::Relaxed)}
    pub fn request_epoch(&self,epoch:u64) {self.0.epoch.store(epoch,Ordering::Release);}
    pub fn stop(&self) {self.0.stop.store(1,Ordering::Release);}
    pub fn stopped(&self)->bool {self.0.stop.load(Ordering::Acquire)!=0}
}
pub enum Frame<'a> {
    Audio(AudioFrame<'a>),
    Video(VideoFrame<'a>),
}
pub struct AudioFrame<'a> {
    pub samples: &'a [f32],
    pub channels: u32,
    pub sample_rate: u32,
    pub pts_us: i64,
    pub duration_us: i64,
}
pub struct VideoFrame<'a> {
    pub planes: [*const u8; 8],
    pub strides: [i32; 8],
    pub format: i32,
    pub width: u32,
    pub height: u32,
    pub pts_us: i64,
    pub duration_us: i64,
    pub color_space: i32,
    pub color_range: i32,
    _owner: PhantomData<&'a mut Decoder>,
}
unsafe extern "C" fn decoder_wake(context:*mut c_void) {unsafe {(&*context.cast::<std::thread::Thread>()).unpark();}}
impl Decoder {
    pub fn controlled(url:&str,audio:bool,rate:u32,channels:u32,control:CancelToken,epoch:u64)->Result<Self,DecodeError> {
        Self::controlled_surface(url,audio,rate,channels,control,epoch,None)
    }
    pub fn controlled_surface(url:&str,audio:bool,rate:u32,channels:u32,control:CancelToken,epoch:u64,surface:Option<Surface>)->Result<Self,DecodeError> {
        let url=CString::new(url).map_err(|_|DecodeError(-22))?;
        let mut handle=std::ptr::null_mut();
        #[cfg(target_os="android")]let window=surface.as_ref().map_or(std::ptr::null_mut(),|surface|surface.window.as_ptr());
        #[cfg(not(target_os="android"))]let window=std::ptr::null_mut();
        let mut wake=Box::new(std::thread::current());
        let code=unsafe {mbb_decoder_open_native(url.as_ptr(),if audio {0}else{1},rate as i32,channels as i32,Arc::as_ptr(&control.0),epoch,window,decoder_wake,(&mut *wake as *mut std::thread::Thread).cast(),&mut handle)};
        if code<0 {return Err(DecodeError(code));}
        Ok(Self {handle:NonNull::new(handle).ok_or(DecodeError(-22))?,_control:Some(control),_surface:surface,_wake:wake,_epoch:epoch})
    }
    pub fn audio(url: &str, sample_rate: u32, channels: u32) -> Result<Self, DecodeError> {
        Self::open(url, 0, sample_rate, channels)
    }
    pub fn video(url: &str) -> Result<Self, DecodeError> {
        Self::open(url, 1, 0, 0)
    }
    fn open(url: &str, kind: i32, rate: u32, channels: u32) -> Result<Self, DecodeError> {
        Self::controlled(url,kind==0,rate,channels,CancelToken::new(0),0)
    }
    /// Returned media is borrowed until the next decode/seek; callers transfer into a
    /// pooled graph buffer before retaining it asynchronously. No encoded intermediary.
    pub fn next_frame(&mut self) -> Result<Option<Frame<'_>>, DecodeError> {
        let mut view = std::mem::MaybeUninit::<FrameView>::uninit();
        let code = unsafe { mbb_decoder_next(self.handle.as_ptr(), view.as_mut_ptr()) };
        if code < 0 {
            return Err(DecodeError(code));
        }
        if code == 0 {
            return Ok(None);
        }
        let view = unsafe { view.assume_init() };
        if view.kind == 0 {
            let count = (view.frames as usize)
                .checked_mul(view.channels as usize)
                .ok_or(DecodeError(-22))?;
            let samples =
                unsafe { std::slice::from_raw_parts(view.planes[0].cast::<f32>(), count) };
            Ok(Some(Frame::Audio(AudioFrame {
                samples,
                channels: view.channels as u32,
                sample_rate: view.sample_rate as u32,
                pts_us: view.pts_us,
                duration_us: view.duration_us,
            })))
        } else {
            Ok(Some(Frame::Video(VideoFrame {
                planes: view.planes.map(|p| p as *const u8),
                strides: view.strides,
                format: view.format,
                width: view.width as u32,
                height: view.height as u32,
                pts_us: view.pts_us,
                duration_us: view.duration_us,
                color_space: view.color_space,
                color_range: view.color_range,
                _owner: PhantomData,
            })))
        }
    }
    pub fn seek(&mut self, position_us: i64) -> Result<(), DecodeError> {
        if let Some(control)=&self._control {self._epoch=control.epoch();unsafe {mbb_decoder_set_epoch(self.handle.as_ptr(),self._epoch)};}
        let code = unsafe { mbb_decoder_seek(self.handle.as_ptr(), position_us) };
        if code < 0 {
            Err(DecodeError(code))
        } else {
            Ok(())
        }
    }
    pub fn read_audio_into(&mut self,pcm:&mut Vec<f32>)->Result<Option<AudioInfo>,DecodeError> {
        match self.next_frame()? {
            Some(Frame::Audio(frame))=>{
                pcm.clear();pcm.extend_from_slice(frame.samples);
                Ok(Some(AudioInfo {pts_us:frame.pts_us,duration_us:frame.duration_us,sample_rate:frame.sample_rate,channels:frame.channels}))
            },None=>Ok(None),_=>Err(DecodeError(-22)),
        }
    }
    pub fn read_video(&mut self)->Result<Option<OwnedVideoFrame>,DecodeError> {
        let info=match self.next_frame()? {
            Some(Frame::Video(f))=>(f.width,f.height,f.pts_us,f.duration_us),None=>return Ok(None),_=>return Err(DecodeError(-22)),
        };
        let handle=NonNull::new(unsafe {mbb_decoder_retain_video(self.handle.as_ptr())}).ok_or(DecodeError(-12))?;
        let mut frame=OwnedVideoFrame::av(handle,info.0,info.1,info.2,info.3,unsafe {mbb_video_is_surface(handle.as_ptr())}!=0);
        #[cfg(target_os="android")]
        if frame.native_surface && unsafe {mbb_decoder_has_images(self.handle.as_ptr())}!=0 {
            let mut description=MediaInfo::default();unsafe {mbb_video_describe(handle.as_ptr(),&mut description);}
            let code=unsafe {mbb_video_to_image(handle.as_ptr(),frame.pts_us)};if code<0 {return Err(DecodeError(code));}
            loop {
                if self._control.as_ref().is_some_and(|control|control.stopped() || control.epoch()!=self._epoch) {return Err(DecodeError(-1414092869));}
                let mut image=std::ptr::null_mut();let mut fence=-1;
                let code=unsafe {mbb_decoder_acquire_image(self.handle.as_ptr(),&mut image,&mut fence,&mut description,frame.pts_us)};
                if code==miaobb_plugin_contracts::AGAIN {std::thread::park_timeout(std::time::Duration::from_millis(20));continue;}
                if code<0 {return Err(DecodeError(code));}
                frame.image=Some(Arc::new(unsafe {crate::android_gpu::HardwareFrame::image(image,description,fence)}.map_err(|_|DecodeError(-22))?));
                frame.native_surface=false;break;
            }
        }
        #[cfg(target_os="linux")]
        if unsafe {mbb_video_has_hardware(handle.as_ptr())}!=0 {
            let mut mapped=match frame.map_drm() {
                Ok(mapped)=>mapped,
                Err(_)=>{
                    let handle=NonNull::new(unsafe {mbb_video_transfer_cpu(frame.handle.as_ptr())}).ok_or(DecodeError(-38))?;
                    HARDWARE_READBACKS.fetch_add(1,std::sync::atomic::Ordering::Relaxed);
                    return Ok(Some(OwnedVideoFrame::av(handle,frame.width,frame.height,frame.pts_us,frame.duration_us,false)));
                }
            };let info=mapped.describe(0)?;
            let mut merged=None;let mut objects=std::collections::HashSet::new();let mut supported=true;
            for plane in &info.planes[..info.plane_count as usize] {if objects.insert(plane.fd) {
                match crate::fence::export_dma(plane.fd) {Ok(fd)=>{merged=crate::fence::merge(merged,Some(fd)).map_err(|_|DecodeError(-5))?;},Err(_)=>{supported=false;break;}}
            }}
            if supported {mapped.producer_fence=merged;}
            else {let code=unsafe {mbb_video_wait_hardware(frame.handle.as_ptr())};if code<0 {return Err(DecodeError(code));}}
            frame=mapped;
        }
        Ok(Some(frame))
    }
}
impl Drop for Decoder {
    fn drop(&mut self) {
        unsafe { mbb_decoder_close(self.handle.as_ptr()) };
    }
}
#[derive(Clone,Copy,Debug)]
pub struct AudioInfo {pub pts_us:i64,pub duration_us:i64,pub sample_rate:u32,pub channels:u32}
pub struct OwnedVideoFrame {
    handle:NonNull<c_void>,pub width:u32,pub height:u32,pub pts_us:i64,pub duration_us:i64,pub native_surface:bool,
    #[cfg(target_os="android")]image:Option<Arc<crate::android_gpu::HardwareFrame>>,
    #[cfg(target_os="linux")]drm:Option<Arc<crate::linux_gpu::DmaFrame>>,
    format_override:u32,producer_fence:Option<std::os::fd::OwnedFd>,release_fences:std::sync::Mutex<Vec<std::os::fd::OwnedFd>>,
}
// Each AVFrame is owned here; backing storage references are immutable while
// shared. Writes go through exclusive/COW operations. Hardware images retain
// their ImageReader and carry producer/consumer fences.
unsafe impl Send for OwnedVideoFrame {}
unsafe impl Sync for OwnedVideoFrame {}
impl OwnedVideoFrame {
    fn av(handle:NonNull<c_void>,width:u32,height:u32,pts_us:i64,duration_us:i64,native_surface:bool)->Self {
        Self {handle,width,height,pts_us,duration_us,native_surface,#[cfg(target_os="android")]image:None,#[cfg(target_os="linux")]drm:None,format_override:0,producer_fence:None,release_fences:std::sync::Mutex::new(Vec::new())}
    }
    pub fn hardware(&self)->bool {
        #[cfg(target_os="android")]if self.image.is_some() {return true;}
        self.native_surface || self.describe(0).is_ok_and(|info|info.memory!=miaobb_plugin_contracts::MEMORY_CPU)
    }
    pub fn ready(&self)->bool {
        if self.producer_fence.as_ref().is_some_and(|fd|!crate::fence::ready(fd)) {return false;}
        #[cfg(target_os="linux")]if let Some(drm)=&self.drm {return drm.ready();}
        #[cfg(target_os="android")]if let Some(image)=&self.image {return image.ready();}
        true
    }
    pub fn present_surface(&self)->Result<(),DecodeError> {let code=unsafe {mbb_video_present_surface(self.handle.as_ptr())};if code<0 {Err(DecodeError(code))}else{Ok(())}}
    pub fn describe(&self,epoch:u64)->Result<MediaInfo,DecodeError> {
        #[cfg(target_os="linux")]
        if let Some(drm)=&self.drm {let mut info=drm.info();info.epoch=epoch;info.pts=self.pts_us;info.duration=self.duration_us;info.time_base_num=1;info.time_base_den=1_000_000;return Ok(info);}
        #[cfg(target_os="android")]
        if let Some(image)=&self.image {let mut info=image.info();info.epoch=epoch;info.pts=self.pts_us;info.duration=self.duration_us;info.time_base_num=1;info.time_base_den=1_000_000;return Ok(info);}
        let mut info=MediaInfo::default();let code=unsafe {mbb_video_describe(self.handle.as_ptr(),&mut info)};
        if code<0 {return Err(DecodeError(code));}
        info.epoch=epoch;info.pts=self.pts_us;info.duration=self.duration_us;info.time_base_num=1;info.time_base_den=1_000_000;if self.format_override!=0 {info.format=self.format_override;}if let Some(fd)=&self.producer_fence {info.ready_fence_fd=std::os::fd::AsRawFd::as_raw_fd(fd);}Ok(info)
    }
    pub fn allocate(info:&MediaInfo)->Result<Self,DecodeError> {
        if info.width==0 || info.height==0 || info.width>i32::MAX as u32 || info.height>i32::MAX as u32 || info.time_base_den<=0 || info.time_base_num<=0 {return Err(DecodeError(-22));}
        let handle=NonNull::new(unsafe {mbb_video_allocate(info.format,info.width as i32,info.height as i32)}).ok_or(DecodeError(-12))?;
        unsafe {mbb_video_set_info(handle.as_ptr(),info);}
        Ok(Self::av(handle,info.width,info.height,((info.pts as i128*info.time_base_num as i128*1_000_000)/info.time_base_den as i128) as i64,((info.duration as i128*info.time_base_num as i128*1_000_000)/info.time_base_den as i128) as i64,false))
    }
    #[cfg(target_os="android")]
    pub fn allocate_gpu(info:&MediaInfo)->Result<Self,DecodeError> {
        let image=crate::android_gpu::HardwareFrame::allocate(*info).map_err(|_|DecodeError(-12))?;
        let handle=NonNull::new(unsafe {mbb_video_metadata_frame(info.width as i32,info.height as i32)}).ok_or(DecodeError(-12))?;
        unsafe {mbb_video_set_info(handle.as_ptr(),info);}
        let mut frame=Self::av(handle,if info.crop_rect[2]>0 {info.crop_rect[2]}else{info.width},if info.crop_rect[3]>0 {info.crop_rect[3]}else{info.height},((info.pts as i128*info.time_base_num as i128*1_000_000)/info.time_base_den as i128) as i64,((info.duration as i128*info.time_base_num as i128*1_000_000)/info.time_base_den as i128) as i64,false);
        frame.image=Some(Arc::new(image));Ok(frame)
    }
    #[cfg(target_os="linux")]
    pub fn allocate_gpu(info:&MediaInfo)->Result<Self,DecodeError> {
        let drm=crate::linux_gpu::DmaFrame::allocate(*info).map_err(|_|DecodeError(-12))?;
        let handle=NonNull::new(unsafe {mbb_video_metadata_frame(info.width as i32,info.height as i32)}).ok_or(DecodeError(-12))?;unsafe {mbb_video_set_info(handle.as_ptr(),info);}
        let mut frame=Self::av(handle,info.width,info.height,((info.pts as i128*info.time_base_num as i128*1_000_000)/info.time_base_den as i128) as i64,((info.duration as i128*info.time_base_num as i128*1_000_000)/info.time_base_den as i128) as i64,false);
        frame.drm=Some(Arc::new(drm));Ok(frame)
    }
    pub fn clone_frame(&self,writable:bool)->Result<Self,DecodeError> {
        #[cfg(target_os="linux")]
        if writable && self.describe(0)?.memory==miaobb_plugin_contracts::MEMORY_DRM {let info=self.describe(0)?;return self.convert_gpu(if [16,18].contains(&info.color_transfer) {miaobb_plugin_contracts::FORMAT_RGBA_F16}else{miaobb_plugin_contracts::FORMAT_RGBA},self.width,self.height);}
        #[cfg(target_os="android")]
        if writable && self.image.is_some() {let info=self.describe(0)?;return self.convert_gpu(if info.color_transfer==16 || info.color_transfer==18 {miaobb_plugin_contracts::FORMAT_RGBA_F16}else{miaobb_plugin_contracts::FORMAT_RGBA},self.width,self.height);}
        let handle=NonNull::new(unsafe {mbb_video_clone(self.handle.as_ptr(),i32::from(writable))}).ok_or(DecodeError(-12))?;
        let mut result=Self::av(handle,self.width,self.height,self.pts_us,self.duration_us,self.native_surface);
        #[cfg(target_os="android")] {result.image=self.image.clone();}
        #[cfg(target_os="linux")] {result.drm=self.drm.clone();}
        result.format_override=self.format_override;
        if let Some(fd)=&self.producer_fence {result.producer_fence=Some(crate::fence::duplicate(std::os::fd::AsRawFd::as_raw_fd(fd)).map_err(|_|DecodeError(-5))?);}
        Ok(result)
    }
    pub fn make_writable(&mut self)->Result<(),DecodeError> {
        #[cfg(target_os="linux")]if self.drm.is_some() {return Err(DecodeError(-38));}
        #[cfg(target_os="android")]
        if self.image.is_some() {return Err(DecodeError(-38));}
        let code=unsafe {mbb_video_writable(self.handle.as_ptr())};if code<0 {Err(DecodeError(code))}else{Ok(())}
    }
    pub fn map_drm(&self)->Result<Self,DecodeError> {
        let handle=NonNull::new(unsafe {mbb_video_map_drm(self.handle.as_ptr())}).ok_or(DecodeError(-38))?;
        let mut result=Self::av(handle,self.width,self.height,self.pts_us,self.duration_us,false);result.format_override=if self.format_override!=0 {self.format_override}else{unsafe {mbb_video_hw_fourcc(self.handle.as_ptr())}};Ok(result)
    }
    pub fn convert_frame(&self,format:u32,width:u32,height:u32)->Result<Self,DecodeError> {
        #[cfg(target_os="linux")]
        if self.describe(0)?.memory==miaobb_plugin_contracts::MEMORY_DRM {
            let input=self.describe(0)?;let mut description=input;description.memory=miaobb_plugin_contracts::MEMORY_CPU;description.format=format;description.width=width;description.height=height;description.crop_rect=[0,0,width,height];description.color_matrix=0;description.color_range=2;
            let result=Self::allocate(&description)?;let mut output=result.describe(0)?;crate::linux_gpu::with_gpu(|gpu|gpu.readback(&input,&mut output)).map_err(|_|DecodeError(-38))?;return Ok(result);
        }
        #[cfg(target_os="android")]
        if self.image.is_some() {
            let input=self.describe(0)?;let mut description=input;description.memory=miaobb_plugin_contracts::MEMORY_CPU;description.format=format;description.width=width;description.height=height;description.crop_rect=[0,0,width,height];description.color_matrix=0;description.color_range=2;
            let result=Self::allocate(&description)?;let mut output=result.describe(0)?;
            crate::android_gpu::with_gpu(|gpu|gpu.readback(&input,&mut output)).map_err(|_|DecodeError(-38))?;return Ok(result);
        }
        let handle=NonNull::new(unsafe {mbb_video_convert_frame(self.handle.as_ptr(),format,width as i32,height as i32)}).ok_or(DecodeError(-38))?;
        Ok(Self::av(handle,width,height,self.pts_us,self.duration_us,false))
    }
    #[cfg(any(target_os="android",target_os="linux"))]
    pub fn convert_gpu(&self,format:u32,width:u32,height:u32)->Result<Self,DecodeError> {
        self.convert_gpu_info(&self.describe(0)?,format,width,height)
    }
    #[cfg(any(target_os="android",target_os="linux"))]
    pub fn convert_gpu_info(&self,info:&MediaInfo,format:u32,width:u32,height:u32)->Result<Self,DecodeError> {
        let mut target=*info;
        #[cfg(target_os="android")] {target.memory=miaobb_plugin_contracts::MEMORY_ANDROID;}
        #[cfg(target_os="linux")] {target.memory=miaobb_plugin_contracts::MEMORY_DRM;}target.format=format;target.width=width;target.height=height;target.crop_rect=[0,0,width,height];target.color_matrix=0;target.color_range=2;
        let mut output=Self::allocate_gpu(&target)?;
        let source=if info.memory==miaobb_plugin_contracts::MEMORY_CPU && ![miaobb_plugin_contracts::FORMAT_RGBA,miaobb_plugin_contracts::FORMAT_RGBA_F16].contains(&info.format) {Some(self.convert_frame(if [16,18].contains(&info.color_transfer) {miaobb_plugin_contracts::FORMAT_RGBA_F16}else{miaobb_plugin_contracts::FORMAT_RGBA},width,height)?)}else{None};
        let source_info=if let Some(source)=&source {source.describe(0)?}else{*info};
        let fence=crate::native_gpu::with_gpu(|gpu|gpu.blit(&source_info,&output.describe(0).map_err(|e|format!("{e:?}"))?)).map_err(|_|DecodeError(-38))?;
        #[cfg(target_os="android")]
        if let Some(image)=&self.image {image.release_after(crate::fence::duplicate(std::os::fd::AsRawFd::as_raw_fd(&fence)).map_err(|_|DecodeError(-5))?);}
        #[cfg(target_os="linux")]
        if let Some(drm)=&self.drm {drm.release_after(crate::fence::duplicate(std::os::fd::AsRawFd::as_raw_fd(&fence)).map_err(|_|DecodeError(-5))?);}
        self.release_fences.lock().unwrap().push(crate::fence::duplicate(std::os::fd::AsRawFd::as_raw_fd(&fence)).map_err(|_|DecodeError(-5))?);
        output.set_ready_fence(fence)?;Ok(output)
    }
    pub fn set_ready_fence(&mut self,fence:std::os::fd::OwnedFd)->Result<(),DecodeError> {
        #[cfg(target_os="linux")]
        if let Some(drm)=self.drm.as_mut().and_then(Arc::get_mut) {return drm.set_fence(Some(fence)).map_err(|_|DecodeError(-5));}
        #[cfg(target_os="android")]
        if let Some(image)=self.image.as_mut().and_then(Arc::get_mut) {return image.set_fence(Some(fence)).map_err(|_|DecodeError(-5));}
        Err(DecodeError(-38))
    }
    pub fn release_after(mut self,fence:std::os::fd::OwnedFd) {
        #[cfg(target_os="linux")]
        if let Some(drm)=&self.drm {drm.release_after(fence);return;}
        #[cfg(target_os="android")]
        if let Some(image)=&self.image {image.release_after(fence);return;}
        self.release_fences.get_mut().unwrap().push(fence);
    }
}
impl Drop for OwnedVideoFrame {
    fn drop(&mut self) {
        let handle=self.handle.as_ptr() as usize;
        let mut fences=std::mem::take(self.release_fences.get_mut().unwrap());if let Some(fd)=self.producer_fence.take() {fences.push(fd);}crate::retire::after(fences,move ||unsafe {mbb_video_release(handle as *mut c_void)});
    }
}
pub struct VideoConverter {handle:NonNull<c_void>}
impl VideoConverter {
    pub fn new()->Result<Self,DecodeError> {Ok(Self {handle:NonNull::new(unsafe {mbb_converter_create()}).ok_or(DecodeError(-12))?})}
    pub fn convert(&mut self,frame:&OwnedVideoFrame,output:&mut [u8],stride:u32,width:u32,height:u32,rgba:bool)->Result<(),DecodeError> {
        #[cfg(target_os="android")]
        let cpu=if frame.image.is_some() {Some(frame.convert_frame(if rgba {miaobb_plugin_contracts::FORMAT_RGBA}else{miaobb_plugin_contracts::FORMAT_BGRA},width,height)?)}else{None};
        #[cfg(target_os="android")]let frame=cpu.as_ref().unwrap_or(frame);
        let code=unsafe {mbb_video_convert(self.handle.as_ptr(),frame.handle.as_ptr(),output.as_mut_ptr(),output.len(),stride as i32,width as i32,height as i32,i32::from(rgba))};
        if code<0 {Err(DecodeError(code))} else {Ok(())}
    }
}
impl Drop for VideoConverter {fn drop(&mut self) {unsafe {mbb_converter_free(self.handle.as_ptr())};}}
pub struct Tempo {handle:NonNull<c_void>,channels:usize}
impl Tempo {
    pub fn new(factor:f64,rate:u32,channels:u32)->Result<Self,DecodeError> {
        if !factor.is_finite() || rate>i32::MAX as u32 || channels>i32::MAX as u32 {return Err(DecodeError(-22));}
        let mut handle=std::ptr::null_mut();let code=unsafe {mbb_tempo_create(factor,rate as i32,channels as i32,&mut handle)};
        if code<0 {Err(DecodeError(code))} else {Ok(Self {handle:NonNull::new(handle).ok_or(DecodeError(-12))?,channels:channels as usize})}
    }
    pub fn submit(&mut self,pcm:&[f32])->Result<(),DecodeError> {
        if !pcm.len().is_multiple_of(self.channels) || pcm.len()/self.channels>i32::MAX as usize {return Err(DecodeError(-22));}
        let code=unsafe {mbb_tempo_submit(self.handle.as_ptr(),pcm.as_ptr(),(pcm.len()/self.channels) as i32)};
        if code<0 {Err(DecodeError(code))} else {Ok(())}
    }
    pub fn receive_into(&mut self,output:&mut Vec<f32>)->Result<bool,DecodeError> {
        let mut data=std::ptr::null();let mut frames=0;let code=unsafe {mbb_tempo_receive(self.handle.as_ptr(),&mut data,&mut frames)};
        if code<0 {return Err(DecodeError(code));}if code==0 {return Ok(false);}
        output.clear();output.extend_from_slice(unsafe {std::slice::from_raw_parts(data,frames as usize*self.channels)});Ok(true)
    }
}
impl Drop for Tempo {fn drop(&mut self) {unsafe {mbb_tempo_free(self.handle.as_ptr())};}}

static HARDWARE_READBACKS:std::sync::atomic::AtomicU64=std::sync::atomic::AtomicU64::new(0);
pub fn hardware_readback_frames()->u64 {HARDWARE_READBACKS.load(std::sync::atomic::Ordering::Relaxed)}
