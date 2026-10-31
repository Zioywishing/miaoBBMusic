use crate::fence;
use miaobb_plugin_contracts::{MediaInfo,NativeGpuContext};
use std::{ffi::c_void,marker::PhantomData,os::fd::{AsRawFd,FromRawFd,OwnedFd},ptr::NonNull,rc::Rc,sync::Mutex};
unsafe extern "C" {
    fn mbb_gpu_finish(context:*mut c_void);
    fn mbb_drm_allocate(context:*mut c_void,info:*mut MediaInfo,result:*mut *mut c_void)->i32;
    fn mbb_drm_release(buffer:*mut c_void);
    fn mbb_gpu_create(unused:*mut c_void)->*mut c_void;
    fn mbb_gpu_destroy(context:*mut c_void);
    fn mbb_gpu_blit(context:*mut c_void,input:*const MediaInfo,output:*const MediaInfo,fence:*mut i32)->i32;
    fn mbb_gpu_compose(context:*mut c_void,inputs:*const MediaInfo,gains:*const f64,count:u32,output:*const MediaInfo,fence:*mut i32)->i32;
    fn mbb_gpu_readback(context:*mut c_void,input:*const MediaInfo,output:*mut MediaInfo)->i32;
    fn mbb_gpu_context(context:*mut c_void,info:*mut NativeGpuContext)->i32;
}
pub struct DmaFrame {owner:NonNull<c_void>,info:MediaInfo,fence:Option<OwnedFd>,uses:Mutex<Vec<OwnedFd>>}
unsafe impl Send for DmaFrame {}
unsafe impl Sync for DmaFrame {}
impl DmaFrame {
    pub fn allocate(mut info:MediaInfo)->Result<Self,String> {
        let mut buffer=std::ptr::null_mut();with_gpu(|gpu|{let code=unsafe {mbb_drm_allocate(gpu.handle.as_ptr(),&mut info,&mut buffer)};if code<0 {Err(format!("DRM_ALLOCATE:{code}"))}else{Ok(())}})?;
        Ok(Self {owner:NonNull::new(buffer).ok_or("DRM_ALLOCATION_MISSING")?,info,fence:None,uses:Mutex::new(Vec::new())})
    }
    pub fn info(&self)->MediaInfo {let mut info=self.info;info.ready_fence_fd=self.fence.as_ref().map_or(-1,AsRawFd::as_raw_fd);info}
    pub fn ready(&self)->bool {self.fence.as_ref().is_none_or(fence::ready)}
    pub fn set_fence(&mut self,fence:Option<OwnedFd>)->Result<(),String> {self.fence=crate::fence::merge(self.fence.take(),fence).map_err(|e|e.to_string())?;Ok(())}
    pub fn release_after(&self,fence:OwnedFd) {self.uses.lock().unwrap().push(fence);}
}
impl Drop for DmaFrame {fn drop(&mut self) {let mut fences=std::mem::take(self.uses.get_mut().unwrap());if let Some(fd)=self.fence.take() {fences.push(fd);}let pointer=self.owner.as_ptr() as usize;crate::retire::after(fences,move ||unsafe {mbb_drm_release(pointer as *mut c_void)});}}
pub struct Gpu {handle:NonNull<c_void>,_thread:PhantomData<Rc<()>>}
impl Gpu {
    pub fn new()->Result<Self,String> {Ok(Self {handle:NonNull::new(unsafe {mbb_gpu_create(std::ptr::null_mut())}).ok_or("LINUX_GPU_UNAVAILABLE")?,_thread:PhantomData})}
    pub fn context(&mut self)->Result<NativeGpuContext,String> {let mut info=NativeGpuContext::default();let code=unsafe {mbb_gpu_context(self.handle.as_ptr(),&mut info)};if code<0 {Err("GPU_CONTEXT_UNAVAILABLE".into())}else{Ok(info)}}
    pub fn blit(&mut self,input:&MediaInfo,output:&MediaInfo)->Result<OwnedFd,String> {let mut fd=-1;let code=unsafe {mbb_gpu_blit(self.handle.as_ptr(),input,output,&mut fd)};if code<0 || fd<0 {unsafe {mbb_gpu_finish(self.handle.as_ptr());}return Err(format!("GPU_BLIT:{code}"));}Ok(unsafe {OwnedFd::from_raw_fd(fd)})}
    pub fn compose(&mut self,inputs:&[MediaInfo],gains:&[f64],output:&MediaInfo)->Result<OwnedFd,String> {if inputs.len()!=gains.len() || inputs.is_empty() {return Err("INVALID_COMPOSITION".into());}let mut fd=-1;let code=unsafe {mbb_gpu_compose(self.handle.as_ptr(),inputs.as_ptr(),gains.as_ptr(),inputs.len() as u32,output,&mut fd)};if code<0 || fd<0 {unsafe {mbb_gpu_finish(self.handle.as_ptr());}return Err(format!("GPU_COMPOSE:{code}"));}Ok(unsafe {OwnedFd::from_raw_fd(fd)})}
    pub fn readback(&mut self,input:&MediaInfo,output:&mut MediaInfo)->Result<(),String> {let code=unsafe {mbb_gpu_readback(self.handle.as_ptr(),input,output)};if code<0 {unsafe {mbb_gpu_finish(self.handle.as_ptr());}Err(format!("GPU_READBACK:{code}"))}else{Ok(())}}
}
impl Drop for Gpu {fn drop(&mut self) {unsafe {mbb_gpu_destroy(self.handle.as_ptr());}}}
thread_local! {static CONTEXT:std::cell::RefCell<Option<Gpu>>=const {std::cell::RefCell::new(None)};}
pub fn with_gpu<T>(operation:impl FnOnce(&mut Gpu)->Result<T,String>)->Result<T,String> {CONTEXT.with(|context|{let mut context=context.borrow_mut();if context.is_none() {*context=Some(Gpu::new()?);}operation(context.as_mut().unwrap())})}
