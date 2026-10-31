use crate::{android_video::Window,fence};
use miaobb_plugin_contracts::{MediaInfo,NativeGpuContext,MEMORY_ANDROID,OK};
use std::{ffi::c_void,marker::PhantomData,os::fd::{AsRawFd,FromRawFd,IntoRawFd,OwnedFd},ptr::NonNull,rc::Rc,sync::Mutex};

unsafe extern "C" {
    fn mbb_gpu_finish(context:*mut c_void);
    fn mbb_image_release(image:*mut c_void,fence:i32);
    fn mbb_pooled_hardware_allocate(context:*mut c_void,info:*mut MediaInfo,result:*mut *mut c_void)->i32;
    fn mbb_pooled_hardware_release(buffer:*mut c_void);
    fn mbb_gpu_create(window:*mut c_void)->*mut c_void;
    fn mbb_gpu_destroy(context:*mut c_void);
    fn mbb_gpu_present(context:*mut c_void,input:*const MediaInfo,presentation_ns:i64,fence:*mut i32)->i32;
    fn mbb_gpu_blit(context:*mut c_void,input:*const MediaInfo,output:*const MediaInfo,fence:*mut i32)->i32;
    fn mbb_gpu_compose(context:*mut c_void,inputs:*const MediaInfo,gains:*const f64,count:u32,output:*const MediaInfo,fence:*mut i32)->i32;
    fn mbb_gpu_readback(context:*mut c_void,input:*const MediaInfo,output:*mut MediaInfo)->i32;
    fn mbb_gpu_context(context:*mut c_void,info:*mut NativeGpuContext)->i32;
}
#[derive(Clone,Copy)]
enum Owner {Image(NonNull<c_void>),Allocation(NonNull<c_void>)}
pub struct HardwareFrame {owner:Owner,info:MediaInfo,fence:Option<OwnedFd>,uses:Mutex<Vec<OwnedFd>>}
// AHardwareBuffer/AImage references may move across processing/output threads.
// Published frames are read-only; an exclusive output sets its fence before publication.
unsafe impl Send for HardwareFrame {}
unsafe impl Sync for HardwareFrame {}
impl HardwareFrame {
    /// # Safety
    /// image transfers the acquired image reference; fd transfers its acquire fence.
    pub unsafe fn image(image:*mut c_void,mut info:MediaInfo,fd:i32)->Result<Self,String> {
        let owner=Owner::Image(NonNull::new(image).ok_or("INVALID_HARDWARE_IMAGE")?);
        let fence=if fd>=0 {Some(unsafe {OwnedFd::from_raw_fd(fd)})}else{None};info.ready_fence_fd=-1;
        Ok(Self {owner,info,fence,uses:Mutex::new(Vec::new())})
    }
    pub fn allocate(mut info:MediaInfo)->Result<Self,String> {
        let mut buffer=std::ptr::null_mut();let code=with_gpu(|gpu|Ok(unsafe {mbb_pooled_hardware_allocate(gpu.handle.as_ptr(),&mut info,&mut buffer)}))?;
        if code!=OK {return Err(format!("HARDWARE_BUFFER_ALLOCATE:{code}"));}
        Ok(Self {owner:Owner::Allocation(NonNull::new(buffer).ok_or("INVALID_HARDWARE_BUFFER")?),info,fence:None,uses:Mutex::new(Vec::new())})
    }
    pub fn info(&self)->MediaInfo {let mut info=self.info;info.memory=MEMORY_ANDROID;info.ready_fence_fd=self.fence.as_ref().map_or(-1,AsRawFd::as_raw_fd);info}
    pub fn ready(&self)->bool {self.fence.as_ref().is_none_or(fence::ready)}
    pub fn set_fence(&mut self,fence:Option<OwnedFd>)->Result<(),String> {self.fence=fence::merge(self.fence.take(),fence).map_err(|e|e.to_string())?;Ok(())}
    pub fn release_after(&self,fence:OwnedFd) {self.uses.lock().unwrap().push(fence);}
}
impl Drop for HardwareFrame {
    fn drop(&mut self) {
        let mut fences=std::mem::take(self.uses.get_mut().unwrap());if let Some(fence)=self.fence.take() {fences.push(fence);}
        let pointer=match self.owner {Owner::Image(p)|Owner::Allocation(p)=>p.as_ptr() as usize};
        match self.owner {
            Owner::Image(_)=>{
                if fences.len()<=1 {unsafe {mbb_image_release(pointer as *mut c_void,fences.pop().map_or(-1,IntoRawFd::into_raw_fd));}}
                else {crate::retire::after(fences,move ||unsafe {mbb_image_release(pointer as *mut c_void,-1);});}
            },
            Owner::Allocation(_)=>crate::retire::after(fences,move ||unsafe {mbb_pooled_hardware_release(pointer as *mut c_void);}),
        }
    }
}
pub struct Gpu {handle:NonNull<c_void>,_thread:PhantomData<Rc<()>>}
impl Gpu {
    pub fn new(window:Option<&Window>)->Result<Self,String> {Ok(Self {handle:NonNull::new(unsafe {mbb_gpu_create(window.map_or(std::ptr::null_mut(),Window::as_ptr))}).ok_or("ANDROID_GPU_UNAVAILABLE")?,_thread:PhantomData})}
    pub fn context(&mut self)->Result<NativeGpuContext,String> {let mut info=NativeGpuContext::default();let code=unsafe {mbb_gpu_context(self.handle.as_ptr(),&mut info)};if code<0 {Err("GPU_CONTEXT_UNAVAILABLE".into())}else{Ok(info)}}
    pub fn present(&mut self,input:&MediaInfo,presentation_ns:i64)->Result<OwnedFd,String> {let mut fence=-1;let code=unsafe {mbb_gpu_present(self.handle.as_ptr(),input,presentation_ns,&mut fence)};if code<0 || fence<0 {unsafe {mbb_gpu_finish(self.handle.as_ptr());}return Err(format!("GPU_PRESENT:{code}"));}Ok(unsafe {OwnedFd::from_raw_fd(fence)})}
    pub fn blit(&mut self,input:&MediaInfo,output:&MediaInfo)->Result<OwnedFd,String> {let mut fence=-1;let code=unsafe {mbb_gpu_blit(self.handle.as_ptr(),input,output,&mut fence)};if code<0 || fence<0 {unsafe {mbb_gpu_finish(self.handle.as_ptr());}return Err(format!("GPU_BLIT:{code}"));}Ok(unsafe {OwnedFd::from_raw_fd(fence)})}
    pub fn compose(&mut self,inputs:&[MediaInfo],gains:&[f64],output:&MediaInfo)->Result<OwnedFd,String> {if inputs.len()!=gains.len() || inputs.is_empty() {return Err("INVALID_COMPOSITION".into());}let mut fence=-1;let code=unsafe {mbb_gpu_compose(self.handle.as_ptr(),inputs.as_ptr(),gains.as_ptr(),inputs.len() as u32,output,&mut fence)};if code<0 || fence<0 {unsafe {mbb_gpu_finish(self.handle.as_ptr());}return Err(format!("GPU_COMPOSE:{code}"));}Ok(unsafe {OwnedFd::from_raw_fd(fence)})}
    pub fn readback(&mut self,input:&MediaInfo,output:&mut MediaInfo)->Result<(),String> {let code=unsafe {mbb_gpu_readback(self.handle.as_ptr(),input,output)};if code<0 {unsafe {mbb_gpu_finish(self.handle.as_ptr());}Err(format!("GPU_READBACK:{code}"))}else{Ok(())}}
}
impl Drop for Gpu {fn drop(&mut self) {unsafe {mbb_gpu_destroy(self.handle.as_ptr());}}}

thread_local! {static CONTEXT:std::cell::RefCell<Option<Gpu>>=const {std::cell::RefCell::new(None)};}
pub fn with_gpu<T>(operation:impl FnOnce(&mut Gpu)->Result<T,String>)->Result<T,String> {
    CONTEXT.with(|context|{let mut context=context.borrow_mut();if context.is_none() {*context=Some(Gpu::new(None)?);}operation(context.as_mut().unwrap())})
}
