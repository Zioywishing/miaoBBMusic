use super::*;

use crate::bindings::Program;

pub(crate) fn id(value: &Value) -> String {
    match num(value) {
        0 => String::new(),
        n => n.to_string(),
    }
}

// Never forward opaque identifiers. An absent field permits a fallback, but a
// present, invalid identifier still occupies its place in the subject order.
fn subject_id(value: &Value) -> Option<String> {
    match value {
        Value::Null => Some(String::new()),
        Value::String(_) if s(value).is_empty() => Some(String::new()),
        Value::String(_) if !s(value).bytes().all(|b| b.is_ascii_digit()) => None,
        _ => Some(id(value)).filter(|v| !v.is_empty()),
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
        "route":route.name,"oid":subject_id(&p["oidStr"]),"replyType":number(&p["replyType"]),
        "commentId":subject_id(&p["commentIdStr"]),"commentType":number(&p["commentType"]),
        "articleOid":subject_id(&article["commentIdStr"]),"articleId":subject_id(&article["id"]),
        "articleType":number(&article["commentType"]),"dynamicId":subject_id(&p["dynamicId"]),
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
    // Keep exactly one list. The discussion lane derives actions from each
    // visible row and the canonical target (including oidStr for non-video replies).
    if controls.pager {
        pager(&mut out, route, &data, owner).await?;
    } else if controls.next {
        let params = merge(
            p,
            json!({"next":data["next"],"offset":data["nextOffset"],"emotes":null}),
        );
        out.next = Some(Route::new("comments", params));
    }
    out.extra = json!({
        "comments": data,
        "commentSort": query.sort,
        "settings": core["settings"],
        "auth": core["auth"],
    });
    Ok(out)
}
