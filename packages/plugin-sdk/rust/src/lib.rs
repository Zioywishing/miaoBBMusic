//! Native plugin control-plane SDK. Call from initialization/background work,
//! never a real-time processing callback. It has no application source imports.
pub use miaobb_plugin_contracts as abi;
pub mod tasks;
use serde_json::{Value,json};

pub struct Host {client:reqwest::blocking::Client,url:String,token:String,generation:u64}
impl Host {
    pub fn from_config(config:&str)->Result<Self,String> {
        let config:Value=serde_json::from_str(config).map_err(|e|e.to_string())?;
        let bridge=&config["hostBridge"];
        let base=bridge["url"].as_str().ok_or("HOST_BRIDGE_UNAVAILABLE")?;
        let id=config["pluginId"].as_str().ok_or("PLUGIN_ID_UNAVAILABLE")?;
        let token=bridge["token"].as_str().ok_or("HOST_BRIDGE_UNAVAILABLE")?.to_owned();
        let client=reqwest::blocking::Client::builder().timeout(std::time::Duration::from_secs(30)).build().map_err(|e|e.to_string())?;
        Ok(Self {client,url:format!("{base}/{id}"),token,generation:bridge["executionGeneration"].as_u64().ok_or("EXECUTION_CONTEXT_UNAVAILABLE")?})
    }
    pub fn request(&self,method:&str,payload:Value)->Result<Value,String> {
        let response=self.client.post(&self.url).bearer_auth(&self.token).header("x-miaobb-execution",self.generation).json(&json!({"method":method,"payload":payload})).send().and_then(|r|r.error_for_status()).map_err(|e|e.to_string())?;
        let response:Value=response.json().map_err(|e|e.to_string())?;
        if !response["error"].is_null() {return Err(response["error"]["message"].as_str().unwrap_or("PLUGIN_RPC_FAILED").to_owned());}
        Ok(response["result"].clone())
    }
}
