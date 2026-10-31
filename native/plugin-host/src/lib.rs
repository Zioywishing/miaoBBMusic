//! Streaming plugin loader for compatible nodes in one media execution group.
use libloading::Library;
use miaobb_plugin_contracts::{ABI_VERSION, AudioFormat, AudioSpan, Entry, OK, StreamingAudioApi};
use std::{
    ffi::{CStr, c_void},
    path::Path,
    ptr::NonNull,
};

pub mod registry;
pub mod audio_graph;
mod audio_node;
pub mod media_node;
pub mod media_graph;
pub mod task;
pub mod declared_graph;
pub mod watch;
mod libraries;

#[derive(Debug)]
pub enum Error {
    Load(String),
    InvalidDescriptor,
    IncompatibleAbi(u32),
    Plugin(i32),
    InvalidBlock,
    WorkTimeout(String),
}

pub struct StreamingPlugin {
    api: StreamingAudioApi,
    instance: NonNull<c_void>,
    format: AudioFormat,
    id: String,
    // Keep executable code alive until after destroy. Instance stays on its worker thread.
    _library: std::sync::Arc<Library>,
}

impl StreamingPlugin {
    /// Loads trusted native code. A malformed native library can crash its execution group.
    /// This function must run on the group's worker, never in the audio callback.
    pub fn load(path: &Path, format: AudioFormat) -> Result<Self, Error> {
        if format.channels == 0 || format.sample_rate == 0 || format.max_frames == 0 {
            return Err(Error::InvalidBlock);
        }
        unsafe {
            let library = libraries::load(path,false)?;
            let entry = library
                .get::<Entry>(b"miaobb_streaming_audio_v1\0")
                .map_err(|e| Error::Load(e.to_string()))?;
            let descriptor = entry();
            if descriptor.is_null() {
                return Err(Error::InvalidDescriptor);
            }
            // Read the fixed prefix before accessing the rest of a versioned descriptor.
            let version = std::ptr::addr_of!((*descriptor).abi_version).read();
            let size = std::ptr::addr_of!((*descriptor).struct_size).read();
            if version != ABI_VERSION {
                return Err(Error::IncompatibleAbi(version));
            }
            if size < std::mem::size_of::<StreamingAudioApi>() as u32 {
                return Err(Error::InvalidDescriptor);
            }
            let api = descriptor.read();
            if api.id.is_null() {
                return Err(Error::InvalidDescriptor);
            }
            let id = CStr::from_ptr(api.id)
                .to_str()
                .map_err(|_| Error::InvalidDescriptor)?
                .to_owned();
            let mut instance = std::ptr::null_mut();
            let code = (api.create)(&format, &mut instance);
            if code != OK {
                return Err(libraries::failure(&library,std::ptr::null_mut(),code));
            }
            let instance = NonNull::new(instance).ok_or(Error::InvalidDescriptor)?;
            Ok(Self {
                api,
                instance,
                format,
                id,
                _library: library,
            })
        }
    }
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn set_parameter(&mut self, parameter: u32, value: f64) -> Result<(), Error> {
        let code = unsafe { (self.api.set_parameter)(self.instance.as_ptr(), parameter, value) };
        if code == OK {
            Ok(())
        } else {
            Err(libraries::failure(&self._library,self.instance.as_ptr(),code))
        }
    }
    /// Owns exclusive access to the caller's interleaved buffer during this call.
    /// No allocation or IPC on the successful processing path.
    pub fn process(
        &mut self,
        samples: &mut [f32],
        epoch: u64,
        pts_frames: i64,
    ) -> Result<(), Error> {
        let channels = self.format.channels as usize;
        if samples.is_empty()
            || !samples.len().is_multiple_of(channels)
            || samples.len() / channels > self.format.max_frames as usize
        {
            return Err(Error::InvalidBlock);
        }
        let mut span = AudioSpan {
            data: samples.as_mut_ptr(),
            capacity_samples: samples.len(),
            frames: (samples.len() / channels) as u32,
            channels: self.format.channels,
            sample_rate: self.format.sample_rate,
            epoch,
            pts_frames,
        };
        let code = unsafe { (self.api.process)(self.instance.as_ptr(), &mut span) };
        if code == OK {
            Ok(())
        } else {
            Err(libraries::failure(&self._library,self.instance.as_ptr(),code))
        }
    }
    pub fn parameter_at(&mut self,key:u32,value:f64,epoch:u64,effective_us:i64)->Result<(),Error> {
        let extension=unsafe {self._library.get::<miaobb_plugin_contracts::ParameterEventFn>(b"miaobb_parameter_event_v1\0").ok().map(|symbol|*symbol)};
        if let Some(extension)=extension {
            let event=miaobb_plugin_contracts::ParameterEvent {struct_size:std::mem::size_of::<miaobb_plugin_contracts::ParameterEvent>() as u32,key,value,epoch,effective_us,ramp_us:5000};
            let code=unsafe {extension(self.instance.as_ptr(),&event)};if code==OK {Ok(())}else{Err(Error::Plugin(code))}
        }else{self.set_parameter(key,value)}
    }
    pub fn reset(&mut self, epoch: u64) -> Result<(), Error> {
        let code = unsafe { (self.api.reset)(self.instance.as_ptr(), epoch) };
        if code == OK {
            Ok(())
        } else {
            Err(libraries::failure(&self._library,self.instance.as_ptr(),code))
        }
    }
}
impl Drop for StreamingPlugin {
    fn drop(&mut self) {
        unsafe { (self.api.destroy)(self.instance.as_ptr()) };
    }
}

impl miaobb_media_core::audio::InPlace for StreamingPlugin {
    fn process(
        &mut self,
        pcm: &mut [f32],
        block: &miaobb_media_core::audio::Block,
    ) -> Result<(), miaobb_media_core::audio::Error> {
        self.process(pcm, block.epoch, block.start_frame)
            .map_err(|e| miaobb_media_core::audio::Error::Node(format!("{e:?}")))
    }
    fn reset(&mut self, epoch: u64) -> Result<(), miaobb_media_core::audio::Error> {
        self.reset(epoch)
            .map_err(|e| miaobb_media_core::audio::Error::Node(format!("{e:?}")))
    }
}
