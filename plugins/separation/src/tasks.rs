//! Plugin-owned durable batch work. Host code does not interpret these records.
use crate::{inference::Model,processor::{Processor,Output}};
use miaobb_plugin_sdk::{abi::*,tasks::Task};
use serde::{Deserialize,Serialize};
use serde_json::{Value,json};
use std::{fs::{self,File,OpenOptions},io::{Seek,SeekFrom,Write},path::{Path,PathBuf}};
#[derive(Serialize,Deserialize)]
#[serde(rename_all="camelCase")]
struct Record {#[serde(default)]source_version:Option<String>,schema:u32,request:Value,source_identity:Value,model:String,model_identity:String,provider:String,model_offset:i64,output_frames:i64,state:String,error:Option<String>}
fn message(error:impl std::fmt::Display)->String {error.to_string()}
fn save(path:&Path,record:&Record)->Result<(),String> {
    let pending=path.with_extension("pending");let mut file=File::create(&pending).map_err(message)?;serde_json::to_writer(&mut file,record).map_err(message)?;file.flush().map_err(message)?;file.sync_data().map_err(message)?;drop(file);fs::rename(pending,path).map_err(message)
}
struct SourceLease {host:miaobb_plugin_sdk::Host,id:String}
impl Drop for SourceLease {fn drop(&mut self) {let _=self.host.request("media.releaseNative",json!({"sourceId":self.id}));}}
fn execute(task:&Task<'_>)->Result<(),String> {
    if task.kind()? != "batch" {return Err("UNKNOWN_TASK_KIND".into());}
    let id=task.id()?;if id.is_empty() || !id.bytes().all(|c|c.is_ascii_alphanumeric() || b"._-".contains(&c)) || id=="." || id==".." {return Err("INVALID_JOB_ID".into());}
    if task.cancelled() {return Ok(());}
    let config=task.config()?;let mut request=task.request()?;let data=PathBuf::from(config["dataDirectory"].as_str().ok_or("MISSING_DATA_DIRECTORY")?);let directory=data.join("jobs").join(id);fs::create_dir_all(&directory).map_err(message)?;let path=directory.join("state.json");let intent=directory.join("request.json");
    if request["videoId"].is_null() && intent.exists() {request=serde_json::from_reader(File::open(&intent).map_err(message)?).map_err(message)?;}
    if !intent.exists() {let pending=intent.with_extension("pending");let mut file=File::create(&pending).map_err(message)?;serde_json::to_writer(&mut file,&request).map_err(message)?;file.sync_data().map_err(message)?;drop(file);fs::rename(pending,&intent).map_err(message)?;}
    let _=fs::remove_file(directory.join("failure.json"));
    let previous=if path.exists() {Some(serde_json::from_reader::<_,Record>(File::open(&path).map_err(message)?).map_err(message)?)}else{None};
    if previous.as_ref().is_some_and(|record|record.schema!=1 || record.model_offset<0 || record.output_frames<0) {return Err("INCOMPATIBLE_JOB_DATA".into());}
    if let Some(record)=&previous {if record.state=="completed" {
        let expected=80+(record.output_frames as u64).checked_mul(8).ok_or("INVALID_OUTPUT_SIZE")?;
        for name in ["instrumental.wav","vocal.wav"] {if fs::metadata(directory.join(name)).map_err(message)?.len()<expected {return Err("COMPLETED_OUTPUT_MISSING".into());}}
        task.result(&json!({"directory":directory,"frames":record.output_frames,"state":"completed"}))?;return Ok(());
    }}
    let media=previous.as_ref().map_or(&request,|record|&record.request).clone();
    task.progress(&json!({"phase":"loading","positionMs":previous.as_ref().map_or(0,|record|record.output_frames)/48}))?;
    let host=task.host()?;let source=host.request("media.prepareNative",media.clone())?;
    let source_id=source["sourceId"].as_str().ok_or("MISSING_SOURCE_ID")?.to_owned();let lease=SourceLease {host,id:source_id};
    let mut cursor=task.audio_source(source["audioUrl"].as_str().ok_or("MISSING_AUDIO_URL")?,48000,2)?;
    let metadata=lease.host.request("media.getSourceIdentity",json!({"sourceId":lease.id}))?;
    let version=metadata["resources"].as_array().into_iter().flatten().find(|resource|resource["url"]==source["audioUrl"]).and_then(|resource|resource["identity"]["etag"].as_str()).map(str::to_owned);
    if previous.as_ref().is_some_and(|record|record.output_frames>0 && (record.source_version.is_none() || record.source_version!=version)) {return Err("CHECKPOINT_SOURCE_CHANGED_OR_UNVERIFIED: create a new task to restart; existing artifacts are preserved".into());}

    let identity=source.get("contentIdentity").cloned().ok_or("MISSING_SOURCE_IDENTITY")?;
    let model_name=previous.as_ref().map(|record|record.model.as_str()).or_else(||request["model"].as_str()).or_else(||config["settings"]["model"].as_str()).unwrap_or("UVR_MDXNET_KARA_2.onnx");
    if model_name.contains('/') || model_name.contains('\\') {return Err("INVALID_MODEL_NAME".into());}
    let model_name=model_name.to_owned();let assets=PathBuf::from(config["assetsDirectory"].as_str().ok_or("MISSING_ASSETS_DIRECTORY")?);let models=PathBuf::from(config["modelsDirectory"].as_str().ok_or("MISSING_MODELS_DIRECTORY")?);let cache=PathBuf::from(config["cacheDirectory"].as_str().ok_or("MISSING_CACHE_DIRECTORY")?);
    let model=Model::load(&if models.join(&model_name).is_file() {models.join(&model_name)}else{assets.join("models").join(&model_name)},&assets,&cache.join("gpu"))?;
    let mut record=previous.unwrap_or_else(||Record {source_version:version,schema:1,request:media,source_identity:identity.clone(),model:model_name,model_identity:model.identity.clone(),provider:model.provider.clone(),model_offset:0,output_frames:0,state:"queued".into(),error:None});
    if record.source_identity!=identity || record.model_identity!=model.identity || record.provider!=model.provider {return Err("CHECKPOINT_INPUT_OR_MODEL_CHANGED".into());}
    if record.state=="completed" {task.result(&json!({"directory":directory,"frames":record.output_frames,"state":"completed"}))?;return Ok(());}
    let mut processor=Processor::new(model,cache,false);processor.set_cache(record.request["cache"].as_bool().unwrap_or(true));let raw_start=processor.restore(record.model_offset);
    let mut files=[Wav::resume(&directory.join("instrumental.wav"),record.output_frames)?,Wav::resume(&directory.join("vocal.wav"),record.output_frames)?];
    if raw_start>0 {cursor.seek(raw_start*1_000_000/48000)?;}
    record.state="running".into();record.error=None;save(&path,&record)?;
    let run=(||->Result<(),String> {
        let mut eof=false;let deadline=crate::scheduler::remaining_budget(task);let running=std::time::Instant::now();
        while !task.cancelled() && deadline.is_none_or(|budget|running.elapsed().as_millis()<(budget as u128)) {
            if !eof {
                match cursor.next() {
                    Ok(Some(frame))=>{
                        let info=frame.info()?;let start=((info.pts as i128*info.time_base_num as i128*48000)/info.time_base_den as i128) as i64;let values=frame.samples()?;
                        let skip=(raw_start-start).max(0).min(info.frames as i64) as usize;if skip==info.frames as usize {continue;}
                        processor.append(&values[skip*2..],start+skip as i64)?;
                    },Ok(None)=>eof=true,Err(_) if task.cancelled()=>break,Err(error)=>return Err(error),
                }
            }
            let old=processor.offset();let mut write_error=None;
            processor.produce(eof,|output| {
                if task.cancelled() {return false;}
                if let Output::Frame {samples,pts,port,..}=output {
                    if let Err(error)=files[port as usize].append(pts,&samples) {write_error=Some(error);return false;}
                }true
            })?;
            if let Some(error)=write_error {return Err(error);}
            if task.cancelled() {break;}
            if processor.offset()!=old || eof {
                if let Some(version)=&record.source_version {let current=lease.host.request("media.getSourceIdentity",json!({"sourceId":lease.id}))?;let current=current["resources"].as_array().into_iter().flatten().find(|resource|resource["url"]==source["audioUrl"]).and_then(|resource|resource["identity"]["etag"].as_str());if current!=Some(version.as_str()) {return Err("CHECKPOINT_SOURCE_CHANGED_OR_UNVERIFIED".into());}}
                if files[0].frames!=files[1].frames {return Err("UNPAIRED_TASK_OUTPUT".into());}
                for file in &mut files {file.checkpoint()?;}
                record.model_offset=processor.offset();record.output_frames=files[0].frames;save(&path,&record)?;
                task.progress(&json!({"phase":"processing","positionMs":record.output_frames as f64/48.0,"durationMs":source["durationMs"]}))?;
            }
            if eof {record.state="completed".into();save(&path,&record)?;task.result(&json!({"directory":directory,"instrumental":directory.join("instrumental.wav"),"vocal":directory.join("vocal.wav"),"frames":record.output_frames,"state":"completed"}))?;return Ok(());}
        }
        record.state="paused".into();save(&path,&record)?;task.result(&json!({"state":"paused","positionMs":record.output_frames as f64/48.0}))?;Ok(())
    })();
    drop(cursor);drop(lease);
    if let Err(error)=&run {record.state="failed".into();record.error=Some(error.clone());let _=save(&path,&record);}run
}
struct Wav {file:File,frames:i64}
impl Wav {
    fn resume(path:&Path,frames:i64)->Result<Self,String> {
        if frames<0 || frames>0 && !path.is_file() {return Err("CHECKPOINT_OUTPUT_MISSING".into());}
        let file=OpenOptions::new().create(true).truncate(false).read(true).write(true).open(path).map_err(message)?;let bytes=80u64.checked_add((frames as u64).checked_mul(8).ok_or("OUTPUT_TOO_LARGE")?).ok_or("OUTPUT_TOO_LARGE")?;
        if frames>0 && file.metadata().map_err(message)?.len()<bytes {return Err("CHECKPOINT_OUTPUT_TRUNCATED".into());}
        file.set_len(bytes).map_err(message)?;let mut writer=Self {file,frames};writer.header()?;writer.file.seek(SeekFrom::Start(bytes)).map_err(message)?;Ok(writer)
    }
    fn append(&mut self,pts:i64,samples:&[f32])->Result<(),String> {
        if pts!=self.frames || !samples.len().is_multiple_of(2) {return Err("NONCONTIGUOUS_TASK_OUTPUT".into());}
        #[cfg(target_endian="little")]self.file.write_all(unsafe {std::slice::from_raw_parts(samples.as_ptr().cast::<u8>(),std::mem::size_of_val(samples))}).map_err(message)?;
        #[cfg(not(target_endian="little"))]for sample in samples {self.file.write_all(&sample.to_le_bytes()).map_err(message)?;}
        self.frames+=samples.len() as i64/2;Ok(())
    }
    fn header(&mut self)->Result<(),String> {
        let data=self.frames as u64*8;let mut header=Vec::with_capacity(80);header.extend(b"RF64");header.extend(u32::MAX.to_le_bytes());header.extend(b"WAVEds64");header.extend(28u32.to_le_bytes());header.extend((data+72).to_le_bytes());header.extend(data.to_le_bytes());header.extend((self.frames as u64).to_le_bytes());header.extend(0u32.to_le_bytes());header.extend(b"fmt ");header.extend(16u32.to_le_bytes());header.extend(3u16.to_le_bytes());header.extend(2u16.to_le_bytes());header.extend(48000u32.to_le_bytes());header.extend(384000u32.to_le_bytes());header.extend(8u16.to_le_bytes());header.extend(32u16.to_le_bytes());header.extend(b"data");header.extend(u32::MAX.to_le_bytes());self.file.seek(SeekFrom::Start(0)).map_err(message)?;self.file.write_all(&header).map_err(message)
    }
    fn checkpoint(&mut self)->Result<(),String> {let end=80+self.frames as u64*8;self.header()?;self.file.flush().map_err(message)?;self.file.sync_data().map_err(message)?;self.file.seek(SeekFrom::Start(end)).map_err(message)?;Ok(())}
}
unsafe extern "C" fn entry(context:*const TaskContext)->i32 {
    let Ok(task)=(unsafe {Task::from_raw(context)}) else {return INVALID_ARGUMENT;};
    let started=std::time::Instant::now();
    let result=match task.kind() {Ok("migrate")=>crate::migration::execute(&task),Ok("schedule")=>crate::scheduler::execute(&task),_=>execute(&task)};
    if task.kind().is_ok_and(|kind|kind=="batch") {crate::scheduler::record_usage(&task,started.elapsed().as_millis() as u64);}
    match result {Ok(())=>OK,Err(error)=>{crate::set_error(&error);
        if let (Ok(config),Ok(id))=(task.config(),task.id()) {if !id.is_empty() && id!="." && id!=".." && id.bytes().all(|c|c.is_ascii_alphanumeric() || b"._-".contains(&c)) {if let Some(data)=config["dataDirectory"].as_str() {let path=Path::new(data).join("jobs").join(id).join("failure.json");let value=json!({"state":if task.cancelled() {"paused"}else{"failed"},"error":if task.cancelled() {Value::Null}else{json!(error)}});let _=fs::write(path,value.to_string());}}}
        let _=task.result(&json!({"error":error}));if task.cancelled() {OK}else{INTERNAL_ERROR}
    }}
}
struct Descriptor(TaskApi);unsafe impl Sync for Descriptor {}
static API:Descriptor=Descriptor(TaskApi {abi_version:ABI_VERSION,struct_size:std::mem::size_of::<TaskApi>() as u32,execute:entry});
#[unsafe(no_mangle)]pub extern "C" fn miaobb_task_v1()->*const TaskApi {&API.0}
