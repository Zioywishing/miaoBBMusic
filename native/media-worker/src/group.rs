//! One compatible media group, with independent bounded A/V source and sink lanes.
use crate::{frame_factory::Factory,frames::{self,Services},protocol::{NodeSelection,GraphEdge},readers::{self,AudioPacket,Decoded}};
use miaobb_media_platform::decoder::{CancelToken,Tempo};
use miaobb_plugin_contracts::*;
use miaobb_plugin_host::{media_graph::{Adapted,FrameFactory,MediaGraph,time_us,duration_us},media_node::MediaLease};
use std::{sync::atomic::{AtomicBool,Ordering},cell::Cell,sync::{Arc,Mutex,mpsc::{self,Receiver,SyncSender,TrySendError}},thread::{self,JoinHandle},time::Duration};

#[derive(Clone)]
struct Config {epoch:u64,position:i64,nodes:Vec<NodeSelection>,edges:Option<Vec<GraphEdge>>,rate:f64,visible:bool,revision:u64}
pub struct Group {
    watch:Arc<miaobb_plugin_host::watch::Watch>,diagnostics:Arc<AtomicBool>,metrics:Arc<Mutex<serde_json::Value>>,audio:Receiver<Decoded<AudioPacket>>,video:Receiver<Decoded<MediaLease>>,config:Arc<Mutex<Config>>,control:CancelToken,thread:Option<JoinHandle<()>>,disconnected:Cell<bool>,
}
impl Group {
    pub fn new(audio_url:String,video_url:String,epoch:u64,position:i64,nodes:Vec<NodeSelection>,edges:Option<Vec<GraphEdge>>,rate:f64,visible:bool,revision:u64,wakeup:Arc<dyn Fn()+Send+Sync>)->Self {
        let config=Arc::new(Mutex::new(Config {epoch,position,nodes,edges,rate,visible,revision}));let settings=config.clone();
        let control=CancelToken::new(epoch);let cancel=control.clone();let (audio_sender,audio)=mpsc::sync_channel(12);let (video_sender,video)=mpsc::sync_channel(4);
        let diagnostics=Arc::new(AtomicBool::new(false));let mode=diagnostics.clone();let metrics=Arc::new(Mutex::new(serde_json::Value::Null));let report=metrics.clone();
        let watch=Arc::new(miaobb_plugin_host::watch::Watch::default());let call_watch=watch.clone();
        let handle=thread::spawn(move || {
            miaobb_plugin_host::watch::install(call_watch);
            let services=Services::new();let mut graph=None;let mut sources=None;let mut generation=0;
            while !cancel.stopped() {
                let current=settings.lock().unwrap().clone();
                if current.epoch==generation {thread::park();continue;}generation=current.epoch;
                let result=run(&audio_url,&video_url,&settings,&cancel,current,&services,&mut graph,&mut sources,&audio_sender,&video_sender,&mode,&report,&*wakeup);
                if let Err(error)=result {
                    sources=None;let epoch=generation;let mut failed=Some(Decoded::Failed(epoch,error));
                    while !cancel.stopped() && cancel.epoch()==epoch && failed.is_some() {if offer(&audio_sender,&mut failed,&*wakeup).is_err() {return;}if failed.is_some() {thread::park_timeout(Duration::from_millis(20));}}
                }
            }
        });
        Self {watch,diagnostics,metrics,audio,video,config,control,thread:Some(handle),disconnected:Cell::new(false)}
    }
    /// Used only immediately before destroying this worker process. Freeze the
    /// session without waiting for an uninterruptible native model call to join.
    pub fn quiesce_for_restart(self) {self.control.stop();if let Some(thread)=&self.thread {thread.thread().unpark();}thread::spawn(move ||drop(self));}
    pub fn seek(&self,epoch:u64,position:i64,nodes:Vec<NodeSelection>,edges:Option<Vec<GraphEdge>>,rate:f64,revision:u64) {
        let mut config=self.config.lock().unwrap();config.epoch=epoch;config.position=position;config.nodes=nodes;config.edges=edges;config.rate=rate;config.revision=revision;drop(config);
        self.control.request_epoch(epoch);if let Some(thread)=&self.thread {thread.thread().unpark();}
    }
    pub fn parameters(&self,nodes:Vec<NodeSelection>,revision:u64) {
        let mut config=self.config.lock().unwrap();config.nodes=nodes;config.revision=revision;drop(config);
        if let Some(thread)=&self.thread {thread.thread().unpark();}
    }
    pub fn set_diagnostics(&self,enabled:bool) {self.diagnostics.store(enabled,Ordering::Relaxed);if let Some(thread)=&self.thread {thread.thread().unpark();}}
    pub fn diagnostics(&self)->serde_json::Value {self.metrics.lock().unwrap().clone()}
    pub fn timeout_error(&self)->Option<String> {self.watch.expired()}
    pub fn visible(&self,visible:bool) {self.config.lock().unwrap().visible=visible;if let Some(thread)=&self.thread {thread.thread().unpark();}}
    fn pop<T>(&self,receiver:&Receiver<Decoded<T>>)->Option<Decoded<T>> {
        let event=match receiver.try_recv() {Ok(event)=>Some(event),Err(mpsc::TryRecvError::Disconnected) if !self.disconnected.replace(true)=>Some(Decoded::Failed(self.control.epoch(),"MEDIA_GROUP_EXITED".into())),_=>None};
        if event.is_some() {if let Some(thread)=&self.thread {thread.thread().unpark();}}event
    }
    pub fn audio(&self)->Option<Decoded<AudioPacket>> {self.pop(&self.audio)}
    pub fn video(&self)->Option<Decoded<MediaLease>> {self.pop(&self.video)}
}
impl Drop for Group {fn drop(&mut self) {self.control.stop();if let Some(thread)=self.thread.take() {thread.thread().unpark();let _=thread.join();}}}
fn offer<T>(sender:&SyncSender<Decoded<T>>,pending:&mut Option<Decoded<T>>,wakeup:&dyn Fn())->Result<bool,String> {
    let Some(event)=pending.take() else {return Ok(false);};match sender.try_send(event) {Ok(())=>{wakeup();Ok(true)},Err(TrySendError::Full(event))=>{*pending=Some(event);Ok(false)},Err(TrySendError::Disconnected(_))=>Err("OUTPUT_CLOSED".into())}
}
fn mapped(error:impl std::fmt::Debug)->String {format!("MEDIA_GRAPH:{error:?}")}
struct Sources {audio:readers::Reader<readers::RawAudioPacket>,video:readers::Reader<miaobb_media_platform::decoder::OwnedVideoFrame>}
fn run(audio_url:&str,video_url:&str,settings:&Mutex<Config>,cancel:&CancelToken,config:Config,services:&Arc<Services>,existing:&mut Option<MediaGraph>,sources:&mut Option<Sources>,audio_sender:&SyncSender<Decoded<AudioPacket>>,video_sender:&SyncSender<Decoded<MediaLease>>,diagnostics:&AtomicBool,metrics:&Mutex<serde_json::Value>,wakeup:&dyn Fn())->Result<(),String> {
    let epoch=config.epoch;
    if let Some(graph)=existing {graph.configure(config.nodes.clone(),config.edges.clone(),epoch).map_err(mapped)?;}
    else {*existing=Some(MediaGraph::new(config.nodes.clone(),config.edges.clone(),epoch,Box::new(Factory::new(services.clone()))).map_err(mapped)?);}
    let graph=existing.as_mut().unwrap();let history=graph.audio_history_us().min(i64::MAX as u64) as i64;
    let preroll=config.position.saturating_sub(history).max(0);let needs_video=graph.video_needed_for_audio();
    let video_history=(if config.visible {graph.video_history_us()}else{0}).max(if needs_video {graph.audio_history_us()}else{0}).min(i64::MAX as u64) as i64;
    let video_start=config.position.saturating_sub(video_history).max(0);
    if let Some(sources)=sources {sources.audio.request_seek(epoch,preroll);sources.video.request_seek(epoch,video_start);}
    else {*sources=Some(Sources {audio:readers::audio(audio_url.to_owned(),epoch,preroll),video:readers::video(video_url.to_owned(),epoch,video_start)});}
    let sources=sources.as_ref().unwrap();let audio=&sources.audio;let video=&sources.video;
    let recycle=audio.recycle();let mut pending=[None,None];let mut source_ends=[false;2];
    let mut output_audio=Some(Decoded::Ready(epoch,config.revision));let mut output_video=None;let mut end_sent=[false;2];let mut final_audio=None;let mut audio_end=config.position;let mut video_end=config.position;
    let mut sink=Factory::new(services.clone());let sink_port=MediaPort {kind:MEDIA_AUDIO,storage_mask:1,format:FORMAT_F32_INTERLEAVED,sample_rate:48000,channels:2,..MediaPort::default()};
    let mut sink_drained=false;let mut tempo_drained=false;let mut tempo_flushed=false;let mut tempo_origin=None;let mut tempo_frames=0u64;
    let mut tempo=if (config.rate-1.0).abs()>f64::EPSILON {Some(Tempo::new(config.rate,48000,2).map_err(mapped)?)}else{None};let mut tempo_values=Vec::with_capacity(8192);let mut revision=config.revision;let mut acknowledged=config.revision;let mut effective_us=config.position;let mut last_report=std::time::Instant::now();let mut last_deadline=std::time::Instant::now();let mut previous_mode=false;
    while !cancel.stopped() && cancel.epoch()==epoch {
        if last_deadline.elapsed()>=Duration::from_secs(1) {graph.check_deadlines().map_err(mapped)?;last_deadline=std::time::Instant::now();}
        let enabled=diagnostics.load(Ordering::Relaxed);graph.set_diagnostics(enabled);
        if enabled && (!previous_mode || last_report.elapsed()>=Duration::from_millis(500)) {let mut report=graph.diagnostics();report["frames"]=services.diagnostics();report["epoch"]=serde_json::json!(epoch);report["revision"]=serde_json::json!(revision);*metrics.lock().unwrap()=report;last_report=std::time::Instant::now();}
        previous_mode=enabled;
        let (visible,update)={let settings=settings.lock().unwrap();(settings.visible,(settings.revision!=revision).then(||(settings.revision,settings.nodes.clone())))};
        if let Some((next,nodes))=update {effective_us=audio_end.max(video_end);graph.update_parameters(nodes,effective_us).map_err(mapped)?;revision=next;}
        let mut progress=offer(audio_sender,&mut output_audio,wakeup)?;
        if output_audio.is_none() && revision!=acknowledged {output_audio=Some(Decoded::Parameters(epoch,revision,effective_us));acknowledged=revision;}

        if visible {progress|=offer(video_sender,&mut output_video,wakeup)?;}else {output_video=None;}
        if !visible && !needs_video && !source_ends[1] {pending[1]=None;graph.finish(MEDIA_VIDEO);source_ends[1]=true;progress=true;}
        progress|=graph.pump().map_err(mapped)?;
        if output_audio.is_none() && !end_sent[0] {
            if let Some(t)=&mut tempo {
                if t.receive_into(&mut tempo_values).map_err(mapped)? {
                    let count=tempo_values.len()/2;let pts=tempo_origin.unwrap_or(config.position)+(tempo_frames as f64*config.rate*1e6/48000.0).round() as i64;tempo_frames+=count as u64;
                    let end=tempo_origin.unwrap_or(config.position)+(tempo_frames as f64*config.rate*1e6/48000.0).round() as i64;audio_end=end;
                    output_audio=Some(Decoded::Frame(epoch,AudioPacket {samples:std::mem::take(&mut tempo_values),pts_us:pts,duration_us:end-pts,recycle:recycle.clone()}));progress=true;
                }else if tempo_flushed {tempo_drained=true;}
            }
            if output_audio.is_none() {
                if final_audio.is_none() {final_audio=graph.pop(MEDIA_AUDIO);}
                if let Some(frame)=final_audio.take() {
                    match sink.adapt(0,frame,&sink_port).map_err(mapped)? {
                        Adapted::Ready(frame)=>{if let Some(frame)=trim_audio(services,frame,config.position)? {emit_audio(frame,&mut tempo,&mut tempo_origin,&mut audio_end,&mut output_audio,&recycle,epoch)?;}progress=true;},
                        Adapted::Consumed=>progress=true,Adapted::Waiting(frame)=>final_audio=Some(frame),
                    }
                }else if graph.drained(MEDIA_AUDIO) && !sink_drained {
                    if let Some(frame)=sink.drain(0).map_err(mapped)? {if let Some(frame)=trim_audio(services,frame,config.position)? {emit_audio(frame,&mut tempo,&mut tempo_origin,&mut audio_end,&mut output_audio,&recycle,epoch)?;}}
                    else {sink_drained=true;}progress=true;
                }
                if sink_drained && !tempo_flushed {if let Some(t)=&mut tempo {t.submit(&[]).map_err(mapped)?;}else{tempo_drained=true;}tempo_flushed=true;progress=true;}
                if sink_drained && tempo_drained && output_audio.is_none() {output_audio=Some(Decoded::End(epoch,audio_end));end_sent[0]=true;progress=true;}
            }
        }
        if output_video.is_none() && !end_sent[1] {
            if let Some(frame)=graph.pop(MEDIA_VIDEO) {
                let info=frame.info().map_err(mapped)?;let end=time_us(&info)+duration_us(&info);video_end=video_end.max(end);
                if end>config.position && visible {output_video=Some(Decoded::Frame(epoch,frame));}progress=true;
            }else if graph.drained(MEDIA_VIDEO) {if visible {output_video=Some(Decoded::End(epoch,video_end));}end_sent[1]=true;progress=true;}
        }
        for index in 0..2 {
            if index==1 && !visible && !needs_video {continue;}
            let kind=(index+1) as u32;
            if let Some(frame)=pending[index].take() {pending[index]=graph.push(kind,frame).map_err(mapped)?;progress|=pending[index].is_none();}
            if pending[index].is_some() || source_ends[index] {continue;}
            if index==0 {
                if let Some(event)=audio.pop() {match event {
                    Decoded::Frame(e,packet) if e==epoch=>{pending[0]=Some(services.audio(packet.samples,packet.pts_frames,epoch,packet.sample_rate,packet.channels)?);},
                    Decoded::End(e,_) if e==epoch=>{source_ends[0]=true;graph.finish(MEDIA_AUDIO);},Decoded::Failed(e,error) if e==epoch=>return Err(error),_=>{},
                }progress=true;}
            }else if let Some(event)=video.pop() {match event {
                Decoded::Frame(e,frame) if e==epoch=>{pending[1]=Some(services.video(frame,epoch)?);},
                Decoded::End(e,_) if e==epoch=>{source_ends[1]=true;graph.finish(MEDIA_VIDEO);},Decoded::Failed(e,error) if e==epoch=>return Err(error),_=>{},
            }progress=true;}
        }
        if !progress {if let Some(budget)=graph.wait_budget().map_err(mapped)? {thread::park_timeout(budget);}else{thread::park();}}
    }Ok(())
}
fn trim_audio(services:&Arc<Services>,frame:MediaLease,position:i64)->Result<Option<MediaLease>,String> {
    let info=frame.info().map_err(mapped)?;let start=((info.pts as i128*info.time_base_num as i128*info.sample_rate as i128)/info.time_base_den as i128) as i64;
    let target=((position as i128*info.sample_rate as i128+999_999)/1_000_000) as i64;let skip=(target-start).max(0) as usize;
    if skip>=info.frames as usize {return Ok(None);}if skip==0 {return Ok(Some(frame));}
    services.slice_audio(frame,skip,info.frames as usize-skip).map(Some)
}
fn emit_audio(frame:MediaLease,tempo:&mut Option<Tempo>,origin:&mut Option<i64>,end:&mut i64,pending:&mut Option<Decoded<AudioPacket>>,recycle:&Option<SyncSender<Vec<f32>>>,epoch:u64)->Result<(),String> {
    let (samples,info)=frames::take_audio(frame)?;let pts=time_us(&info);*end=pts+duration_us(&info);
    if let Some(tempo)=tempo {origin.get_or_insert(pts);tempo.submit(&samples).map_err(mapped)?;if let Some(pool)=recycle {let _=pool.try_send(samples);}}
    else {*pending=Some(Decoded::Frame(epoch,AudioPacket {samples,pts_us:pts,duration_us:duration_us(&info),recycle:recycle.clone()}));}Ok(())
}
