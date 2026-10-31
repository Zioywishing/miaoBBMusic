//! Cold control-plane RPC for native plugins. PCM/video never use this bridge.
use crate::{host::HostError,NativeHost};
use axum::{Router,routing::post,extract::{Path,State},http::{HeaderMap,StatusCode},Json};
use serde::Deserialize;
use serde_json::{Value,json};
use std::sync::{Arc,Weak};

#[derive(Clone)]
struct Context {host:Weak<NativeHost>,token:String}
#[derive(Deserialize)]
struct Request {method:String,#[serde(default)]payload:Value}
pub(crate) async fn start(host:&Arc<NativeHost>)->Result<Value,HostError> {
    let listener=tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST,0)).await.map_err(|e|HostError::Storage(e.to_string()))?;
    let address=listener.local_addr().map_err(|e|HostError::Storage(e.to_string()))?;
    let token=uuid::Uuid::new_v4().to_string();
    let context=Context {host:Arc::downgrade(host),token:token.clone()};
    let routes=Router::new().route("/rpc/{id}",post(request)).route("/native",post(native_request)).with_state(context);
    tokio::spawn(async move {let _=axum::serve(listener,routes).await;});
    Ok(json!({"url":format!("http://{address}/rpc"),"token":token,"controlUrl":format!("http://{address}/native")}))
}
async fn request(State(context):State<Context>,Path(id):Path<String>,headers:HeaderMap,Json(request):Json<Request>)->Result<Json<Value>,StatusCode> {
    if headers.get("authorization").and_then(|h|h.to_str().ok())!=Some(format!("Bearer {}",context.token).as_str()) {return Err(StatusCode::UNAUTHORIZED);}
    let host=context.host.upgrade().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let generation=headers.get("x-miaobb-execution").and_then(|value|value.to_str().ok()).and_then(|value|value.parse::<u64>().ok()).ok_or(StatusCode::BAD_REQUEST)?;
    let result=host.dispatch("plugins.call",json!({"id":id,"executionGeneration":generation,"method":request.method,"payload":request.payload})).await;
    Ok(Json(match result {Ok(value)=>json!({"result":value}),Err(error)=>json!({"error":{"code":"PLUGIN_RPC_FAILED","message":error.to_string()}})}))
}

async fn native_request(State(context):State<Context>,headers:HeaderMap,Json(request):Json<Request>)->Result<Json<Value>,StatusCode> {
    if headers.get("authorization").and_then(|header|header.to_str().ok())!=Some(format!("Bearer {}",context.token).as_str()) {return Err(StatusCode::UNAUTHORIZED);}
    let host=context.host.upgrade().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let generation=headers.get("x-miaobb-execution").and_then(|value|value.to_str().ok()).and_then(|value|value.parse::<u64>().ok()).ok_or(StatusCode::BAD_REQUEST)?;
    if generation!=host.execution_generation() {return Ok(Json(json!({"error":"EXECUTION_REPLACED"})));}
    let mut payload=request.payload;if !payload.is_object() {payload=json!({});}payload["_executionGeneration"]=json!(generation);
    let result=host.dispatch(&request.method,payload).await;
    Ok(Json(match result {Ok(result)=>json!({"result":result}),Err(error)=>json!({"error":error.to_string()})}))
}
