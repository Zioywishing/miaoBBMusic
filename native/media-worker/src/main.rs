use std::io::{BufRead,Write};
use serde_json::{Value,json};
fn main() {
    let controller=miaobb_media_worker::Controller::new();
    let input=std::io::stdin();let output=std::io::stdout();let mut output=output.lock();
    for line in input.lock().lines() {
        let Ok(line)=line else {break;};
        let request:Value=match serde_json::from_str(&line) {Ok(v)=>v,Err(_)=>continue};
        let id=request["requestId"].clone();
        let result=controller.dispatch(request["method"].as_str().unwrap_or(""),request["payload"].clone());
        let response=match result {Ok(value)=>json!({"requestId":id,"result":value}),Err(error)=>json!({"requestId":id,"error":error})};
        if writeln!(output,"{response}").and_then(|_|output.flush()).is_err() {break;}
    }
}
