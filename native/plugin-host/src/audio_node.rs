use crate::Error;
use libloading::Library;
use miaobb_plugin_contracts::*;
use std::{ffi::{CString,c_void},path::Path,ptr::NonNull,thread::Thread};

pub(crate) struct AudioNode {
    api:AudioNodeApi,instance:NonNull<c_void>,pub ports:AudioPorts,
    // Stable callback address, alive until destroy has joined plugin work.
    _wake:Box<Thread>,_library:std::sync::Arc<Library>,
}
unsafe extern "C" fn wake(context:*mut c_void) {unsafe {(&*context.cast::<Thread>()).unpark();}}
impl AudioNode {
    pub fn load(path:&Path,node:&str,config:&str)->Result<Self,Error> {
        unsafe {
            let library=crate::libraries::load(path,false)?;
            let entry=library.get::<AudioNodeEntry>(b"miaobb_audio_node_v1\0").map_err(|e|Error::Load(e.to_string()))?;
            let pointer=entry();if pointer.is_null() {return Err(Error::InvalidDescriptor);}
            if (*pointer).abi_version!=ABI_VERSION {return Err(Error::IncompatibleAbi((*pointer).abi_version));}
            if (*pointer).struct_size<(std::mem::size_of::<AudioNodeApi>() as u32) {return Err(Error::InvalidDescriptor);}
            let api=pointer.read();let node=CString::new(node).map_err(|_|Error::InvalidDescriptor)?;
            let config=CString::new(config).map_err(|_|Error::InvalidDescriptor)?;
            let mut owner=Box::new(std::thread::current());
            let settings=AudioNodeConfig {format:AudioFormat {sample_rate:48_000,channels:2,max_frames:262144},node_id:node.as_ptr(),config_json:config.as_ptr(),wake_context:(&mut *owner as *mut Thread).cast(),wake};
            let mut instance=std::ptr::null_mut();let code=(api.create)(&settings,&mut instance);
            if code!=OK {return Err(crate::libraries::failure(&library,std::ptr::null_mut(),code));}
            let instance=NonNull::new(instance).ok_or(Error::InvalidDescriptor)?;
            let mut ports=AudioPorts::default();let code=(api.ports)(instance.as_ptr(),&mut ports);
            if code!=OK || ports.inputs==0 || ports.outputs==0 || ports.inputs>32 || ports.outputs>32 {
                (api.destroy)(instance.as_ptr());return Err(Error::InvalidDescriptor);
            }
            Ok(Self {api,instance,ports,_wake:owner,_library:library})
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
    pub fn submit(&mut self,input:&AudioInput)->Result<bool,Error> {
        match unsafe {(self.api.submit)(self.instance.as_ptr(),input)} {OK=>Ok(true),AGAIN=>Ok(false),code=>Err(crate::libraries::failure(&self._library,self.instance.as_ptr(),code))}
    }
    pub fn receive(&mut self,epoch:u64)->Result<super::audio_graph::Received,Error> {
        let mut output=AudioOutput {data:std::ptr::null(),frames:0,channels:0,sample_rate:0,port:0,epoch:0,pts_frames:0,token:std::ptr::null_mut()};
        match unsafe {(self.api.receive)(self.instance.as_ptr(),&mut output)} {
            AGAIN=>Ok(super::audio_graph::Received::Pending),END=>Ok(super::audio_graph::Received::End),
            OK=>{
                let valid=output.epoch==epoch && !output.data.is_null() && output.frames>0 && output.frames<=262144 && output.channels==2 && output.sample_rate==48000 && output.port<self.ports.outputs;
                let packet=if valid {Some(super::audio_graph::Packet::new(unsafe {std::slice::from_raw_parts(output.data,output.frames as usize*2)}.to_vec(),output.pts_frames,epoch))}else{None};
                unsafe {(self.api.release_output)(self.instance.as_ptr(),output.token);}
                packet.map(|packet|super::audio_graph::Received::Frame(output.port as usize,packet)).ok_or(Error::InvalidBlock)
            },code=>Err(crate::libraries::failure(&self._library,self.instance.as_ptr(),code)),
        }
    }
}
impl Drop for AudioNode {fn drop(&mut self) {unsafe {(self.api.destroy)(self.instance.as_ptr());}}}
