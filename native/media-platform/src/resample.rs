//! A converter belongs to an edge, retaining fractional delay until EOS/reset.
use crate::decoder::DecodeError;
use std::{ffi::c_void,ptr::NonNull};
unsafe extern "C" {
    fn mbb_audio_convert_create(input_rate:i32,input_channels:i32,output_rate:i32,output_channels:i32,result:*mut *mut c_void)->i32;
    fn mbb_audio_convert_free(converter:*mut c_void);
    fn mbb_audio_convert_capacity(converter:*mut c_void,frames:i32)->i32;
    fn mbb_audio_convert_process(converter:*mut c_void,input:*const f32,frames:i32,output:*mut f32,capacity:i32)->i32;
}
pub struct Resampler {handle:NonNull<c_void>,pub input:(u32,u32),pub output:(u32,u32),next_pts:i64,epoch:u64}
impl Resampler {
    pub fn new(input:(u32,u32),output:(u32,u32),pts:i64,epoch:u64)->Result<Self,DecodeError> {
        if [input.0,input.1,output.0,output.1].iter().any(|v|*v==0 || *v>i32::MAX as u32) {return Err(DecodeError(-22));}
        let mut handle=std::ptr::null_mut();let code=unsafe {mbb_audio_convert_create(input.0 as i32,input.1 as i32,output.0 as i32,output.1 as i32,&mut handle)};
        if code<0 {return Err(DecodeError(code));}Ok(Self {handle:NonNull::new(handle).ok_or(DecodeError(-12))?,input,output,next_pts:pts,epoch})
    }
    pub fn process(&mut self,input:&[f32])->Result<(Vec<f32>,i64,u64),DecodeError> {
        if !input.len().is_multiple_of(self.input.1 as usize) || input.len()/self.input.1 as usize>i32::MAX as usize {return Err(DecodeError(-22));}
        let frames=(input.len()/self.input.1 as usize) as i32;let capacity=unsafe {mbb_audio_convert_capacity(self.handle.as_ptr(),frames)};
        if capacity<0 {return Err(DecodeError(capacity));}
        let start=self.next_pts;if capacity==0 {return Ok((Vec::new(),start,self.epoch));}
        let mut values=Vec::<f32>::with_capacity(capacity as usize*self.output.1 as usize);
        let count=unsafe {mbb_audio_convert_process(self.handle.as_ptr(),input.as_ptr(),frames,values.as_mut_ptr(),capacity)};
        if count<0 {return Err(DecodeError(count));}unsafe {values.set_len(count as usize*self.output.1 as usize);}
        self.next_pts+=count as i64;Ok((values,start,self.epoch))
    }
}
impl Drop for Resampler {fn drop(&mut self) {unsafe {mbb_audio_convert_free(self.handle.as_ptr());}}}
