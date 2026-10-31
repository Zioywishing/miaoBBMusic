use serde::{Deserialize,Serialize};
pub use miaobb_plugin_host::audio_graph::{NodeConfig as NodeSelection,Edge as GraphEdge};
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(rename_all="camelCase")]
pub struct OpenRequest {
    pub video_url:String,pub audio_url:String,pub duration_ms:f64,
    #[serde(default)]pub position_ms:f64,#[serde(default)]pub autoplay:bool,
    #[serde(default)]pub nodes:Vec<NodeSelection>,
    #[serde(default)]pub graph_revision:u64,
    #[serde(default)]pub intent_revision:Option<u64>,
    #[serde(default)]pub seek_revision:Option<u64>,
    #[serde(default)]pub edges:Option<Vec<GraphEdge>>,
}
#[derive(Clone,Debug,Serialize)]
#[serde(rename_all="camelCase")]
pub struct Snapshot {
    pub epoch:u64,pub intent_revision:u64,pub seek_revision:u64,pub user_desired:String,pub graph_revision:u64,pub graph_state:String,pub state:String,pub desired:String,pub position_ms:f64,pub duration_ms:f64,
    pub volume:f64,pub rate:f64,pub error:Option<String>,pub rendered_frames:u64,pub dropped_frames:u64,
    pub audio_frames_submitted:u64,pub backend:String,
    pub video_width:u32,pub video_height:u32,
    pub waiting_reasons:Vec<String>,pub ready_ranges:[(i64,i64);2],pub diagnostics:Option<serde_json::Value>,pub buffering_count:u64,pub wait_reason:Option<String>,pub parameter_effective_from_ms:Option<f64>,
}
impl Default for Snapshot {
    fn default()->Self {Self {epoch:0,intent_revision:0,seek_revision:0,user_desired:"paused".into(),graph_revision:0,graph_state:"idle".into(),state:"idle".into(),desired:"paused".into(),position_ms:0.0,duration_ms:0.0,volume:1.0,rate:1.0,error:None,rendered_frames:0,dropped_frames:0,audio_frames_submitted:0,backend:"native".into(),video_width:0,video_height:0,waiting_reasons:Vec::new(),ready_ranges:[(0,0);2],diagnostics:None,buffering_count:0,wait_reason:None,parameter_effective_from_ms:None}}
}
