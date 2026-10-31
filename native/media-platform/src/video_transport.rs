//! Fixed-size final-frame metadata + SCM_RIGHTS. Pixels remain in DMA-BUFs.
use miaobb_plugin_contracts::{MediaInfo,FORMAT_BGRA,FORMAT_RGBA,FORMAT_RGBA_F16};
use std::{io,os::fd::{AsRawFd,RawFd},os::unix::net::UnixDatagram};
pub const HEADER_SIZE:usize=256;
#[derive(Clone,Copy,Debug,Default)]
pub struct PlaneDescriptor {pub stride:u32,pub offset:u64,pub size:u64,pub modifier:u64}
#[derive(Clone,Copy,Debug,Default)]
pub struct FrameDescriptor {pub id:u64,pub epoch:u64,pub pts_us:i64,pub width:u32,pub height:u32,pub format:u32,pub plane_count:u32,pub crop:[u32;4],pub color:[u32;4],pub planes:[PlaneDescriptor;4],pub mastering_display:[f32;10],pub content_light:[u32;2]}
impl FrameDescriptor {
    pub fn from_info(id:u64,epoch:u64,info:&MediaInfo)->io::Result<Self> {
        let mut result=Self {id,epoch,pts_us:((info.pts as i128*info.time_base_num as i128*1_000_000)/info.time_base_den.max(1) as i128) as i64,width:info.width,height:info.height,format:info.format,plane_count:info.plane_count,crop:info.crop_rect,color:[info.color_primaries,info.color_transfer,info.color_matrix,info.color_range],mastering_display:info.mastering_display,content_light:info.content_light,..Self::default()};
        for (out,plane) in result.planes.iter_mut().zip(info.planes) {if plane.stride<0 || plane.stride>u32::MAX as i64 {return Err(invalid());}*out=PlaneDescriptor {stride:plane.stride as u32,offset:plane.offset,size:plane.length as u64,modifier:plane.modifier};}
        result.validate()?;Ok(result)
    }
    pub fn encode(self)->[u8;HEADER_SIZE] {
        let mut b=[0u8;HEADER_SIZE];b[..8].copy_from_slice(b"MBBV0002");
        for (offset,value) in [(8,self.id),(16,self.epoch),(24,self.pts_us as u64)] {b[offset..offset+8].copy_from_slice(&value.to_le_bytes());}
        for (offset,value) in [(32,self.width),(36,self.height),(40,self.format),(44,self.plane_count)] {b[offset..offset+4].copy_from_slice(&value.to_le_bytes());}
        for (index,value) in self.crop.into_iter().chain(self.color).enumerate() {b[48+index*4..52+index*4].copy_from_slice(&value.to_le_bytes());}
        for (index,plane) in self.planes.iter().enumerate() {let start=80+index*32;b[start..start+4].copy_from_slice(&plane.stride.to_le_bytes());for (offset,value) in [(8,plane.offset),(16,plane.size),(24,plane.modifier)] {b[start+offset..start+offset+8].copy_from_slice(&value.to_le_bytes());}}
        for (index,value) in self.mastering_display.iter().enumerate() {b[208+index*4..212+index*4].copy_from_slice(&value.to_le_bytes());}
        for (index,value) in self.content_light.iter().enumerate() {b[248+index*4..252+index*4].copy_from_slice(&value.to_le_bytes());}b
    }
    pub fn decode(b:&[u8])->io::Result<Self> {
        if b.len()!=HEADER_SIZE || &b[..8]!=b"MBBV0002" {return Err(invalid());}
        let u64_at=|n|u64::from_le_bytes(b[n..n+8].try_into().unwrap());let u32_at=|n|u32::from_le_bytes(b[n..n+4].try_into().unwrap());
        let mut value=Self {id:u64_at(8),epoch:u64_at(16),pts_us:u64_at(24) as i64,width:u32_at(32),height:u32_at(36),format:u32_at(40),plane_count:u32_at(44),..Self::default()};
        for index in 0..4 {value.crop[index]=u32_at(48+index*4);value.color[index]=u32_at(64+index*4);let start=80+index*32;value.planes[index]=PlaneDescriptor {stride:u32_at(start),offset:u64_at(start+8),size:u64_at(start+16),modifier:u64_at(start+24)};}
        for index in 0..10 {value.mastering_display[index]=f32::from_le_bytes(b[208+index*4..212+index*4].try_into().unwrap());}value.content_light=[u32_at(248),u32_at(252)];value.validate()?;Ok(value)
    }
    pub fn pixel_format(&self)->io::Result<&'static str> {match self.format {
        FORMAT_BGRA=>Ok("bgra"),FORMAT_RGBA=>Ok("rgba"),FORMAT_RGBA_F16=>Ok("rgbaf16"),
        x if x==u32::from_le_bytes(*b"NV12")=>Ok("nv12"),x if x==u32::from_le_bytes(*b"NV16")=>Ok("nv16"),x if x==u32::from_le_bytes(*b"P010")=>Ok("p010le"),_=>Err(invalid()),
    }}
    fn validate(&self)->io::Result<()> {
        self.pixel_format()?;
        if self.width==0 || self.height==0 || self.plane_count==0 || self.plane_count>4 || self.planes[..self.plane_count as usize].iter().any(|p|p.stride==0 || p.offset>=p.size || p.modifier!=self.planes[0].modifier) {return Err(invalid());}
        if self.crop[0].checked_add(self.crop[2]).is_none_or(|end|end>self.width) || self.crop[1].checked_add(self.crop[3]).is_none_or(|end|end>self.height) {return Err(invalid());}Ok(())
    }
}
fn invalid()->io::Error {io::Error::new(io::ErrorKind::InvalidData,"invalid final video descriptor")}
pub fn send_frame(socket:&UnixDatagram,frame:FrameDescriptor,fds:&[RawFd])->io::Result<()> {
    if fds.len()!=frame.plane_count as usize {return Err(invalid());}
    let mut bytes=frame.encode();let mut iov=libc::iovec {iov_base:bytes.as_mut_ptr().cast(),iov_len:bytes.len()};let mut control=[0usize;8];
    unsafe {
        let mut message:libc::msghdr=std::mem::zeroed();message.msg_iov=&mut iov;message.msg_iovlen=1;message.msg_control=control.as_mut_ptr().cast();message.msg_controllen=libc::CMSG_SPACE(std::mem::size_of_val(fds) as u32) as usize;
        let header=libc::CMSG_FIRSTHDR(&message);(*header).cmsg_level=libc::SOL_SOCKET;(*header).cmsg_type=libc::SCM_RIGHTS;(*header).cmsg_len=libc::CMSG_LEN(std::mem::size_of_val(fds) as u32) as usize;std::ptr::copy_nonoverlapping(fds.as_ptr(),libc::CMSG_DATA(header).cast::<i32>(),fds.len());
        let sent=libc::sendmsg(socket.as_raw_fd(),&message,libc::MSG_NOSIGNAL);if sent<0 {return Err(io::Error::last_os_error());}if sent as usize!=bytes.len() {return Err(io::Error::new(io::ErrorKind::WriteZero,"partial frame descriptor"));}Ok(())
    }
}
