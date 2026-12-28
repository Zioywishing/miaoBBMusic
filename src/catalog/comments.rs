use super::*;

pub(super) async fn list(host: &Host, route: &Route) -> Result<Page> {
    let p = &route.params;
    let root = num(&p["root"]);
    let thread = root > 0;
    let method = if thread {
        "comments.replies"
    } else {
        "comments.list"
    };
    let first_page = p["next"].is_null() && p["offset"].is_null() && num(&p["page"]) <= 1;
    let (data, core, blocked, emotes) = tokio::join!(
        call(host, method, p.clone()),
        call(host, "app.getCoreSnapshot", json!({})),
        Blocklist::read(host),
        async {
            if first_page {
                call(host, "comments.emotePanel", json!({"business":"reply"}))
                    .await
                    .ok()
            } else {
                None
            }
        }
    );
    let mut data = data?;
    let core = core?;
    let blocked = blocked?;
    blocked.filter_comments(&mut data);
    let title = if thread { "回复" } else { "评论" };
    let mut out = page(format!("{title}  ·  {}", count(&data["total"])));
    let account = s(&core["auth"]["user"]["id"]);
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
    if !thread {
        out.blocks
            .push(tabs(route, "sort", &[("hot", "热门"), ("time", "最新")]));
    }
    if account.is_empty() {
        out.blocks.push(Block::Buttons(vec![Button::new(
            "登录后参与评论",
            Action::Go(Route::root("login")),
        )]));
    } else {
        let mut controls = vec![Button::new(
            if thread { "回复楼主" } else { "写评论" },
            ctx.compose(root, "", ""),
        )];
        let show = yes(&p["emotes"]);
        controls.push(
            Button::new(
                if show { "收起表情" } else { "表情" },
                Action::Run("ui.params", json!({"emotes":!show})),
            )
            .active(show),
        );
        out.blocks.push(Block::Buttons(controls));
        if show && let Some(panel) = &emotes {
            for package in items(&panel["packages"]) {
                let choices: Vec<_> = items(&package["emotes"])
                    .iter()
                    .filter_map(|item| {
                        let text = s(&item["text"]);
                        (!text.is_empty()).then(|| Button::new(text, ctx.compose(root, "", text)))
                    })
                    .collect();
                if !choices.is_empty() {
                    out.blocks.push(Block::Section(s(&package["name"]).into()));
                    out.blocks.push(Block::Buttons(choices));
                }
            }
        }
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
    if thread {
        pager(&mut out, route, &data);
    } else if data["isEnd"] == false {
        let next = &data["next"];
        let offset = &data["nextOffset"];
        if next != &p["next"] || offset != &p["offset"] {
            let target = Route::new(
                "comments",
                merge(p, json!({"next":next,"offset":offset,"emotes":null})),
            );
            out.next = Some(target);
            out.blocks.push(Block::Buttons(vec![Button::new(
                "更多评论",
                Action::Run("ui.append", Value::Null),
            )]));
        }
    }
    let emote_packages = emotes
        .as_ref()
        .map(|panel| panel["packages"].clone())
        .unwrap_or(Value::Null);
    out.extra = json!({
        "comments": data,
        "settings": core["settings"],
        "auth": core["auth"],
        "emotePackages": emote_packages,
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
