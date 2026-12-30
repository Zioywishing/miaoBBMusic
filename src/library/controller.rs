use super::*;
use crate::bindings::Controller;
use serde::de::DeserializeOwned;
impl Controller {
    pub(super) async fn login<T: DeserializeOwned + Send + 'static>(
        &self,
        event: Value,
    ) -> Result<T> {
        self.owner(move |vm| vm.login(&event).map_err(|e| e.to_string()))
            .await
    }
    pub(super) async fn preference_page<T: DeserializeOwned + Send + 'static>(
        &self,
        event: Value,
    ) -> Result<T> {
        self.owner(move |vm| vm.preference_page(&event).map_err(|e| e.to_string()))
            .await
    }
    pub(super) async fn decide<T: DeserializeOwned + Send + 'static>(
        &self,
        event: Value,
    ) -> Result<T> {
        self.owner(move |vm| decide(vm, event)).await
    }
}

pub(super) fn decide<T: DeserializeOwned>(vm: &Program, event: Value) -> Result<T> {
    vm.library(&event).map_err(|error| error.to_string())
}

// Whitelist scalar columns. Keep integer identity in the native DTO, including
// cursor type. Only projected decimals are used for comparisons in the VM.
pub(super) fn project(input: &Value, keys: &[&str]) -> Value {
    let mut out = serde_json::Map::new();
    for &key in keys {
        if let Some(v) = input.get(key) {
            let val = match v {
                Value::String(_) | Value::Bool(_) | Value::Null => v.clone(),
                Value::Number(n) => Value::String(n.to_string()),
                _ => continue,
            };
            out.insert(key.to_owned(), val);
        }
    }
    Value::Object(out)
}

pub(super) fn params(p: &Value) -> Value {
    project(
        p,
        &[
            "tab",
            "pick",
            "folderId",
            "srcFolderId",
            "readOnly",
            "subscribed",
            "_keepFolders",
            "keyword",
            "query",
            "business",
            "page",
            "pending",
            "filter",
            "followType",
            "followStatus",
            "timelineType",
            "date",
            "order",
            "localSort",
        ],
    )
}

pub(super) const BATCH: usize = 64;

#[cfg(test)]
pub(super) fn fixture_controller() -> Controller {
    // Only used by current-thread fixture tests. Each test thread owns its VM.
    thread_local! {
        static VM: Program = crate::script::Script::new().unwrap().program();
    }
    Controller::new(|decision| {
        VM.with(|vm| decision.resolve(vm));
        true
    })
}
