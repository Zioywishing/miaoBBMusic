use crate::{AudioDevice, DevicePosition, Error};
use libloading::Library;
use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void};

type Open = unsafe extern "C" fn(*mut *mut c_void, *const c_char, c_int, c_int) -> c_int;
type Configure =
    unsafe extern "C" fn(*mut c_void, c_int, c_int, c_uint, c_uint, c_int, c_uint) -> c_int;
type Write = unsafe extern "C" fn(*mut c_void, *const c_void, c_ulong) -> c_long;
type Action = unsafe extern "C" fn(*mut c_void) -> c_int;
type Pause = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;
type Delay = unsafe extern "C" fn(*mut c_void, *mut c_long) -> c_int;
type Recover = unsafe extern "C" fn(*mut c_void, c_int, c_int) -> c_int;
type State = unsafe extern "C" fn(*mut c_void) -> c_int;

pub struct AlsaDevice {
    handle: *mut c_void,
    channels: usize,
    written: u64,
    priming:usize,
    started: bool,
    write: Write,
    pause: Pause,
    delay: Delay,
    recover: Recover,
    state: State,
    drop_stream: Action,
    prepare: Action,
    close: Action,
    _library: Library,
}
impl AlsaDevice {
    pub fn open(sample_rate: u32, channels: u32, latency_us: u32) -> Result<Self, Error> {
        if sample_rate == 0 || channels == 0 || latency_us == 0 {
            return Err(Error::InvalidFormat);
        }
        unsafe {
            let library =
                Library::new("libasound.so.2").map_err(|e| Error::Library(e.to_string()))?;
            macro_rules! symbol {
                ($name:literal,$t:ty) => {
                    *library
                        .get::<$t>(concat!($name, "\0").as_bytes())
                        .map_err(|e| Error::Library(e.to_string()))?
                };
            }
            let open = symbol!("snd_pcm_open", Open);
            let configure = symbol!("snd_pcm_set_params", Configure);
            let write = symbol!("snd_pcm_writei", Write);
            let pause = symbol!("snd_pcm_pause", Pause);
            let delay = symbol!("snd_pcm_delay", Delay);
            let recover = symbol!("snd_pcm_recover", Recover);
            let state = symbol!("snd_pcm_state", State);
            let drop_stream = symbol!("snd_pcm_drop", Action);
            let prepare = symbol!("snd_pcm_prepare", Action);
            let close = symbol!("snd_pcm_close", Action);
            let mut handle = std::ptr::null_mut();
            let code = open(&mut handle, c"default".as_ptr(), 0, 1);
            if code < 0 {
                return Err(Error::Device(code));
            }
            // ALSA FLOAT_LE=14, RW_INTERLEAVED=3; rate adaptation belongs to the sink boundary.
            let code = configure(handle, 14, 3, channels, sample_rate, 1, latency_us);
            if code < 0 {
                close(handle);
                return Err(Error::Device(code));
            }
            // Prime one actual ALSA period. snd_pcm_set_params otherwise uses
            // a near-full FIFO threshold, which can exceed the media budget at
            // accelerated rates and leave automatic start waiting forever.
            let get_params=symbol!("snd_pcm_get_params",unsafe extern "C" fn(*mut c_void,*mut c_ulong,*mut c_ulong)->c_int);
            let mut buffer=0;let mut period=0;let code=get_params(handle,&mut buffer,&mut period);
            if code<0 {close(handle);return Err(Error::Device(code));}
            let alloc=symbol!("snd_pcm_sw_params_malloc",unsafe extern "C" fn(*mut *mut c_void)->c_int);
            let free=symbol!("snd_pcm_sw_params_free",unsafe extern "C" fn(*mut c_void));
            let current=symbol!("snd_pcm_sw_params_current",unsafe extern "C" fn(*mut c_void,*mut c_void)->c_int);
            let threshold=symbol!("snd_pcm_sw_params_set_start_threshold",unsafe extern "C" fn(*mut c_void,*mut c_void,c_ulong)->c_int);
            let apply=symbol!("snd_pcm_sw_params",unsafe extern "C" fn(*mut c_void,*mut c_void)->c_int);
            let mut params=std::ptr::null_mut();let code=alloc(&mut params);
            if code<0 {close(handle);return Err(Error::Device(code));}
            let start=period.max(1).min(buffer.max(1));
            let mut code=current(handle,params);if code>=0 {code=threshold(handle,params,start);}if code>=0 {code=apply(handle,params);}free(params);
            if code<0 {close(handle);return Err(Error::Device(code));}
            Ok(Self {
                handle,
                channels: channels as usize,
                written: 0,
                priming:start as usize,
                started:false,
                write,
                pause,
                delay,
                recover,
                state,
                drop_stream,
                prepare,
                close,
                _library: library,
            })
        }
    }
}
impl AudioDevice for AlsaDevice {
    fn priming_frames(&self)->usize {self.priming}

    fn write(&mut self, pcm: &[f32]) -> Result<usize, Error> {
        if !pcm.len().is_multiple_of(self.channels) {
            return Err(Error::InvalidFormat);
        }
        let frames = pcm.len() / self.channels;
        if frames == 0 {
            return Ok(0);
        }
        let mut code = unsafe { (self.write)(self.handle, pcm.as_ptr().cast(), frames as c_ulong) };
        if code == -11 {return Ok(0);}
        if code == -32 {
            let recovered = unsafe { (self.recover)(self.handle, code as c_int, 1) };
            if recovered < 0 {
                return Err(Error::Device(recovered));
            }
            code = unsafe { (self.write)(self.handle, pcm.as_ptr().cast(), frames as c_ulong) };
        }
        if code == -11 {return Ok(0);}
        if code < 0 {
            return Err(Error::Device(code as i32));
        }
        self.written += code as u64;
        self.started|=code>0;
        Ok(code as usize)
    }
    fn position(&self) -> Result<Option<DevicePosition>, Error> {
        let mut delay = 0;
        let code = unsafe { (self.delay)(self.handle, &mut delay) };
        // XRUN means the submitted content has drained, including its last
        // sample. Let the controller freeze at that boundary and buffer.
        if code < 0 && code != -32 {
            return Err(Error::Device(code));
        }
        Ok(Some(DevicePosition {
            frame: self.written.saturating_sub(delay.max(0) as u64),
            monotonic_ns: crate::monotonic_ns(),
        }))
    }
    fn pause(&mut self, paused: bool) -> Result<(), Error> {
        let state=unsafe {(self.state)(self.handle)};
        if state==4 {let prepared=unsafe {(self.prepare)(self.handle)};self.started=false;return if prepared<0 {Err(Error::Device(prepared))}else{Ok(())};}
        if paused && state!=3 || !paused && state!=6 {return Ok(());}
        let code = unsafe { (self.pause)(self.handle, i32::from(paused)) };
        if code == -32 {
            let prepared = unsafe { (self.prepare)(self.handle) };
            self.started = false;
            return if prepared < 0 {Err(Error::Device(prepared))}else{Ok(())};
        }
        if matches!(code,-5|-38|-77) {return Err(Error::PauseUnsupported);}
        if code < 0 {
            Err(Error::Device(code))
        } else {
            Ok(())
        }
    }
    fn discard(&mut self) -> Result<(), Error> {
        let code = unsafe { (self.drop_stream)(self.handle) };
        if code < 0 {
            return Err(Error::Device(code));
        }
        let code = unsafe { (self.prepare)(self.handle) };
        if code < 0 {
            return Err(Error::Device(code));
        }
        self.written = 0;
        self.started=false;
        Ok(())
    }
}
impl Drop for AlsaDevice {
    fn drop(&mut self) {
        unsafe {
            (self.drop_stream)(self.handle);
            (self.close)(self.handle);
        }
    }
}
