use super::*;
use miaobb_native_host::NativeHost;
use std::sync::{Arc, Mutex, Weak};
use tokio::sync::Mutex as AsyncMutex;

// The native source owns the login key. Only keep the loopback image URL until
// expiry. Serializing changes and polls avoids authenticating a superseded QR.
struct Ticket {
    image: String,
    expires: u64,
    next_poll: u64,
}
#[derive(Default)]
enum LoginStatus {
    #[default]
    Idle,
    Waiting(Ticket),
    Expired,
}
#[derive(Default)]
struct Session {
    generation: u64,
    ticket: LoginStatus,
}

impl Session {
    fn replace(&mut self, ticket: LoginStatus) {
        self.generation = self.generation.wrapping_add(1);
        self.ticket = ticket;
    }

    fn input(&self, command: &str, auth: &Value, rejected: bool, payload: &Value) -> Value {
        let (ticket, expires, next) = match &self.ticket {
            LoginStatus::Waiting(t) => ("waiting", t.expires, t.next_poll),
            LoginStatus::Expired => ("expired", 0, 0),
            LoginStatus::Idle => ("idle", 0, 0),
        };
        let stale = payload
            .get("loginGeneration")
            .is_some_and(|v| number(v) != self.generation);
        json!({"op":"login","command":command,"ticket":ticket,"expires":expires.to_string(),"next":next.to_string(),
            "now":now_ms().to_string(),"status":s(&auth["status"]),"rejected":rejected,"stale":stale})
    }
}

type Login = Arc<AsyncMutex<Session>>;
static LOGINS: Mutex<Vec<(Weak<NativeHost>, Login)>> = Mutex::new(Vec::new());

fn login(host: &Host) -> Login {
    let weak = Arc::downgrade(host);
    let mut logins = LOGINS.lock().unwrap_or_else(|e| e.into_inner());
    logins.retain(|(key, _)| key.strong_count() > 0);
    if let Some((_, login)) = logins.iter().find(|(key, _)| key.ptr_eq(&weak)) {
        return login.clone();
    }
    let login = Login::default();
    logins.push((weak, login.clone()));
    login
}

pub(super) async fn snapshot_with_generation(host: &Host) -> Result<(Value, u64)> {
    let login = login(host);
    let session = login.lock().await;
    Ok((snapshot(host).await?, session.generation))
}

// Keep the lock across both the request and its result. Neither the owner
// continuation nor rendering acquires this lock. A cancelled reader drops it.
async fn resolve(
    host: &Host,
    ctl: &Controller,
    session: &mut Session,
    command: &str,
    payload: &Value,
    auth: &mut Value,
) -> Result<Value> {
    let event = session.input(command, auth, host.session_rejection().is_some(), payload);
    let mut plan: Value = ctl.login(event).await?;
    if let Some(effect) = plan["effect"].as_str() {
        let method = match effect {
            "start" => "auth.startQrLogin",
            "poll" => "auth.pollQrLogin",
            "logout" => "auth.logout",
            "reject" => return Err(s(&plan["error"]).to_owned()),
            _ => return Err("登录操作无效".into()),
        };
        let result = call(host, method, json!({})).await;
        // Persist successful native changes before the next suspension point.
        // A later screen can retrieve the ticket even if this read was aborted.
        if let Ok(value) = &result {
            match effect {
                "start" => session.replace(LoginStatus::Waiting(Ticket {
                    image: s(&value["qrResourceId"]).into(),
                    expires: number(&value["expiresAtMs"]),
                    next_poll: now_ms().saturating_add(number(&plan["refresh"])),
                })),
                "logout" => session.replace(LoginStatus::Idle),
                "poll" => *auth = value.clone(),
                _ => unreachable!(),
            }
        }
        let status = result.as_ref().map(|v| s(&v["status"])).unwrap_or_default();
        let completed:Value=ctl.login(json!({"op":"loginResult","effect":effect,"failed":result.is_err(),"status":status})).await?;
        if result.is_err() && command != "load" {
            return Err(s(&completed["error"]).into());
        }
        if effect == "poll"
            && let LoginStatus::Waiting(ticket) = &mut session.ticket
        {
            ticket.next_poll = now_ms().saturating_add(number(&completed["refresh"]));
        }
        plan = completed;
    }
    match s(&plan["view"]) {
        "signed" if !matches!(session.ticket, LoginStatus::Idle) => {
            session.replace(LoginStatus::Idle)
        }
        "expired" if !matches!(session.ticket, LoginStatus::Expired) => {
            session.replace(LoginStatus::Expired)
        }
        _ => {}
    }
    Ok(plan)
}

pub(super) async fn change(
    host: &Host,
    method: &str,
    payload: &Value,
    ctl: &Controller,
) -> Result<String> {
    let login = login(host);
    let mut session = login.lock().await;
    let mut auth = Value::Null;
    let plan = resolve(host, ctl, &mut session, method, payload, &mut auth).await?;
    plan["message"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "登录结果无效".to_owned())
}

pub(super) async fn load(host: &Host, ctl: &Controller) -> Result<Page> {
    let login = login(host);
    let mut session = login.lock().await;
    let mut auth = snapshot(host).await?["auth"].take();
    let plan = resolve(host, ctl, &mut session, "load", &Value::Null, &mut auth).await?;
    let status = s(&plan["view"]);
    let mut p = Page::default();
    p.account.generation = Some(session.generation);
    if status == "signed" {
        p.extra = json!({"auth":auth});
        if plan["completed"] == true {
            p.extra["qrCompleted"] = json!(true);
        }
        return Ok(p);
    }
    p.extra = json!({"auth":{"status":status,"user":null}});
    match status {
        "waiting" => {
            let LoginStatus::Waiting(ticket) = &session.ticket else {
                return Err("二维码状态已变化，请重试。".into());
            };
            p.extra["expiresAtMs"] = json!(ticket.expires);
            p.account.qr = Some(ticket.image.clone());
            p.refresh_ms = plan["refresh"].as_u64();
        }
        "anonymous" | "expired" => {}
        _ => return Err("登录状态无效".into()),
    }
    if let Some(error) = plan["error"].as_str() {
        p.extra["error"] = json!(error);
    }
    Ok(p)
}

#[cfg(test)]
pub(super) async fn set_deadlines(host: &Host, expired: bool) {
    if let LoginStatus::Waiting(ticket) = &mut login(host).lock().await.ticket {
        ticket.next_poll = 0;
        if expired {
            ticket.expires = 0;
        }
    } else {
        panic!("Expected pending login");
    }
}
