use std::{ffi::c_void,ptr::NonNull};

#[link(name="android")]
unsafe extern "C" {
    fn ANativeWindow_release(window:*mut c_void);
    fn ANativeWindow_acquire(window:*mut c_void);
}
/// One owned ANativeWindow reference returned by ANativeWindow_fromSurface.
pub struct Window(NonNull<c_void>);
// Ownership transfers to the media worker, which alone accesses its reference.
unsafe impl Send for Window {}
impl Window {
    /// # Safety
    /// Pointer must own one valid ANativeWindow reference; ownership is transferred.
    pub unsafe fn adopt(pointer:*mut c_void)->Option<Self> {NonNull::new(pointer).map(Self)}
    pub fn as_ptr(&self)->*mut c_void {self.0.as_ptr()}
}
impl Clone for Window {fn clone(&self)->Self {unsafe {ANativeWindow_acquire(self.0.as_ptr());}Self(self.0)}}
impl Drop for Window {fn drop(&mut self) {unsafe {ANativeWindow_release(self.0.as_ptr())};}}
