use super::*;
use serde::Deserialize;
pub(super) async fn load(
    host: &Host,
    params: &Value,
    account: Value,
    plan: &Value,
    ctl: &Controller,
) -> Result<Page> {
    let mut p = page("消息");
    let kind = s(&plan["active"]);
    let method = match kind {
        "at" => "messages.at",
        "like" => "messages.like",
        "system" => "messages.system",
        "reply" => "messages.reply",
        _ => return Err("无效的消息类型".into()),
    };
    let (data, counts) = tokio::join!(
        call(
            host,
            method,
            json!({"cursorId":params["cursorId"],"cursorTime":params["cursorTime"]})
        ),
        async {
            if params["unread"].is_object() {
                Ok(params["unread"].clone())
            } else if params["cursorId"].is_null() && params["_keepUnread"] != true {
                call(host, "messages.unread", json!({})).await
            } else {
                Ok(Value::Null)
            }
        },
    );
    let data = data?;
    let counts = counts.unwrap_or_default();
    for items in list(&data["items"]).chunks(BATCH) {
        let bindings: Vec<MessageBinding> = ctl.decide(MessageBinding::event(items)).await?;
        if bindings.len() != items.len() {
            return Err("无效的消息行绑定".into());
        }
        p.messages.extend(bindings);
    }
    let next:Option<String>=ctl.decide(json!({"op":"next","kind":"messages","p":{},"more":data["hasMore"]==true,
        "changed":data["cursorId"]!=params["cursorId"] || data["cursorTime"]!=params["cursorTime"]})).await?;
    if next.as_deref() == Some("cursor") {
        p.next = Some(Route::new(
            "messages",
            json!({"tab":kind,"cursorId":data["cursorId"],"cursorTime":data["cursorTime"]}),
        ));
    }
    p.extra = data;
    p.extra["unread"] = counts;
    p.extra["inboxUser"] = account["auth"]["user"]["id"].clone();
    Ok(p)
}

// Project capabilities only. Media identifiers and display text stay on their
// original row, in particular for full-width object ids and reply excerpts.
fn facts(item: &Value) -> Value {
    let t = &item["target"];
    let oid = s(&t["oidStr"]);
    let tag = |v: &Value| s(v).chars().take(16).collect::<String>();
    json!({"kind":tag(&item["kind"]),"target":(!t.is_null()).then(||tag(&t["kind"])),
           "extra":number(&item["extraActorsCount"]).to_string(),"hasActor":number(&item["actorMid"])>0,
           "video":!s(&t["bvid"]).is_empty(),"dynamic":!s(&t["dynamicId"]).is_empty(),
           "oid":number(&t["oidStr"])>0,"oidText":!oid.is_empty(),"longOid":oid.len()>=17,
           "aid":number(&t["aid"])>0,"parent":number(&t["rpid"])>0,"root":number(&t["rootRpid"])>0,
           "type":number(&t["replyType"]).to_string()})
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Link {
    Actor,
    None,
    Notice,
    Detail,
    Dynamic,
    Comments,
    Thread,
    Album,
    Like,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Control {
    action: Link,
    label: String,
    icon: String,
    selected_label: Option<String>,
    selected_icon: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MessageBinding {
    pub system: bool,
    pub title_fallback: String,
    pub summary: String,
    actor: Link,
    body: Link,
    cover: Link,
    controls: Vec<Control>,
    post: Option<String>,
    parent: bool,
    root: bool,
    include_oid: bool,
    include_type: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Surface {
    Cover,
    Body,
    Reply,
}

impl MessageBinding {
    pub(crate) fn event(items: &[Value]) -> Value {
        json!({"op":"messages","items":items.iter().map(facts).collect::<Vec<_>>()})
    }

    pub fn actor(&self, item: &Value) -> Action {
        self.bind(item, self.actor, Surface::Body)
    }
    pub fn body(&self, item: &Value) -> Action {
        self.bind(item, self.body, Surface::Body)
    }
    pub fn cover(&self, item: &Value) -> Action {
        self.bind(item, self.cover, Surface::Cover)
    }
    pub fn has_controls(&self) -> bool {
        !self.controls.is_empty()
    }
    // Read current reaction from the projected target. Optimism/rollback use
    // exactly the same row as the visible state and the next hit payload.
    pub fn controls<'a>(
        &'a self,
        item: &'a Value,
    ) -> impl Iterator<Item = (&'a str, &'a str, bool, Action)> + 'a {
        self.controls.iter().map(|c| {
            let active = matches!(c.action, Link::Like) && item["target"]["liked"] == true;
            let label = if active {
                c.selected_label.as_ref().unwrap_or(&c.label)
            } else {
                &c.label
            };
            let icon = if active {
                c.selected_icon.as_ref().unwrap_or(&c.icon)
            } else {
                &c.icon
            };
            (
                label.as_str(),
                icon.as_str(),
                active,
                self.bind(item, c.action, Surface::Reply),
            )
        })
    }
    fn bind(&self, item: &Value, link: Link, surface: Surface) -> Action {
        let t = &item["target"];
        let parent = number(&t["rpid"]);
        let root = if self.root {
            number(&t["rootRpid"])
        } else {
            parent
        };
        let kind = number(&t["replyType"]);
        let (name, mut params) = match link {
            Link::None => return Action::None,
            Link::Actor => return go("space", json!({"mid":number(&item["actorMid"])})),
            Link::Notice => {
                return Action::Run(
                    "ui.control",
                    json!({"kind":"messageNotice","value":"unsupported"}),
                );
            }
            Link::Like => {
                return Action::Run(
                    "comments.like",
                    json!({
                "replyType":kind,"oidStr":t["oidStr"],"aid":t["aid"],"videoId":t["bvid"],
                "root":root,"rpid":parent,"liked":t["liked"]!=true}),
                );
            }
            Link::Detail if surface == Surface::Cover => return detail(s(&t["bvid"])),
            Link::Detail => (
                "detail",
                json!({"videoId":t["bvid"],"tab":"comments","watchSide":"comments","watchMobile":"comments"}),
            ),
            Link::Dynamic => {
                let Some(field @ ("dynamicId" | "oidStr")) = self.post.as_deref() else {
                    return Action::None;
                };
                let mut params = json!({"dynamicId":s(&t[field])});
                if self.include_oid {
                    params["oidStr"] = t["oidStr"].clone();
                }
                if self.include_type {
                    params["replyType"] = if surface == Surface::Reply {
                        json!(kind)
                    } else {
                        t["replyType"].clone()
                    };
                }
                ("dynamic", params)
            }
            Link::Album => {
                return go(
                    "comments",
                    json!({"oidStr":t["oidStr"],"replyType":kind.max(11)}),
                );
            }
            Link::Comments => (
                "comments",
                json!({"oidStr":t["oidStr"],"replyType":if surface==Surface::Reply{json!(kind)}else{t["replyType"].clone()}}),
            ),
            Link::Thread => (
                "comments",
                json!({"replyType":kind,"oidStr":t["oidStr"],"aid":t["aid"]}),
            ),
        };
        match surface {
            Surface::Cover => {}
            Surface::Body => {
                if self.parent {
                    params["focusRpid"] = t["rpid"].clone();
                }
                if self.root {
                    params["focusRootRpid"] = t["rootRpid"].clone();
                }
            }
            Surface::Reply => {
                params["autoReply"] = json!(true);
                params["focusRpid"] = json!(parent);
                params["focusRootRpid"] = json!(root);
                for (key, field) in [("focusActor", "actorName"), ("focusExcerpt", "content")] {
                    let text = s(&item[field]);
                    if !text.is_empty() {
                        params[key] = json!(text)
                    }
                }
            }
        }
        go(name, params)
    }
}
