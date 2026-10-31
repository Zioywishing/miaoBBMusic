use crate::{decoder::{OwnedVideoFrame,VideoConverter},video_transport::{FrameDescriptor,PlaneDescriptor,send_frame}};
use libloading::Library;
use miaobb_plugin_contracts::{MediaInfo,FORMAT_BGRA};
use std::collections::BTreeMap;
use std::{ffi::c_void,fs::File,io,os::fd::{AsRawFd,FromRawFd,OwnedFd},os::unix::net::UnixDatagram,path::{Path,PathBuf},ptr::NonNull,rc::Rc};

type CreateDevice=unsafe extern "C" fn(i32)->*mut c_void;
type Destroy=unsafe extern "C" fn(*mut c_void);
type CreateBo=unsafe extern "C" fn(*mut c_void,u32,u32,u32,u32)->*mut c_void;
type Map=unsafe extern "C" fn(*mut c_void,u32,u32,u32,u32,u32,*mut u32,*mut *mut c_void)->*mut c_void;
type Unmap=unsafe extern "C" fn(*mut c_void,*mut c_void);
type GetFd=unsafe extern "C" fn(*mut c_void)->i32;
type GetModifier=unsafe extern "C" fn(*mut c_void)->u64;
struct Api {destroy_device:Destroy,create_bo:CreateBo,destroy_bo:Destroy,map:Map,unmap:Unmap,get_fd:GetFd,get_modifier:GetModifier,_library:Library}
struct Device {handle:NonNull<c_void>,api:Rc<Api>,_drm:File}
impl Drop for Device {fn drop(&mut self) {unsafe {(self.api.destroy_device)(self.handle.as_ptr())};}}
struct Slot {bo:NonNull<c_void>,api:Rc<Api>,width:u32,height:u32,inflight:Option<u64>}
impl Drop for Slot {fn drop(&mut self) {unsafe {(self.api.destroy_bo)(self.bo.as_ptr())};}}
pub struct GbmVideoOutput {slots:Vec<Slot>,device:Device,converter:VideoConverter,socket:UnixDatagram,path:PathBuf,next_id:u64,native:BTreeMap<u64,Box<dyn FnOnce()+Send>>}

impl GbmVideoOutput {
    pub fn new(receiver:&Path,local:&Path)->Result<Self,String> {
        let library=unsafe {Library::new("libgbm.so.1")}.map_err(|e|e.to_string())?;
        unsafe {
            macro_rules! symbol {($name:literal,$t:ty)=>{*library.get::<$t>(concat!($name,"\0").as_bytes()).map_err(|e|e.to_string())?}}
            let create=symbol!("gbm_create_device",CreateDevice);
            let api=Rc::new(Api {destroy_device:symbol!("gbm_device_destroy",Destroy),create_bo:symbol!("gbm_bo_create",CreateBo),destroy_bo:symbol!("gbm_bo_destroy",Destroy),
                map:symbol!("gbm_bo_map",Map),unmap:symbol!("gbm_bo_unmap",Unmap),get_fd:symbol!("gbm_bo_get_fd",GetFd),get_modifier:symbol!("gbm_bo_get_modifier",GetModifier),_library:library});
            let drm=std::fs::OpenOptions::new().read(true).write(true).open("/dev/dri/renderD128").map_err(|e|e.to_string())?;
            let handle=NonNull::new(create(drm.as_raw_fd())).ok_or("GBM_DEVICE_UNAVAILABLE")?;
            let device=Device {handle,api,_drm:drm};
            match std::fs::remove_file(local) {Ok(())=>{},Err(e) if e.kind()==io::ErrorKind::NotFound=>{},Err(e)=>return Err(e.to_string())}
            let socket=UnixDatagram::bind(local).map_err(|e|e.to_string())?;socket.connect(receiver).map_err(|e|e.to_string())?;socket.set_nonblocking(true).map_err(|e|e.to_string())?;
            Ok(Self {slots:Vec::with_capacity(3),device,converter:VideoConverter::new().map_err(|e|format!("{e:?}"))?,socket,path:local.to_owned(),next_id:1,native:BTreeMap::new()})
        }
    }
    fn allocate(&self,width:u32,height:u32)->Result<Slot,String> {
        // ARGB8888's little-endian memory is BGRA. LINEAR enables explicit portable import.
        let bo=NonNull::new(unsafe {(self.device.api.create_bo)(self.device.handle.as_ptr(),width,height,0x34325241,4|16)}).ok_or("GBM_BUFFER_UNAVAILABLE")?;
        Ok(Slot {bo,api:self.device.api.clone(),width,height,inflight:None})
    }
    fn reclaim(&mut self)->Result<(),String> {
        let mut ack=[0u8;8];
        loop {match self.socket.recv(&mut ack) {
            Ok(8)=>{let id=u64::from_le_bytes(ack);if let Some(release)=self.native.remove(&id) {release();}for slot in &mut self.slots {if slot.inflight==Some(id) {slot.inflight=None;}}},
            Ok(_)=>{},Err(e) if e.kind()==io::ErrorKind::WouldBlock=>break,Err(e)=>return Err(e.to_string()),
        }}Ok(())
    }
    pub fn present_native(&mut self,info:&MediaInfo,epoch:u64,release:Box<dyn FnOnce()+Send>)->Result<bool,String> {
        self.reclaim()?;if self.native.len()>=3 {return Ok(false);}
        if info.ready_fence_fd>=0 && !crate::fence::ready_raw(info.ready_fence_fd) {return Ok(false);}
        let id=self.next_id;let descriptor=FrameDescriptor::from_info(id,epoch,info).map_err(|e|e.to_string())?;
        let fds=info.planes[..info.plane_count as usize].iter().map(|plane|plane.fd).collect::<Vec<_>>();
        match send_frame(&self.socket,descriptor,&fds) {Ok(())=>{self.next_id+=1;self.native.insert(id,release);Ok(true)},Err(e) if e.kind()==io::ErrorKind::WouldBlock=>Ok(false),Err(e)=>Err(e.to_string())}
    }
    pub fn present(&mut self,frame:&OwnedVideoFrame,epoch:u64)->Result<bool,String> {
        self.reclaim()?;
        let index=if let Some(index)=self.slots.iter().position(|s|s.inflight.is_none()) {index}
            else if self.slots.len()<3 {let slot=self.allocate(frame.width,frame.height)?;self.slots.push(slot);self.slots.len()-1}
            else {return Ok(false);};
        if (self.slots[index].width,self.slots[index].height)!=(frame.width,frame.height) {self.slots[index]=self.allocate(frame.width,frame.height)?;}
        let slot=&mut self.slots[index];
        let mut stride=0;let mut mapping=std::ptr::null_mut();
        let data=unsafe {(slot.api.map)(slot.bo.as_ptr(),0,0,frame.width,frame.height,2,&mut stride,&mut mapping)};
        if data.is_null() {return Err("GBM_MAP_FAILED".into());}
        let size=u64::from(stride)*u64::from(frame.height);
        let converted=self.converter.convert(frame,unsafe {std::slice::from_raw_parts_mut(data.cast::<u8>(),size as usize)},stride,frame.width,frame.height,false);
        unsafe {(slot.api.unmap)(slot.bo.as_ptr(),mapping)};
        converted.map_err(|e|format!("{e:?}"))?;
        let raw_fd=unsafe {(slot.api.get_fd)(slot.bo.as_ptr())};if raw_fd<0 {return Err("GBM_EXPORT_FAILED".into());}
        let fd=unsafe {OwnedFd::from_raw_fd(raw_fd)};
        let id=self.next_id;self.next_id+=1;
        let original=frame.describe(epoch).map_err(|e|format!("{e:?}"))?;
        let descriptor=FrameDescriptor {id,epoch,pts_us:frame.pts_us,width:frame.width,height:frame.height,format:FORMAT_BGRA,plane_count:1,crop:[0,0,frame.width,frame.height],color:[original.color_primaries,original.color_transfer,0,2],planes:[PlaneDescriptor {stride,offset:0,size,modifier:unsafe {(slot.api.get_modifier)(slot.bo.as_ptr())}},PlaneDescriptor::default(),PlaneDescriptor::default(),PlaneDescriptor::default()],mastering_display:original.mastering_display,content_light:original.content_light};
        match send_frame(&self.socket,descriptor,&[fd.as_raw_fd()]) {
            Ok(())=>{slot.inflight=Some(id);Ok(true)},Err(e) if e.kind()==io::ErrorKind::WouldBlock=>Ok(false),Err(e)=>Err(e.to_string()),
        }
    }
}
impl Drop for GbmVideoOutput {fn drop(&mut self) {
    if self.native.is_empty() {let _=std::fs::remove_file(&self.path);return;}
    let mut pending=std::mem::take(&mut self.native);let path=self.path.clone();
    if let Ok(socket)=self.socket.try_clone() {
        std::thread::spawn(move || {
            let _=socket.set_nonblocking(false);let mut ack=[0u8;8];
            while !pending.is_empty() {match socket.recv(&mut ack) {Ok(8)=>{if let Some(release)=pending.remove(&u64::from_le_bytes(ack)) {release();}},Ok(_)=>{},Err(e) if e.kind()==io::ErrorKind::Interrupted=>{},Err(_)=>break,}}
            let _=std::fs::remove_file(path);
        });
    }
}}
