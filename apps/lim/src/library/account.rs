use super::*;
use miaobb_native_host::NativeHost;
use std::sync::{Arc, Mutex, Weak};
use tokio::sync::Mutex as AsyncMutex;

const POLL_MS: u64 = 2000;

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
type Login = Arc<AsyncMutex<LoginStatus>>;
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

async fn start(host: &Host) -> Result<LoginStatus> {
    let result = call(host, "auth.startQrLogin", json!({})).await?;
    Ok(LoginStatus::Waiting(Ticket {
        image: s(&result["qrResourceId"]).into(),
        expires: number(&result["expiresAtMs"]),
        next_poll: now_ms() + POLL_MS,
    }))
}

async fn poll(host: &Host, state: &mut LoginStatus) -> Result<Value> {
    let auth = call(host, "auth.pollQrLogin", json!({})).await?;
    match s(&auth["status"]) {
        "authenticated" => *state = LoginStatus::Idle,
        "expired" => *state = LoginStatus::Expired,
        _ => {
            if let LoginStatus::Waiting(ticket) = state {
                ticket.next_poll = now_ms() + POLL_MS;
            }
        }
    }
    Ok(auth)
}

pub(super) async fn change(host: &Host, method: &str) -> Result<String> {
    let login = login(host);
    let mut state = login.lock().await;
    match method {
        "auth.logout" => {
            call(host, method, json!({})).await?;
            *state = LoginStatus::Idle;
            Ok("已退出登录".into())
        }
        "auth.pollQrLogin" => {
            let auth = poll(host, &mut state).await?;
            Ok(match s(&auth["status"]) {
                "authenticated" => "登录成功",
                "expired" => "二维码已过期",
                _ => "等待手机确认",
            }
            .into())
        }
        _ => {
            *state = start(host).await?;
            Ok("二维码已生成".into())
        }
    }
}

pub(super) fn account_row(auth: &Value) -> Block {
    let user = &auth["user"];
    if auth["status"] != "authenticated" {
        return row(
            "登录 B 站",
            "同步收藏、稍后再看和云端历史",
            "",
            go("login", Value::Null),
            vec![],
        );
    }
    let action = if number(&user["id"]) > 0 {
        go("space", json!({"mid": number(&user["id"])}))
    } else {
        Action::None
    };
    row(
        s(&user["name"]),
        format!("UID {}", s(&user["id"])),
        s(&user["avatarResourceId"]),
        action,
        vec![Button::new(
            "退出登录",
            confirm("确定要退出当前账号吗？", "auth.logout", json!({})),
        )],
    )
}

fn signed_in(auth: &Value) -> Page {
    let mut p = page("我的账号");
    p.extra = json!({"auth":auth});
    p.blocks.push(account_row(auth));
    p.blocks.push(Block::Buttons(vec![
        Button::new("我的收藏", go("favorites", Value::Null)),
        Button::new("云端历史", go("history", json!({"tab":"cloud"}))),
        Button::new("稍后再看", go("later", Value::Null)),
        Button::new("我的消息", go("messages", Value::Null)),
    ]));
    p
}

pub(super) async fn load(host: &Host) -> Result<Page> {
    let login = login(host);
    let mut state = login.lock().await;
    let core = snapshot(host).await?;
    // During renewal the previous local user remains available until the
    // new QR is approved. Its snapshot must not short-circuit the QR poll.
    let renewing = core["auth"]["status"] == "authenticated" && host.session_rejection().is_some();
    if core["auth"]["status"] == "authenticated" && !renewing {
        *state = LoginStatus::Idle;
        return Ok(signed_in(&core["auth"]));
    }
    let mut p = page("登录");
    let mut error = None;
    match &*state {
        LoginStatus::Idle => match start(host).await {
            Ok(waiting) => *state = waiting,
            Err(_) => error = Some("登录二维码生成失败，请检查网络后重试。"),
        },
        LoginStatus::Waiting(ticket)
            if ticket.expires <= now_ms() || (!renewing && core["auth"]["status"] != "waiting") =>
        {
            *state = LoginStatus::Expired;
        }
        LoginStatus::Waiting(ticket) if ticket.next_poll <= now_ms() => {
            match poll(host, &mut state).await {
                Ok(auth) if auth["status"] == "authenticated" => {
                    // The user may have left the QR page while a ticket was pending.
                    // Returning can complete it on the first load of a fresh screen.
                    let mut page = signed_in(&auth);
                    page.extra["qrCompleted"] = true.into();
                    return Ok(page);
                }
                Err(_) => error = Some("暂时无法刷新登录状态，请检查网络后重试。"),
                _ => {}
            }
        }
        _ => {}
    }
    let mut actions = vec![];
    p.blocks
        .push(Block::Text("使用哔哩哔哩 App 扫码登录".into()));
    if let LoginStatus::Waiting(ticket) = &*state {
        p.extra = json!({"auth":{"status":"waiting","user":null},"expiresAtMs":ticket.expires});
        p.blocks.push(Block::Qr(ticket.image.clone()));
        p.refresh_ms = Some(POLL_MS);
        actions.push(Button::new(
            "刷新状态",
            Action::Run("auth.pollQrLogin", json!({})),
        ));
    } else {
        let expired = matches!(&*state, LoginStatus::Expired);
        if expired {
            error = Some("登录二维码已过期，请重新获取。");
        }
        p.extra =
            json!({"auth":{"status":if expired { "expired" } else { "anonymous" },"user":null}});
        actions.push(
            Button::new(
                if expired {
                    "重新获取二维码"
                } else {
                    "获取二维码"
                },
                Action::Run("auth.startQrLogin", json!({})),
            )
            .active(true),
        );
    }
    if let Some(message) = error {
        p.extra["error"] = json!(message);
        p.blocks.push(Block::Text(message.into()));
    }
    actions.push(Button::new("稍后登录", replace("search", Value::Null)));
    p.blocks.push(Block::Buttons(actions));
    Ok(p)
}

#[cfg(test)]
pub(super) async fn set_deadlines(host: &Host, expired: bool) {
    if let LoginStatus::Waiting(ticket) = &mut *login(host).lock().await {
        ticket.next_poll = 0;
        if expired {
            ticket.expires = 0;
        }
    } else {
        panic!("Expected pending login");
    }
}
