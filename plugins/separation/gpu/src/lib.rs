#![cfg(all(target_os = "android", target_arch = "aarch64"))]
#![deny(unsafe_op_in_unsafe_fn)]
//! Android OpenCL execution and one-time, content-addressed ONNX conversion.
//! Model math is guarded inside the pinned MNN runtime; no CPU fallback.
use libloading::Library;
use sha2::{Digest, Sha256};
use std::{
    ffi::{CStr, CString, c_char, c_void},
    path::Path,
    ptr::NonNull,
};

type Create = unsafe extern "C" fn(*const c_char, i32, i32, *mut c_char, usize) -> *mut c_void;
type Run =
    unsafe extern "C" fn(*mut c_void, *const f32, usize, *mut f32, *mut c_char, usize) -> i32;
type Destroy = unsafe extern "C" fn(*mut c_void);
pub struct AndroidGpuSession {
    handle: NonNull<c_void>,
    run: Run,
    destroy: Destroy,
    _library: Library,
    size: usize,
}
// The caller serializes all runs and destruction through its model Mutex.
// MNN/OpenCL sessions are not bound to the thread that created them.
unsafe impl Send for AndroidGpuSession {}
impl AndroidGpuSession {
    pub fn load(source: &Path, assets: &Path, cache: &Path, bins: usize, frames: usize) -> Result<Self, String> {
        unsafe {
            let library = Library::new(assets.join("native/libmiaobb_gpu.so")).map_err(|e| e.to_string())?;
            let create = *library
                .get::<Create>(b"miaobb_gpu_create\0")
                .map_err(|e| e.to_string())?;
            let run = *library
                .get::<Run>(b"miaobb_gpu_run\0")
                .map_err(|e| e.to_string())?;
            let destroy = *library
                .get::<Destroy>(b"miaobb_gpu_destroy\0")
                .map_err(|e| e.to_string())?;
            let mut hash = Sha256::new();
            let mut file = std::fs::File::open(source).map_err(|e| e.to_string())?;
            std::io::copy(&mut file, &mut hash).map_err(|e| e.to_string())?;
            std::fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
            let destination = cache.join(format!("{:x}-mnn-3.6.2-gpu-v1.mnn", hash.finalize()));
            if !destination.is_file() {
                let temporary = destination.with_extension("partial");
                type Convert = unsafe extern "C" fn(*const c_char,*const c_char)->i32;
                let converter=Library::new(assets.join("native/libmiaobb_convert.so")).map_err(|e|e.to_string())?;
                let convert=converter.get::<Convert>(b"miaobb_convert_onnx\0").map_err(|e|e.to_string())?;
                let input=CString::new(source.to_string_lossy().as_bytes()).map_err(|e|e.to_string())?;
                let output=CString::new(temporary.to_string_lossy().as_bytes()).map_err(|e|e.to_string())?;
                if convert(input.as_ptr(),output.as_ptr())!=0 {let _=std::fs::remove_file(&temporary);return Err("ONNX GPU conversion failed".into());}
                std::fs::rename(temporary, &destination).map_err(|e| e.to_string())?;
            }
            let path = CString::new(destination.to_string_lossy().as_bytes())
                .map_err(|e| e.to_string())?;
            let mut error = [0 as c_char; 4096];
            let handle = NonNull::new(create(
                path.as_ptr(),
                bins as i32,
                frames as i32,
                error.as_mut_ptr(),
                error.len(),
            ))
            .ok_or_else(|| message(&error))?;
            Ok(Self {
                handle,
                run,
                destroy,
                _library: library,
                size: 4 * bins * frames,
            })
        }
    }
    pub fn infer(&mut self, input: &[f32]) -> Result<Vec<f32>, String> {
        if input.len() != self.size {
            return Err("Invalid GPU spectrum length".into());
        }
        let mut output = vec![0.0; self.size];
        let mut error = [0 as c_char; 4096];
        let code = unsafe {
            (self.run)(
                self.handle.as_ptr(),
                input.as_ptr(),
                input.len(),
                output.as_mut_ptr(),
                error.as_mut_ptr(),
                error.len(),
            )
        };
        if code != 0 {
            return Err(message(&error));
        }
        Ok(output)
    }
}
impl Drop for AndroidGpuSession {
    fn drop(&mut self) {
        unsafe { (self.destroy)(self.handle.as_ptr()) }
    }
}
fn message(buffer: &[c_char]) -> String {
    unsafe {
        CStr::from_ptr(buffer.as_ptr())
            .to_string_lossy()
            .into_owned()
    }
}
