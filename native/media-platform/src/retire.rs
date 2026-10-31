//! Event-driven reclamation for buffers still referenced by GPU commands.
use crate::fence;
use std::{os::fd::{AsRawFd,FromRawFd,OwnedFd},sync::{OnceLock,mpsc},thread};
struct Item {fences:Vec<OwnedFd>,release:Box<dyn FnOnce()+Send>}
struct Queue {sender:mpsc::Sender<Item>,wake:OwnedFd}
static QUEUE:OnceLock<Queue>=OnceLock::new();
fn queue()->&'static Queue {
    QUEUE.get_or_init(||{
        let raw=unsafe {libc::eventfd(0,libc::EFD_CLOEXEC|libc::EFD_NONBLOCK)};assert!(raw>=0,"GPU reclamation eventfd unavailable");
        let wake=unsafe {OwnedFd::from_raw_fd(raw)};let reader=fence::duplicate(wake.as_raw_fd()).expect("GPU reclamation wake descriptor");
        let (sender,receiver)=mpsc::channel::<Item>();
        thread::spawn(move || {
            let mut pending:Vec<Item>=Vec::new();let mut poll=Vec::new();
            loop {
                pending.extend(receiver.try_iter());
                let mut index=0;
                while index<pending.len() {
                    if pending[index].fences.iter().all(fence::ready) {let item=pending.swap_remove(index);(item.release)();}else{index+=1;}
                }
                poll.clear();poll.push(libc::pollfd {fd:reader.as_raw_fd(),events:libc::POLLIN,revents:0});
                for item in &pending {for fence in &item.fences {if !fence::ready(fence) {poll.push(libc::pollfd {fd:fence.as_raw_fd(),events:libc::POLLIN,revents:0});}}}
                let code=unsafe {libc::poll(poll.as_mut_ptr(),poll.len() as libc::nfds_t,-1)};
                if code<0 {continue;}
                if poll[0].revents!=0 {let mut count=0u64;unsafe {libc::read(reader.as_raw_fd(),(&mut count as *mut u64).cast(),8);}}
            }
        });Queue {sender,wake}
    })
}
pub fn after(fences:Vec<OwnedFd>,release:impl FnOnce()+Send+'static) {
    if fences.iter().all(fence::ready) {release();return;}
    let queue=queue();
    queue.sender.send(Item {fences,release:Box::new(release)}).expect("GPU reclamation worker exited");
    let count=1u64;unsafe {libc::write(queue.wake.as_raw_fd(),(&count as *const u64).cast(),8);}
}
