//! Cold authenticated control RPC. Raw frames never pass through this server.
use crate::Controller;
use axum::{Router,Json,extract::State,http::{HeaderMap,StatusCode},routing::post};
use serde::Deserialize;
use serde_json::{Value,json};
use std::sync::{Arc,Weak};
#[derive(Clone)]struct Context {controller:Weak<Controller>,token:String}
#[derive(Deserialize)]struct Request {method:String,#[serde(default)]payload:Value}
pub fn start(controller:&Arc<Controller>)->Result<(Value,tokio::sync::oneshot::Sender<()>),String> {
    let listener=std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST,0)).map_err(|e|e.to_string())?;listener.set_nonblocking(true).map_err(|e|e.to_string())?;
    let address=listener.local_addr().map_err(|e|e.to_string())?;let token=uuid::Uuid::new_v4().to_string();let context=Context {controller:Arc::downgrade(controller),token:token.clone()};let (stop,closed)=tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let runtime=tokio::runtime::Builder::new_current_thread().max_blocking_threads(8).enable_all().build().expect("media control runtime");
        runtime.block_on(async move {if let Ok(listener)=tokio::net::TcpListener::from_std(listener) {let routes=Router::new().route("/rpc",post(request)).with_state(context);let _=axum::serve(listener,routes).with_graceful_shutdown(async {let _=closed.await;}).await;}});
    });Ok((json!({"url":format!("http://{address}/rpc"),"token":token}),stop))
}
async fn request(State(context):State<Context>,headers:HeaderMap,Json(request):Json<Request>)->Result<Json<Value>,StatusCode> {
    if headers.get("authorization").and_then(|header|header.to_str().ok())!=Some(format!("Bearer {}",context.token).as_str()) {return Err(StatusCode::UNAUTHORIZED);}
    let controller=context.controller.upgrade().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let result=if request.method=="nativePlayer.snapshot" || request.method.starts_with("nativeTasks.") {controller.dispatch(&request.method,request.payload)}else{tokio::task::spawn_blocking(move ||controller.dispatch(&request.method,request.payload)).await.map_err(|_|StatusCode::INTERNAL_SERVER_ERROR)?};
    Ok(Json(match result {Ok(result)=>json!({"result":result}),Err(error)=>json!({"error":error})}))
}
