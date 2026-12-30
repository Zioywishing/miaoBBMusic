//! Only an owned continuation is queued. Cancellation closes the response
//! before UI delivery and no QuickJS object enters a worker.
use super::Program;
use crate::model::Result;
use tokio::sync::oneshot;
type Continuation = Box<dyn FnOnce(&Program) + Send>;

pub(crate) struct Decision(Continuation);
impl Decision {
    pub(crate) fn resolve(self, program: &Program) {
        (self.0)(program)
    }
}

pub(crate) struct Controller(Box<dyn Fn(Decision) -> bool + Send + Sync>);
impl Controller {
    pub(crate) fn new(send: impl Fn(Decision) -> bool + Send + Sync + 'static) -> Self {
        Self(Box::new(send))
    }

    pub(crate) async fn owner<T: Send + 'static>(
        &self,
        f: impl FnOnce(&Program) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let (reply, result) = oneshot::channel();
        if !(self.0)(Decision(Box::new(move |program| {
            if !reply.is_closed() {
                let _ = reply.send(f(program));
            }
        }))) {
            return Err("页面已关闭".into());
        }
        result.await.map_err(|_| "页面请求已取消".to_owned())?
    }
}
