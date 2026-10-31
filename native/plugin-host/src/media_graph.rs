//! Typed A/V processing in one compatible execution group. Native async nodes
//! accept input ports independently; only real branches/asynchrony queue frames.
use crate::{Error,StreamingPlugin,audio_node::AudioNode,audio_graph::{NodeConfig,Edge,Received},media_node::{MediaLease,MediaNode,MediaResult}};
use miaobb_media_core::graph::{self,Node,Port,MediaKind};
use miaobb_plugin_contracts::*;
use std::{collections::VecDeque,path::Path};

pub enum Adapted {Ready(MediaLease),Waiting(MediaLease),Consumed}
pub trait FrameFactory {
    fn host(&self)->*const MediaHostApi;
    fn audio(&mut self,values:Vec<f32>,pts:i64,epoch:u64,rate:u32,channels:u32)->Result<MediaLease,Error>;
    fn adapt(&mut self,key:usize,frame:MediaLease,port:&MediaPort)->Result<Adapted,Error>;
    fn drain(&mut self,key:usize)->Result<Option<MediaLease>,Error>;
    fn mix_audio(&mut self,inputs:&[MediaLease],gains:&[f64],previous:&[f64],frames:usize)->Result<MediaLease,Error>;
    fn compose_video(&mut self,inputs:&[MediaLease],gains:&[f64])->Result<MediaLease,Error>;
    fn slice_audio(&mut self,frame:MediaLease,skip:usize,frames:usize)->Result<MediaLease,Error>;
    fn video_budget(&mut self,_retained:usize,_queue_us:u64) {}
    fn reset(&mut self,epoch:u64);
}
struct Queued {frame:MediaLease,converted:bool}
enum Processor {Streaming(Option<StreamingPlugin>),Window(AudioNode),Media(MediaNode),AudioMix,VideoMix}
struct Instance {
    dependencies:Vec<Vec<usize>>,output_latency:Vec<u64>,call_id:usize,config:NodeConfig,processor:Processor,input_ports:Vec<MediaPort>,output_ports:Vec<MediaPort>,
    inputs:Vec<VecDeque<Queued>>,outputs:Vec<Option<MediaLease>>,input_ends:Vec<bool>,submitted_ends:Vec<bool>,drained:Vec<bool>,
    applied_gains:Vec<f64>,allowance_us:Vec<i64>,key_base:usize,ended:bool,end_sent:bool,_libraries:Vec<std::sync::Arc<libloading::Library>>,
}
fn port(kind:u32)->MediaPort {MediaPort {kind,..MediaPort::default()}}
fn audio_port()->MediaPort {MediaPort {kind:MEDIA_AUDIO,storage_mask:1,format:FORMAT_F32_INTERLEAVED,..MediaPort::default()}}
fn load_libraries(paths:&[String])->Result<Vec<std::sync::Arc<libloading::Library>>,Error> {crate::libraries::dependencies(paths)}

impl Instance {
    fn load(config:NodeConfig,old:Option<Self>,host:*const MediaHostApi,epoch:u64,key_base:usize)->Result<Self,Error> {
        let call_id=crate::watch::register(&config.instance_id);let _call=crate::watch::Call::enter(call_id,true);
        let (processor,libraries)=if let Some(old)=old {(old.processor,old._libraries)}else {
            let libraries=load_libraries(&config.dependencies)?;
            let processor=match config.interface.as_str() {
                "streaming-audio"=>Processor::Streaming(None),
                "audio-node"=>Processor::Window(AudioNode::load(Path::new(&config.path),&config.node_id,&config.config.to_string())?),
                "media-node"=>Processor::Media(unsafe {MediaNode::load(Path::new(&config.path),&config.node_id,&config.config.to_string(),host)}?),
                "mix"=>Processor::AudioMix,"compose"=>Processor::VideoMix,_=>return Err(Error::InvalidDescriptor),
            };(processor,libraries)
        };
        let (inputs,outputs)=match &processor {
            Processor::Streaming(_)=>(vec![audio_port()],vec![audio_port()]),
            Processor::Window(node)=>{
                let fixed=MediaPort {sample_rate:48000,channels:2,..audio_port()};
                (vec![fixed;node.ports.inputs as usize],vec![fixed;node.ports.outputs as usize])
            },
            Processor::Media(node)=>(node.inputs.clone(),node.outputs.clone()),
            Processor::AudioMix=>(vec![MediaPort {sample_rate:48000,channels:2,..audio_port()};config.parameters.keys().max().map_or(2,|key|(*key as usize+1).max(2))],vec![MediaPort {sample_rate:48000,channels:2,..audio_port()}]),
            Processor::VideoMix=>(vec![port(MEDIA_VIDEO);config.parameters.keys().max().map_or(2,|key|(*key as usize+1).max(2))],vec![port(MEDIA_VIDEO)]),
        };
        let declared=crate::declared_graph::ports(&config)?;
        if declared.inputs.len()!=inputs.len() || declared.outputs.len()!=outputs.len() || declared.inputs.iter().zip(&inputs).chain(declared.outputs.iter().zip(&outputs)).any(|(declaration,port)|crate::declared_graph::media_kind(&declaration.kind).ok()!=kind(port.kind).ok()) {return Err(Error::InvalidDescriptor);}
        let dependencies=declared.outputs.iter().map(|port|port.dependencies.clone().unwrap_or_else(||(0..inputs.len()).collect())).collect();
        let output_latency=declared.outputs.iter().map(|port|port.latency_us.unwrap_or(config.latency_us)).collect();
        let applied_gains=(0..inputs.len()).map(|key|*config.parameters.get(&(key as u32)).unwrap_or(&1.0)).collect();
        let mut instance=Self {dependencies,output_latency,applied_gains,call_id,config,processor,inputs:(0..inputs.len()).map(|_|VecDeque::with_capacity(4)).collect(),outputs:(0..outputs.len()).map(|_|None).collect(),input_ends:vec![false;inputs.len()],submitted_ends:vec![false;inputs.len()],drained:vec![false;inputs.len()],allowance_us:vec![100_000;inputs.len()],input_ports:inputs,output_ports:outputs,key_base,ended:false,end_sent:false,_libraries:libraries};
        instance.reset(epoch)?;
        for (&key,&value) in &instance.config.parameters {match &mut instance.processor {
            Processor::Streaming(Some(node))=>node.set_parameter(key,value)?,Processor::Window(node)=>node.parameter(key,value)?,Processor::Media(node)=>node.parameter(key,value)?,_=>{},
        }}Ok(instance)
    }
    fn reset(&mut self,epoch:u64)->Result<(),Error> {
        match &mut self.processor {Processor::Streaming(Some(node))=>node.reset(epoch)?,Processor::Window(node)=>node.reset(epoch)?,Processor::Media(node)=>node.reset(epoch)?,_=>{}}
        for queue in &mut self.inputs {queue.clear();}for output in &mut self.outputs {*output=None;}self.input_ends.fill(false);self.submitted_ends.fill(false);self.drained.fill(false);self.ended=false;self.end_sent=false;Ok(())
    }
    fn normalize(&mut self,factory:&mut dyn FrameFactory)->Result<bool,Error> {
        let mut progress=false;
        for index in 0..self.inputs.len() {
            if self.inputs[index].front().is_some_and(|item|!item.converted) {
                let input=self.inputs[index].pop_front().unwrap();
                match factory.adapt(self.key_base+index,input.frame,&self.input_ports[index])? {
                    Adapted::Ready(frame)=>{self.inputs[index].push_front(Queued {frame,converted:true});progress=true;},
                    Adapted::Waiting(frame)=>self.inputs[index].push_front(Queued {frame,converted:false}),Adapted::Consumed=>progress=true,
                }
            }else if self.inputs[index].is_empty() && self.input_ends[index] && !self.drained[index] {
                if let Some(frame)=factory.drain(self.key_base+index)? {self.inputs[index].push_back(Queued {frame,converted:true});progress=true;}
                else {self.drained[index]=true;progress=true;}
            }
        }Ok(progress)
    }
    fn step(&mut self,epoch:u64,factory:&mut dyn FrameFactory)->Result<bool,Error> {
        if self.ended || self.outputs.iter().any(Option::is_some) {return Ok(false);}
        let _call=crate::watch::Call::enter(self.call_id,false);
        match &mut self.processor {
            Processor::Window(node)=>match node.receive(epoch)? {
                Received::Frame(index,packet)=>{let pts=packet.start_frame;self.outputs[index]=Some(factory.audio(packet.into_samples(),pts,epoch,48000,2)?);return Ok(true);},
                Received::End=>{if !self.submitted_ends.iter().all(|x|*x) {return Err(Error::InvalidBlock);}self.ended=true;return Ok(true);},Received::Pending=>{},
            },
            Processor::Media(node)=>match node.receive(epoch)? {
                MediaResult::Frame(index,frame)=>{self.outputs[index]=Some(frame);return Ok(true);},
                MediaResult::End=>{if !self.submitted_ends.iter().all(|x|*x) {return Err(Error::InvalidBlock);}self.ended=true;return Ok(true);},MediaResult::Pending=>{},
            },_=>{},
        }
        let mut progress=self.normalize(factory)?;
        let audio_mix=matches!(&self.processor,Processor::AudioMix);
        match &mut self.processor {
            Processor::Streaming(slot)=>{
                if self.inputs[0].front().is_some_and(|q|q.converted) {
                    let mut frame=self.inputs[0].pop_front().unwrap().frame;let info=frame.info()?;
                    if slot.is_none() {
                        let mut plugin=StreamingPlugin::load(Path::new(&self.config.path),AudioFormat {sample_rate:info.sample_rate,channels:info.channels,max_frames:16384})?;
                        for (&key,&value) in &self.config.parameters {plugin.set_parameter(key,value)?;}plugin.reset(epoch)?;*slot=Some(plugin);
                    }
                    match frame.make_writable() {Ok(())=>{},Err(Error::Plugin(AGAIN))=>{self.inputs[0].push_front(Queued {frame,converted:true});return Ok(progress);},Err(error)=>return Err(error)}let info=frame.info()?;
                    let data=unsafe {std::slice::from_raw_parts_mut(info.planes[0].data.add(info.planes[0].offset as usize).cast::<f32>(),info.frames as usize*info.channels as usize)};
                    let start=sample_pts(&info,info.sample_rate);
                    for (index,chunk) in data.chunks_mut(16384*info.channels as usize).enumerate() {slot.as_mut().unwrap().process(chunk,epoch,start+(index*16384) as i64)?;}
                    self.outputs[0]=Some(frame);return Ok(true);
                }
                if self.drained[0] && self.inputs[0].is_empty() {self.ended=true;return Ok(true);}
            },
            Processor::Window(node)=>{
                for index in 0..self.inputs.len() {
                    if self.inputs[index].front().is_some_and(|q|q.converted) {
                        let frame=&self.inputs[index].front().unwrap().frame;let info=frame.info()?;
                        let input=AudioInput {data:unsafe {info.planes[0].data.add(info.planes[0].offset as usize).cast()},frames:info.frames,channels:info.channels,sample_rate:info.sample_rate,port:index as u32,flags:0,epoch,pts_frames:sample_pts(&info,info.sample_rate)};
                        if node.submit(&input)? {self.inputs[index].pop_front();progress=true;}
                    }else if self.inputs[index].is_empty() && self.drained[index] && !self.submitted_ends[index] {
                        let input=AudioInput {data:std::ptr::null(),frames:0,channels:2,sample_rate:48000,port:index as u32,flags:AUDIO_EOS,epoch,pts_frames:0};
                        if node.submit(&input)? {self.submitted_ends[index]=true;progress=true;}
                    }
                }
            },
            Processor::Media(node)=>{
                for index in 0..self.inputs.len() {
                    if self.inputs[index].front().is_some_and(|q|q.converted) {
                        if self.input_ports[index].flags&PORT_OWNED_INPUT!=0 {
                            let frame=self.inputs[index].pop_front().unwrap().frame;
                            if let Some(frame)=node.submit_owned(index,frame)? {self.inputs[index].push_front(Queued {frame,converted:true});}else{progress=true;}
                        }else if node.submit(index,Some(&self.inputs[index].front().unwrap().frame))? {self.inputs[index].pop_front();progress=true;}
                    }else if self.inputs[index].is_empty() && self.drained[index] && !self.submitted_ends[index] {
                        if node.submit(index,None)? {self.submitted_ends[index]=true;progress=true;}
                    }
                }
            },
            Processor::AudioMix|Processor::VideoMix=>{
                if self.inputs.iter().any(|queue|queue.front().is_none_or(|q|!q.converted)) {
                    if self.inputs.iter().zip(&self.drained).all(|(q,end)|q.is_empty() && *end) {self.ended=true;return Ok(true);}
                    if self.inputs.iter().zip(&self.drained).any(|(q,end)|q.is_empty() && *end) && self.inputs.iter().zip(&self.drained).all(|(q,end)|!q.is_empty() || *end) {return Err(Error::InvalidBlock);}
                    return Ok(progress);
                }
                let mut inputs=Vec::with_capacity(self.inputs.len());let mut infos=Vec::with_capacity(self.inputs.len());
                for queue in &mut self.inputs {let frame=queue.pop_front().unwrap().frame;infos.push(frame.info()?);inputs.push(frame);}
                let first=&infos[0];if infos.iter().any(|info|time_us(info)!=time_us(first)) {return Err(Error::InvalidBlock);}
                let gains=(0..inputs.len()).map(|port|*self.config.parameters.get(&(port as u32)).unwrap_or(&1.0)).collect::<Vec<_>>();
                if audio_mix {
                    let count=infos.iter().map(|info|info.frames as usize).min().unwrap();self.outputs[0]=match factory.mix_audio(&inputs,&gains,&self.applied_gains,count) {Ok(frame)=>Some(frame),Err(Error::Plugin(AGAIN))=>{for (index,frame) in inputs.into_iter().enumerate() {self.inputs[index].push_front(Queued {frame,converted:true});}return Ok(progress);},Err(error)=>return Err(error)};
                    let fraction=(count as f64/(first.sample_rate as f64*0.005).max(1.0)).min(1.0);for (applied,target) in self.applied_gains.iter_mut().zip(&gains) {*applied+=(*target-*applied)*fraction;}
                    for (index,frame) in inputs.into_iter().enumerate() {if infos[index].frames as usize>count {self.inputs[index].push_front(Queued {frame:factory.slice_audio(frame,count,infos[index].frames as usize-count)?,converted:true});}}
                }else {self.outputs[0]=match factory.compose_video(&inputs,&gains) {Ok(frame)=>Some(frame),Err(Error::Plugin(AGAIN))=>{for (index,frame) in inputs.into_iter().enumerate() {self.inputs[index].push_front(Queued {frame,converted:true});}return Ok(progress);},Err(error)=>return Err(error)};}
                return Ok(true);
            },
        }Ok(progress)
    }
}
#[derive(Default,serde::Serialize)]
struct CallStats {calls:u64,total_us:u64,max_us:u64,histogram:[u64;32]}
impl CallStats {fn add(&mut self,elapsed:std::time::Duration) {let micros=elapsed.as_micros().min(u64::MAX as u128) as u64;self.calls+=1;self.total_us+=micros;self.max_us=self.max_us.max(micros);let bucket=(64-micros.max(1).leading_zeros()).min(31) as usize;self.histogram[bucket]+=1;}}
pub struct MediaGraph {
    sink_histories:[u64;2],source_inputs:Vec<Vec<Option<Port>>>,diagnostics:bool,stats:Vec<CallStats>,instances:Vec<Instance>,routes:Vec<Vec<Vec<Port>>>,root_routes:Vec<Vec<Port>>,order:Vec<usize>,required:Vec<bool>,
    sinks:[VecDeque<MediaLease>;2],sink_ends:[bool;2],epoch:u64,configs:Vec<NodeConfig>,edges:Option<Vec<Edge>>,fast:bool,factory:Box<dyn FrameFactory>,
}
fn kind(value:u32)->Result<MediaKind,Error> {match value {MEDIA_AUDIO=>Ok(MediaKind::Audio),MEDIA_VIDEO=>Ok(MediaKind::Video),MEDIA_METADATA=>Ok(MediaKind::Metadata),_=>Err(Error::InvalidDescriptor)}}
fn identity(a:&NodeConfig,b:&NodeConfig)->bool {a.id==b.id && a.path==b.path && a.instance_id==b.instance_id && a.node_id==b.node_id && a.interface==b.interface && a.config==b.config && a.parameters.keys().eq(b.parameters.keys())}
pub fn parameter_compatible(old:&[NodeConfig],new:&[NodeConfig],old_edges:&Option<Vec<Edge>>,new_edges:&Option<Vec<Edge>>)->bool {
    old_edges==new_edges && old.len()==new.len() && old.iter().zip(new).all(|(old,new)| {
        if !old.parameters.keys().all(|key|new.parameters.contains_key(key)) {return false;}
        if ["mix","compose"].contains(&old.interface.as_str()) {let count=|config:&NodeConfig|config.parameters.keys().max().map_or(2,|key|(*key as usize+1).max(2));if count(old)!=count(new) {return false;}}
        let mut previous=old.clone();previous.parameters=new.parameters.clone();previous==*new
    })
}
impl MediaGraph {
    pub fn new(configs:Vec<NodeConfig>,edges:Option<Vec<Edge>>,epoch:u64,factory:Box<dyn FrameFactory>)->Result<Self,Error> {
        let mut graph=Self {sink_histories:[0;2],source_inputs:Vec::new(),diagnostics:false,stats:Vec::new(),instances:Vec::new(),routes:Vec::new(),root_routes:vec![Vec::new(),Vec::new()],order:Vec::new(),required:Vec::new(),sinks:[VecDeque::with_capacity(1),VecDeque::with_capacity(1)],sink_ends:[false;2],epoch,configs:Vec::new(),edges:None,fast:false,factory};
        graph.configure(configs,edges,epoch)?;Ok(graph)
    }
    pub fn configure(&mut self,configs:Vec<NodeConfig>,edges:Option<Vec<Edge>>,epoch:u64)->Result<(),Error> {
        if !self.routes.is_empty() && configs==self.configs && edges==self.edges {return self.reset(epoch);}
        crate::declared_graph::validate(&configs,edges.as_deref())?;
        let saved_configs=configs.clone();let saved_edges=edges.clone();let mut old=std::mem::take(&mut self.instances);
        old.retain(|instance|configs.iter().any(|config|identity(config,&instance.config)));
        let mut instances:Vec<Instance>=Vec::with_capacity(configs.len());let mut key_base=0;
        for config in configs {
            if config.instance_id.is_empty() || instances.iter().any(|node|node.config.instance_id==config.instance_id) {return Err(Error::InvalidDescriptor);}
            let reuse=old.iter().position(|node|identity(&config,&node.config)).map(|index|old.remove(index));
            let instance=Instance::load(config,reuse,self.factory.host(),epoch,key_base)?;key_base+=instance.inputs.len();instances.push(instance);
        }
        let audio_sink=instances.len()+1;let video_sink=audio_sink+1;
        self.fast=edges.is_none() && instances.iter().all(|instance|matches!(&instance.processor,Processor::Streaming(_)));
        let mut nodes=vec![Node {inputs:vec![],outputs:vec![MediaKind::Audio,MediaKind::Video]}];
        for instance in &instances {nodes.push(Node {inputs:instance.input_ports.iter().map(|p|kind(p.kind)).collect::<Result<_,_>>()?,outputs:instance.output_ports.iter().map(|p|kind(p.kind)).collect::<Result<_,_>>()?});}
        nodes.push(Node {inputs:vec![MediaKind::Audio],outputs:vec![]});nodes.push(Node {inputs:vec![MediaKind::Video],outputs:vec![]});
        let topology=if let Some(edges)=edges {
            let endpoint=|name:&str,index:usize|->Result<Port,Error> {Ok(match name {
                "$source"|"$audio"=>Port {node:0,index:if name=="$source" {index}else{0}},"$video"=>Port {node:0,index:1},
                "$output"|"$audioOutput"=>Port {node:audio_sink,index:0},"$videoOutput"=>Port {node:video_sink,index:0},
                _=>Port {node:instances.iter().position(|n|n.config.instance_id==name).ok_or(Error::InvalidDescriptor)?+1,index},
            })};
            let mut topology=edges.into_iter().map(|edge|Ok(graph::Edge {from:endpoint(&edge.from.node,edge.from.port)?,to:endpoint(&edge.to.node,edge.to.port)?})).collect::<Result<Vec<_>,Error>>()?;
            for (sink,k) in [(audio_sink,MEDIA_AUDIO),(video_sink,MEDIA_VIDEO)] {
                if !topology.iter().any(|edge|edge.to.node==sink) && !instances.iter().any(|n|n.output_ports.iter().any(|port|port.kind==k)) {topology.push(graph::Edge {from:Port {node:0,index:(k-1) as usize},to:Port {node:sink,index:0}});}
            }topology
        }else {
            let mut current=[Port {node:0,index:0},Port {node:0,index:1}];let mut topology=Vec::new();
            for (index,instance) in instances.iter().enumerate() {
                for (port,input) in instance.input_ports.iter().enumerate() {if input.kind>MEDIA_VIDEO {return Err(Error::InvalidDescriptor);}topology.push(graph::Edge {from:current[(input.kind-1) as usize],to:Port {node:index+1,index:port}});}
                for k in [MEDIA_AUDIO,MEDIA_VIDEO] {if let Some(port)=instance.output_ports.iter().position(|port|port.kind==k) {current[(k-1) as usize]=Port {node:index+1,index:port};}}
            }
            topology.push(graph::Edge {from:current[0],to:Port {node:audio_sink,index:0}});topology.push(graph::Edge {from:current[1],to:Port {node:video_sink,index:0}});topology
        };
        let plan=graph::compile(&nodes,&topology,&[audio_sink,video_sink]).map_err(|e|Error::Load(format!("GRAPH:{e:?}")))?;
        let mut routes:Vec<Vec<Vec<Port>>>=nodes.iter().map(|node|vec![Vec::new();node.outputs.len()]).collect();for edge in &topology {routes[edge.from.node][edge.from.index].push(edge.to);}
        // Buffer latency only where branches from the same source reconverge.
        // Independent A/V producers can wait for one another without retaining
        // seconds of decoded video or blocking the other source's input.
        let mut inputs:Vec<Vec<Option<Port>>>=nodes.iter().map(|node|vec![None;node.inputs.len()]).collect();for edge in &topology {inputs[edge.to.node][edge.to.index]=Some(edge.from);}
        let mut history:Vec<Vec<u64>>=nodes.iter().map(|node|vec![0;node.outputs.len()]).collect();let mut latency:Vec<Vec<i64>>=nodes.iter().map(|node|vec![0;node.outputs.len()]).collect();let mut origins:Vec<Vec<u8>>=nodes.iter().map(|node|vec![0;node.outputs.len()]).collect();origins[0]=vec![1,2];
        for &id in &plan.order {
            if id==0 || id>=audio_sink {continue;}
            let instance=&mut instances[id-1];
            for (output,dependencies) in instance.dependencies.iter().enumerate() {
                let sources=dependencies.iter().filter_map(|input|inputs[id][*input]).collect::<Vec<_>>();
                origins[id][output]=sources.iter().fold(0u8,|mask,source|mask|origins[source.node][source.index]);
                history[id][output]=sources.iter().map(|source|history[source.node][source.index]).max().unwrap_or(0).saturating_add(instance.config.history_us);
                latency[id][output]=sources.iter().map(|source|latency[source.node][source.index]).max().unwrap_or(0)+instance.output_latency[output] as i64;
            }
            for (input,source) in inputs[id].iter().enumerate() {let Some(source)=source else {continue;};let own=latency[source.node][source.index];let mask=origins[source.node][source.index];let mut needed=own;
                for dependencies in &instance.dependencies {if !dependencies.contains(&input) {continue;}for other in dependencies.iter().filter_map(|input|inputs[id][*input]) {if origins[other.node][other.index]&mask!=0 {needed=needed.max(latency[other.node][other.index]);}}}
                instance.allowance_us[input]=100_000+(needed-own).max(0);
            }
        }
        let retained=instances.iter().flat_map(|node|&node.input_ports).filter(|port|port.kind==MEDIA_VIDEO).map(|port|port.retained_frames as usize).sum();
        let queue_us=instances.iter().map(|node|node.input_ports.iter().zip(&node.allowance_us).filter(|(port,_)|port.kind==MEDIA_VIDEO).map(|(_,allowance)|*allowance as u64).sum::<u64>()).sum();
        self.sink_histories=[audio_sink,video_sink].map(|sink|inputs[sink][0].map_or(0,|source|history[source.node][source.index]));
        self.factory.video_budget(retained,queue_us);self.source_inputs=inputs;
        self.root_routes=routes.remove(0);routes.truncate(instances.len());self.routes=routes;self.instances=instances;
        self.order=plan.order.into_iter().filter(|id|*id>0 && *id<audio_sink).map(|id|id-1).collect();self.required=plan.required;self.stats=(0..self.instances.len()).map(|_|CallStats::default()).collect();self.configs=saved_configs;self.edges=saved_edges;self.epoch=epoch;self.sink_ends=[false;2];for sink in &mut self.sinks {sink.clear();}self.factory.reset(epoch);Ok(())
    }
    /// Parameter-only transactions preserve queues, converters and inference.
    pub fn parameters_only(&self,configs:&[NodeConfig],edges:&Option<Vec<Edge>>)->bool {
        parameter_compatible(&self.configs,configs,&self.edges,edges)
    }
    pub fn update_parameters(&mut self,configs:Vec<NodeConfig>,effective_us:i64)->Result<(),Error> {
        if !self.parameters_only(&configs,&self.edges) {return Err(Error::InvalidDescriptor);}
        for (instance,config) in self.instances.iter_mut().zip(&configs) {
            for (&key,&value) in &config.parameters {
                if instance.config.parameters.get(&key)==Some(&value) {continue;}
                match &mut instance.processor {Processor::Streaming(Some(node))=>node.parameter_at(key,value,self.epoch,effective_us)?,Processor::Window(node)=>node.parameter_at(key,value,self.epoch,effective_us)?,Processor::Media(node)=>node.parameter_at(key,value,self.epoch,effective_us)?,_=>{}}
            }
            instance.config.parameters=config.parameters.clone();
        }
        self.configs=configs;Ok(())
    }
    pub fn reset(&mut self,epoch:u64)->Result<(),Error> {for instance in &mut self.instances {instance.reset(epoch)?;for (&key,&value) in &instance.config.parameters {match &mut instance.processor {Processor::Streaming(Some(node))=>node.set_parameter(key,value)?,Processor::Window(node)=>node.parameter(key,value)?,Processor::Media(node)=>node.parameter(key,value)?,_=>{}}}}self.epoch=epoch;self.sink_ends=[false;2];for sink in &mut self.sinks {sink.clear();}self.factory.reset(epoch);Ok(())}
    fn sink_index(&self,node:usize)->Option<usize> {node.checked_sub(self.instances.len()+1).filter(|index|*index<2)}
    fn target_room(&self,target:Port)->Result<bool,Error> {
        if let Some(index)=self.sink_index(target.node) {return Ok(self.sinks[index].is_empty());}
        let instance=&self.instances[target.node-1];let queue=&instance.inputs[target.index];
        if let (Some(first),Some(last))=(queue.front(),queue.back()) {
            let first=first.frame.info()?;let last=last.frame.info()?;
            return Ok(time_us(&last)+duration_us(&last)-time_us(&first)<instance.allowance_us[target.index]);
        }Ok(true)
    }
    fn room(&self,routes:&[Port])->Result<bool,Error> {
        for target in routes {
            if !self.required[target.node] {continue;}
            if !self.target_room(*target)? {return Ok(false);}
        }Ok(true)
    }
    fn deliver(&mut self,routes:&[Port],frame:MediaLease)->Result<Option<MediaLease>,Error> {
        let info=frame.info()?;let detach=info.kind==MEDIA_VIDEO && info.flags&MEDIA_PRODUCER_POOL!=0 && routes.iter().any(|target|self.sink_index(target.node).is_none() && self.instances[target.node-1].allowance_us[target.index]>100_000);
        let detached=if detach {let mut target=info;target.flags&=!MEDIA_PRODUCER_POOL;if target.format==FORMAT_NATIVE {target.format=if [16,18].contains(&target.color_transfer) {FORMAT_RGBA_F16}else{FORMAT_RGBA};}match frame.convert(&target) {Ok(frame)=>Some(frame),Err(Error::Plugin(AGAIN))=>return Ok(Some(frame)),Err(error)=>return Err(error)}}else{None};
        let mut remaining=Some(frame);
        for (position,target) in routes.iter().enumerate() {
            if !self.required[target.node] && !self.target_room(*target)? {continue;}
            let long=detached.is_some() && self.sink_index(target.node).is_none() && self.instances[target.node-1].allowance_us[target.index]>100_000;
            let frame=if long {detached.as_ref().unwrap().clone()}else if position+1==routes.len() {remaining.take().unwrap()}else{remaining.as_ref().unwrap().clone()};
            if let Some(index)=self.sink_index(target.node) {if self.sinks[index].is_empty() {self.sinks[index].push_back(frame);}}
            else {self.instances[target.node-1].inputs[target.index].push_back(Queued {frame,converted:false});}
        }Ok(None)
    }
    pub fn push(&mut self,kind:u32,frame:MediaLease)->Result<Option<MediaLease>,Error> {
        let info=frame.info()?;if info.epoch!=self.epoch || info.kind!=kind || !(MEDIA_AUDIO..=MEDIA_VIDEO).contains(&kind) {return Err(Error::InvalidBlock);}
        if self.fast && kind==MEDIA_AUDIO {
            if !self.sinks[0].is_empty() {return Ok(Some(frame));}
            let mut frame=frame;
            match frame.make_writable() {Ok(())=>{},Err(Error::Plugin(AGAIN))=>return Ok(Some(frame)),Err(error)=>return Err(error)}
            for (id,instance) in self.instances.iter_mut().enumerate() {
                let started=self.diagnostics.then(std::time::Instant::now);let _call=crate::watch::Call::enter(instance.call_id,false);
                let Processor::Streaming(slot)=&mut instance.processor else {unreachable!()};
                let info=frame.info()?;
                if info.memory!=MEMORY_CPU || info.format!=FORMAT_F32_INTERLEAVED || info.channels==0 || info.sample_rate==0 {return Err(Error::InvalidBlock);}
                if slot.is_none() {
                    let mut plugin=StreamingPlugin::load(Path::new(&instance.config.path),AudioFormat {sample_rate:info.sample_rate,channels:info.channels,max_frames:16384})?;
                    for (&key,&value) in &instance.config.parameters {plugin.set_parameter(key,value)?;}plugin.reset(self.epoch)?;*slot=Some(plugin);
                }
                let info=frame.info()?;
                let data=unsafe {std::slice::from_raw_parts_mut(info.planes[0].data.add(info.planes[0].offset as usize).cast::<f32>(),info.frames as usize*info.channels as usize)};
                for (index,chunk) in data.chunks_mut(16384*info.channels as usize).enumerate() {slot.as_mut().unwrap().process(chunk,self.epoch,sample_pts(&info,info.sample_rate)+(index*16384) as i64)?;}
                if let Some(started)=started {self.stats[id].add(started.elapsed());}
            }
            self.sinks[0].push_back(frame);return Ok(None);
        }
        let index=(kind-1) as usize;if !self.room(&self.root_routes[index])? {return Ok(Some(frame));}
        let routes=self.root_routes[index].clone();self.deliver(&routes,frame)
    }
    fn end_routes(&mut self,routes:&[Port]) {for target in routes {if let Some(index)=self.sink_index(target.node) {self.sink_ends[index]=true;}else{self.instances[target.node-1].input_ends[target.index]=true;}}}
    pub fn finish(&mut self,kind:u32) {if self.fast && kind==MEDIA_AUDIO {self.sink_ends[0]=true;return;}let routes=self.root_routes[(kind-1) as usize].clone();self.end_routes(&routes);}
    pub fn pump(&mut self)->Result<bool,Error> {
        if self.fast {return Ok(false);}
        let mut progress=false;
        for position in 0..self.order.len() {
            let id=self.order[position];
            for port in 0..self.routes[id].len() {
                if self.instances[id].outputs[port].is_some() && self.room(&self.routes[id][port])? {
                    let frame=self.instances[id].outputs[port].take().unwrap();let routes=self.routes[id][port].clone();if let Some(frame)=self.deliver(&routes,frame)? {self.instances[id].outputs[port]=Some(frame);}else{progress=true;}
                }
            }
            if self.instances[id].outputs.iter().all(Option::is_none) {
                let started=self.diagnostics.then(std::time::Instant::now);
                progress|=self.instances[id].step(self.epoch,&mut *self.factory)?;
                if let Some(started)=started {self.stats[id].add(started.elapsed());}
                if self.instances[id].ended && !self.instances[id].end_sent {for port in 0..self.routes[id].len() {let routes=self.routes[id][port].clone();self.end_routes(&routes);}self.instances[id].end_sent=true;progress=true;}
            }
        }Ok(progress)
    }
    pub fn pop(&mut self,kind:u32)->Option<MediaLease> {self.sinks[(kind-1) as usize].pop_front()}
    pub fn drained(&self,kind:u32)->bool {let index=(kind-1) as usize;self.sink_ends[index] && self.sinks[index].is_empty()}
    pub fn set_diagnostics(&mut self,enabled:bool) {if self.diagnostics!=enabled {self.stats=(0..self.instances.len()).map(|_|CallStats::default()).collect();self.diagnostics=enabled;}}
    pub fn diagnostics(&self)->serde_json::Value {serde_json::json!({"enabled":self.diagnostics,"nodes":self.instances.iter().zip(&self.stats).map(|(node,stats)|serde_json::json!({"instanceId":node.config.instance_id,"pluginId":node.config.id,"hostCall":stats,"inputDepth":node.inputs.iter().map(VecDeque::len).collect::<Vec<_>>(),"outputDepth":node.outputs.iter().filter(|frame|frame.is_some()).count()})).collect::<Vec<_>>()})}
    /// Wake only for a genuine outstanding dependency. Queue consumers and
    /// asynchronous nodes otherwise wake the group through their normal events.
    pub fn wait_budget(&self)->Result<Option<std::time::Duration>,Error> {
        let mut budget=None;
        for node in &self.instances {
            for (index,queue) in node.inputs.iter().enumerate() {if let Some(input)=queue.front() {if !input.converted {let info=input.frame.info()?;if info.ready_fence_fd>=0 && (node.input_ports[index].storage_mask==1 || info.kind==MEDIA_AUDIO) {budget=Some(std::time::Duration::from_millis(20));}}}}
            let status=match &node.processor {Processor::Window(plugin)=>plugin.work_status()?,Processor::Media(plugin)=>plugin.work_status()?,_=>None};
            if let Some(status)=status.filter(|status|status.state==1 && status.budget_us>0) {let remaining=std::time::Duration::from_micros(status.budget_us.saturating_sub(status.elapsed_us).max(1000)).min(std::time::Duration::from_secs(1));budget=Some(budget.map_or(remaining,|old:std::time::Duration|old.min(remaining)));}
        }Ok(budget)
    }
    pub fn check_deadlines(&self)->Result<(),Error> {
        for node in &self.instances {let status=match &node.processor {Processor::Window(plugin)=>plugin.work_status()?,Processor::Media(plugin)=>plugin.work_status()?,_=>None};
            if status.is_some_and(|status|status.state==1 && status.budget_us>0 && status.elapsed_us>status.budget_us) {return Err(Error::WorkTimeout(node.config.instance_id.clone()));}
        }Ok(())
    }
    pub fn history_us(&self)->u64 {self.sink_histories[0].max(self.sink_histories[1])}
    pub fn audio_history_us(&self)->u64 {self.sink_histories[0]}
    pub fn video_history_us(&self)->u64 {self.sink_histories[1]}
    pub fn video_needed_for_audio(&self)->bool {
        let audio_sink=self.instances.len()+1;let Some(source)=self.source_inputs[audio_sink][0] else {return false;};let mut pending=vec![source];let mut seen=std::collections::HashSet::new();
        while let Some(source)=pending.pop() {if !seen.insert((source.node,source.index)) {continue;}if source.node==0 {if source.index==1 {return true;}continue;}
            for input in &self.instances[source.node-1].dependencies[source.index] {if let Some(source)=self.source_inputs[source.node][*input] {pending.push(source);}}
        }false
    }
}
pub fn time_us(info:&MediaInfo)->i64 {((info.pts as i128*info.time_base_num as i128*1_000_000)/info.time_base_den.max(1) as i128) as i64}
pub fn duration_us(info:&MediaInfo)->i64 {((info.duration as i128*info.time_base_num as i128*1_000_000)/info.time_base_den.max(1) as i128) as i64}
fn sample_pts(info:&MediaInfo,rate:u32)->i64 {((info.pts as i128*info.time_base_num as i128*rate as i128)/info.time_base_den.max(1) as i128) as i64}
