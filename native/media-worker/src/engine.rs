use crate::{protocol::{NodeSelection,GraphEdge,OpenRequest,Snapshot},readers::{AudioPacket,Decoded},group::Group,frames};
use miaobb_media_core::playback::{Session,Watermarks,Coverage,State,Intent,Stream};
use miaobb_media_platform::{AudioDevice,NativeAudioDevice};
use miaobb_plugin_host::media_node::MediaLease;
use miaobb_plugin_contracts::MEMORY_CPU;
use std::{collections::VecDeque,path::PathBuf,sync::{Arc,Mutex,mpsc::{self,Receiver,Sender}},thread::{self,JoinHandle},time::{Duration,Instant}};

pub enum VideoTarget {
    #[cfg(target_os="linux")]
    Desktop {receiver:PathBuf,local:PathBuf},
    #[cfg(target_os="android")]
    Android(miaobb_media_platform::android_video::Window),
}
enum Renderer {
    #[cfg(target_os="linux")]
    Desktop(DesktopRenderer),
    #[cfg(target_os="android")]
    Android(crate::android_output::AndroidOutput),
}
#[cfg(target_os="linux")]
struct DesktopRenderer {output:miaobb_media_platform::gbm_video::GbmVideoOutput,converted:Option<(u64,u64,MediaLease)>}
impl Renderer {
    fn new(target:VideoTarget,wakeup:Arc<dyn Fn()+Send+Sync>)->Result<Self,String> {match target {
        #[cfg(target_os="linux")]
        VideoTarget::Desktop {receiver,local}=>{let _=wakeup;Ok(Self::Desktop(DesktopRenderer {output:miaobb_media_platform::gbm_video::GbmVideoOutput::new(&receiver,&local)?,converted:None}))},
        #[cfg(target_os="android")]
        VideoTarget::Android(window)=>Ok(Self::Android(crate::android_output::AndroidOutput::new(window,wakeup)?)),
    }}
    fn reset(&mut self,epoch:u64) {
        #[cfg(target_os="android")]if let Self::Android(output)=self {output.reset(epoch);}
        #[cfg(target_os="linux")]if let Self::Desktop(output)=self {output.converted=None;let _=epoch;}
    }
    fn present(&mut self,packet:&VideoPacket,epoch:u64,deadline_ns:i64)->Result<bool,String> {match self {
        #[cfg(target_os="linux")]
        Self::Desktop(renderer)=>{
            use miaobb_plugin_contracts::{MEMORY_DRM,FORMAT_BGRA,FORMAT_RGBA,FORMAT_RGBA_F16};
            let info=packet.lease.info().map_err(|e|format!("VIDEO_OUTPUT:{e:?}"))?;
            if info.memory==MEMORY_DRM {
                // Electron 44 Linux imports request GLES_WRITE, which its
                // multi-plane SharedImage factory rejects. Convert once at the
                // final GPU boundary; keep the converted frame while in flight.
                let convert=![FORMAT_BGRA,FORMAT_RGBA,FORMAT_RGBA_F16].contains(&info.format);
                if convert && renderer.converted.as_ref().is_none_or(|(e,handle,_)|*e!=epoch || *handle!=packet.lease.handle()) {
                    let mut target=info;target.format=if [16,18].contains(&info.color_transfer) {FORMAT_RGBA_F16}else{FORMAT_BGRA};
                    let frame=packet.lease.convert(&target).map_err(|error|format!("VIDEO_OUTPUT_CONVERT:{error:?}"))?;
                    renderer.converted=Some((epoch,packet.lease.handle(),frame));
                }
                let output=if convert {&renderer.converted.as_ref().unwrap().2}else{&packet.lease};
                let info=output.info().map_err(|e|format!("VIDEO_OUTPUT:{e:?}"))?;let retained=output.clone();
                let shown=renderer.output.present_native(&info,epoch,Box::new(move ||drop(retained)))?;
                if shown {renderer.converted=None;}Ok(shown)
            }else {renderer.converted=None;renderer.output.present(frames::video(&packet.lease)?,epoch)}
        },
        #[cfg(target_os="android")]
        Self::Android(renderer)=>renderer.present(&packet.lease,epoch,deadline_ns),
    }}
}
pub enum Command {Wake,Open(OpenRequest),Play,Pause,Seek(i64),Volume(f64),Rate(f64),Nodes(Vec<NodeSelection>,Option<Vec<GraphEdge>>,Option<u64>,u64),Video(VideoTarget),DetachVideo,Visible(bool),OutputFailed(String),Diagnostics(bool),AudioFocus(bool),SuspendForRestart,Suspend,Stop,Shutdown}
pub(crate) type Notifier=Arc<dyn Fn()+Send+Sync>;
pub(crate) type Notifications=Arc<Mutex<Option<Notifier>>>;
pub(crate) fn notify(callback:&Notifications) {let callback=callback.lock().unwrap().clone();if let Some(callback)=callback {callback();}}
#[derive(Default)]struct UserIntent {revision:u64,playing:bool,seek_revision:u64,seek_position:i64}
struct Request {command:Command,intent_revision:u64,seek_revision:u64,reply:Option<Sender<Result<Snapshot,String>>>}
pub struct Controller {notifications:Notifications,intent:Arc<Mutex<UserIntent>>,sender:Sender<Request>,snapshot:Arc<Mutex<Snapshot>>,thread:Mutex<Option<JoinHandle<()>>>,pub(crate) tasks:crate::tasks::Tasks,pub(crate) runtime_bridge:std::sync::OnceLock<serde_json::Value>,pub(crate) control_proxy:Mutex<Option<serde_json::Value>>,bridge_stop:Mutex<Option<tokio::sync::oneshot::Sender<()>>>}
impl Controller {
    pub fn new()->Arc<Self> {
        let notifications:Notifications=Arc::new(Mutex::new(None));let engine_notifications=notifications.clone();
        let intent=Arc::new(Mutex::new(UserIntent::default()));let engine_intent=intent.clone();let (sender,receiver)=mpsc::channel();let snapshot=Arc::new(Mutex::new(Snapshot::default()));let shared=snapshot.clone();
        let wake=sender.clone();let handle=thread::spawn(move ||Engine::new(shared,engine_intent,engine_notifications,wake).run(receiver));
        let controller=Arc::new(Self {notifications:notifications.clone(),intent,sender,snapshot,thread:Mutex::new(Some(handle)),tasks:crate::tasks::Tasks::new(notifications),runtime_bridge:std::sync::OnceLock::new(),control_proxy:Mutex::new(None),bridge_stop:Mutex::new(None)});
        let (bridge,stop)=crate::control_bridge::start(&controller).expect("native media control bridge");
        controller.runtime_bridge.set(bridge).expect("single media connection");*controller.bridge_stop.lock().unwrap()=Some(stop);controller
    }
    pub(crate) fn set_notifier(&self,callback:Notifier) {*self.notifications.lock().unwrap()=Some(callback);}
    pub fn snapshot(&self)->Snapshot {let mut snapshot=self.snapshot.lock().unwrap().clone();let intent=self.intent.lock().unwrap();snapshot.intent_revision=intent.revision;snapshot.seek_revision=intent.seek_revision;snapshot.user_desired=if intent.playing {"playing"}else{"paused"}.into();snapshot.desired=snapshot.user_desired.clone();if !intent.playing && matches!(snapshot.state.as_str(),"preparing"|"seeking"|"buffering") {snapshot.state="paused".into();}snapshot}
    pub fn request(&self,command:Command)->Result<Snapshot,String> {self.request_checked(command,None,None).map(|(snapshot,_)|snapshot)}
    pub(crate) fn request_checked(&self,mut command:Command,expected_intent:Option<u64>,expected_seek:Option<u64>)->Result<(Snapshot,Option<u64>),String> {
        if let Command::Open(source)=&command {if !source.position_ms.is_finite() || source.position_ms<0.0 || !source.duration_ms.is_finite() || source.duration_ms<0.0 {return Err("INVALID_POSITION".into());}}
        let (reply,result)=mpsc::channel();let mut intent=self.intent.lock().unwrap();
        if expected_intent.is_some_and(|revision|revision!=intent.revision) || expected_seek.is_some_and(|revision|revision!=intent.seek_revision) {drop(intent);return Ok((self.snapshot(),None));}
        match &mut command {
            Command::Play=>{intent.revision+=1;intent.playing=true;},Command::Pause|Command::Stop=>{intent.revision+=1;intent.playing=false;},
            Command::Seek(position) if *position>=0=>{intent.seek_revision+=1;intent.seek_position=*position;},
            Command::Open(source)=>{
                if source.intent_revision.is_none_or(|revision|revision==intent.revision) {intent.revision+=1;intent.playing=source.autoplay;}
                source.autoplay=intent.playing;
            },_=>{},
        }
        let applied=if expected_seek.is_some() {intent.seek_revision}else{intent.revision};
        self.sender.send(Request {command,intent_revision:intent.revision,seek_revision:intent.seek_revision,reply:Some(reply)}).map_err(|_|"MEDIA_WORKER_EXITED")?;drop(intent);
        result.recv().map_err(|_|"MEDIA_WORKER_EXITED")?.map(|snapshot|(snapshot,Some(applied)))
    }
}
impl Drop for Controller {
    fn drop(&mut self) {if let Some(stop)=self.bridge_stop.get_mut().unwrap().take() {let _=stop.send(());}let _=self.sender.send(Request {command:Command::Shutdown,intent_revision:0,seek_revision:0,reply:None});if let Some(handle)=self.thread.lock().unwrap().take() {let _=handle.join();}}
}
struct AudioCursor {packet:AudioPacket,offset:usize}
struct VideoPacket {lease:MediaLease,pts_us:i64,duration_us:i64}
struct Engine {
    wake:Sender<Request>,notifications:Notifications,intent:Arc<Mutex<UserIntent>>,session:Session,snapshot:Snapshot,shared:Arc<Mutex<Snapshot>>,source:Option<OpenRequest>,
    group:Option<Group>,
    audio_queue:VecDeque<AudioCursor>,video_queue:VecDeque<VideoPacket>,
    device:Option<NativeAudioDevice>,renderer:Option<Renderer>,device_paused:bool,
    audio_end:Option<i64>,video_end:Option<i64>,audio_horizon:i64,video_horizon:i64,
    submitted_frames:u64,device_origin:u64,media_origin:i64,accepted_end:i64,last_frame:Option<VideoPacket>,
    output_scratch:Vec<f32>,recovery:Option<(Instant,u32)>,last_publish:Instant,last_work_check:Instant,wait_mask:u32,
    visible:bool,diagnostics:bool,focus_allowed:bool,applied_intent_revision:u64,
}
impl Engine {
    fn new(shared:Arc<Mutex<Snapshot>>,intent:Arc<Mutex<UserIntent>>,notifications:Notifications,wake:Sender<Request>)->Self {
        Self {wake,notifications,intent,session:Session::new(true,true,Watermarks {startup_us:40_000,seek_us:25_000,recovery_us:60_000}).unwrap(),
            snapshot:Snapshot::default(),shared,source:None,group:None,audio_queue:VecDeque::with_capacity(12),video_queue:VecDeque::with_capacity(6),visible:true,diagnostics:false,focus_allowed:!cfg!(target_os="android"),applied_intent_revision:0,
            device:None,renderer:None,device_paused:true,audio_end:None,video_end:None,audio_horizon:0,video_horizon:0,submitted_frames:0,device_origin:0,media_origin:0,accepted_end:0,last_frame:None,output_scratch:Vec::with_capacity(2048),recovery:None,last_publish:Instant::now(),last_work_check:Instant::now(),wait_mask:0}
    }
    fn publish(&mut self,force:bool) {
        let state=match self.session.state() {State::Idle=>"idle",State::Preparing=>"preparing",State::Playing=>"playing",State::Paused=>"paused",State::Buffering=>"buffering",State::Seeking=>"seeking",State::Ended=>"ended",State::Error=>"error"};
        let changed=self.snapshot.state!=state;
        if changed && state=="buffering" {self.snapshot.buffering_count+=1;}
        if changed {self.snapshot.state.clear();self.snapshot.state.push_str(state);}
        if !force && !changed && self.last_publish.elapsed()<Duration::from_millis(50) {return;}
        let desired=if self.session.intent()==Intent::Playing {"playing"}else{"paused"};
        if self.snapshot.desired!=desired {self.snapshot.desired.clear();self.snapshot.desired.push_str(desired);}
        {let mut intent=self.intent.lock().unwrap();if self.session.state()==State::Ended && intent.revision==self.applied_intent_revision {intent.playing=false;}self.snapshot.intent_revision=intent.revision;self.snapshot.seek_revision=intent.seek_revision;self.snapshot.user_desired=if intent.playing {"playing"}else{"paused"}.into();}
        self.snapshot.epoch=self.session.epoch();self.snapshot.position_ms=self.session.position_us() as f64/1000.0;self.snapshot.audio_frames_submitted=self.submitted_frames;
        let waiting=self.session.waiting_outputs();let position=self.session.position_us();
        self.snapshot.ready_ranges=[(position,self.audio_horizon.max(position)),(position,self.video_horizon.max(position))];
        let active=self.source.is_some() && !matches!(self.session.state(),State::Idle|State::Ended|State::Error);
        let flags=[active && waiting[0],active && waiting[1],active && self.device.is_none(),active && self.visible && self.renderer.is_none(),active && !self.focus_allowed,active && self.recovery.is_some(),active && self.snapshot.graph_state=="preparing",active && self.visible && self.video_queue.front().is_some_and(|frame|!frames::ready(&frame.lease))];
        let mask=flags.iter().enumerate().fold(0,|mask,(index,set)|mask|if *set {1<<index}else{0});
        if mask!=self.wait_mask {self.wait_mask=mask;self.snapshot.waiting_reasons.clear();for (index,name) in ["audioSupply","videoSupply","audioDevice","videoOutput","audioFocus","deviceRecovery","graphPreparation","gpuDependency"].iter().enumerate() {if flags[index] {self.snapshot.waiting_reasons.push((*name).into());}}}
        let reason=if !self.focus_allowed && self.session.intent()==Intent::Playing {Some("正在等待音频焦点")}else if self.recovery.is_some() {Some("正在恢复播放设备")}
            else if matches!(self.session.state(),State::Buffering|State::Preparing|State::Seeking) {
                Some(if self.audio_horizon<=self.session.position_us() {if self.source.as_ref().is_some_and(|s|!s.nodes.is_empty()) {"正在等待音频处理"}else{"正在加载媒体"}}
                    else if self.video_horizon<=self.session.position_us() {"正在等待视频数据"}else{"正在等待播放输出"})
            }else{None};
        if self.snapshot.wait_reason.as_deref()!=reason {self.snapshot.wait_reason=reason.map(str::to_owned);}
        if force || changed || self.last_publish.elapsed()>=Duration::from_millis(50) {
            if self.diagnostics {let mut details=self.group.as_ref().map(Group::diagnostics).unwrap_or_else(||serde_json::json!({}));if let Some(device)=&self.device {details["audioDevice"]=serde_json::json!(device.diagnostics());}self.snapshot.diagnostics=Some(details);}else{self.snapshot.diagnostics=None;}
            *self.shared.lock().unwrap()=self.snapshot.clone();self.last_publish=Instant::now();if force || changed {notify(&self.notifications);}
        }
    }
    fn run(&mut self,receiver:Receiver<Request>) {
        loop {
            let needs_clock=self.session.state()==State::Playing || self.visible && self.last_frame.is_none() && self.session.intent()==Intent::Paused && !self.video_queue.is_empty();
            let gpu_wait=self.visible && self.session.intent()==Intent::Playing && self.video_queue.iter().any(|frame|!frames::ready(&frame.lease));
            let mut timeout=if needs_clock || gpu_wait {Duration::from_millis(8)}else if self.source.is_some() {Duration::from_secs(1)}else{Duration::from_secs(3600)};
            if let Some((deadline,_))=self.recovery {timeout=timeout.min(deadline.saturating_duration_since(Instant::now()));}
            match receiver.recv_timeout(timeout) {
                Ok(request)=>{
                    if matches!(request.command,Command::Shutdown) {break;}
                    let stale={let intent=self.intent.lock().unwrap();match &request.command {Command::Play|Command::Pause=>request.intent_revision<intent.revision,Command::Seek(_)=>request.seek_revision<intent.seek_revision,_=>false}};
                    let wake=matches!(request.command,Command::Wake);
                    let mut result=if stale || wake {Ok(())}else{self.applied_intent_revision=request.intent_revision;self.command(request.command)};
                    if let Err(error)=&result {
                        if self.source.is_some() && error.starts_with("DEVICE_DISCONNECTED:") {self.device.take();self.device_paused=true;self.session.device_ready(false);self.recovery=Some((Instant::now(),0));result=Ok(());}
                        else if self.source.is_some() && self.device.is_none() {self.snapshot.error=Some(error.clone());self.session.fail(self.session.epoch());}
                    }
                    if !wake {self.publish(true);}
                    if let Some(reply)=request.reply {let _=reply.send(result.map(|_|self.snapshot.clone()));}
                },Err(mpsc::RecvTimeoutError::Disconnected)=>break,Err(mpsc::RecvTimeoutError::Timeout)=>{},
            }
            if self.source.is_some() && self.session.state()!=State::Error {
                if let Err(error)=self.tick() {
                    if error.starts_with("DEVICE_DISCONNECTED:") {self.device.take();self.device_paused=true;self.session.device_ready(false);self.recovery=Some((Instant::now(),0));}
                    else {self.snapshot.graph_state="failed".into();self.snapshot.error=Some(error);self.session.fail(self.session.epoch());if let Some(device)=&mut self.device {let _=device.pause(true);}self.device_paused=true;}
                }
                self.publish(false);
            }
        }
        self.stop();
    }
    fn command(&mut self,command:Command)->Result<(),String> {
        match command {
            Command::Wake=>{},
            Command::Open(mut source)=>{
                if !source.position_ms.is_finite() || source.position_ms<0.0 || !source.duration_ms.is_finite() || source.duration_ms<0.0 {return Err("INVALID_POSITION".into());}
                {let intent=self.intent.lock().unwrap();source.autoplay=intent.playing;if source.seek_revision.is_some_and(|revision|revision!=intent.seek_revision) {source.position_ms=intent.seek_position as f64/1000.0;}}
                self.stop();
                {let intent=self.intent.lock().unwrap();source.autoplay=intent.playing;if source.seek_revision.is_some_and(|revision|revision!=intent.seek_revision) {source.position_ms=intent.seek_position as f64/1000.0;}}
                self.snapshot.graph_revision=source.graph_revision;self.snapshot.graph_state="preparing".into();self.snapshot.error=None;self.snapshot.duration_ms=source.duration_ms;
                self.session.open(source.autoplay).map_err(|e|format!("{e:?}"))?;
                if source.position_ms>0.0 {self.session.seek((source.position_ms*1000.0) as i64).map_err(|e|format!("{e:?}"))?;}
                self.source=Some(source);self.restart(self.session.position_us())?;
            },
            Command::Play=>{if self.source.is_none() {return Err("PLAYER_NOT_OPEN".into());}if self.session.state()==State::Ended {self.seek(0)?;}self.session.play();},
            Command::Pause=>{self.update_clock()?;self.session.pause();self.pause_output(true,"AUDIO_PAUSE")?;},
            Command::Seek(position)=>{
                if self.source.is_none() && self.snapshot.graph_state=="stopped" && position>=0 {self.session.seek(position).map_err(|e|format!("{e:?}"))?;}
                else {self.seek(position)?;}
            },
            Command::Volume(volume)=>{if !volume.is_finite() || !(0.0..=1.0).contains(&volume) {return Err("INVALID_VOLUME".into());}self.snapshot.volume=volume;},
            Command::Rate(rate)=>{
                if !rate.is_finite() || !(0.5..=2.0).contains(&rate) {return Err("INVALID_RATE".into());}
                self.update_clock()?;self.snapshot.rate=rate;
                if self.source.is_some() {self.seek(self.session.position_us())?;}
            },
            Command::Nodes(nodes,edges,expected,revision)=>{
                if expected.is_some_and(|value|value!=self.snapshot.graph_revision) {return Err("GRAPH_REVISION_CONFLICT".into());}
                self.snapshot.graph_revision=revision;self.snapshot.graph_state="preparing".into();
                self.update_clock()?;
                if let Some(source)=self.source.as_mut() {
                    let parameters_only=miaobb_plugin_host::media_graph::parameter_compatible(&source.nodes,&nodes,&source.edges,&edges);
                    let changed=source.nodes!=nodes || source.edges!=edges;source.nodes=nodes;source.edges=edges;source.graph_revision=revision;
                    if changed {if parameters_only {if let Some(group)=&self.group {group.parameters(source.nodes.clone(),revision);}}else{self.seek(self.session.position_us())?;}}
                    else {self.snapshot.graph_state="ready".into();}
                }
            },
            Command::Video(target)=>{
                self.update_clock()?;self.session.device_ready(false);self.renderer.take();
                let mut renderer=Renderer::new(target,{let wake=self.wake.clone();Arc::new(move ||{let _=wake.send(Request {command:Command::Wake,intent_revision:0,seek_revision:0,reply:None});})})?;renderer.reset(self.session.epoch());self.renderer=Some(renderer);
                if let Some(frame)=self.last_frame.take() {self.video_queue.push_front(frame);}
                // A display rebind changes presentation only. Decoders, window
                // context, graph queues and models remain valid in this epoch.
                self.session.device_ready(self.output_ready());
            },
            Command::Visible(visible)=>{
                if self.visible!=visible {
                    self.update_clock()?;self.visible=visible;if let Some(group)=&self.group {group.visible(visible);}self.session.require_outputs(true,visible).map_err(|e|format!("{e:?}"))?;
                    if visible && self.source.is_some() {self.seek(self.session.position_us())?;}
                    else if !visible {self.video_queue.clear();self.session.device_ready(self.output_ready());}
                }
            },
            Command::DetachVideo=>{self.renderer.take();if self.visible {self.session.device_ready(false);}},
            Command::OutputFailed(error)=>{
                self.snapshot.error=Some(error);self.session.fail(self.session.epoch());
                if let Some(device)=&mut self.device {let _=device.pause(true);}self.device_paused=true;
            },
            Command::Diagnostics(enabled)=>{self.diagnostics=enabled;if let Some(group)=&self.group {group.set_diagnostics(enabled);}},
            Command::AudioFocus(allowed)=>{
                self.update_clock()?;self.focus_allowed=allowed;
                if !allowed {self.pause_output(true,"AUDIO_FOCUS")?;}
                self.session.device_ready(self.output_ready());
            },
            Command::SuspendForRestart=>{
                self.update_clock()?;self.session.device_ready(false);self.snapshot.graph_state="stopped".into();
                if let Some(device)=&mut self.device {let _=device.pause(true);}self.device.take();self.device_paused=true;
                if let Some(group)=self.group.take() {group.quiesce_for_restart();}self.audio_queue.clear();self.video_queue.clear();self.last_frame=None;self.source=None;
            },
            Command::Suspend=>{
                self.update_clock()?;self.session.device_ready(false);self.snapshot.graph_state="stopped".into();
                if let Some(device)=&mut self.device {device.pause(true).map_err(|e|audio_error("AUDIO_SUSPEND",e))?;}self.device.take();self.device_paused=true;self.publish(true);
                self.group.take();self.audio_queue.clear();self.video_queue.clear();self.last_frame=None;self.source=None;
            },
            Command::Stop=>{self.stop();},Command::Shutdown=>{},
        }Ok(())
    }
    fn output_ready(&self)->bool {self.device.is_some() && self.focus_allowed && (!self.visible || self.renderer.is_some())}
    fn stop(&mut self) {
        self.recovery=None;self.device.take();let _=self.session.stop();self.device_paused=true;
        self.audio_queue.clear();self.video_queue.clear();self.last_frame=None;
        self.group.take();self.source=None;self.audio_end=None;self.video_end=None;
    }
    fn seek(&mut self,position:i64)->Result<(),String> {
        if position<0 || self.source.is_none() {return Err("INVALID_SEEK".into());}
        self.recovery=None;self.snapshot.error=None;
        let epoch=self.session.seek(position).map_err(|e|format!("{e:?}"))?;
        if let Some(renderer)=&mut self.renderer {renderer.reset(epoch);}
        self.audio_queue.clear();self.video_queue.clear();self.last_frame=None;
        self.audio_end=None;self.video_end=None;self.audio_horizon=position;self.video_horizon=position;self.accepted_end=position;
        self.device.take();self.submitted_frames=0;self.device_origin=0;self.media_origin=position;self.device_paused=true;
        if let Some(group)=&self.group {let source=self.source.as_ref().unwrap();group.seek(epoch,position,source.nodes.clone(),source.edges.clone(),self.snapshot.rate,self.snapshot.graph_revision);}
        if let Some(group)=&self.group {group.set_diagnostics(self.diagnostics);}
        let mut device=NativeAudioDevice::open(48_000,2,60_000).map_err(|e|audio_error("AUDIO_OPEN",e))?;
        device.pause(true).map_err(|e|audio_error("AUDIO_PAUSE",e))?;self.device=Some(device);
        self.session.device_ready(self.output_ready());Ok(())
    }
    fn restart(&mut self,position:i64)->Result<(),String> {
        self.group.take();self.device.take();self.audio_queue.clear();self.video_queue.clear();self.last_frame=None;
        self.audio_end=None;self.video_end=None;self.audio_horizon=position;self.video_horizon=position;self.accepted_end=position;
        self.submitted_frames=0;self.device_origin=0;self.media_origin=position;self.device_paused=true;
        let source=self.source.as_ref().ok_or("PLAYER_NOT_OPEN")?;let epoch=self.session.epoch();
        self.group=Some(Group::new(source.audio_url.clone(),source.video_url.clone(),epoch,position,source.nodes.clone(),source.edges.clone(),self.snapshot.rate,self.visible,self.snapshot.graph_revision,{let wake=self.wake.clone();Arc::new(move ||{let _=wake.send(Request {command:Command::Wake,intent_revision:0,seek_revision:0,reply:None});})}));
        if let Some(group)=&self.group {group.set_diagnostics(self.diagnostics);}
        let mut device=NativeAudioDevice::open(48_000,2,60_000).map_err(|e|audio_error("AUDIO_OPEN",e))?;
        device.pause(true).map_err(|e|audio_error("AUDIO_PAUSE",e))?;
        self.device=Some(device);self.session.device_ready(self.output_ready());Ok(())
    }
    fn drain_events(&mut self)->Result<(),String> {
        let epoch=self.session.epoch();
        while self.audio_queue.len()<12 {
            let Some(event)=self.group.as_ref().and_then(Group::audio) else {break;};
            match event {
                Decoded::Parameters(e,revision,at) if e==epoch && revision==self.snapshot.graph_revision=>{self.snapshot.graph_state="ready".into();self.snapshot.parameter_effective_from_ms=Some(at as f64/1000.0);},
                Decoded::Ready(e,revision) if e==epoch && revision==self.snapshot.graph_revision=>self.snapshot.graph_state="ready".into(),
                Decoded::Frame(e,packet) if e==epoch=>{if packet.pts_us>self.audio_horizon+22 || packet.duration_us<=0 {return Err("AUDIO_TIMELINE_GAP".into());}self.audio_horizon=self.audio_horizon.max(packet.pts_us+packet.duration_us);self.audio_queue.push_back(AudioCursor {packet,offset:0});},
                Decoded::End(e,end) if e==epoch=>self.audio_end=Some(end),
                Decoded::Failed(e,error) if e==epoch=>return Err(error),_=>{},
            }
        }
        while self.visible && self.video_queue.len()<6 {
            let Some(event)=self.group.as_ref().and_then(Group::video) else {break;};
            match event {
                Decoded::Frame(e,lease) if e==epoch=>{let info=lease.info().map_err(|e|format!("VIDEO_OUTPUT:{e:?}"))?;self.snapshot.backend=if info.memory==MEMORY_CPU {"native-software"}else{"native-hardware"}.into();self.snapshot.video_width=if info.crop_rect[2]>0 {info.crop_rect[2]}else{info.width};self.snapshot.video_height=if info.crop_rect[3]>0 {info.crop_rect[3]}else{info.height};self.video_queue.push_back(VideoPacket {pts_us:miaobb_plugin_host::media_graph::time_us(&info),duration_us:miaobb_plugin_host::media_graph::duration_us(&info),lease});},
                Decoded::End(e,end) if e==epoch=>self.video_end=Some(end),
                Decoded::Failed(e,error) if e==epoch=>return Err(error),_=>{},
            }
        }
        if self.visible {
            let mut horizon=self.last_frame.as_ref().map_or(self.session.position_us(),|frame|frame.pts_us+frame.duration_us);
            // Native video time bases may quantize adjacent intervals by <1 ms.
            for frame in &self.video_queue {if frame.pts_us>horizon+1000 || !frames::ready(&frame.lease) {break;}horizon=horizon.max(frame.pts_us+frame.duration_us);}
            self.video_horizon=horizon;
        }
        if self.video_end.is_some_and(|end|self.video_horizon>=end) && self.video_queue.iter().all(|frame|frames::ready(&frame.lease)) {self.video_horizon=self.video_horizon.max(self.audio_horizon);}
        if self.visible && self.audio_end.is_some() {
            let audio=self.audio_end.unwrap();let end=self.video_horizon;
            // Explicit post-EOS source padding: hold the last video and silence only a
            // track that has ended. Never treat an unknown/missing plugin input as silence.
            if self.audio_queue.is_empty() && self.accepted_end<end {
                let start=self.accepted_end.max(audio);let duration=(end-start).min(20_000);
                if duration>0 {let frames=(duration as f64*48_000.0/(1e6*self.snapshot.rate)).ceil() as usize;
                    self.audio_queue.push_back(AudioCursor {packet:AudioPacket {samples:vec![0.0;frames*2],pts_us:start,duration_us:duration,recycle:None},offset:0});}
            }
            self.audio_horizon=self.audio_horizon.max(end);
        }
        if let Some(audio)=self.audio_end {
            if !self.visible {self.session.finish(epoch,audio).map_err(|e|format!("{e:?}"))?;}
            else if let Some(video)=self.video_end {self.session.finish(epoch,audio.max(video)).map_err(|e|format!("{e:?}"))?;}
        }
        let position=self.session.position_us();
        self.session.supply(epoch,Stream::Audio,Coverage {start_us:position,end_us:self.audio_horizon.max(position)}).map_err(|e|format!("{e:?}"))?;
        self.session.supply(epoch,Stream::Video,Coverage {start_us:position,end_us:self.video_horizon.max(position)}).map_err(|e|format!("{e:?}"))?;Ok(())
    }
    fn pause_output(&mut self,paused:bool,context:&str)->Result<(),String> {
        let result=self.device.as_mut().map_or(Ok(()),|device|device.pause(paused));
        match result {
            Err(miaobb_media_platform::Error::PauseUnsupported) if paused=>{
                // The selected ALSA adapter cannot retain its FIFO on pause.
                // Reprime this same graph from the frozen presented position;
                // compatible model instances stay alive, and old epochs drain.
                if self.source.is_some() {self.seek(self.session.position_us())?;}
                else if let Some(device)=&mut self.device {device.discard().map_err(|error|audio_error(context,error))?;}
            },
            Err(error)=>return Err(audio_error(context,error)),_=>{},
        }
        self.device_paused=paused;Ok(())
    }
    fn update_clock(&mut self)->Result<(),String> {
        if self.device_paused || self.session.state()!=State::Playing {return Ok(());}
        if let Some(position)=self.device.as_ref().ok_or("NO_AUDIO_DEVICE")?.position().map_err(|e|audio_error("AUDIO_CLOCK",e))? {
            let presented=position.frame.saturating_sub(self.device_origin).min(self.submitted_frames);
            let media=self.media_origin+(presented as f64*self.snapshot.rate*1e6/48_000.0) as i64;
            let delta=(media.min(self.accepted_end)-self.session.position_us()).max(0);
            self.session.present(self.session.epoch(),delta).map_err(|e|format!("{e:?}"))?;
        }Ok(())
    }
    fn tick(&mut self)->Result<(),String> {
        if self.last_work_check.elapsed()>=Duration::from_secs(1) {self.last_work_check=Instant::now();if let Some(error)=self.group.as_ref().and_then(Group::timeout_error) {return Err(error);}}
        if let Some((at,attempts))=self.recovery {
            if Instant::now()<at {return Ok(());}
            if attempts>=6 {return Err("AUDIO_DEVICE_RECOVERY_EXHAUSTED".into());}
            // Reopen and seek the same graph at the frozen content position;
            // models remain in their readers. Never replay an old device FIFO.
            match self.seek(self.session.position_us()) {
                Ok(())=>{self.recovery=None;},
                Err(error) if error.starts_with("DEVICE_DISCONNECTED:") || error.starts_with("AUDIO_OPEN:")=>{
                    self.session.device_ready(false);self.recovery=Some((Instant::now()+Duration::from_millis(250),attempts+1));return Ok(());
                },Err(error)=>return Err(error),
            }
        }
        self.drain_events()?;self.update_clock()?;
        let playing=self.session.state()==State::Playing;
        if self.device.is_some() && playing==self.device_paused && (!playing || self.submitted_frames>0) {self.pause_output(!playing,"AUDIO_STATE")?;}
        // An AAudio route may need its negotiated FIFO to be primed before
        // the hardware timestamp advances. Budget the actual device frames.
        let device_budget=self.device.as_ref().map_or(0,|device|(device.priming_frames() as f64*self.snapshot.rate*1e6/48_000.0).ceil() as i64);
        if playing && self.accepted_end-self.session.position_us()<60_000.max(device_budget) {
            if let Some(front)=self.audio_queue.front_mut() {
                let frames=front.packet.samples.len()/2;
                let remaining=frames-front.offset;
                let horizon=if self.visible {self.video_horizon}else{self.audio_horizon};
                let available=((horizon-self.accepted_end).max(0) as f64*48_000.0/(1e6*self.snapshot.rate)) as usize;
                let take=remaining.min(available).min(1024);
                if take>0 {
                    let start=front.offset*2;let end=start+take*2;
                    // Apply user volume once, to samples not yet submitted; partial writes
                    // must not multiply the same samples repeatedly.
                    let input=&front.packet.samples[start..end];
                    let output=if self.snapshot.volume==1.0 {input}else{
                        self.output_scratch.clear();self.output_scratch.extend(input.iter().map(|sample|*sample*self.snapshot.volume as f32));&self.output_scratch
                    };
                    let written=self.device.as_mut().unwrap().write(output).map_err(|e|audio_error("AUDIO_WRITE",e))?;
                    front.offset+=written;self.submitted_frames+=written as u64;
                    self.accepted_end=front.packet.pts_us+(front.offset as f64*self.snapshot.rate*1e6/48_000.0) as i64;
                    if front.offset==frames {self.audio_queue.pop_front();}
                }
            }
        }
        if playing && self.device_paused && self.submitted_frames>0 {
            self.pause_output(false,"AUDIO_STATE")?;
        }
        let position=self.session.position_us();
        while self.video_queue.len()>1 && self.video_queue.get(1).is_some_and(|frame|frame.pts_us<=position) {
            self.video_queue.pop_front();self.snapshot.dropped_frames+=1;
        }
        let preview=self.last_frame.is_none() && self.session.intent()==Intent::Paused;
        if self.visible && self.video_queue.front().is_some_and(|frame|frame.pts_us<=position+if cfg!(target_os="android") {30_000}else{5_000} || preview) {
            if let Some(renderer)=&mut self.renderer {
                let deadline_ns=miaobb_media_platform::monotonic_time_ns()+(((self.video_queue.front().unwrap().pts_us-position).max(0) as f64/self.snapshot.rate)*1000.0) as i64;
                if renderer.present(self.video_queue.front().unwrap(),self.session.epoch(),deadline_ns)? {
                    self.last_frame=self.video_queue.pop_front();self.snapshot.rendered_frames+=1;self.session.device_ready(self.output_ready());
                } else if self.video_queue.front().unwrap().pts_us<=position {
                    self.session.device_ready(false);
                    self.pause_output(true,"AUDIO_BUFFERING")?;
                }
            }
        }
        Ok(())
    }
}

fn audio_error(context:&str,error:miaobb_media_platform::Error)->String {
    if error.device_disconnected() {format!("DEVICE_DISCONNECTED:{context}:{error:?}")}else{format!("{context}:{error:?}")}
}
