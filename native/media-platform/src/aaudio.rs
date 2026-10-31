use crate::{AudioDevice, DevicePosition, Error};
use libloading::Library;
use std::ffi::c_void;

type Create = unsafe extern "C" fn(*mut *mut c_void) -> i32;
type Set = unsafe extern "C" fn(*mut c_void, i32);
type Open = unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> i32;
type Action = unsafe extern "C" fn(*mut c_void) -> i32;
type Get64 = unsafe extern "C" fn(*mut c_void) -> i64;
type Get = unsafe extern "C" fn(*mut c_void) -> i32;
type Write = unsafe extern "C" fn(*mut c_void, *const c_void, i32, i64) -> i32;
type Timestamp = unsafe extern "C" fn(*mut c_void, i32, *mut i64, *mut i64) -> i32;
type WaitState = unsafe extern "C" fn(*mut c_void, i32, *mut i32, i64) -> i32;

pub struct AAudioDevice {
    stream: *mut c_void,
    channels: usize,
    priming:usize,
    desired_paused:std::cell::Cell<bool>,
    write: Write,
    start: Action,
    pause: Action,
    flush: Action,
    stop: Action,
    close: Action,
    timestamp: Timestamp,
    state: Get,
    wait_state: WaitState,
    buffer_size:Get,burst:Get,frames_read:Get64,frames_written:Get64,
    _library: Library,
}
impl AAudioDevice {
    pub fn open(sample_rate: u32, channels: u32, _latency_us: u32) -> Result<Self, Error> {
        if sample_rate == 0
            || channels == 0
            || sample_rate > i32::MAX as u32
            || channels > i32::MAX as u32
        {
            return Err(Error::InvalidFormat);
        }
        unsafe {
            let library =
                Library::new("libaaudio.so").map_err(|e| Error::Library(e.to_string()))?;
            macro_rules! symbol {
                ($name:literal,$t:ty) => {
                    *library
                        .get::<$t>(concat!($name, "\0").as_bytes())
                        .map_err(|e| Error::Library(e.to_string()))?
                };
            }
            let create = symbol!("AAudio_createStreamBuilder", Create);
            let delete = symbol!("AAudioStreamBuilder_delete", Action);
            let format = symbol!("AAudioStreamBuilder_setFormat", Set);
            let rate = symbol!("AAudioStreamBuilder_setSampleRate", Set);
            let count = symbol!("AAudioStreamBuilder_setChannelCount", Set);
            let mode = symbol!("AAudioStreamBuilder_setPerformanceMode", Set);
            let open = symbol!("AAudioStreamBuilder_openStream", Open);
            let get_format = symbol!("AAudioStream_getFormat", Get);
            let get_rate = symbol!("AAudioStream_getSampleRate", Get);
            let get_channels = symbol!("AAudioStream_getChannelCount", Get);
            let start = symbol!("AAudioStream_requestStart", Action);
            let pause = symbol!("AAudioStream_requestPause", Action);
            let flush = symbol!("AAudioStream_requestFlush", Action);
            let stop = symbol!("AAudioStream_requestStop", Action);
            let close = symbol!("AAudioStream_close", Action);
            let write = symbol!("AAudioStream_write", Write);
            let timestamp = symbol!("AAudioStream_getTimestamp", Timestamp);
            let state = symbol!("AAudioStream_getState", Get);
            let wait_state = symbol!("AAudioStream_waitForStateChange", WaitState);
            let mut builder = std::ptr::null_mut();
            let code = create(&mut builder);
            if code < 0 {
                return Err(Error::Device(code));
            }
            format(builder, 2);
            rate(builder, sample_rate as i32);
            count(builder, channels as i32);
            mode(builder, 12); // Request the device low-latency path; size follows its actual burst.
            let mut stream = std::ptr::null_mut();
            let code = open(builder, &mut stream);
            delete(builder);
            if code < 0 {
                return Err(Error::Device(code));
            }
            if get_format(stream) != 2
                || get_rate(stream) != sample_rate as i32
                || get_channels(stream) != channels as i32
            {
                close(stream);
                return Err(Error::InvalidFormat);
            }
            let burst = symbol!("AAudioStream_getFramesPerBurst", Get)(stream);
            let set_buffer = symbol!("AAudioStream_setBufferSizeInFrames", unsafe extern "C" fn(*mut c_void,i32)->i32);
            if burst>0 {let code=set_buffer(stream,burst);if code<0 {close(stream);return Err(Error::Device(code));}}
            Ok(Self {
                stream,
                channels: channels as usize,
                desired_paused:std::cell::Cell::new(true),
                priming:symbol!("AAudioStream_getBufferSizeInFrames",Get)(stream).max(0) as usize,
                write,
                start,
                pause,
                flush,
                stop,
                close,
                timestamp,
                state,
                wait_state,
                buffer_size:symbol!("AAudioStream_getBufferSizeInFrames",Get),burst:symbol!("AAudioStream_getFramesPerBurst",Get),
                frames_read:symbol!("AAudioStream_getFramesRead",Get64),frames_written:symbol!("AAudioStream_getFramesWritten",Get64),
                _library: library,
            })
        }
    }
    fn progress_state(&self)->Result<(),Error> {
        let state=unsafe {(self.state)(self.stream)};
        let code=if self.desired_paused.get() && state==4 {unsafe {(self.pause)(self.stream)}}
            else if !self.desired_paused.get() && matches!(state,2|6|8|10) {unsafe {(self.start)(self.stream)}}else{0};
        if code<0 {Err(Error::Device(code))}else{Ok(())}
    }
    fn wait_for(&self, target: i32) -> Result<(), Error> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
        let mut state = unsafe { (self.state)(self.stream) };
        while state != target {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                return Err(Error::Device(-885));
            }
            let code = unsafe {
                (self.wait_state)(self.stream, state, &mut state, left.as_nanos() as i64)
            };
            if code < 0 {
                return Err(Error::Device(code));
            }
        }
        Ok(())
    }
}
impl AudioDevice for AAudioDevice {
    fn priming_frames(&self)->usize {self.priming}

    fn diagnostics(&self)->Option<String> {
        let mut frame=0;let mut nanos=0;let code=unsafe {(self.timestamp)(self.stream,1,&mut frame,&mut nanos)};
        Some(format!("state={} buffer={} burst={} read={} written={} timestampCode={} frame={} nanos={}",unsafe {(self.state)(self.stream)},unsafe {(self.buffer_size)(self.stream)},unsafe {(self.burst)(self.stream)},unsafe {(self.frames_read)(self.stream)},unsafe {(self.frames_written)(self.stream)},code,frame,nanos))
    }

    fn write(&mut self, pcm: &[f32]) -> Result<usize, Error> {
        self.progress_state()?;
        if !pcm.len().is_multiple_of(self.channels) || pcm.len() / self.channels > i32::MAX as usize
        {
            return Err(Error::InvalidFormat);
        }
        let frames = pcm.len() / self.channels;
        let code =
            unsafe { (self.write)(self.stream, pcm.as_ptr().cast(), frames as i32, 0) };
        if code < 0 {
            Err(Error::Device(code))
        } else {
            Ok(code as usize)
        }
    }
    fn position(&self) -> Result<Option<DevicePosition>, Error> {
        self.progress_state()?;
        let mut frame = 0;
        let mut nanos = 0;
        let code = unsafe { (self.timestamp)(self.stream, 1, &mut frame, &mut nanos) };
        if code == -895 {
            return Ok(None);
        } // INVALID_STATE before the stream has a hardware timestamp.
        if code < 0 {
            return Err(Error::Device(code));
        }
        Ok(Some(DevicePosition {
            frame: frame.max(0) as u64,
            monotonic_ns: nanos,
        }))
    }
    fn pause(&mut self, paused: bool) -> Result<(), Error> {
        // AAudio transitions asynchronously. The next write/position or user
        // command advances a deferred opposite transition; never block the
        // native session waiting a second for PAUSED/STARTED in its hot loop.
        self.desired_paused.set(paused);self.progress_state()
    }
    fn discard(&mut self) -> Result<(), Error> {
        self.pause(true)?;
        if unsafe {(self.state)(self.stream)}==5 {self.wait_for(6)?;}
        let code = unsafe { (self.flush)(self.stream) };
        if code < 0 {
            return Err(Error::Device(code));
        }
        self.wait_for(8)
    }
}
impl Drop for AAudioDevice {
    fn drop(&mut self) {
        unsafe {
            (self.stop)(self.stream);
            (self.close)(self.stream);
        }
    }
}
