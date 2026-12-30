use super::*;

use crate::bindings::Program;

pub(crate) fn id(value: &Value) -> String {
    match num(value) {
        0 => String::new(),
        n => n.to_string(),
    }
}

pub(crate) fn discussion_input(route: &Route, extra: &Value) -> Value {
    let p = &route.params;
    let article = &extra["article"];
    let detail = &extra["detail"];
    let comments = &extra["comments"];
    let video = if detail.is_object() {
        &detail["bvid"]
    } else {
        &p["videoId"]
    };
    let number = |v: &Value| u32::try_from(num(v)).unwrap_or_default();
    json!({
        "route":route.name,"oid":id(&p["oidStr"]),"replyType":number(&p["replyType"]),
        "commentId":id(&p["commentIdStr"]),"commentType":number(&p["commentType"]),
        "articleOid":id(&article["commentIdStr"]),"articleId":id(&article["id"]),
        "articleType":number(&article["commentType"]),"dynamicId":id(&p["dynamicId"]),
        "canonical":id(&comments["oidStr"]),"canonicalType":number(&comments["replyType"]),
        "detail":detail.is_object(),"video":token(video),
        "aid":id(if detail.is_object(){&detail["aid"]}else{&p["aid"]}),
        "focusRoot":id(&p["focusRootRpid"]),"focus":id(&p["focusRpid"]),
    })
}

#[derive(Deserialize)]
pub(crate) struct CommentQuery {
    pub(super) sort: String,
    pub(super) changed: bool,
    pub(super) append: bool,
    pub(super) enabled: bool,
    pub(super) target: Option<Value>,
    thread: bool,
    seek: String,
    cursor: bool,
    read: ReadPolicy,
}

pub(crate) fn comment_query(
    program: &Program,
    route: &Route,
    extra: &Value,
) -> Result<CommentQuery> {
    let p = &route.params;
    let input = merge(
        &discussion_input(route, extra),
        json!({
            "type":"query","standalone":route.name=="comments","thread":id(&p["root"]),
            "first":p["next"].is_null()&&p["offset"].is_null()&&num(&p["page"])<=1,
            "sort":token(&p["commentSort"]),"routeSort":token(&p["sort"]),
            "previous":token(&extra["commentSort"]),"loaded":extra["comments"].is_object(),
            "cursor":num(&p["commentNext"])>0||!s(&p["commentOffset"]).is_empty(),
            "show":extra["settings"]["showComments"]!=false,
            "interact":extra["detail"]["pgc"]["canInteract"]!=false,
        }),
    );
    program
        .social(&input)
        .map_err(|_| "评论请求生成失败，请重试".into())
}

impl CommentQuery {
    fn focus(&self, payload: &mut Value) -> Result<()> {
        if !self.seek.is_empty() {
            payload["seekRpid"] = json!(self.seek.parse::<u64>().map_err(|_| "无效的评论定位")?);
        }
        Ok(())
    }
    pub(super) async fn panel(
        &self,
        host: &Host,
        p: &Value,
        mut payload: Value,
    ) -> Result<Option<Value>> {
        if !self.enabled {
            return Ok(None);
        }
        payload["sort"] = json!(self.sort);
        if self.cursor {
            payload["next"] = p["commentNext"].clone();
            payload["offset"] = p["commentOffset"].clone();
        }
        self.focus(&mut payload)?;
        read_discussion(host, "comments.list", &payload, &self.read)
            .await
            .map(Some)
    }
}

#[derive(Deserialize)]
struct Controls {
    title: String,
    label: String,
    sort: bool,
    compose: bool,
    pager: bool,
    next: bool,
}
pub(super) async fn list(
    host: &Host,
    route: &Route,
    query: CommentQuery,
    owner: &impl CatalogOwner,
) -> Result<Page> {
    let p = &route.params;
    let root = num(&p["root"]);
    let thread = query.thread;
    let method = if thread {
        "comments.replies"
    } else {
        "comments.list"
    };
    let mut req = p.clone();
    query.focus(&mut req)?;
    if !thread {
        req["sort"] = json!(query.sort);
    }
    let (data, core, blocked) = tokio::join!(
        read_discussion(host, method, &req, &query.read),
        call(host, "app.getCoreSnapshot", json!({})),
        Blocklist::read(host),
    );
    let mut data = data?;
    let core = core?;
    let blocked = blocked?;
    blocked.filter_comments(&mut data);
    let account = s(&core["auth"]["user"]["id"]);
    let controls: Controls = owner
        .decide(json!({"type":"comments","thread":thread,
            "loggedIn":!account.is_empty(),"end":data["isEnd"]!=false,
            "changed":data["next"]!=p["next"]||data["nextOffset"]!=p["offset"]
        }))
        .await?;
    let title = &controls.title;
    let mut out = page(format!("{title}  ·  {}", count(&data["total"])));
    // The host canonicalizes the target. Keep oidStr as text even for type 1,
    // so a reply opened from a dynamic cannot silently become a video reply.
    let target = json!({"oidStr":data["oidStr"],"replyType":data["replyType"]});
    let ctx = CommentContext {
        blocked: &blocked,
        target: &target,
        account,
        badges: yes(&core["settings"]["showCommentBadges"]),
        root,
    };
    if controls.sort {
        out.blocks
            .push(tabs(route, "sort", &[("hot", "热门"), ("time", "最新")]));
    }
    if !controls.compose {
        out.blocks.push(Block::Buttons(vec![Button::new(
            "登录后参与评论",
            Action::Go(Route::root("login")),
        )]));
    } else {
        let controls = vec![Button::new(controls.label, ctx.compose(root, "", ""))];
        out.blocks.push(Block::Buttons(controls));
    }

    let top = if thread {
        &data["root"]
    } else {
        &data["pinned"]
    };
    let mut shown = usize::from(ctx.render(&mut out, top));
    for item in items(&data["items"]) {
        if top.is_object() && item["rpid"] == top["rpid"] {
            continue;
        }
        shown += usize::from(ctx.render(&mut out, item));
    }
    if shown == 0 {
        out.blocks
            .push(Block::Empty(format!("暂无可显示的{title}")));
    }
    if controls.pager {
        pager(&mut out, route, &data, owner).await?;
    } else if controls.next {
        let params = merge(
            p,
            json!({"next":data["next"],"offset":data["nextOffset"],"emotes":null}),
        );
        out.next = Some(Route::new("comments", params));
        out.blocks.push(Block::Buttons(vec![Button::new(
            "更多评论",
            Action::Run("ui.append", Value::Null),
        )]));
    }
    out.extra = json!({
        "comments": data,
        "commentSort": query.sort,
        "settings": core["settings"],
        "auth": core["auth"],
    });
    Ok(out)
}

struct CommentContext<'a> {
    blocked: &'a Blocklist,
    target: &'a Value,
    account: &'a str,
    badges: bool,
    root: u64,
}

impl CommentContext<'_> {
    fn compose(&self, parent: u64, user: &str, prefix: &str) -> Action {
        let mut payload = merge(self.target, json!({"message":"$input"}));
        if parent != 0 {
            payload["root"] = json!(if self.root == 0 { parent } else { self.root });
            payload["parent"] = json!(parent);
        }
        let label = if !user.is_empty() {
            format!("回复 {user}")
        } else if parent != 0 {
            "回复楼主".to_owned()
        } else {
            "写评论".to_owned()
        };
        input(&label, prefix, Action::Run("comments.post", payload))
    }

    fn render(&self, out: &mut Page, item: &Value) -> bool {
        let rpid = num(&item["rpid"]);
        if rpid == 0 || self.blocked.hides(&item["memberMid"], s(&item["message"])) {
            return false;
        }
        let user = s(&item["memberName"]).if_empty("用户");
        let mut labels = Vec::new();
        if yes(&item["isPinned"]) {
            labels.push("置顶".into());
        }
        if self.root == rpid {
            labels.push("楼主".into());
        }
        if yes(&item["isUp"]) {
            labels.push("UP 主".into());
        }
        if self.badges && num(&item["memberLevel"]) > 0 {
            labels.push(format!("Lv.{}", num(&item["memberLevel"])));
        }
        if yes(&item["upLiked"]) {
            labels.push("UP 主觉得很赞".into());
        }
        if !s(&item["location"]).is_empty() {
            labels.push(s(&item["location"]).to_owned());
        }
        let mut actions = Vec::new();
        if !self.account.is_empty() {
            let liked = yes(&item["liked"]);
            actions.push(
                Button::new(
                    format!(
                        "{} {}",
                        if liked { "已赞" } else { "赞" },
                        count(&item["likeCount"])
                    ),
                    Action::Run(
                        "comments.like",
                        merge(self.target, json!({"rpid":rpid,"liked":!liked})),
                    ),
                )
                .active(liked),
            );
            let prefix = if self.root != 0 && self.root != rpid {
                format!("回复 @{user}：")
            } else {
                String::new()
            };
            actions.push(Button::new("回复", self.compose(rpid, user, &prefix)));
            if self.account == s(&item["memberMid"]) {
                actions.push(Button::new(
                    "删除",
                    confirm(
                        "确定删除这条评论？",
                        Action::Run("comments.delete", merge(self.target, json!({"rpid":rpid}))),
                    ),
                ));
            }
        } else {
            labels.push(format!("{} 赞", count(&item["likeCount"])));
        }
        out.blocks.push(Block::Row {
            title: user.into(),
            meta: labels.join("  ·  "),
            image: s(&item["memberAvatar"]).into(),
            action: space_action(&item["memberMid"]),
            buttons: actions,
        });
        out.blocks.push(Block::Text(s(&item["message"]).into()));
        let pictures: Vec<_> = items(&item["pictures"])
            .iter()
            .filter_map(|v| v.as_str())
            .map(|url| social::picture(url, ""))
            .collect();
        if !pictures.is_empty() {
            out.blocks.push(Block::Grid(pictures));
        }
        let mut links = Vec::new();
        if let Some(mentions) = item["mentions"].as_object() {
            for (name, mid) in mentions {
                if num(mid) > 0 {
                    links.push(Button::new(format!("@{name}"), space_action(mid)));
                }
            }
        }
        if self.root == 0 && num(&item["replyCount"]) > 0 {
            for reply in items(&item["repliesPreview"]) {
                if self
                    .blocked
                    .hides(&reply["memberMid"], s(&reply["message"]))
                {
                    continue;
                }
                out.blocks.push(Block::Text(format!(
                    "{}  ·  {}",
                    s(&reply["memberName"]),
                    s(&reply["message"])
                )));
            }
            links.push(Button::new(
                format!("查看 {} 条回复", count(&item["replyCount"])),
                go("comments", merge(self.target, json!({"root":rpid}))),
            ));
        }
        if !links.is_empty() {
            out.blocks.push(Block::Buttons(links));
        }
        true
    }
}
