//! Generic media ABI loader. The application provides a stable frame service
//! table; plugins never depend on a decoder's AVFrame or an app's internal type.
use crate::Error;
use libloading::Library;
use miaobb_plugin_contracts::*;
use std::{ffi::{CString,c_void},path::Path,ptr::NonNull,thread::Thread};

pub struct MediaLease {handle:MediaHandle,host:NonNull<MediaHostApi>}
// Host tables live until every execution-group frame has been released. Frame
// references may move between decoding/processing/output threads; mutations
// require exclusive ownership, and GPU consumers release with a completion fence.
unsafe impl Send for MediaLease {}
unsafe impl Sync for MediaLease {}
impl MediaLease {
    /// # Safety
    /// `handle` transfers one live reference and the service table outlives it.
    pub unsafe fn adopt(handle:MediaHandle,host:*const MediaHostApi)->Result<Self,Error> {
        if handle==0 {return Err(Error::InvalidBlock);}
        Ok(Self {handle,host:NonNull::new(host.cast_mut()).ok_or(Error::InvalidDescriptor)?})
    }
    pub fn handle(&self)->MediaHandle {self.handle}
    pub fn host(&self)->*const MediaHostApi {self.host.as_ptr()}
    pub fn info(&self)->Result<MediaInfo,Error> {
        let mut info=MediaInfo::default();let api=unsafe {self.host.as_ref()};
        let code=unsafe {(api.describe)(api.context,self.handle,&mut info)};
        if code==OK {Ok(info)}else{Err(Error::Plugin(code))}
    }
    pub fn make_writable(&mut self)->Result<(),Error> {
        let api=unsafe {self.host.as_ref()};let code=unsafe {(api.make_writable)(api.context,&mut self.handle)};
        if code==OK {Ok(())}else{Err(Error::Plugin(code))}
    }
    pub fn convert(&self,format:&MediaInfo)->Result<Self,Error> {
        let api=unsafe {self.host.as_ref()};let mut handle=0;
        let code=unsafe {(api.convert)(api.context,self.handle,format,&mut handle)};
        if code!=OK {return Err(Error::Plugin(code));}unsafe {Self::adopt(handle,self.host.as_ptr())}
    }
    pub fn release_after(mut self,fence:i32) {
        let api=unsafe {self.host.as_ref()};unsafe {(api.release_after)(api.context,self.handle,fence)};self.handle=0;
    }
    pub fn into_raw(mut self)->MediaHandle {let handle=self.handle;self.handle=0;handle}
}
impl Clone for MediaLease {fn clone(&self)->Self {let api=unsafe {self.host.as_ref()};unsafe {(api.retain)(api.context,self.handle)};Self {handle:self.handle,host:self.host}}}
impl Drop for MediaLease {fn drop(&mut self) {if self.handle!=0 {let api=unsafe {self.host.as_ref()};unsafe {(api.release)(api.context,self.handle)};}}}

pub struct MediaNode {
    api:MediaNodeApi,instance:NonNull<c_void>,host:NonNull<MediaHostApi>,
    pub inputs:Vec<MediaPort>,pub outputs:Vec<MediaPort>,
    pub capabilities:u64,
    _wake:Box<Thread>,_library:std::sync::Arc<Library>,
}
unsafe extern "C" fn wake(context:*mut c_void) {unsafe {(&*context.cast::<Thread>()).unpark();}}
impl MediaNode {
    /// # Safety
    /// The frame service table remains valid until the node and its outputs die.
    pub unsafe fn load(path:&Path,node:&str,config:&str,host:*const MediaHostApi)->Result<Self,Error> {
        unsafe {
            let host=NonNull::new(host.cast_mut()).ok_or(Error::InvalidDescriptor)?;
            if host.as_ref().abi_version!=ABI_VERSION || host.as_ref().struct_size<std::mem::size_of::<MediaHostApi>() as u32 {return Err(Error::InvalidDescriptor);}
            let library=crate::libraries::load(path,false)?;
            let entry=library.get::<MediaNodeEntry>(b"miaobb_media_node_v1\0").map_err(|e|Error::Load(e.to_string()))?;
            let pointer=entry();if pointer.is_null() {return Err(Error::InvalidDescriptor);}
            if (*pointer).abi_version!=ABI_VERSION || (*pointer).struct_size<std::mem::size_of::<MediaNodeApi>() as u32 {return Err(Error::InvalidDescriptor);}
            let api=pointer.read();let node=CString::new(node).map_err(|_|Error::InvalidDescriptor)?;let config=CString::new(config).map_err(|_|Error::InvalidDescriptor)?;
            let mut owner=Box::new(std::thread::current());
            let settings=MediaNodeConfig {struct_size:std::mem::size_of::<MediaNodeConfig>() as u32,node_id:node.as_ptr(),config_json:config.as_ptr(),host:host.as_ptr(),wake_context:(&mut *owner as *mut Thread).cast(),wake};
            let mut instance=std::ptr::null_mut();let code=(api.create)(&settings,&mut instance);
            if code!=OK {return Err(crate::libraries::failure(&library,std::ptr::null_mut(),code));}let instance=NonNull::new(instance).ok_or(Error::InvalidDescriptor)?;
            let query=|direction|->Result<Vec<MediaPort>,Error> {
                let mut count=0;let code=(api.ports)(instance.as_ptr(),direction,std::ptr::null_mut(),&mut count);
                if code!=OK || count>32 {return Err(Error::InvalidDescriptor);}
                let mut ports=vec![MediaPort::default();count as usize];let capacity=count;
                let code=(api.ports)(instance.as_ptr(),direction,ports.as_mut_ptr(),&mut count);
                if code!=OK || count>capacity {return Err(Error::InvalidDescriptor);}ports.truncate(count as usize);
                if ports.iter().any(|p|![MEDIA_AUDIO,MEDIA_VIDEO,MEDIA_METADATA].contains(&p.kind)) {return Err(Error::InvalidDescriptor);}Ok(ports)
            };
            let result=(||{let inputs=query(0)?;let outputs=query(1)?;if inputs.is_empty() || outputs.is_empty() {return Err(Error::InvalidDescriptor);}Ok((inputs,outputs))})();
            let (inputs,outputs)=match result {Ok(value)=>value,Err(error)=>{(api.destroy)(instance.as_ptr());return Err(error);}};
            let capabilities=api.capabilities;Ok(Self {api,instance,host,inputs,outputs,capabilities,_wake:owner,_library:library})
        }
    }
    pub fn parameter(&mut self,key:u32,value:f64)->Result<(),Error> {self.check(unsafe {(self.api.set_parameter)(self.instance.as_ptr(),key,value)})}
    pub fn work_status(&self)->Result<Option<WorkStatus>,Error> {
        let extension=unsafe {self._library.get::<WorkStatusFn>(b"miaobb_work_status_v1\0").ok().map(|symbol|*symbol)};
        if let Some(extension)=extension {let mut status=WorkStatus {struct_size:std::mem::size_of::<WorkStatus>() as u32,..WorkStatus::default()};let code=unsafe {extension(self.instance.as_ptr(),&mut status)};if code!=OK {return Err(Error::Plugin(code));}Ok(Some(status))}else{Ok(None)}
    }
    pub fn parameter_at(&mut self,key:u32,value:f64,epoch:u64,effective_us:i64)->Result<(),Error> {
        let extension=unsafe {self._library.get::<miaobb_plugin_contracts::ParameterEventFn>(b"miaobb_parameter_event_v1\0").ok().map(|symbol|*symbol)};
        if let Some(extension)=extension {
            let event=miaobb_plugin_contracts::ParameterEvent {struct_size:std::mem::size_of::<miaobb_plugin_contracts::ParameterEvent>() as u32,key,value,epoch,effective_us,ramp_us:5000};
            let code=unsafe {extension(self.instance.as_ptr(),&event)};if code==OK {Ok(())}else{Err(crate::libraries::failure(&self._library,self.instance.as_ptr(),code))}
        }else{self.parameter(key,value)}
    }
    pub fn reset(&mut self,epoch:u64)->Result<(),Error> {self.check(unsafe {(self.api.reset)(self.instance.as_ptr(),epoch)})}
    fn check(&self,code:i32)->Result<(),Error> {if code==OK {Ok(())}else{Err(crate::libraries::failure(&self._library,self.instance.as_ptr(),code))}}
    pub fn submit(&mut self,port:usize,frame:Option<&MediaLease>)->Result<bool,Error> {
        match unsafe {(self.api.submit)(self.instance.as_ptr(),port as u32,frame.map_or(0,MediaLease::handle),if frame.is_none() {AUDIO_EOS}else{0})} {OK=>Ok(true),AGAIN=>Ok(false),code=>Err(crate::libraries::failure(&self._library,self.instance.as_ptr(),code))}
    }
    pub fn submit_owned(&mut self,port:usize,frame:MediaLease)->Result<Option<MediaLease>,Error> {
        match unsafe {(self.api.submit)(self.instance.as_ptr(),port as u32,frame.handle(),MEDIA_OWNED_INPUT)} {
            OK=>{frame.into_raw();Ok(None)},AGAIN=>Ok(Some(frame)),code=>Err(crate::libraries::failure(&self._library,self.instance.as_ptr(),code)),
        }
    }
    pub fn receive(&mut self,epoch:u64)->Result<MediaResult,Error> {
        let mut output=MediaOutput::default();
        match unsafe {(self.api.receive)(self.instance.as_ptr(),&mut output)} {
            AGAIN=>Ok(MediaResult::Pending),END=>Ok(MediaResult::End),OK=>{
                let frame=unsafe {MediaLease::adopt(output.frame,self.host.as_ptr())}?;
                let info=frame.info()?;
                if info.epoch!=epoch || self.outputs.get(output.port as usize).is_none_or(|port|port.kind!=info.kind) {return Err(Error::InvalidBlock);}
                Ok(MediaResult::Frame(output.port as usize,frame))
            },code=>Err(crate::libraries::failure(&self._library,self.instance.as_ptr(),code)),
        }
    }
}
pub enum MediaResult {Frame(usize,MediaLease),Pending,End}
impl Drop for MediaNode {fn drop(&mut self) {unsafe {(self.api.destroy)(self.instance.as_ptr());}}}
