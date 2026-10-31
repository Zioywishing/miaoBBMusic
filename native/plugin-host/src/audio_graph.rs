//! Group-local PCM graph. Only branches/window nodes use queues; unary DSP
//! chains mutate the same owned block. No app business or plugin-specific types.
use crate::{audio_node::AudioNode,Error,StreamingPlugin};
use miaobb_media_core::graph::{self,MediaKind,Node,Port};
use miaobb_plugin_contracts::{AudioFormat,AudioInput,AUDIO_EOS};
use serde::{Deserialize,Serialize};
use std::{collections::{BTreeMap,VecDeque},path::Path,sync::Arc};

#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(rename_all="camelCase")]
pub struct NodeConfig {
    pub id:String,pub path:String,
    #[serde(default)]pub instance_id:String,
    #[serde(default)]pub node_id:String,
    #[serde(default="streaming")]pub interface:String,
    #[serde(default)]pub parameters:BTreeMap<u32,f64>,
    #[serde(default)]pub config:serde_json::Value,
    #[serde(default)]pub dependencies:Vec<String>,
    #[serde(default)]pub latency_us:u64,
    #[serde(default)]pub history_us:u64,
}
fn streaming()->String {"streaming-audio".into()}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(rename_all="camelCase")]
pub struct Endpoint {pub node:String,#[serde(default)]pub port:usize}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
pub struct Edge {pub from:Endpoint,pub to:Endpoint}
#[derive(Clone)]
pub struct Packet {pub data:Arc<Vec<f32>>,pub offset:usize,pub frames:usize,pub start_frame:i64,pub epoch:u64}
impl Packet {
    pub fn new(data:Vec<f32>,start_frame:i64,epoch:u64)->Self {let frames=data.len()/2;Self {data:Arc::new(data),offset:0,frames,start_frame,epoch}}
    pub fn samples(&self)->&[f32] {&self.data[self.offset*2..(self.offset+self.frames)*2]}
    fn advance(&mut self,frames:usize) {self.offset+=frames;self.frames-=frames;self.start_frame+=frames as i64;}
    pub fn into_samples(self)->Vec<f32> {
        if self.offset==0 && self.frames*2==self.data.len() {match Arc::try_unwrap(self.data) {Ok(data)=>data,Err(data)=>(*data).clone()}}
        else {self.samples().to_vec()}
    }
}
pub(crate) enum Received {Frame(usize,Packet),Pending,End}
enum Plugin {Streaming(StreamingPlugin),Window(AudioNode),Mix}
struct Instance {
    config:NodeConfig,plugin:Plugin,inputs:Vec<VecDeque<Packet>>,input_ends:Vec<bool>,
    submitted_ends:Vec<bool>,outputs:Vec<Option<Packet>>,ended:bool,end_sent:bool,
    _dependencies:Vec<Arc<libloading::Library>>,
}
impl Instance {
    fn load(config:NodeConfig,old:Option<Self>,epoch:u64)->Result<Self,Error> {
        let (reused,dependencies)=if let Some(old)=old {(Some(old.plugin),old._dependencies)}else{
            (None,crate::libraries::dependencies(&config.dependencies)?)
        };
        let plugin=if let Some(old)=reused {old} else {match config.interface.as_str() {
            "streaming-audio"=>Plugin::Streaming(StreamingPlugin::load(Path::new(&config.path),AudioFormat {sample_rate:48000,channels:2,max_frames:16384})?),
            "audio-node"=>Plugin::Window(AudioNode::load(Path::new(&config.path),&config.node_id,&config.config.to_string())?),
            "mix"=>Plugin::Mix,_=>return Err(Error::InvalidDescriptor),
        }};
        let (inputs,outputs)=match &plugin {Plugin::Streaming(_)=>(1,1),Plugin::Window(node)=>(node.ports.inputs as usize,node.ports.outputs as usize),Plugin::Mix=>(config.parameters.len().max(2),1)};
        let mut instance=Self {config,plugin,inputs:(0..inputs).map(|_|VecDeque::with_capacity(4)).collect(),input_ends:vec![false;inputs],submitted_ends:vec![false;inputs],outputs:vec![None;outputs],ended:false,end_sent:false,_dependencies:dependencies};
        // Cancel an old asynchronous window before sending parameter commands:
        // its output/input queues may both be full while the player is paused.
        instance.reset(epoch)?;instance.parameters()?;Ok(instance)
    }
    fn parameters(&mut self)->Result<(),Error> {
        for (&key,&value) in &self.config.parameters {match &mut self.plugin {Plugin::Streaming(node)=>node.set_parameter(key,value)?,Plugin::Window(node)=>node.parameter(key,value)?,Plugin::Mix=>{}}}Ok(())
    }
    fn reset(&mut self,epoch:u64)->Result<(),Error> {
        match &mut self.plugin {Plugin::Streaming(node)=>node.reset(epoch)?,Plugin::Window(node)=>node.reset(epoch)?,Plugin::Mix=>{}}
        for queue in &mut self.inputs {queue.clear();}self.outputs.fill(None);self.input_ends.fill(false);self.submitted_ends.fill(false);self.ended=false;self.end_sent=false;Ok(())
    }
    fn process(&mut self,epoch:u64)->Result<bool,Error> {
        if self.ended || self.outputs.iter().any(Option::is_some) {return Ok(false);}
        match &mut self.plugin {
            Plugin::Streaming(node)=>{
                if let Some(mut block)=self.inputs[0].pop_front() {
                    let range=block.offset*2..(block.offset+block.frames)*2;
                    let data=Arc::make_mut(&mut block.data);
                    for (index,chunk) in data[range].chunks_mut(16384*2).enumerate() {node.process(chunk,epoch,block.start_frame+(index*16384) as i64)?;}
                    self.outputs[0]=Some(block);Ok(true)
                }else if self.input_ends[0] {self.ended=true;Ok(true)}else{Ok(false)}
            },
            Plugin::Window(node)=>{
                match node.receive(epoch)? {Received::Frame(port,packet)=>{self.outputs[port]=Some(packet);return Ok(true);},Received::End=>{
                    if !self.submitted_ends.iter().all(|x|*x) {return Err(Error::InvalidBlock);}self.ended=true;return Ok(true);
                },Received::Pending=>{}}
                let mut progressed=false;
                for port in 0..self.inputs.len() {
                    if let Some(packet)=self.inputs[port].front() {
                        let input=AudioInput {data:packet.samples().as_ptr(),frames:packet.frames as u32,channels:2,sample_rate:48000,port:port as u32,flags:0,epoch,pts_frames:packet.start_frame};
                        if node.submit(&input)? {self.inputs[port].pop_front();progressed=true;}
                    }else if self.input_ends[port] && !self.submitted_ends[port] {
                        let input=AudioInput {data:std::ptr::null(),frames:0,channels:2,sample_rate:48000,port:port as u32,flags:AUDIO_EOS,epoch,pts_frames:0};
                        if node.submit(&input)? {self.submitted_ends[port]=true;progressed=true;}
                    }
                }Ok(progressed)
            },
            Plugin::Mix=>{
                if self.inputs.iter().any(VecDeque::is_empty) {
                    if self.inputs.iter().zip(&self.input_ends).all(|(q,end)|q.is_empty() && *end) {self.ended=true;return Ok(true);}
                    // Unequal ends are a format/timeline error, never silent missing input.
                    if self.inputs.iter().zip(&self.input_ends).any(|(q,end)|q.is_empty() && *end)
                        && self.inputs.iter().zip(&self.input_ends).all(|(q,end)|!q.is_empty() || *end) {return Err(Error::InvalidBlock);}
                    return Ok(false);
                }
                let start=self.inputs[0].front().unwrap().start_frame;
                if self.inputs.iter().any(|q|q.front().unwrap().start_frame!=start) {return Err(Error::InvalidBlock);}
                let frames=self.inputs.iter().map(|q|q.front().unwrap().frames).min().unwrap();
                let mut samples=vec![0.0;frames*2];
                for (port,queue) in self.inputs.iter_mut().enumerate() {
                    let packet=queue.front_mut().unwrap();let gain=*self.config.parameters.get(&(port as u32)).unwrap_or(&1.0) as f32;
                    for (dst,src) in samples.iter_mut().zip(packet.samples()) {*dst+=src*gain;}
                    packet.advance(frames);if packet.frames==0 {queue.pop_front();}
                }
                self.outputs[0]=Some(Packet::new(samples,start,epoch));Ok(true)
            },
        }
    }
}
pub struct AudioGraph {
    nodes:Vec<Instance>,routes:Vec<Vec<Vec<Port>>>,source_routes:Vec<Port>,sink:VecDeque<Packet>,sink_ended:bool,
    order:Vec<usize>,required:Vec<bool>,epoch:u64,source_end:bool,fast:bool,
    next_output:Option<i64>,
    configs:Vec<NodeConfig>,edges:Option<Vec<Edge>>,
}
impl AudioGraph {
    pub fn new(configs:Vec<NodeConfig>,edges:Option<Vec<Edge>>,epoch:u64)->Result<Self,Error> {
        let mut result=Self {nodes:Vec::new(),routes:Vec::new(),source_routes:Vec::new(),sink:VecDeque::with_capacity(1),sink_ended:false,order:Vec::new(),required:Vec::new(),epoch,source_end:false,fast:false,next_output:None,configs:Vec::new(),edges:None};
        result.configure(configs,edges,epoch)?;Ok(result)
    }
    pub fn configure(&mut self,configs:Vec<NodeConfig>,edges:Option<Vec<Edge>>,epoch:u64)->Result<(),Error> {
        if !self.routes.is_empty() && self.configs==configs && self.edges==edges {return self.reset(epoch);}
        let saved_configs=configs.clone();let saved_edges=edges.clone();
        let mut old=std::mem::take(&mut self.nodes);
        old.retain(|node|configs.iter().any(|c|identity(c,&node.config)));
        // Removed libraries/models are released before replacements are loaded.
        let mut nodes=Vec::with_capacity(configs.len());
        for config in configs {
            if config.instance_id.is_empty() || nodes.iter().any(|n:&Instance|n.config.instance_id==config.instance_id) {return Err(Error::InvalidDescriptor);}
            let reuse=old.iter().position(|node|identity(&config,&node.config)).map(|i|old.remove(i));
            nodes.push(Instance::load(config,reuse,epoch)?);
        }
        self.fast=edges.is_none() && nodes.iter().all(|n|matches!(n.plugin,Plugin::Streaming(_)));
        let mut topology=vec![Node {inputs:vec![],outputs:vec![MediaKind::Audio]}];
        for node in &nodes {topology.push(Node {inputs:vec![MediaKind::Audio;node.inputs.len()],outputs:vec![MediaKind::Audio;node.outputs.len()]});}
        let sink=topology.len();topology.push(Node {inputs:vec![MediaKind::Audio],outputs:vec![]});
        let index=|name:&str|->Result<usize,Error> {if name=="$source" {return Ok(0);}if name=="$output" {return Ok(sink);}nodes.iter().position(|n|n.config.instance_id==name).map(|i|i+1).ok_or(Error::InvalidDescriptor)};
        let edges=if let Some(edges)=edges {edges.into_iter().map(|e|Ok(graph::Edge {from:Port {node:index(&e.from.node)?,index:e.from.port},to:Port {node:index(&e.to.node)?,index:e.to.port}})).collect::<Result<Vec<_>,Error>>()?}
        else {(0..sink).map(|i|graph::Edge {from:Port {node:i,index:0},to:Port {node:i+1,index:0}}).collect()};
        let plan=graph::compile(&topology,&edges,&[sink]).map_err(|e|Error::Load(format!("GRAPH:{e:?}")))?;
        let mut routes:Vec<Vec<Vec<Port>>>=topology.iter().map(|n|vec![Vec::new();n.outputs.len()]).collect();
        for edge in edges {routes[edge.from.node][edge.from.index].push(edge.to);}
        self.source_routes=routes.remove(0).remove(0);routes.pop();self.routes=routes;self.nodes=nodes;
        self.order=plan.order.into_iter().filter(|id|*id>0 && *id<sink).map(|id|id-1).collect();self.required=plan.required;
        self.configs=saved_configs;self.edges=saved_edges;
        self.epoch=epoch;self.sink.clear();self.source_end=false;self.sink_ended=false;self.next_output=None;Ok(())
    }
    pub fn reset(&mut self,epoch:u64)->Result<(),Error> {for node in &mut self.nodes {node.reset(epoch)?;}self.epoch=epoch;self.sink.clear();self.source_end=false;self.sink_ended=false;self.next_output=None;Ok(())}
    fn room(&self,route:&[Port])->bool {
        route.iter().all(|p|!self.required[p.node] || if p.node==self.nodes.len()+1 {self.sink.is_empty()}else{self.nodes[p.node-1].inputs[p.index].len()<4})
    }
    fn deliver(&mut self,route:&[Port],packet:Packet)->Result<(),Error> {
        for p in route {
            if p.node==self.nodes.len()+1 {if self.sink.is_empty() {self.validate_output(&packet)?;self.sink.push_back(packet.clone());}}
            else {let queue=&mut self.nodes[p.node-1].inputs[p.index];if queue.len()<4 {queue.push_back(packet.clone());}}
        }Ok(())
    }
    fn validate_output(&mut self,packet:&Packet)->Result<(),Error> {
        if packet.epoch!=self.epoch || packet.frames==0 || self.next_output.is_some_and(|expected|(packet.start_frame-expected).abs()>1) {return Err(Error::InvalidBlock);}
        self.next_output=Some(packet.start_frame+packet.frames as i64);Ok(())
    }
    pub fn push(&mut self,mut packet:Packet)->Result<Option<Packet>,Error> {
        if packet.epoch!=self.epoch || self.source_end {return Err(Error::InvalidBlock);}
        if self.next_output.is_none() {self.next_output=Some(packet.start_frame);}
        if self.fast {
            if !self.sink.is_empty() {return Ok(Some(packet));}
            for node in &mut self.nodes {
                if let Plugin::Streaming(plugin)=&mut node.plugin {
                    let data=Arc::make_mut(&mut packet.data);let range=packet.offset*2..(packet.offset+packet.frames)*2;
                    for (i,chunk) in data[range].chunks_mut(16384*2).enumerate() {plugin.process(chunk,packet.epoch,packet.start_frame+(i*16384) as i64)?;}
                }
            }self.validate_output(&packet)?;self.sink.push_back(packet);return Ok(None);
        }
        if !self.room(&self.source_routes) {return Ok(Some(packet));}
        let routes=self.source_routes.clone();self.deliver(&routes,packet)?;Ok(None)
    }
    pub fn finish(&mut self) {self.source_end=true;if self.fast {self.sink_ended=true;}else{for p in &self.source_routes {if p.node==self.nodes.len()+1 {self.sink_ended=true;}else{self.nodes[p.node-1].input_ends[p.index]=true;}}}}
    pub fn pump(&mut self)->Result<bool,Error> {
        if self.fast {return Ok(false);}
        let mut progress=false;
        for order in 0..self.order.len() {
            let id=self.order[order];
            for port in 0..self.routes[id].len() {
                if self.nodes[id].outputs[port].is_some() && self.room(&self.routes[id][port]) {
                    let packet=self.nodes[id].outputs[port].take().unwrap();let route=self.routes[id][port].clone();self.deliver(&route,packet)?;progress=true;
                }
            }
            if self.nodes[id].outputs.iter().all(Option::is_none) {
                progress|=self.nodes[id].process(self.epoch)?;
                if self.nodes[id].ended && !self.nodes[id].end_sent {
                    for route in &self.routes[id] {for p in route {if p.node==self.nodes.len()+1 {self.sink_ended=true;}else{self.nodes[p.node-1].input_ends[p.index]=true;}}}
                    self.nodes[id].end_sent=true;progress=true;
                }
            }
        }Ok(progress)
    }
    pub fn pop(&mut self)->Option<Packet> {self.sink.pop_front()}
    pub fn drained(&self)->bool {self.sink_ended && self.sink.is_empty()}
}
fn identity(a:&NodeConfig,b:&NodeConfig)->bool {a.id==b.id && a.path==b.path && a.instance_id==b.instance_id && a.node_id==b.node_id && a.interface==b.interface && a.config==b.config && a.parameters.keys().eq(b.parameters.keys())}
