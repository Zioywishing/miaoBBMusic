//! GPU presentation runs outside the audio/control thread. A Surface that is
//! temporarily unable to swap cannot block device writes or pause/seek commands.
use miaobb_media_platform::{android_gpu::Gpu,android_video::Window,fence};
use miaobb_plugin_contracts::*;
use miaobb_plugin_host::media_node::MediaLease;
use std::{os::fd::{AsRawFd,IntoRawFd,OwnedFd},sync::{Arc,atomic::{AtomicU64,Ordering},mpsc::{self,Receiver,SyncSender}},thread};
struct Job {frame:MediaLease,epoch:u64,deadline_ns:i64}
struct Completion {epoch:u64,handle:u64,result:Result<OwnedFd,String>}
pub struct AndroidOutput {sender:SyncSender<Job>,completed:Receiver<Completion>,epoch:Arc<AtomicU64>,pending:Option<(u64,u64)>,completion:Option<Completion>}
impl AndroidOutput {
    pub fn new(window:Window,wakeup:Arc<dyn Fn()+Send+Sync>)->Result<Self,String> {
        let (sender,jobs)=mpsc::sync_channel::<Job>(1);let (done,completed)=mpsc::channel();let epoch=Arc::new(AtomicU64::new(0));let generation=epoch.clone();let (ready,initialization)=mpsc::channel();
        thread::spawn(move || {
            let mut gpu=match Gpu::new(Some(&window)) {Ok(gpu)=>{let _=ready.send(Ok(()));gpu},Err(error)=>{let _=ready.send(Err(error));return;}};
            while let Ok(job)=jobs.recv() {
                if generation.load(Ordering::Acquire)!=job.epoch {continue;}
                let handle=job.frame.handle();let result=(|| {
                    let info=job.frame.info().map_err(|e|format!("{e:?}"))?;
                    let converted=if info.memory==MEMORY_CPU && ![FORMAT_RGBA,FORMAT_RGBA_F16].contains(&info.format) {
                        let mut target=info;target.format=if [16,18].contains(&info.color_transfer) {FORMAT_RGBA_F16}else{FORMAT_RGBA};
                        Some(job.frame.convert(&target).map_err(|e|format!("VIDEO_UPLOAD:{e:?}"))?)
                    }else{None};
                    let input=converted.as_ref().unwrap_or(&job.frame);let info=input.info().map_err(|e|format!("{e:?}"))?;
                    let completion=gpu.present(&info,job.deadline_ns)?;
                    input.clone().release_after(fence::duplicate(completion.as_raw_fd()).map_err(|e|e.to_string())?.into_raw_fd());Ok(completion)
                })();
                if done.send(Completion {epoch:job.epoch,handle,result}).is_ok() {wakeup();}
            }
        });
        initialization.recv().map_err(|_|"VIDEO_OUTPUT_EXITED")??;
        Ok(Self {sender,completed,epoch,pending:None,completion:None})
    }
    pub fn reset(&mut self,epoch:u64) {self.epoch.store(epoch,Ordering::Release);self.pending=None;self.completion=None;}
    pub fn present(&mut self,frame:&MediaLease,epoch:u64,deadline_ns:i64)->Result<bool,String> {
        if self.epoch.load(Ordering::Acquire)!=epoch {self.reset(epoch);}
        while let Ok(completion)=self.completed.try_recv() {if self.pending==Some((completion.epoch,completion.handle)) {self.completion=Some(completion);}}
        if let Some(completion)=&self.completion {
            match &completion.result {Ok(fd) if !fence::ready(fd)=>return Ok(false),Err(error)=>return Err(error.clone()),_=>{}}
            let matches=self.pending==Some((epoch,frame.handle()));self.pending=None;self.completion=None;if matches {return Ok(true);}
        }
        if self.pending.is_none() {
            match self.sender.try_send(Job {frame:frame.clone(),epoch,deadline_ns}) {
                Ok(())=>self.pending=Some((epoch,frame.handle())),Err(mpsc::TrySendError::Disconnected(_))=>return Err("VIDEO_OUTPUT_EXITED".into()),Err(mpsc::TrySendError::Full(_))=>{},
            }
        }Ok(false)
    }
}
impl Drop for AndroidOutput {fn drop(&mut self) {self.epoch.store(u64::MAX,Ordering::Release);}}
