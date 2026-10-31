use crate::inference::Model;
use sha2::{Digest,Sha256};
use std::{fs,path::{Path,PathBuf},sync::{Arc,atomic::{AtomicBool,AtomicU32,AtomicU64,AtomicUsize,Ordering},mpsc::{self,Receiver,SyncSender,TrySendError}},thread};

pub enum Input {Shutdown,Frame {samples:Vec<f32>,pts:i64,epoch:u64},End(u64),Reset(u64,SyncSender<()>)}
pub enum Output {Frame {samples:Vec<f32>,pts:i64,epoch:u64,port:u32},End,Failed(String)}
#[derive(Default)]pub struct Activity {pub state:AtomicU32,pub started:AtomicU64,pub progress:AtomicU64}
pub fn monotonic_us()->u64 {let mut value=libc::timespec {tv_sec:0,tv_nsec:0};unsafe {libc::clock_gettime(libc::CLOCK_MONOTONIC,&mut value);}value.tv_sec as u64*1_000_000+value.tv_nsec as u64/1000}
impl Activity {fn set(&self,state:u32) {if self.state.load(Ordering::Relaxed)!=state {self.started.store(monotonic_us(),Ordering::Relaxed);self.state.store(state,Ordering::Release);}}}
pub struct Worker {pub activity:Arc<Activity>,pub cache_enabled:Arc<AtomicBool>,pub input:SyncSender<Input>,pub output:Receiver<Output>,pub epoch:Arc<AtomicU64>,pub queued:Arc<AtomicUsize>,pub stopped:Arc<AtomicBool>,pub thread:Option<thread::JoinHandle<()>>}
impl Worker {
    pub fn start(model:PathBuf,assets:PathBuf,cache:PathBuf,mixed:bool,wake:impl Fn()+Send+'static)->Result<Self,String> {
        let (input,requests)=mpsc::sync_channel(8);let (responses,output)=mpsc::sync_channel(8);let (ready,initialized)=mpsc::sync_channel(1);
        let epoch=Arc::new(AtomicU64::new(0));let stopped=Arc::new(AtomicBool::new(false));let generation=epoch.clone();let stop=stopped.clone();
        let activity=Arc::new(Activity::default());let status=activity.clone();let queued=Arc::new(AtomicUsize::new(0));let pending=queued.clone();let cache_enabled=Arc::new(AtomicBool::new(true));let cache_flag=cache_enabled.clone();
        let handle=thread::spawn(move || {
            let model=match Model::load(&model,&assets,&cache.join("gpu")) {Ok(m)=>{let _=ready.send(Ok(()));m},Err(e)=>{let _=ready.send(Err(e));return;}};
            let mut state=Processor::new(model,cache,mixed);let mut current=0;
            while !stop.load(Ordering::Acquire) {
                status.set(3);let command=match requests.recv() {Ok(c)=>c,Err(_)=>break};
                if matches!(&command,Input::Frame {..}) {pending.fetch_sub(1,Ordering::Release);}
                status.set(1);let result=match command {
                    Input::Shutdown=>break,
                    Input::Reset(epoch,ack)=>{state.reset();state.epoch=epoch;current=epoch;let _=ack.send(());Ok(())},
                    Input::Frame {samples,pts,epoch} if epoch==current && epoch==generation.load(Ordering::Acquire)=>{
                        state.cache_enabled=cache_flag.load(Ordering::Relaxed);state.append(&samples,pts).and_then(|_|state.produce(false,|output|send(&responses,output,&generation,&stop,current,&wake,&status)))
                    },
                    Input::End(epoch) if epoch==current && epoch==generation.load(Ordering::Acquire)=>{
                        state.produce(true,|output|send(&responses,output,&generation,&stop,current,&wake,&status)).map(|_|{send(&responses,Output::End,&generation,&stop,current,&wake,&status);})
                    },_=>Ok(()),
                };
                status.progress.fetch_add(1,Ordering::Relaxed);status.set(0);
                if let Err(error)=result {send(&responses,Output::Failed(error),&generation,&stop,current,&wake,&status);}
            }
        });
        match initialized.recv().map_err(|_|"PLUGIN_INITIALIZATION_EXITED")? {Ok(())=>Ok(Self {activity,cache_enabled,input,output,epoch,queued,stopped,thread:Some(handle)}),Err(error)=>{let _=handle.join();Err(error)}}
    }
}
impl Drop for Worker {fn drop(&mut self) {self.stopped.store(true,Ordering::Release);let _=self.input.try_send(Input::Shutdown);if let Some(handle)=self.thread.take() {let _=handle.join();}}}
fn send(sender:&SyncSender<Output>,mut value:Output,epoch:&AtomicU64,stopped:&AtomicBool,current:u64,wake:&impl Fn(),status:&Activity)->bool {
    loop {
        if stopped.load(Ordering::Acquire) || epoch.load(Ordering::Acquire)!=current {return false;}
        match sender.try_send(value) {Ok(())=>{status.set(1);wake();return true;},Err(TrySendError::Disconnected(_))=>return false,Err(TrySendError::Full(v))=>{status.set(2);value=v;thread::park_timeout(std::time::Duration::from_millis(5));}}
    }
}
struct Resampler {numerator:i64,denominator:i64,weights:Vec<[f32;32]>}
impl Resampler {
    fn new(numerator:i64,denominator:i64)->Self {
        let cutoff=(denominator as f64/numerator as f64).min(1.0)*0.96;
        let weights=(0..denominator).map(|phase| {
            let fraction=phase as f64/denominator as f64;let mut weights=[0.0;32];let mut sum=0.0;
            for (index,weight) in weights.iter_mut().enumerate() {
                let x=index as f64-15.0-fraction;let a=std::f64::consts::PI*x*cutoff;
                let sinc=if a.abs()<1e-10 {1.0}else{a.sin()/a};
                *weight=(cutoff*sinc*(0.5+0.5*(std::f64::consts::PI*x/16.0).cos())) as f32;sum+=*weight;
            }
            for weight in &mut weights {*weight/=sum;}weights
        }).collect();Self {numerator,denominator,weights}
    }
    fn sample(&self,frame:i64,mut sample:impl FnMut(i64)->f32)->f32 {
        let time=frame*self.numerator;let center=time.div_euclid(self.denominator);let phase=time.rem_euclid(self.denominator) as usize;
        self.weights[phase].iter().enumerate().map(|(i,w)|sample(center+i as i64-15)**w).sum()
    }
}
pub(crate) struct Processor {
    writer:Option<CacheWriter>,model:Model,cache:PathBuf,cache_enabled:bool,mixed:bool,gains:[f32;2],
    down:Resampler,up:Resampler,input:Vec<f32>,raw_start:i64,total:i64,origin:Option<i64>,offset:i64,epoch:u64,
}
impl Processor {
    pub(crate) fn new(model:Model,cache:PathBuf,mixed:bool)->Self {Self {writer:None,model,cache,cache_enabled:true,mixed,gains:[1.0,0.0],down:Resampler::new(160,147),up:Resampler::new(147,160),input:Vec::new(),raw_start:0,total:0,origin:None,offset:0,epoch:0}}
    pub(crate) fn offset(&self)->i64 {self.offset}
    pub(crate) fn set_cache(&mut self,enabled:bool) {self.cache_enabled=enabled;}
    pub(crate) fn restore(&mut self,offset:i64)->i64 {self.reset();self.offset=offset;let raw_start=((offset-self.model.trim() as i64)*160/147-17).max(0);self.raw_start=raw_start;self.total=raw_start;self.origin=Some(0);raw_start}
    fn reset(&mut self) {self.input.clear();self.raw_start=0;self.total=0;self.origin=None;self.offset=0;}
    pub(crate) fn append(&mut self,samples:&[f32],pts:i64)->Result<(),String> {
        let origin=*self.origin.get_or_insert(pts);
        if (origin+self.total-pts).abs()>1 {return Err("NONCONTIGUOUS_PLUGIN_INPUT".into());}
        self.input.extend_from_slice(samples);self.total+=(samples.len()/2) as i64;Ok(())
    }
    fn raw(&self,frame:i64,channel:usize)->f32 {if frame<self.raw_start || frame>=self.total {0.0}else{self.input[((frame-self.raw_start)*2) as usize+channel]}}
    pub(crate) fn produce(&mut self,eos:bool,mut emit:impl FnMut(Output)->bool)->Result<(),String> {
        let trim=self.model.trim() as i64;let hop=self.model.hop() as i64;
        loop {
            let start=ceil(self.offset*160,147);let end=ceil((self.offset+hop)*160,147).min(self.total);
            if start>=self.total {return Ok(());}
            let need=(self.offset+hop+trim)*160/147+17;
            if !eos && self.total<need {return Ok(());}
            let base=self.offset-trim;let count=self.model.window();
            let padded=std::array::from_fn(|channel|(0..count).map(|i|self.down.sample(base+i as i64,|frame|self.raw(frame,channel))).collect::<Vec<f32>>());
            let path=if self.cache_enabled {
                let mut hash=Sha256::new();hash.update(b"separation-window-v1");hash.update(self.model.identity.as_bytes());hash.update(self.model.provider.as_bytes());
                for channel in &padded {hash.update(bytes(channel));}
                self.cache.join("windows").join(format!("{:x}.pcm",hash.finalize()))
            }else{PathBuf::new()};
            let primary=if self.cache_enabled {load_cache(&path,count).unwrap_or_else(||[Vec::new(),Vec::new()])}else{[Vec::new(),Vec::new()]};
            let (primary,fresh)=if primary[0].len()==count {(primary,false)}else{(self.model.infer(&padded)?,true)};
            let mut outputs=[Vec::with_capacity(((end-start)*2) as usize),Vec::with_capacity(((end-start)*2) as usize)];
            for frame in start..end {
                for channel in 0..2 {
                    let value=self.up.sample(frame,|index| {let index=index-base;if index<0 || index>=count as i64 {0.0}else{primary[channel][index as usize]}});
                    let complement=self.raw(frame,channel)-value;
                    let (instrumental,vocal)=if self.model.primary_is_vocal() {(complement,value)}else{(value,complement)};
                    outputs[0].push(if self.mixed {instrumental*self.gains[0]+vocal*self.gains[1]}else{instrumental});
                    if !self.mixed {outputs[1].push(vocal);}
                }
            }
            let pts=self.origin.unwrap()+start;
            // Outputs are segmented for bounded transport and prompt downstream scheduling.
            for offset in (0..((end-start) as usize)).step_by(1024) {
                let frames=1024.min((end-start) as usize-offset);
                for (port,data) in outputs.iter().enumerate().take(if self.mixed {1}else{2}) {
                    if !emit(Output::Frame {samples:data[offset*2..(offset+frames)*2].to_vec(),pts:pts+offset as i64,epoch:self.epoch,port:port as u32}) {return Ok(());}
                }
            }
            // Cache persistence is plugin-owned and never gates the first output.
            if self.cache_enabled && fresh {self.writer.get_or_insert_with(CacheWriter::new).enqueue(path,primary);}
            self.offset+=hop;
            let retain=((self.offset-trim)*160/147-17).max(0);let discard=(retain-self.raw_start).max(0).min(self.total-self.raw_start);
            self.input.drain(..(discard*2) as usize);self.raw_start+=discard;
        }
    }
}
fn ceil(n:i64,d:i64)->i64 {(n+d-1)/d}
fn load_cache(path:&Path,count:usize)->Option<[Vec<f32>;2]> {
    let bytes=fs::read(path).ok()?;if bytes.len()!=count*8 {return None;}
    let values=bytes.chunks_exact(4).map(|b|f32::from_le_bytes(b.try_into().unwrap())).collect::<Vec<_>>();
    Some([values[..count].to_vec(),values[count..].to_vec()])
}
struct CacheWriter {sender:Option<SyncSender<(PathBuf,[Vec<f32>;2])>>,stopped:Arc<AtomicBool>,thread:Option<thread::JoinHandle<()>>}
impl CacheWriter {
    fn new()->Self {let (sender,receiver)=mpsc::sync_channel::<(PathBuf,[Vec<f32>;2])>(2);let stopped=Arc::new(AtomicBool::new(false));let stop=stopped.clone();let thread=thread::spawn(move ||while let Ok((path,values))=receiver.recv() {if stop.load(Ordering::Acquire) {break;}let _=save_cache(&path,&values);});Self {sender:Some(sender),stopped,thread:Some(thread)}}
    fn enqueue(&self,path:PathBuf,values:[Vec<f32>;2]) {if let Some(sender)=&self.sender {let _=sender.try_send((path,values));}}
}
impl Drop for CacheWriter {fn drop(&mut self) {self.stopped.store(true,Ordering::Release);self.sender.take();if let Some(thread)=self.thread.take() {let _=thread.join();}}}
fn save_cache(path:&Path,values:&[Vec<f32>;2])->std::io::Result<()> {
    use std::io::Write;
    fs::create_dir_all(path.parent().unwrap())?;static SEQUENCE:AtomicU64=AtomicU64::new(0);let temporary=path.with_extension(format!("pending-{}-{}",std::process::id(),SEQUENCE.fetch_add(1,Ordering::Relaxed)));let mut file=std::io::BufWriter::new(fs::File::create(&temporary)?);
    for channel in values {file.write_all(bytes(channel))?;}file.flush()?;drop(file);fs::rename(temporary,path)
}
// First-release targets are little-endian Linux x64 / Android arm64. The
// plugin's cache format is native f32 LE and is independent of host storage.
fn bytes(values:&[f32])->&[u8] {unsafe {std::slice::from_raw_parts(values.as_ptr().cast(),std::mem::size_of_val(values))}}
