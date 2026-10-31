//! Sync-file dependencies: poll only at actual CPU access/final consumption.
use std::os::fd::{AsRawFd,FromRawFd,OwnedFd};

pub fn ready(fence:&OwnedFd)->bool {
    ready_raw(fence.as_raw_fd())
}
pub fn ready_raw(fd:i32)->bool {
    let mut poll=libc::pollfd {fd,events:libc::POLLIN,revents:0};
    unsafe {libc::poll(&mut poll,1,0)>0}
}
pub fn wait(fence:&OwnedFd)->Result<(),std::io::Error> {
    let mut poll=libc::pollfd {fd:fence.as_raw_fd(),events:libc::POLLIN,revents:0};
    loop {let code=unsafe {libc::poll(&mut poll,1,-1)};if code>0 {return if poll.revents&libc::POLLNVAL!=0 {Err(std::io::Error::from_raw_os_error(libc::EBADF))}else{Ok(())};}
        if code<0 {let error=std::io::Error::last_os_error();if error.kind()!=std::io::ErrorKind::Interrupted {return Err(error);}}
    }
}
pub fn duplicate(fd:i32)->Result<OwnedFd,std::io::Error> {
    let result=unsafe {libc::fcntl(fd,libc::F_DUPFD_CLOEXEC,0)};
    if result<0 {Err(std::io::Error::last_os_error())}else{Ok(unsafe {OwnedFd::from_raw_fd(result)})}
}
pub fn merge(first:Option<OwnedFd>,second:Option<OwnedFd>)->Result<Option<OwnedFd>,std::io::Error> {
    match (first,second) {
        (None,other)|(other,None)=>Ok(other),
        (Some(first),Some(second))=>{
            if ready(&first) {return Ok(Some(second));}if ready(&second) {return Ok(Some(first));}
            #[repr(C)]struct Merge {name:[u8;32],fd2:i32,fence:i32,flags:u32,pad:u32}
            let mut input=Merge {name:[0;32],fd2:second.as_raw_fd(),fence:-1,flags:0,pad:0};input.name[..12].copy_from_slice(b"miaobb-frame");
            let code=unsafe {libc::ioctl(first.as_raw_fd(),0xc0303e03u64 as _,&mut input)};
            if code<0 {
                // Drivers without sync-file merge still retain both dependencies
                // until completion. Never drop an unsignalled ownership fence.
                wait(&first)?;wait(&second)?;return Ok(None);
            }Ok(Some(unsafe {OwnedFd::from_raw_fd(input.fence)}))
        },
    }
}
/// Exports the DMA-BUF reservation dependency without waiting for a VA surface.
pub fn export_dma(fd:i32)->Result<OwnedFd,std::io::Error> {
    #[repr(C)]struct Export {flags:u32,fd:i32}
    let mut input=Export {flags:1,fd:-1};
    let code=unsafe {libc::ioctl(fd,0xc0086202u64 as _,&mut input)};
    if code<0 {Err(std::io::Error::last_os_error())}else{Ok(unsafe {OwnedFd::from_raw_fd(input.fd)})}
}
