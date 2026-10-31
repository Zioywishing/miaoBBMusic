//! Task ABI is called only by a media/background worker process.
use crate::Error;
use libloading::Library;
use miaobb_plugin_contracts::*;
use std::path::Path;
pub struct TaskPlugin {api:TaskApi,_library:std::sync::Arc<Library>,_dependencies:Vec<std::sync::Arc<Library>>}
impl TaskPlugin {
    pub fn load(path:&Path,dependencies:&[String])->Result<Self,Error> {
        let libraries=crate::libraries::dependencies(dependencies)?;
        unsafe {
            let library=crate::libraries::load(path,false)?;let entry=library.get::<TaskEntry>(b"miaobb_task_v1\0").map_err(|e|Error::Load(e.to_string()))?;
            let api=entry();if api.is_null() || (*api).abi_version!=ABI_VERSION || (*api).struct_size<std::mem::size_of::<TaskApi>() as u32 {return Err(Error::InvalidDescriptor);}
            Ok(Self {api:api.read(),_library:library,_dependencies:libraries})
        }
    }
    /// # Safety
    /// Context tables/pointers and callbacks stay alive until execute returns.
    pub unsafe fn execute(&mut self,context:&TaskContext)->Result<(),Error> {let code=unsafe {(self.api.execute)(context)};if code==OK {Ok(())}else{Err(crate::libraries::failure(&self._library,std::ptr::null_mut(),code))}}
}
