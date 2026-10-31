//! Candidate validation from manifest ports; no library/model is instantiated.
use crate::{Error,audio_graph::{NodeConfig,Edge}};
use miaobb_media_core::graph::{self,Node,Port,MediaKind};
use serde::{Deserialize,Serialize};
#[derive(Clone,Debug,Default,Deserialize,Serialize)]
#[serde(rename_all="camelCase")]
pub struct NamedPort {pub id:String,pub kind:String,#[serde(default)]pub dependencies:Option<Vec<usize>>,#[serde(default)]pub latency_us:Option<u64>}
#[derive(Clone,Debug,Default,Deserialize,Serialize)]
pub struct Ports {pub inputs:Vec<NamedPort>,pub outputs:Vec<NamedPort>}
pub fn media_kind(kind:&str)->Result<MediaKind,Error> {match kind {"audio"=>Ok(MediaKind::Audio),"video"=>Ok(MediaKind::Video),"metadata"=>Ok(MediaKind::Metadata),_=>Err(Error::InvalidDescriptor)}}
pub fn ports(config:&NodeConfig)->Result<Ports,Error> {
    if let Some(value)=config.config.get("nodePorts") {return serde_json::from_value(value.clone()).map_err(|e|Error::Load(e.to_string()));}
    if config.interface=="streaming-audio" {return Ok(Ports {inputs:vec![NamedPort {id:"input".into(),kind:"audio".into(),..NamedPort::default()}],outputs:vec![NamedPort {id:"output".into(),kind:"audio".into(),..NamedPort::default()}]});}
    Err(Error::Load(format!("MISSING_MANIFEST_PORTS:{}",config.instance_id)))
}
pub fn validate(configs:&[NodeConfig],edges:Option<&[Edge]>)->Result<(),Error> {
    let mut nodes=vec![Node {inputs:vec![],outputs:vec![MediaKind::Audio,MediaKind::Video]}];let mut ids=std::collections::HashSet::new();
    for config in configs {
        if config.instance_id.is_empty() || config.instance_id.starts_with('$') || !ids.insert(&config.instance_id) {return Err(Error::InvalidDescriptor);}
        let ports=ports(config)?;
        if ports.inputs.len()>32 || ports.outputs.len()>32 || ports.inputs.is_empty() || ports.outputs.is_empty() {return Err(Error::InvalidDescriptor);}
        if ports.outputs.iter().any(|output|output.dependencies.as_ref().is_some_and(|inputs|inputs.iter().any(|index|*index>=ports.inputs.len()))) {return Err(Error::InvalidDescriptor);}
        nodes.push(Node {inputs:ports.inputs.iter().map(|p|media_kind(&p.kind)).collect::<Result<_,_>>()?,outputs:ports.outputs.iter().map(|p|media_kind(&p.kind)).collect::<Result<_,_>>()?});
    }
    let audio=nodes.len();let video=audio+1;nodes.push(Node {inputs:vec![MediaKind::Audio],outputs:vec![]});nodes.push(Node {inputs:vec![MediaKind::Video],outputs:vec![]});
    let topology=if let Some(edges)=edges {
        let endpoint=|name:&str,index:usize|->Result<Port,Error> {Ok(match name {
            "$source"=>Port {node:0,index},"$audio"=>Port {node:0,index:0},"$video"=>Port {node:0,index:1},"$output"|"$audioOutput"=>Port {node:audio,index:0},"$videoOutput"=>Port {node:video,index:0},
            _=>Port {node:configs.iter().position(|n|n.instance_id==name).ok_or_else(||Error::Load(format!("UNKNOWN_GRAPH_INSTANCE:{name}")))?+1,index},
        })};
        let mut topology=edges.iter().map(|edge|Ok(graph::Edge {from:endpoint(&edge.from.node,edge.from.port)?,to:endpoint(&edge.to.node,edge.to.port)?})).collect::<Result<Vec<_>,Error>>()?;
        for (sink,kind,index) in [(audio,MediaKind::Audio,0),(video,MediaKind::Video,1)] {if !topology.iter().any(|edge|edge.to.node==sink) && !nodes[1..audio].iter().any(|node|node.outputs.contains(&kind)) {topology.push(graph::Edge {from:Port {node:0,index},to:Port {node:sink,index:0}});}}topology
    }else {
        let mut current=[Port {node:0,index:0},Port {node:0,index:1}];let mut topology=Vec::new();
        for (index,node) in nodes.iter().enumerate().take(audio).skip(1) {
            for (input,kind) in node.inputs.iter().enumerate() {let source=match kind {MediaKind::Audio=>current[0],MediaKind::Video=>current[1],_=>return Err(Error::InvalidDescriptor)};topology.push(graph::Edge {from:source,to:Port {node:index,index:input}});}
            for (k,kind) in [MediaKind::Audio,MediaKind::Video].iter().enumerate() {if let Some(port)=node.outputs.iter().position(|output|output==kind) {current[k]=Port {node:index,index:port};}}
        }
        topology.push(graph::Edge {from:current[0],to:Port {node:audio,index:0}});topology.push(graph::Edge {from:current[1],to:Port {node:video,index:0}});topology
    };
    graph::compile(&nodes,&topology,&[audio,video]).map_err(|error|Error::Load(format!("GRAPH:{error:?}")))?;Ok(())
}
