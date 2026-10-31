//! Safe borrowed task context over the public ABI. No application crate imports.
use crate::abi::*;
use serde_json::Value;
use std::{ffi::{CStr,CString,c_void},marker::PhantomData,ptr::NonNull};
pub struct Task<'a> {context:&'a TaskContext}
impl<'a> Task<'a> {
    /// # Safety
    /// Context is supplied by the host for the entire execute call. Task users
    /// join all callbacks/threads and close cursors before that call returns.
    pub unsafe fn from_raw(pointer:*const TaskContext)->Result<Self,String> {
        let context=unsafe {pointer.as_ref()}.ok_or("MISSING_TASK_CONTEXT")?;
        if context.struct_size<std::mem::size_of::<TaskContext>() as u32 || context.media.is_null() || context.sources.is_null() {return Err("INCOMPATIBLE_TASK_CONTEXT".into());}
        Ok(Self {context})
    }
    pub fn id(&self)->Result<&str,String> {unsafe {CStr::from_ptr(self.context.job_id)}.to_str().map_err(|e|e.to_string())}
    pub fn kind(&self)->Result<&str,String> {unsafe {CStr::from_ptr(self.context.kind)}.to_str().map_err(|e|e.to_string())}
    pub fn config(&self)->Result<Value,String> {serde_json::from_slice(unsafe {CStr::from_ptr(self.context.config_json)}.to_bytes()).map_err(|e|e.to_string())}
    pub fn request(&self)->Result<Value,String> {serde_json::from_slice(unsafe {CStr::from_ptr(self.context.request_json)}.to_bytes()).map_err(|e|e.to_string())}
    pub fn host(&self)->Result<crate::Host,String> {crate::Host::from_config(unsafe {CStr::from_ptr(self.context.config_json)}.to_str().map_err(|e|e.to_string())?)}
    pub fn cancelled(&self)->bool {unsafe {(self.context.cancelled)(self.context.context)!=0}}
    pub fn progress(&self,value:&Value)->Result<(),String> {let text=CString::new(value.to_string()).unwrap();check(unsafe {(self.context.progress)(self.context.context,text.as_ptr())})}
    pub fn result(&self,value:&Value)->Result<(),String> {let text=CString::new(value.to_string()).unwrap();check(unsafe {(self.context.result)(self.context.context,text.as_ptr())})}
    pub fn source(&self,url:&str,kind:u32)->Result<Source<'_>,String> {self.source_format(url,kind,0,0)}
    pub fn audio_source(&self,url:&str,rate:u32,channels:u32)->Result<Source<'_>,String> {self.source_format(url,MEDIA_AUDIO,rate,channels)}
    fn source_format(&self,url:&str,kind:u32,rate:u32,channels:u32)->Result<Source<'_>,String> {
        let url=CString::new(url).map_err(|e|e.to_string())?;let api=unsafe {&*self.context.sources};let mut cursor=std::ptr::null_mut();check(unsafe {(api.open)(api.context,url.as_ptr(),kind,rate,channels,&mut cursor)})?;
        Ok(Source {api,cursor:NonNull::new(cursor).ok_or("MISSING_SOURCE_CURSOR")?,media:unsafe {&*self.context.media},_task:PhantomData})
    }
}
fn check(code:i32)->Result<(),String> {if code==OK {Ok(())}else{Err(format!("HOST_MEDIA_ERROR:{code}"))}}
pub struct Source<'a> {api:&'a MediaSourceApi,cursor:NonNull<c_void>,media:&'a MediaHostApi,_task:PhantomData<&'a Task<'a>>}
impl<'a> Source<'a> {
    pub fn next(&mut self)->Result<Option<Frame<'a>>,String> {let mut handle=0;let code=unsafe {(self.api.read)(self.api.context,self.cursor.as_ptr(),&mut handle)};if code==END {return Ok(None);}check(code)?;if handle==0 {return Err("MISSING_MEDIA_FRAME".into());}Ok(Some(Frame {handle,api:self.media}))}
    pub fn seek(&mut self,position_us:i64)->Result<(),String> {check(unsafe {(self.api.seek)(self.api.context,self.cursor.as_ptr(),position_us)})}
}
impl Drop for Source<'_> {fn drop(&mut self) {unsafe {(self.api.close)(self.api.context,self.cursor.as_ptr());}}}
pub struct Frame<'a> {handle:MediaHandle,api:&'a MediaHostApi}
impl Frame<'_> {
    pub fn info(&self)->Result<MediaInfo,String> {let mut info=MediaInfo::default();check(unsafe {(self.api.describe)(self.api.context,self.handle,&mut info)})?;Ok(info)}
    pub fn samples(&self)->Result<&[f32],String> {
        let info=self.info()?;
        if info.kind!=MEDIA_AUDIO || info.memory!=MEMORY_CPU || info.format!=FORMAT_F32_INTERLEAVED || info.planes[0].data.is_null() || info.ready_fence_fd>=0 {return Err("CPU_AUDIO_REQUIRED".into());}
        Ok(unsafe {std::slice::from_raw_parts(info.planes[0].data.add(info.planes[0].offset as usize).cast::<f32>(),info.frames as usize*info.channels as usize)})
    }
    pub fn make_writable(&mut self)->Result<(),String> {check(unsafe {(self.api.make_writable)(self.api.context,&mut self.handle)})}
    pub fn samples_mut(&mut self)->Result<&mut [f32],String> {self.make_writable()?;let info=self.info()?;if info.kind!=MEDIA_AUDIO || info.memory!=MEMORY_CPU || info.format!=FORMAT_F32_INTERLEAVED || info.ready_fence_fd>=0 {return Err("CPU_AUDIO_REQUIRED".into());}Ok(unsafe {std::slice::from_raw_parts_mut(info.planes[0].data.add(info.planes[0].offset as usize).cast::<f32>(),info.frames as usize*info.channels as usize)})}
}
impl Clone for Frame<'_> {fn clone(&self)->Self {unsafe {(self.api.retain)(self.api.context,self.handle);}Self {handle:self.handle,api:self.api}}}
impl Drop for Frame<'_> {fn drop(&mut self) {unsafe {(self.api.release)(self.api.context,self.handle);}}}
