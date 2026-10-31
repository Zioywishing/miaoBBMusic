//! Native libraries live for the worker process. Instances/models are destroyed
//! normally; upgrades/uninstall use a controlled worker restart, never dlclose
//! around backend globals or callbacks that a library cannot enumerate.
use crate::Error;
use libloading::Library;
use std::{collections::HashMap,path::{Path,PathBuf},sync::{Arc,Mutex,OnceLock}};
static LOADED:OnceLock<Mutex<HashMap<(PathBuf,bool),Arc<Library>>>>=OnceLock::new();
pub fn load(path:&Path,global:bool)->Result<Arc<Library>,Error> {
    let key=(path.to_owned(),global);let mut loaded=LOADED.get_or_init(||Mutex::new(HashMap::new())).lock().unwrap();if let Some(library)=loaded.get(&key) {return Ok(library.clone());}
    #[cfg(unix)]let library=unsafe {libloading::os::unix::Library::open(Some(path),libloading::os::unix::RTLD_NOW|if global {libloading::os::unix::RTLD_GLOBAL}else{libloading::os::unix::RTLD_LOCAL})}.map(Library::from);
    #[cfg(not(unix))]let library=unsafe {Library::new(path)};
    let library=Arc::new(library.map_err(|e|Error::Load(e.to_string()))?);loaded.insert(key,library.clone());Ok(library)
}
pub fn dependencies(paths:&[String])->Result<Vec<Arc<Library>>,Error> {paths.iter().map(|path|load(Path::new(path),true)).collect()}

pub fn failure(library:&Library,instance:*mut std::ffi::c_void,code:i32)->Error {
    type LastError=unsafe extern "C" fn(*mut std::ffi::c_void)->*const std::ffi::c_char;
    let detail=unsafe {library.get::<LastError>(b"miaobb_last_error_v1\0").ok().and_then(|entry|{let text=entry(instance);if text.is_null() {None}else{std::ffi::CStr::from_ptr(text).to_str().ok().filter(|text|!text.is_empty()).map(str::to_owned)}})};
    detail.map_or(Error::Plugin(code),|message|Error::Load(format!("PLUGIN[{code}]: {message}")))
}
