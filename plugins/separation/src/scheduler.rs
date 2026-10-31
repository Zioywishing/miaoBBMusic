//! Plugin policy and durable rule admission. The host only runs generic tasks.
use miaobb_plugin_sdk::tasks::Task;
use serde_json::{Value,json};
use std::{fs,path::{Path,PathBuf},sync::Mutex,time::{SystemTime,UNIX_EPOCH}};
static LOCK:Mutex<()>=Mutex::new(());
fn err(error:impl std::fmt::Display)->String {error.to_string()}
fn read(path:&Path)->Option<Value> {serde_json::from_reader(fs::File::open(path).ok()?).ok()}
fn write(path:&Path,value:&Value)->Result<(),String> {let temp=path.with_extension("pending");let mut file=fs::File::create(&temp).map_err(err)?;serde_json::to_writer(&mut file,value).map_err(err)?;file.sync_data().map_err(err)?;drop(file);fs::rename(temp,path).map_err(err)}
fn data(task:&Task<'_>)->Result<PathBuf,String> {let config=task.config()?;Ok(PathBuf::from(config["dataDirectory"].as_str().ok_or("MISSING_DATA_DIRECTORY")?))}
fn day()->u64 {SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()/86400}
pub(crate) fn record_usage(task:&Task<'_>,elapsed:u64) {
    let Ok(data)=data(task) else {return;};let _guard=LOCK.lock().unwrap();let path=data.join("automatic-usage.json");let previous=read(&path).unwrap_or(Value::Null);let spent=if previous["day"]==day() {previous["spentMs"].as_u64().unwrap_or(0)}else{0};let _=write(&path,&json!({"day":day(),"spentMs":spent.saturating_add(elapsed)}));
}
pub(crate) fn remaining_budget(task:&Task<'_>)->Option<u64> {
    if !task.id().ok()?.starts_with("auto-") {return None;}let data=data(task).ok()?;let config=read(&data.join("automatic.json"))?;let budget=config["policy"]["dailyBudgetSeconds"].as_u64()?.checked_mul(1000)?;if budget==0 {return None;}let usage=read(&data.join("automatic-usage.json")).unwrap_or(Value::Null);let spent=if usage["day"]==day() {usage["spentMs"].as_u64().unwrap_or(0)}else{0};Some(budget.saturating_sub(spent))
}
pub(crate) fn execute(task:&Task<'_>)->Result<(),String> {
    let data=data(task)?;let Some(config)=read(&data.join("automatic.json")) else {return Ok(());};
    let policy=&config["policy"];if policy["enabled"]!=true || task.cancelled() {return Ok(());}
    let host=task.host()?;let environment=host.request("system.getEnvironment",json!({}))?;let conditions=&environment["conditions"];
    let blocked=policy["chargingOnly"]==true && conditions["charging"]!=true || policy["wifiOnly"]==true && conditions["unmetered"]!=true || policy["idleOnly"]==true && conditions["idle"]!=true;
    let jobs=host.request("plugin.tasks.list",json!({}))?;let active=jobs["items"].as_array().into_iter().flatten().filter(|job|job["kind"]=="batch" && matches!(job["state"].as_str(),Some("running"|"queued"|"cancelling"))).collect::<Vec<_>>();
    let usage=read(&data.join("automatic-usage.json")).unwrap_or(Value::Null);let budget=policy["dailyBudgetSeconds"].as_u64().unwrap_or(0)*1000;let exhausted=budget>0 && usage["day"]==day() && usage["spentMs"].as_u64().unwrap_or(0)>=budget;
    if blocked || exhausted {
        for job in active {if job["jobId"].as_str().is_some_and(|id|id.starts_with("auto-")) {host.request("plugin.tasks.cancel",json!({"jobId":job["jobId"]}))?;}}
        task.result(&json!({"state":"waiting","reason":if exhausted {"dailyBudget"}else{"conditions"}}))?;return Ok(());
    }
    let parallel=policy["parallel"].as_u64().unwrap_or(1).clamp(1,4) as usize;if active.len()>=parallel {return Ok(());}
    let mut slots=parallel-active.len();
    for rule in config["rules"].as_array().into_iter().flatten() {
        if slots==0 || task.cancelled() {break;}if rule["enabled"]!=true {continue;}
        let id=rule["id"].as_str().ok_or("INVALID_RULE_ID")?;if id.is_empty() || id.len()>64 || !id.bytes().all(|byte|byte.is_ascii_alphanumeric() || b"._-".contains(&byte)) {return Err("INVALID_RULE_ID".into());}
        let job_id=format!("auto-{id}-{}",rule["revision"].as_u64().unwrap_or(1));let directory=data.join("jobs").join(&job_id);
        if active.iter().any(|job|job["jobId"]==job_id) {continue;}
        if let Some(record)=read(&directory.join("state.json")) {if record["state"]=="completed" || record["state"]=="failed" {continue;}}
        if directory.join("failure.json").is_file() {continue;}
        host.request("plugin.tasks.start",json!({"kind":"batch","jobId":job_id,"parameters":rule["request"]}))?;slots-=1;
    }
    task.result(&json!({"state":"admitted","remainingSlots":slots}))
}
