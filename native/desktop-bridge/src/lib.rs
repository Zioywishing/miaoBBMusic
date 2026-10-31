//! Electron N-API boundary for DMA-BUF file descriptors. Pixel data never enters JS IPC.
use miaobb_media_platform::video_transport::{FrameDescriptor,HEADER_SIZE};
use napi::{Env,Error,Result,Task};
use napi::bindgen_prelude::AsyncTask;
use napi_derive::napi;
use std::{collections::HashMap,os::fd::{AsRawFd,FromRawFd,OwnedFd},os::unix::{ffi::OsStringExt,net::UnixDatagram},path::PathBuf,
    sync::{Arc,Mutex,OnceLock,atomic::{AtomicBool,AtomicU32,Ordering}}};

struct Receiver {socket:UnixDatagram,path:PathBuf,closed:AtomicBool}
struct Imported {fds:Vec<OwnedFd>,receiver:Arc<Receiver>,reply:PathBuf,frame_id:u64}
#[derive(Default)]
struct Registry {receivers:HashMap<u32,Arc<Receiver>>,frames:HashMap<u32,Imported>}
static REGISTRY:OnceLock<Mutex<Registry>>=OnceLock::new();
static NEXT:AtomicU32=AtomicU32::new(1);
fn registry()->&'static Mutex<Registry> {REGISTRY.get_or_init(||Mutex::new(Registry::default()))}
fn err(e:impl std::fmt::Display)->Error {Error::from_reason(e.to_string())}

#[napi(object)]
pub struct TexturePlane {pub fd:i32,pub stride:u32,pub offset:f64,pub size:f64}
#[napi(object)]
pub struct TextureFrame {pub token:u32,pub frame_id:String,pub epoch:String,pub timestamp:f64,pub width:u32,pub height:u32,pub pixel_format:String,pub planes:Vec<TexturePlane>,pub modifier:String,pub crop:Vec<u32>,pub color:Vec<u32>,pub mastering_display:Vec<f64>,pub content_light:Vec<u32>}

#[napi]
pub fn create_receiver(path:String)->Result<u32> {
    let socket=UnixDatagram::bind(&path).map_err(err)?;
    let id=NEXT.fetch_add(1,Ordering::Relaxed);
    registry().lock().map_err(err)?.receivers.insert(id,Arc::new(Receiver {socket,path:PathBuf::from(path),closed:AtomicBool::new(false)}));Ok(id)
}
pub struct ReceiveTask {receiver:Arc<Receiver>}
pub struct Received {descriptor:FrameDescriptor,fds:Vec<OwnedFd>,reply:PathBuf}
impl Task for ReceiveTask {
    type Output=Received;
    type JsValue=TextureFrame;
    fn compute(&mut self)->Result<Received> {
        if self.receiver.closed.load(Ordering::Acquire) {return Err(err("VIDEO_RECEIVER_CLOSED"));}
        let mut bytes=[0u8;HEADER_SIZE];let mut control=[0usize;8];
        let mut address:libc::sockaddr_un=unsafe {std::mem::zeroed()};
        let mut iov=libc::iovec {iov_base:bytes.as_mut_ptr().cast(),iov_len:bytes.len()};
        let mut message:libc::msghdr=unsafe {std::mem::zeroed()};
        message.msg_name=(&mut address as *mut libc::sockaddr_un).cast();message.msg_namelen=std::mem::size_of_val(&address) as _;
        message.msg_iov=&mut iov;message.msg_iovlen=1;message.msg_control=control.as_mut_ptr().cast();message.msg_controllen=std::mem::size_of_val(&control);
        let count=unsafe {libc::recvmsg(self.receiver.socket.as_raw_fd(),&mut message,libc::MSG_CMSG_CLOEXEC)};
        if count<0 {return Err(err(std::io::Error::last_os_error()));}
        let mut fds=Vec::with_capacity(1);
        unsafe {
            let mut header=libc::CMSG_FIRSTHDR(&message);
            while !header.is_null() {
                if (*header).cmsg_level==libc::SOL_SOCKET && (*header).cmsg_type==libc::SCM_RIGHTS {
                    let size=(*header).cmsg_len.saturating_sub(libc::CMSG_LEN(0) as usize)/std::mem::size_of::<i32>();
                    for i in 0..size {fds.push(OwnedFd::from_raw_fd(libc::CMSG_DATA(header).cast::<i32>().add(i).read()));}
                }
                header=libc::CMSG_NXTHDR(&message,header);
            }
        }
        if self.receiver.closed.load(Ordering::Acquire) || message.msg_flags&(libc::MSG_CTRUNC|libc::MSG_TRUNC)!=0 || fds.is_empty() || fds.len()>4 || count as usize!=HEADER_SIZE {return Err(err("INVALID_VIDEO_DESCRIPTOR"));}
        let descriptor=FrameDescriptor::decode(&bytes).map_err(err)?;if fds.len()!=descriptor.plane_count as usize {return Err(err("INVALID_VIDEO_PLANES"));}
        let path=address.sun_path.iter().take_while(|&&c|c!=0).map(|&c|c as u8).collect::<Vec<_>>();
        if path.is_empty() {return Err(err("MISSING_VIDEO_RETURN_ADDRESS"));}
        Ok(Received {descriptor,fds,reply:PathBuf::from(std::ffi::OsString::from_vec(path))})
    }
    fn resolve(&mut self,_env:Env,value:Received)->Result<TextureFrame> {
        let token=NEXT.fetch_add(1,Ordering::Relaxed);let d=value.descriptor;
        let planes=value.fds.iter().zip(d.planes).map(|(fd,p)|TexturePlane {fd:fd.as_raw_fd(),stride:p.stride,offset:p.offset as f64,size:p.size as f64}).collect();
        let result=TextureFrame {token,frame_id:d.id.to_string(),epoch:d.epoch.to_string(),timestamp:d.pts_us as f64,width:d.width,height:d.height,pixel_format:d.pixel_format().map_err(err)?.into(),planes,modifier:d.planes[0].modifier.to_string(),crop:d.crop.to_vec(),color:d.color.to_vec(),mastering_display:d.mastering_display.iter().map(|v|*v as f64).collect(),content_light:d.content_light.to_vec()};
        registry().lock().map_err(err)?.frames.insert(token,Imported {fds:value.fds,receiver:self.receiver.clone(),reply:value.reply,frame_id:d.id});Ok(result)
    }
}
#[napi]
pub fn receive_frame(receiver:u32)->Result<AsyncTask<ReceiveTask>> {
    let receiver=registry().lock().map_err(err)?.receivers.get(&receiver).cloned().ok_or_else(||err("VIDEO_RECEIVER_CLOSED"))?;
    Ok(AsyncTask::new(ReceiveTask {receiver}))
}
#[napi]
pub fn release_frame(token:u32)->Result<()> {
    if let Some(frame)=registry().lock().map_err(err)?.frames.remove(&token) {
        let _=frame.receiver.socket.send_to(&frame.frame_id.to_le_bytes(),&frame.reply);
        drop(frame.fds);
    }Ok(())
}
#[napi]
pub fn close_receiver(receiver:u32)->Result<()> {
    if let Some(receiver)=registry().lock().map_err(err)?.receivers.remove(&receiver) {
        receiver.closed.store(true,Ordering::Release);
        // If a receive is sleeping the queue has room for this wakeup; if it
        // is full, that receive is already runnable. Never block Electron's
        // main thread trying to wake an inactive/full receiver during close.
        if let Ok(wake)=UnixDatagram::unbound() {let _=wake.set_nonblocking(true);let _=wake.send_to(&[],&receiver.path);}
        let _=std::fs::remove_file(&receiver.path);
    }Ok(())
}
