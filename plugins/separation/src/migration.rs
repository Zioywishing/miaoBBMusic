//! One-way ownership transfer from the removed built-in module. All legacy
//! schema knowledge belongs to this plugin; the host supplies only raw paths.
use miaobb_plugin_sdk::tasks::Task;
use rusqlite::{Connection,OpenFlags};
use serde_json::{Value,json};
use std::{fs,path::{Path,PathBuf}};
fn err(error:impl std::fmt::Display)->String {error.to_string()}
fn write(path:&Path,value:&Value)->Result<(),String> {let temporary=path.with_extension("pending");let mut file=fs::File::create(&temporary).map_err(err)?;serde_json::to_writer(&mut file,value).map_err(err)?;file.sync_data().map_err(err)?;drop(file);fs::rename(temporary,path).map_err(err)}
fn database(root:&Path,name:&str,sql:&str)->Result<Vec<Value>,String> {
    let path=root.join(name);if !path.is_file() {return Ok(Vec::new());}
    let db=Connection::open_with_flags(path,OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(err)?;
    let mut statement=db.prepare(sql).map_err(err)?;let names=statement.column_names().into_iter().map(str::to_owned).collect::<Vec<_>>();
    let rows=statement.query_map([],|row|{let mut value=serde_json::Map::new();for (index,name) in names.iter().enumerate() {use rusqlite::types::ValueRef;let field=match row.get_ref(index)? {ValueRef::Null=>Value::Null,ValueRef::Integer(number)=>json!(number),ValueRef::Real(number)=>json!(number),ValueRef::Text(text)=>{let text=String::from_utf8_lossy(text);serde_json::from_str(&text).unwrap_or(json!(text))},ValueRef::Blob(_)=>Value::Null};value.insert(name.clone(),field);}Ok(Value::Object(value))}).map_err(err)?;
    rows.map(|row|row.map_err(err)).collect()
}
static MIGRATION:std::sync::Mutex<()>=std::sync::Mutex::new(());
pub(crate) fn execute(task:&Task<'_>)->Result<(),String> {
    let _guard=MIGRATION.lock().unwrap();let config=task.config()?;let data=PathBuf::from(config["dataDirectory"].as_str().ok_or("MISSING_DATA_DIRECTORY")?);let host=task.host()?;
    let environment=host.request("system.getEnvironment",json!({}))?;let source=PathBuf::from(environment["dataDirectory"].as_str().ok_or("MISSING_LEGACY_DIRECTORY")?).join("separation-v2");
    let target=data.join("legacy-v2");fs::create_dir_all(&data).map_err(err)?;let journal=data.join("migration.json");
    if journal.is_file() {let previous:Value=serde_json::from_reader(fs::File::open(&journal).map_err(err)?).map_err(err)?;if previous["state"]=="completed" {task.result(&previous)?;return Ok(());}}
    write(&journal,&json!({"schema":1,"state":"transferring","source":source,"target":target}))?;
    if source.exists() {
        if target.exists() {return Err("LEGACY_SOURCE_AND_DESTINATION_BOTH_EXIST".into());}
        if task.cancelled() {return Ok(());}
        // Same data directory/filesystem: directory rename preserves models,
        // checkpoints, SQLite WALs and artifacts without a full physical copy.
        fs::rename(&source,&target).map_err(err)?;
    }
    if !target.exists() {return Err("NO_LEGACY_DATA".into());}
    let inference=database(&target,"inference.sqlite","SELECT id,artifact_key,identity_json,state,checkpoint,generation,error FROM separation_tasks")?;
    let preparation=database(&target,"preparation.sqlite","SELECT id,identity_json,state,inference_task_id,error FROM preparation_v1")?;
    let policy=database(&target,"scheduler.sqlite","SELECT json FROM scheduler_policy_v1 WHERE id=1")?;
    let rules=database(&target,"scheduler.sqlite","SELECT id,enabled,json,admitted_revision FROM scheduler_rules_v1")?;
    let stored=host.request("app.getStoredState",json!({"key":"settings"}))?;
    let index=json!({"schema":1,"root":target,"inference":inference,"preparation":preparation,"policy":policy,"rules":rules,"settings":stored["value"],"checkpointCompatibility":"legacy-only","note":"旧任务检查点和产物保留原格式；新算法任务从原视频重新计算，不把旧检查点当作新流水线检查点。"});
    write(&data.join("legacy-index.json"),&index)?;
    let mut model_names=std::collections::BTreeMap::new();let model_index=target.join("models");
    if model_index.is_dir() {for entry in fs::read_dir(&model_index).map_err(err)? {let path=entry.map_err(err)?.path();if path.extension().and_then(|ext|ext.to_str())!=Some("json") {continue;}let value:Value=serde_json::from_reader(fs::File::open(&path).map_err(err)?).map_err(err)?;if let Some(model)=value.as_str() {if let Some(name)=Path::new(model).file_name().and_then(|name|name.to_str()) {model_names.insert(path.file_stem().unwrap().to_string_lossy().into_owned(),name.to_owned());}}}}
    write(&data.join("legacy-models.json"),&json!(model_names))?;
    if !data.join("automatic.json").exists() {
        let policy=index["policy"][0]["json"].clone();let rules=index["rules"].as_array().into_iter().flatten().map(|row| {
            let rule=&row["json"];let identity=&rule["identity"];let model=model_names.get(identity["model_hash"].as_str().unwrap_or(""));
            json!({"id":rule["id"],"revision":rule["revision"],"enabled":false,"legacyEnabled":rule["enabled"],"migrationReason":"需要确认新处理版本后启用","request":{"videoId":identity["video_id"],"partId":identity["part_id"],"quality":80,"model":model},"legacy":row})
        }).collect::<Vec<_>>();write(&data.join("automatic.json"),&json!({"schema":1,"policy":policy,"rules":rules}))?;
    }
    let result=json!({"schema":1,"state":"completed","source":source,"target":target,"index":"legacy-index.json","taskCount":index["inference"].as_array().unwrap().len(),"preparationCount":index["preparation"].as_array().unwrap().len(),"ruleCount":index["rules"].as_array().unwrap().len()});write(&journal,&result)?;task.result(&result)
}
