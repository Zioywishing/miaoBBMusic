use miaobb_media_platform::decoder::{CancelToken,Decoder,OwnedVideoFrame,Surface};
use std::{cell::Cell,sync::{Arc,Mutex,mpsc::{self,Receiver,SyncSender,TrySendError}},thread::{self,JoinHandle}};

pub struct AudioPacket {pub samples:Vec<f32>,pub pts_us:i64,pub duration_us:i64,pub(crate) recycle:Option<SyncSender<Vec<f32>>>}
impl Drop for AudioPacket {fn drop(&mut self) {if let Some(pool)=&self.recycle {let _=pool.try_send(std::mem::take(&mut self.samples));}}}
pub struct RawAudioPacket {pub samples:Vec<f32>,pub pts_frames:i64,pub sample_rate:u32,pub channels:u32}
pub enum Decoded<T> {Ready(u64,u64),Parameters(u64,u64,i64),Frame(u64,T),End(u64,i64),Failed(u64,String)}
pub struct Reader<T> {
    events:Receiver<Decoded<T>>,control:CancelToken,seek:Arc<Mutex<(u64,i64)>>,thread:Option<JoinHandle<()>>,disconnected:Cell<bool>,recycle:Option<SyncSender<Vec<f32>>>,
}
impl<T> Reader<T> {
    pub fn request_seek(&self,epoch:u64,position_us:i64) {
        *self.seek.lock().unwrap()=(epoch,position_us);self.control.request_epoch(epoch);
        if let Some(thread)=&self.thread {thread.thread().unpark();}
    }
    pub fn recycle(&self)->Option<SyncSender<Vec<f32>>> {self.recycle.clone()}
    pub fn pop(&self)->Option<Decoded<T>> {
        let result=match self.events.try_recv() {Ok(value)=>Some(value),Err(mpsc::TryRecvError::Disconnected) if !self.disconnected.replace(true)=>Some(Decoded::Failed(self.control.epoch(),"DECODER_WORKER_EXITED".into())),_=>None};
        if result.is_some() {if let Some(thread)=&self.thread {thread.thread().unpark();}}result
    }
}
impl<T> Drop for Reader<T> {
    fn drop(&mut self) {self.control.stop();if let Some(thread)=self.thread.take() {thread.thread().unpark();let _=thread.join();}}
}
fn send<T>(sender:&SyncSender<Decoded<T>>,mut value:Decoded<T>,control:&CancelToken,epoch:u64,consumer:&thread::Thread)->bool {
    loop {
        if control.stopped() || control.epoch()!=epoch {return false;}
        match sender.try_send(value) {Ok(())=>{consumer.unpark();return true;},Err(TrySendError::Disconnected(_))=>return false,
            Err(TrySendError::Full(v))=>{value=v;thread::park_timeout(std::time::Duration::from_millis(100));}}
    }
}
fn open(url:&str,audio:bool,cancel:&CancelToken,seek:&Mutex<(u64,i64)>,surface:&Option<Surface>)->Result<Decoder,String> {
    let mut attempts=0;
    loop {
        if cancel.stopped() {return Err("DECODER_STOPPED".into());}
        let (epoch,_)=*seek.lock().unwrap();
        match Decoder::controlled_surface(url,audio,0,0,cancel.clone(),epoch,surface.clone()) {
            Ok(decoder)=>return Ok(decoder),Err(_) if epoch!=cancel.epoch()=>{attempts=0;continue;},
            Err(error) if network(url) && error.temporary_io() && attempts<3=>{attempts+=1;thread::park_timeout(std::time::Duration::from_millis(250*attempts));},
            Err(error) if error.stream_absent()=>return Err("NO_MEDIA_STREAM".into()),
            Err(error)=>return Err(format!("DECODE_OPEN:{error:?}")),
        }
    }
}
fn absent<T>(sender:&SyncSender<Decoded<T>>,control:&CancelToken,seek:&Mutex<(u64,i64)>,consumer:&thread::Thread) {
    while !control.stopped() {let (epoch,position)=*seek.lock().unwrap();if !send(sender,Decoded::End(epoch,position),control,epoch,consumer) {break;}while !control.stopped() && control.epoch()==epoch {thread::park();}}
}
fn network(url:&str)->bool {url.starts_with("http://") || url.starts_with("https://")}
fn reconnect(url:&str,audio:bool,cancel:&CancelToken,seek:&Mutex<(u64,i64)>,surface:&Option<Surface>,epoch:u64,position:i64)->Result<Decoder,String> {
    let mut decoder=open(url,audio,cancel,seek,surface)?;
    if cancel.epoch()==epoch {decoder.seek(position).map_err(|e|format!("NETWORK_SEEK:{e:?}"))?;}
    Ok(decoder)
}
pub fn video(url:String,epoch:u64,position_us:i64)->Reader<OwnedVideoFrame> {
    let surface=None;let consumer=thread::current();
    let (sender,events)=mpsc::sync_channel(6);let control=CancelToken::new(epoch);let seek=Arc::new(Mutex::new((epoch,position_us)));
    let cancel=control.clone();let request=seek.clone();
    let handle=thread::spawn(move || {
        let mut decoder=Some(match open(&url,false,&cancel,&request,&surface) {Ok(d)=>d,Err(error) if error=="NO_MEDIA_STREAM"=>{absent(&sender,&cancel,&request,&consumer);return;},Err(e)=>{let epoch=cancel.epoch();send(&sender,Decoded::Failed(epoch,e),&cancel,epoch,&consumer);return;}});
        let mut current=0;let mut target=0;let mut end=0;let mut io_failures=0;
        while !cancel.stopped() {
            if current!=cancel.epoch() {
                let (next,position)=*request.lock().unwrap();current=next;target=position;end=position;io_failures=0;
                if position>0 || next!=epoch {if let Err(e)=decoder.as_mut().unwrap().seek(position) {if cancel.epoch()==current {send(&sender,Decoded::Failed(current,format!("VIDEO_SEEK:{e:?}")),&cancel,current,&consumer);}continue;}}
            }
            match decoder.as_mut().unwrap().read_video() {
                Ok(Some(frame))=>{
                    end=end.max(frame.pts_us+frame.duration_us);
                    if end<=target {continue;}
                    io_failures=0;
                    send(&sender,Decoded::Frame(current,frame),&cancel,current,&consumer);
                },
                Ok(None)=>{send(&sender,Decoded::End(current,end),&cancel,current,&consumer);while !cancel.stopped() && current==cancel.epoch() {thread::park();}},
                Err(e)=>{
                    if current!=cancel.epoch() {continue;}
                    if network(&url) && e.temporary_io() && io_failures<3 {
                        io_failures+=1;decoder.take();target=end;
                        match reconnect(&url,false,&cancel,&request,&surface,current,end) {Ok(next)=>{decoder=Some(next);continue;},Err(error)=>{send(&sender,Decoded::Failed(current,error),&cancel,current,&consumer);return;}}
                    }
                    send(&sender,Decoded::Failed(current,format!("VIDEO_DECODE:{e:?}")),&cancel,current,&consumer);while !cancel.stopped() && current==cancel.epoch() {thread::park();}
                },
            }
        }
    });
    Reader {events,control,seek,thread:Some(handle),disconnected:Cell::new(false),recycle:None}
}
pub fn audio(url:String,epoch:u64,position_us:i64)->Reader<RawAudioPacket> {
    let consumer=thread::current();let (sender,events)=mpsc::sync_channel(8);let control=CancelToken::new(epoch);let seek=Arc::new(Mutex::new((epoch,position_us)));
    let (recycle,pool)=mpsc::sync_channel(32);for _ in 0..24 {let _=recycle.try_send(Vec::with_capacity(8192));}
    let returned=recycle.clone();let cancel=control.clone();let request=seek.clone();
    let handle=thread::spawn(move || {
        let run=||->Result<(),String> {
            let mut decoder=Some(open(&url,true,&cancel,&request,&None)?);let mut scratch=pool.try_recv().unwrap_or_default();
            let mut io_failures=0;let mut current=0;let mut target=position_us;let mut end=position_us;
            while !cancel.stopped() {
                if current!=cancel.epoch() {
                    let (next,position)=*request.lock().unwrap();current=next;target=position;end=position;io_failures=0;
                    if position>0 || next!=epoch {if let Err(error)=decoder.as_mut().unwrap().seek(position) {if current!=cancel.epoch() {continue;}return Err(format!("AUDIO_SEEK:{error:?}"));}}
                }
                let decoded=match decoder.as_mut().unwrap().read_audio_into(&mut scratch) {
                    Ok(frame)=>frame,Err(_) if current!=cancel.epoch()=>continue,
                    Err(e) if network(&url) && e.temporary_io() && io_failures<3=>{io_failures+=1;decoder.take();target=end;decoder=Some(reconnect(&url,true,&cancel,&request,&None,current,end)?);continue;},
                    Err(e)=>return Err(format!("AUDIO_DECODE:{e:?}")),
                };
                let Some(info)=decoded else {send(&sender,Decoded::End(current,end),&cancel,current,&consumer);while !cancel.stopped() && current==cancel.epoch() {thread::park();}continue;};
                end=end.max(info.pts_us+info.duration_us);if end<=target {continue;}io_failures=0;
                let start=((info.pts_us as i128*info.sample_rate as i128+500_000)/1_000_000) as i64;
                let target_frame=((target as i128*info.sample_rate as i128+999_999)/1_000_000) as i64;
                let skip=(target_frame-start).max(0) as usize;let skip=skip.min(scratch.len()/info.channels as usize);
                if skip>0 {scratch.drain(..skip*info.channels as usize);}if scratch.is_empty() {continue;}
                let samples=std::mem::replace(&mut scratch,pool.try_recv().unwrap_or_else(|_|Vec::with_capacity(8192)));
                send(&sender,Decoded::Frame(current,RawAudioPacket {samples,pts_frames:start+skip as i64,sample_rate:info.sample_rate,channels:info.channels}),&cancel,current,&consumer);
            }Ok(())
        };
        if let Err(error)=run() {if error=="NO_MEDIA_STREAM" {absent(&sender,&cancel,&request,&consumer);return;}let epoch=cancel.epoch();send(&sender,Decoded::Failed(epoch,error),&cancel,epoch,&consumer);while !cancel.stopped() {thread::park();}}
    });
    Reader {events,control,seek,thread:Some(handle),disconnected:Cell::new(false),recycle:Some(returned)}
}
