use crate::frames::{self,Services};
use miaobb_media_platform::{fence,resample::Resampler};
use miaobb_plugin_contracts::*;
use miaobb_plugin_host::{Error,media_node::MediaLease,media_graph::{Adapted,FrameFactory}};
use std::{collections::HashMap,sync::Arc};

pub struct Factory {pub services:Arc<Services>,converters:HashMap<usize,Resampler>}
impl Factory {
    pub fn new(services:Arc<Services>)->Self {Self {services,converters:HashMap::new()}}
    fn error(error:impl std::fmt::Debug)->Error {Error::Load(format!("FRAME_CONVERSION:{error:?}"))}
    fn resampled(&mut self,key:usize,frame:MediaLease,rate:u32,channels:u32)->Result<Adapted,Error> {
        let info=frame.info()?;let input=(info.sample_rate,info.channels);let output=(rate,channels);
        if self.converters.get(&key).is_some_and(|c|c.input!=input || c.output!=output) {return Err(Error::InvalidBlock);}
        if !self.converters.contains_key(&key) {
            let pts=((info.pts as i128*info.time_base_num as i128*rate as i128)/info.time_base_den as i128) as i64;
            self.converters.insert(key,Resampler::new(input,output,pts,info.epoch).map_err(Self::error)?);
        }
        let samples=unsafe {std::slice::from_raw_parts(info.planes[0].data.add(info.planes[0].offset as usize).cast::<f32>(),info.frames as usize*info.channels as usize)};
        let (values,pts,epoch)=self.converters.get_mut(&key).unwrap().process(samples).map_err(Self::error)?;
        if values.is_empty() {Ok(Adapted::Consumed)}else{Ok(Adapted::Ready(self.audio(values,pts,epoch,rate,channels)?))}
    }
}
impl FrameFactory for Factory {
    fn video_budget(&mut self,retained:usize,queue_us:u64) {self.services.video_budget(retained,queue_us);}
    fn host(&self)->*const MediaHostApi {self.services.api()}
    fn audio(&mut self,values:Vec<f32>,pts:i64,epoch:u64,rate:u32,channels:u32)->Result<MediaLease,Error> {self.services.audio(values,pts,epoch,rate,channels).map_err(Self::error)}
    fn adapt(&mut self,key:usize,frame:MediaLease,port:&MediaPort)->Result<Adapted,Error> {
        let info=frame.info()?;if info.kind!=port.kind {return Err(Error::InvalidBlock);}
        let accepts_storage=port.storage_mask==0 || port.storage_mask&(1u32<<(info.memory-1))!=0;
        let accepts_format=port.format==FORMAT_NATIVE || port.format==info.format;
        if info.kind==MEDIA_AUDIO {
            if info.memory!=MEMORY_CPU || info.format!=FORMAT_F32_INTERLEAVED {return Err(Error::InvalidBlock);}
            if !frames::ready(&frame) {return Ok(Adapted::Waiting(frame));}
            let rate=if port.sample_rate>0 {port.sample_rate}else{info.sample_rate};let channels=if port.channels>0 {port.channels}else{info.channels};
            if rate==info.sample_rate && channels==info.channels {return Ok(Adapted::Ready(frame));}
            return self.resampled(key,frame,rate,channels);
        }
        let retain_copy=info.flags&MEDIA_PRODUCER_POOL!=0 && port.retained_frames>4;
        if accepts_storage && accepts_format && !retain_copy {
            if info.memory==MEMORY_CPU && !frames::ready(&frame) {return Ok(Adapted::Waiting(frame));}
            return Ok(Adapted::Ready(frame));
        }
        let mut target=info;
        if !accepts_storage {
            if port.storage_mask&1!=0 {target.memory=MEMORY_CPU;}
            else {
                #[cfg(target_os="android")] {if port.storage_mask&(1<<(MEMORY_ANDROID-1))!=0 {target.memory=MEMORY_ANDROID;}else{return Err(Error::Plugin(UNSUPPORTED));}}
                #[cfg(target_os="linux")] {if port.storage_mask&(1<<(MEMORY_DRM-1))!=0 {target.memory=MEMORY_DRM;}else{return Err(Error::Plugin(UNSUPPORTED));}}
            }
        }
        target.format=if port.format!=FORMAT_NATIVE {port.format}else if [16,18].contains(&info.color_transfer) {FORMAT_RGBA_F16}else{FORMAT_RGBA};
        if target.memory==MEMORY_CPU && info.ready_fence_fd>=0 && !frames::ready(&frame) {return Ok(Adapted::Waiting(frame));}
        match frame.convert(&target) {Ok(converted)=>Ok(Adapted::Ready(converted)),Err(Error::Plugin(AGAIN))=>Ok(Adapted::Waiting(frame)),Err(error)=>Err(error)}
    }
    fn drain(&mut self,key:usize)->Result<Option<MediaLease>,Error> {
        let Some(converter)=self.converters.get_mut(&key) else {return Ok(None);};let output=converter.output;
        let (values,pts,epoch)=converter.process(&[]).map_err(Self::error)?;
        if values.is_empty() {self.converters.remove(&key);Ok(None)}else{Ok(Some(self.audio(values,pts,epoch,output.0,output.1)?))}
    }
    fn mix_audio(&mut self,inputs:&[MediaLease],gains:&[f64],previous:&[f64],count:usize)->Result<MediaLease,Error> {
        let first=inputs[0].info()?;let mut values=vec![0f32;count*first.channels as usize];
        for (port,(input,gain)) in inputs.iter().zip(gains).enumerate() {
            let info=input.info()?;if info.channels!=first.channels || info.sample_rate!=first.sample_rate || info.frames<(count as u32) {return Err(Error::InvalidBlock);}
            let samples=unsafe {std::slice::from_raw_parts(info.planes[0].data.add(info.planes[0].offset as usize).cast::<f32>(),values.len())};
            let initial=previous.get(port).copied().unwrap_or(*gain);
            if initial==*gain {for (out,sample) in values.iter_mut().zip(samples) {*out+=*sample*(*gain as f32);}}
            else {let ramp=(first.sample_rate as f64*0.005).max(1.0);for (index,(out,sample)) in values.iter_mut().zip(samples).enumerate() {let fraction=((index/first.channels as usize+1) as f64/ramp).min(1.0);*out+=*sample*((initial+(*gain-initial)*fraction) as f32);}}
        }
        let pts=((first.pts as i128*first.time_base_num as i128*first.sample_rate as i128)/first.time_base_den as i128) as i64;
        self.audio(values,pts,first.epoch,first.sample_rate,first.channels)
    }
    fn compose_video(&mut self,inputs:&[MediaLease],gains:&[f64])->Result<MediaLease,Error> {
        let first=inputs[0].info()?;
        if inputs.iter().any(|input|input.info().is_ok_and(|info|info.width!=first.width || info.height!=first.height || info.color_primaries!=first.color_primaries || info.color_transfer!=first.color_transfer)) {return Err(Error::InvalidBlock);}
        if cfg!(target_os="android") || inputs.iter().any(|input|input.info().is_ok_and(|info|info.memory!=MEMORY_CPU)) || [16,18].contains(&first.color_transfer) {
            let mut target=first;target.memory=if cfg!(target_os="android") {MEMORY_ANDROID}else{MEMORY_DRM};target.format=if [16,18].contains(&first.color_transfer) {FORMAT_RGBA_F16}else{FORMAT_RGBA};target.ready_fence_fd=-1;target.color_matrix=0;target.color_range=2;
            let output=frames::allocate_owned(&self.services,&target).map_err(Error::Plugin)?;
            let mut prepared=Vec::with_capacity(inputs.len());
            for input in inputs {let info=input.info()?;if info.memory==MEMORY_CPU && ![FORMAT_RGBA,FORMAT_RGBA_F16].contains(&info.format) {let mut format=info;format.format=if [16,18].contains(&info.color_transfer) {FORMAT_RGBA_F16}else{FORMAT_RGBA};prepared.push(input.convert(&format)?);}else{prepared.push(input.clone());}}
            let descriptions=prepared.iter().map(MediaLease::info).collect::<Result<Vec<_>,_>>()?;
            let completion=miaobb_media_platform::native_gpu::with_gpu(|gpu|gpu.compose(&descriptions,gains,&output.info().map_err(|e|format!("{e:?}"))?)).map_err(Self::error)?;
            use std::os::fd::{AsRawFd,IntoRawFd};
            for input in &prepared {input.clone().release_after(fence::duplicate(completion.as_raw_fd()).map_err(Self::error)?.into_raw_fd());}
            let api=unsafe {&*output.host()};let code=unsafe {(api.set_ready_fence)(api.context,output.handle(),completion.into_raw_fd())};if code!=OK {return Err(Error::Plugin(code));}return Ok(output);
        }
        {
            // CPU composition is an explicitly selected CPU node. Native GPU
            // composition is selected by its storage ports on GPU execution groups.
            if [16,18].contains(&first.color_transfer) {return Err(Error::Plugin(UNSUPPORTED));}
            let mut target=first;target.memory=MEMORY_CPU;target.format=FORMAT_RGBA;target.ready_fence_fd=-1;target.color_matrix=0;target.color_range=2;
            let converted=inputs.iter().map(|input|input.convert(&target)).collect::<Result<Vec<_>,_>>()?;
            let descriptions=converted.iter().map(MediaLease::info).collect::<Result<Vec<_>,_>>()?;
            let output=frames::allocate_owned(&self.services,&target).map_err(Error::Plugin)?;let info=output.info()?;
            for y in 0..first.height as usize {for x in 0..first.width as usize*4 {
                let mut value=0f64;
                for (src,gain) in descriptions.iter().zip(gains) {value+=unsafe {*src.planes[0].data.add(src.planes[0].offset as usize+y*src.planes[0].stride as usize+x)} as f64*gain;}
                unsafe {*info.planes[0].data.add(info.planes[0].offset as usize+y*info.planes[0].stride as usize+x)=value.round().clamp(0.0,255.0) as u8;}
            }}Ok(output)
        }
    }
    fn slice_audio(&mut self,frame:MediaLease,skip:usize,count:usize)->Result<MediaLease,Error> {self.services.slice_audio(frame,skip,count).map_err(Self::error)}
    fn reset(&mut self,_epoch:u64) {self.converters.clear();}
}
