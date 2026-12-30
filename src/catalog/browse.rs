use super::*;
use crate::{
    bindings::Program,
    search_ui::{Controls, bind_query, search_projection},
};
use miaobb_native_core::infrastructure::bilibili::{
    classify_bilibili_url, validate_short_link_entry,
};
use reqwest::Url;
use serde::Deserialize;
#[cfg(test)]
use serde::de::DeserializeOwned;
#[cfg(test)]
use std::rc::Rc;

// Exercise each standalone projection without mounting the entire root.
#[cfg(test)]
pub(crate) struct DiscoveryCache<T>(Option<(Value, bool, Result<Rc<T>>)>);

#[cfg(test)]
impl<T> Default for DiscoveryCache<T> {
    fn default() -> Self {
        Self(None)
    }
}

#[cfg(test)]
impl<T: DeserializeOwned> DiscoveryCache<T> {
    pub(crate) fn get(&mut self, program: &Program, input: Value, loading: bool) -> Result<Rc<T>> {
        if let Some((key, was_loading, result)) = &self.0
            && key == &input
            && (result.is_ok() || *was_loading == loading)
        {
            return result.clone();
        }
        let result = if input["type"] == "feed" {
            program.feed::<T>(&input)
        } else {
            program.discovery::<T>(&input)
        }
        .map(Rc::new)
        .map_err(|_| "页面控件加载失败，点按重试".to_owned());
        self.0 = Some((input, loading, result.clone()));
        result
    }
}

// Plans are owned by the request. No JS value or callable crosses into Tokio.
#[derive(Default)]
pub(crate) struct ReadResources {
    pub profile: Value,
    pub folder: Value,
    pub issues: Value,
    pub areas: Value,
}
pub(crate) struct LoadPlan(Plan, ReadResources);
impl LoadPlan {
    pub(crate) fn submit(mut self, writer: &crate::app::session::Writer) -> Result<Self> {
        if let Plan::Feed(feed) = &mut self.0
            && let Some(category) = feed.save.take()
        {
            feed.receipt = Some(writer.category(category)?);
        }
        Ok(self)
    }
}
enum Plan {
    Other,
    Feed(FeedPlan),
    Search(SearchPlan),
    Following(social::Feed),
    Space(social::Space),
    Groups(groups::Mode),
    Comments(CommentQuery),
    Live(LivePlan),
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FeedPlan {
    title: String,
    method: FeedMethod,
    payload: Value,
    save: Option<String>,
    #[serde(skip)]
    receipt: Option<tokio::sync::oneshot::Receiver<Result<()>>>,
    pub(crate) show: bool,
    pub(crate) empty: String,
    tabs: Vec<Tab>,
    pub(crate) picker: Option<Picker>,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
enum FeedMethod {
    Recommended,
    Ranking,
}

#[derive(Deserialize, Debug)]
struct Tab {
    label: String,
    active: bool,
    params: Value,
}

#[derive(Deserialize, Debug)]
pub(crate) struct Picker {
    source: IssueSource,
    selected: Option<u32>,
    params: Value,
    pub(crate) title: String,
    failure: String,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
enum IssueSource {
    Cached,
    Skip,
    Fetch,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SearchPlan {
    show_discovery: bool,
    #[serde(flatten)]
    mode: SearchMode,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum SearchMode {
    Idle(IdleOptions),
    Link {
        keyword: Value,
    },
    Results {
        method: SearchMethod,
        payload: Value,
        record: bool,
        cursor: bool,
        view: Box<Controls>,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IdleOptions {
    suggest: bool,
    history: bool,
    hot: bool,
    edit: bool,
    keyword: Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum SearchMethod {
    Videos,
    Users,
    Pgc,
    Live,
}

// Only protocol tokens are projected. Never forward route extras, saved paths,
// arbitrary URL text, suggestion contents or a media DTO to the controller.
pub(crate) fn token(value: &Value) -> &str {
    let raw = s(value);
    if raw.len() <= 64 && raw.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        raw
    } else {
        ""
    }
}

pub(crate) fn feed_input(route: &Route, settings: &Value) -> Value {
    feed_facts(route, settings, false)
}
fn feed_facts(route: &Route, settings: &Value, cached: bool) -> Value {
    let p = &route.params;
    let index = |v: &Value| u32::try_from(num(v)).ok();
    if route.name == "ranking" {
        json!({
            "type":"feed", "ranking":true, "page":index(&p["page"]),
            "board":token(&p["board"]), "queue":yes(&settings["enablePlayQueue"]),
            "weeklyNumber":index(p.get("weeklyNumber").unwrap_or(&p["weekly_number"])),
            "cached":cached, "skipIssues":yes(&p["_skipWeeklyIssues"]),
        })
    } else {
        json!({
            "type":"feed", "ranking":false, "page":index(&p["page"]),
            "category":token(&p["category"]), "saved":token(&settings["lastFeedCategory"]),
            "showCategories":yes(&settings["showHomeCategories"]), "freshIdx":index(&p["freshIdx"]),
        })
    }
}

pub(crate) fn plan(
    program: &Program,
    route: &Route,
    settings: &Value,
    resources: ReadResources,
) -> Result<LoadPlan> {
    let plan = match route.name {
        "home" | "ranking" => Plan::Feed(
            program
                .feed(&feed_facts(route, settings, resources.issues.is_array()))
                .map_err(|_| "无法生成内容列表，请重试")?,
        ),
        "search" => {
            let p = &route.params;
            let query = s(&p["query"]);
            let mut params = search_projection(p);
            for key in ["literal", "edit", "_skipHistory"] {
                if p[key].is_boolean() {
                    params[key] = p[key].clone();
                }
            }
            if !p["page"].is_null() {
                params["page"] = json!(u32::try_from(num(&p["page"])).map_err(|_| "搜索页码无效")?);
            }
            let input = json!({
                "type":"search", "params":params, "hasQuery":!query.is_empty(),
                "hasSuggest":!s(&p["suggest"]).is_empty(),
                "link":!yes(&p["literal"]) && classify_query(query).is_some(),
                "showHistory":settings["showSearchHistory"]!=false,
                "showDiscovery":yes(&settings["showSearchDiscovery"]),
            });
            Plan::Search(
                program
                    .discovery(&input)
                    .map_err(|_| "无法生成搜索请求，请重试")?,
            )
        }
        "following" => Plan::Following(social::feed_plan(program, route)?),
        "space" | "collection" => {
            Plan::Space(social::space_plan(program, route, &resources.profile)?)
        }
        "groups" => Plan::Groups(groups::plan(program, route)?),
        "comments" => Plan::Comments(comment_query(program, route, &Value::Null)?),
        "live" => {
            let p = &route.params;
            Plan::Live(
                program
                    .social(&json!({
                        "type":"liveList","room":num(&p["roomId"])>0,"tab":token(&p["tab"]),
                        "cached":resources.areas.is_array(),"skip":yes(&p["_skipAreas"]),
                    }))
                    .map_err(|_| "直播请求生成失败，请重试")?,
            )
        }
        _ => Plan::Other,
    };
    Ok(LoadPlan(plan, resources))
}

pub(super) async fn load(
    host: &Host,
    route: &Route,
    plan: LoadPlan,
    owner: &impl CatalogOwner,
) -> Result<Page> {
    let resources = plan.1;
    match (route.name, plan.0) {
        ("home" | "ranking", Plan::Feed(plan)) => {
            feed(host, route, plan, owner, resources.issues).await
        }
        ("search", Plan::Search(plan)) => search(host, route, plan, owner).await,
        ("following", Plan::Following(plan)) => social::following(host, route, plan, owner).await,
        ("space" | "collection", Plan::Space(plan)) => {
            social::space(host, route, plan, owner, resources).await
        }
        ("groups", Plan::Groups(mode)) => groups::load(host, route, mode, owner).await,
        ("comments", Plan::Comments(query)) => comments::list(host, route, query, owner).await,
        ("dynamic", Plan::Other) => social::article(host, route, owner).await,
        ("live", Plan::Live(plan)) => live(host, route, plan, owner, resources.areas).await,
        _ => Err("页面与请求不匹配，请重试".into()),
    }
}

impl FeedPlan {
    pub(crate) fn buttons(&self, name: &'static str) -> Vec<Button> {
        self.tabs
            .iter()
            .map(|tab| {
                Button::new(
                    &tab.label,
                    Action::Replace(Route::new(name, tab.params.clone())),
                )
                .active(tab.active)
            })
            .collect()
    }
}

impl Picker {
    // Bind a list returned after the controller has yielded. The same binding
    // is used for the retained header while changing issues.
    pub(crate) fn choices(&self, issues: &[Value]) -> (Vec<Button>, String) {
        let mut name = String::new();
        let choices = issues
            .iter()
            .enumerate()
            .map(|(i, item)| {
                let n = num(&item["number"]);
                let active = self
                    .selected
                    .map_or(i == 0, |selected| u64::from(selected) == n);
                let subject = s(&item["subject"]).if_empty(s(&item["name"]));
                let mut label = format!("第 {n} 期");
                if !subject.is_empty() {
                    label.push_str(" · ");
                    label.push_str(subject);
                }
                if active {
                    name = s(&item["name"]).to_owned();
                }
                let params = merge(
                    &self.params,
                    json!({"weeklyNumber":n,"weeklyName":item["name"]}),
                );
                Button::new(label, Action::Replace(Route::new("ranking", params))).active(active)
            })
            .collect();
        (choices, name)
    }
}

async fn feed(
    host: &Host,
    route: &Route,
    mut plan: FeedPlan,
    owner: &impl CatalogOwner,
    cached_issues: Value,
) -> Result<Page> {
    let mut out = page(&plan.title);
    out.blocks.push(Block::Buttons(plan.buttons(route.name)));
    let method = match plan.method {
        FeedMethod::Recommended => {
            out.extra = json!({"showHomeCategories":plan.show,"category":plan.payload["category"]});
            "feed.recommended"
        }
        FeedMethod::Ranking => "feed.ranking",
    };
    if plan.save.is_some() {
        return Err("首页分类尚未提交".into());
    }
    if let Some(receipt) = plan.receipt.take() {
        receipt.await.map_err(|_| "首页分类请求已取消")??;
    }
    let resolved = Route::new(route.name, merge(&route.params, plan.payload.clone()));
    let issues = async {
        match plan.picker.as_ref().map(|p| &p.source) {
            Some(IssueSource::Cached) => Ok(cached_issues),
            Some(IssueSource::Fetch) => call(host, "feed.weeklyIssues", json!({}))
                .await
                .map(|mut list| list["items"].take()),
            _ => Ok(Value::Null),
        }
    };
    let (data, blocked, issues) = tokio::join!(
        call(host, method, plan.payload),
        Blocklist::read(host),
        issues
    );
    let data = data?;
    if let Some(picker) = plan.picker {
        match issues {
            Ok(list) if !items(&list).is_empty() => {
                let (choices, name) = picker.choices(items(&list));
                out.extra["weeklyIssues"] = list;
                out.extra["weeklyName"] = json!(name);
                out.blocks.push(Block::Buttons(choices));
            }
            Err(error) => unavailable(&mut out, &picker.failure, error),
            _ => {}
        }
    }
    out.extra["chartLabel"] = data["chartLabel"].clone();
    out.extra["freshIdx"] = data["freshIdx"].clone();
    if !s(&data["chartLabel"]).is_empty() {
        out.blocks
            .push(Block::Section(s(&data["chartLabel"]).into()));
    }
    blocked
        .map_err(|_| "无法读取屏蔽规则，请重试")?
        .clips(&mut out, &data);
    discovery_pager(&mut out, &resolved, &data, owner).await?;
    if let Some(next) = &mut out.next
        && out.extra["weeklyIssues"].is_array()
    {
        // Appending keeps the existing picker. Do not carry its full list
        // through every page request, or fetch it a second time.
        if let Some(params) = next.params.as_object_mut() {
            params.insert("_skipWeeklyIssues".into(), json!(true));
        }
    }
    Ok(out)
}

async fn search(
    host: &Host,
    route: &Route,
    plan: SearchPlan,
    owner: &impl CatalogOwner,
) -> Result<Page> {
    let p = &route.params;
    let q = s(&p["query"]);
    let mut out = page(if q.is_empty() {
        "搜索".to_owned()
    } else {
        format!("搜索 · {q}")
    });
    out.extra = json!({"query":q,"showSearchDiscovery":plan.show_discovery,"history":[],"hot":[],"items":[]});
    let search_button = || {
        Button::new(
            if q.is_empty() {
                "搜索视频、番剧、影视或粘贴链接"
            } else {
                "修改关键词"
            },
            input(
                "搜索视频、番剧、影视或粘贴链接",
                q,
                go("search", json!({"query":"$input"})),
            ),
        )
    };
    let (method, mut payload, record_history, cursor, view) = match plan.mode {
        SearchMode::Idle(options) => {
            out.blocks.push(Block::Buttons(vec![search_button()]));
            discovery(host, route, &mut out, options).await;
            return Ok(out);
        }
        SearchMode::Link { keyword } => {
            let target = search_jump(host, q).await.ok_or("无法识别链接，请重试")?;
            out.extra["link"] = json!(true);
            out.blocks.push(Block::Buttons(vec![
                search_button(),
                Button::new("按关键词搜索", bind_query(&keyword, q)),
            ]));
            match target {
                Ok((title, action)) => out.blocks.push(Block::Row {
                    title,
                    meta: q.to_owned(),
                    image: String::new(),
                    action,
                    buttons: vec![],
                }),
                Err(error) => unavailable(&mut out, "链接", error),
            }
            return Ok(out);
        }
        SearchMode::Results {
            method,
            payload,
            record,
            cursor,
            view,
        } => (method, payload, record, cursor, view),
    };
    out.extra["tab"] = json!(view.active);
    view.append_controls(&mut out, q);
    payload["query"] = json!(q);
    if cursor && p["cursor"].is_string() {
        payload["cursor"] = p["cursor"].clone();
    }
    let endpoint = match method {
        SearchMethod::Users => "search.users",
        SearchMethod::Videos => "search.videos",
        SearchMethod::Pgc => "search.pgc",
        SearchMethod::Live => "search.live",
    };
    let add_history = async {
        if record_history {
            call(host, "search.history.add", json!({"keyword":q})).await?;
        }
        Ok::<_, String>(())
    };
    let (data, blocked, history) = tokio::join!(
        call(host, endpoint, payload),
        Blocklist::read(host),
        add_history
    );
    let mut data = data?;
    let blocked = blocked.map_err(|_| "无法读取屏蔽规则，请重试")?;
    // Filter the DTO and the rendered rows together. Keep the server cursor
    // and total, even when this page contains only hidden items.
    if let Some(results) = data["items"].as_array_mut() {
        results.retain(|item| match method {
            SearchMethod::Users => !blocked.creators.contains(&num(&item["mid"])),
            SearchMethod::Live => !blocked.hides(&item["uid"], s(&item["title"])),
            SearchMethod::Pgc => true,
            SearchMethod::Videos => !blocked.hides(&item["authorId"], s(&item["title"])),
        });
    }
    if history.is_err() {
        unavailable(&mut out, "搜索历史", "无法保存本次搜索记录".into());
    }
    out.extra["items"] = data["items"].clone();
    out.extra["total"] = data["total"].clone();
    let list = items(&data["items"]);
    if let Some(total) = data["total"].as_u64().filter(|v| *v > 0) {
        out.blocks.push(Block::Section(format!("{total} 条结果")));
    }
    if list.is_empty() {
        out.blocks.push(Block::Empty(
            "没有匹配的内容，试试其他关键词或筛选条件".into(),
        ));
    } else {
        match method {
            SearchMethod::Users => {
                for item in list {
                    out.blocks.push(user_row(item));
                }
            }
            SearchMethod::Live => rooms(&mut out, &data),
            SearchMethod::Pgc => {
                for item in list {
                    let score = s(&item["score"]);
                    let score = if score.is_empty() {
                        String::new()
                    } else {
                        format!("{score} 分")
                    };
                    out.blocks.push(Block::Row {
                        title: s(&item["title"]).into(),
                        meta: join(&[
                            s(&item["seasonTypeName"]),
                            s(&item["areas"]),
                            s(&item["indexShow"]),
                            &score,
                            s(&item["badge"]),
                        ]),
                        image: s(&item["coverResourceId"]).into(),
                        action: go(
                            "detail",
                            json!({"videoId":format!("ss{}",num(&item["seasonId"])),"_search":item}),
                        ),
                        buttons: vec![],
                    });
                }
            }
            SearchMethod::Videos => grid(
                &mut out,
                list.iter().map(clip_card).collect(),
                "暂无可显示的视频",
            ),
        }
    }
    discovery_pager(&mut out, route, &data, owner).await?;
    Ok(out)
}

async fn discovery_pager(
    out: &mut Page,
    route: &Route,
    data: &Value,
    owner: &impl CatalogOwner,
) -> Result<()> {
    pager(out, route, data, owner).await?;
    if out.next.is_some() {
        out.blocks.retain(|block| !matches!(block, Block::Empty(_)));
    }
    Ok(())
}

async fn discovery(host: &Host, route: &Route, out: &mut Page, options: IdleOptions) {
    let term = s(&route.params["suggest"]);
    let search_chip = |query: &str| Button::new(query, bind_query(&options.keyword, query));
    let edit = options.edit;
    if options.suggest {
        match call(host, "search.suggest", json!({"term":term})).await {
            Ok(data) => {
                out.blocks.push(Block::Section(format!("与「{term}」相关")));
                let buttons = items(&data["items"])
                    .iter()
                    .filter_map(|v| v.as_str())
                    .map(search_chip)
                    .collect::<Vec<_>>();
                if !buttons.is_empty() {
                    out.blocks.push(Block::Buttons(buttons));
                } else {
                    out.blocks.push(Block::Empty("没有更多相关搜索".into()));
                }
            }
            Err(error) => unavailable(out, "搜索建议", error),
        }
        return;
    }
    let (history, hot) = tokio::join!(
        async {
            if options.history {
                call(host, "search.history.list", json!({})).await
            } else {
                Ok(Value::Null)
            }
        },
        async {
            if options.hot {
                call(host, "search.hot", json!({})).await
            } else {
                Ok(Value::Null)
            }
        }
    );
    match history {
        Ok(data) if !items(&data["items"]).is_empty() => {
            out.extra["history"] = data["items"].clone();
            if !options.hot {
                return;
            }
            out.blocks.push(Block::Section("搜索历史".into()));
            let mut controls = items(&data["items"])
                .iter()
                .filter_map(|v| v.as_str())
                .map(|keyword| {
                    if edit {
                        Button::new(
                            format!("移除 {keyword}"),
                            Action::Run("search.history.remove", json!({"keyword":keyword})),
                        )
                    } else {
                        search_chip(keyword)
                    }
                })
                .collect::<Vec<_>>();
            controls.push(Button::new(
                if edit { "完成" } else { "管理" },
                replace(route, json!({"edit":!edit})),
            ));
            if edit {
                controls.push(Button::new(
                    "全部清空",
                    confirm(
                        "清空本机的搜索历史？",
                        Action::Run("search.history.clear", json!({})),
                    ),
                ));
            }
            out.blocks.push(Block::Buttons(controls));
        }
        Err(_) => unavailable(out, "搜索历史", "无法读取本机搜索记录".into()),
        _ => {}
    }
    if !options.hot {
        return;
    }
    match hot {
        Ok(data) => {
            out.extra["hot"] = data["items"].clone();
            out.extra["items"] = data["items"].clone();
            out.blocks.push(Block::Section("热门搜索".into()));
            for (i, item) in items(&data["items"]).iter().enumerate() {
                let term = s(&item["keyword"]);
                out.blocks.push(Block::Row {
                    title: format!("{:02}   {}", i + 1, s(&item["showName"]).if_empty(term)),
                    meta: String::new(),
                    image: s(&item["iconResourceId"]).into(),
                    action: bind_query(&merge(&options.keyword, json!({"_search":item})), term),
                    buttons: vec![],
                });
            }
        }
        Err(error) => unavailable(out, "热门搜索", error),
    }
}

pub(super) fn user_row(item: &Value) -> Block {
    let mut meta = Vec::new();
    if yes(&item["isLive"]) {
        meta.push("直播中".to_owned());
    }
    if yes(&item["mutual"]) {
        meta.push("互相关注".to_owned());
    }
    if item["fans"].is_number() {
        meta.push(format!("{} 粉丝", count(&item["fans"])));
    }
    if item["videos"].is_number() {
        meta.push(format!("{} 投稿", count(&item["videos"])));
    }
    let sign = s(&item["officialDesc"]).if_empty(s(&item["sign"]));
    if !sign.is_empty() {
        meta.push(sign.into());
    }
    Block::Row {
        title: s(&item["name"]).into(),
        meta: meta.join("  ·  "),
        image: s(&item["avatarResourceId"]).into(),
        action: go("space", json!({"mid":num(&item["mid"]),"_search":item})),
        buttons: vec![follow_button(
            &item["mid"],
            yes(&item["isFollowing"]) || yes(&item["following"]),
        )],
    }
}

// Reuse the host's exact allowlist for short links. Ordinary pasted links
// never make a request to the pasted URL, only the classified ID is used.
enum Link {
    Local(Value),
    Short(Url),
}
fn classify_query(query: &str) -> Option<Link> {
    let identifier = query.get(..2).unwrap_or_default().to_ascii_lowercase();
    let bare = match identifier.as_str() {
        "ep" | "ss" => Some(format!("https://www.bilibili.com/bangumi/play/{query}")),
        "av" | "bv" => Some(format!("https://www.bilibili.com/video/{query}")),
        _ => None,
    };
    let candidate = if let Some(url) = bare {
        url
    } else {
        let start = query
            .find("https://")
            .or_else(|| query.find("http://"))
            .unwrap_or(0);
        let raw = query[start..]
            .split_whitespace()
            .next()?
            .trim_end_matches(['。', '，', '！', '）', '】', '》', '.', ')', ',', '!']);
        if raw.starts_with("http://") || raw.starts_with("https://") {
            raw.to_owned()
        } else if raw.contains('/') {
            format!("https://{raw}")
        } else {
            return None;
        }
    };
    let url = Url::parse(&candidate).ok()?;
    if !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    match url.host_str()?.trim_end_matches('.') {
        "bilibili.com" | "www.bilibili.com" | "m.bilibili.com" | "space.bilibili.com"
        | "live.bilibili.com" => {
            let target = classify_bilibili_url(&url);
            if bare_id(query) && !matches!(target.target_kind.as_str(), "video" | "pgc") {
                return None;
            }
            Some(Link::Local(serde_json::to_value(target).ok()?))
        }
        _ if validate_short_link_entry(&url).is_ok()
            && !url.path().trim_matches('/').is_empty() =>
        {
            Some(Link::Short(url))
        }
        _ => None,
    }
}

pub(super) async fn search_jump(host: &Host, query: &str) -> Option<Result<(String, Action)>> {
    let target = match classify_query(query)? {
        Link::Local(value) => value,
        Link::Short(url) => {
            match call(host, "link.resolveShort", json!({"url":url.as_str()})).await {
                Ok(value) => value,
                Err(_) => return Some(Err("短链解析失败，请重试".into())),
            }
        }
    };
    let start_ms = num(&target["startSeconds"]).saturating_mul(1000);
    let (label, action) = match s(&target["targetKind"]) {
        "video" | "pgc" => {
            let id = if num(&target["epId"]) > 0 {
                format!("ep{}", num(&target["epId"]))
            } else if num(&target["seasonId"]) > 0 {
                format!("ss{}", num(&target["seasonId"]))
            } else {
                s(&target["videoId"]).to_owned()
            };
            let part = num(&target["page"]);
            let mut label = format!("打开 {id}");
            if part > 1 {
                label.push_str(&format!("  ·  P{part}"));
            }
            if start_ms > 0 {
                label.push_str(&format!("  ·  {}", clock(start_ms)));
            }
            let mut params = json!({"videoId":id});
            if part > 0 {
                params["partNumber"] = json!(part);
            }
            if target["startSeconds"].as_u64().is_some() {
                params["startMs"] = json!(start_ms);
            }
            (label, go("detail", params))
        }
        "space" => ("进入个人空间".to_owned(), space_action(&target["mid"])),
        "live" => (
            format!("进入直播间 {}", num(&target["roomId"])),
            go("live", json!({"roomId":target["roomId"]})),
        ),
        _ if bare_id(query) => return None,
        _ => return Some(Err("暂不支持这个链接，可按关键词搜索".into())),
    };
    Some(Ok((label, action)))
}

fn bare_id(query: &str) -> bool {
    !query.contains('/') && !query.contains(':')
}

#[derive(Deserialize)]
struct LivePlan {
    source: LiveSource,
    areas: AreaSource,
    tabs: Vec<Tab>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum LiveSource {
    Room,
    Followed,
    Popular,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum AreaSource {
    Reuse,
    Skip,
    Fetch,
}
#[derive(Deserialize)]
struct RoomActions {
    play: bool,
    follow: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LiveRows {
    visible: Vec<usize>,
    parent: isize,
    all_parents: bool,
    children: bool,
    all_children: bool,
    child: isize,
}

async fn live(
    host: &Host,
    route: &Route,
    plan: LivePlan,
    owner: &impl CatalogOwner,
    cached_areas: Value,
) -> Result<Page> {
    let p = &route.params;
    let room_id = num(&p["roomId"]);
    let method = match plan.source {
        LiveSource::Room => {
            let mut out = page("直播间");
            let data = call(host, "live.roomDetail", json!({"roomId":room_id})).await?;
            let actions:RoomActions=owner.decide(json!({
            "type":"liveRoom","live":num(&data["liveStatus"])==1,"follow":data["following"].is_boolean()
        })).await?;
            out.extra["room"] = data.clone();
            let mut card = room_card(&data);
            if actions.play {
                card.action = Action::Live {
                    room_id: num(&data["roomId"]),
                    title: card.title.clone(),
                    cover: card.cover.clone(),
                };
            } else {
                card.action = Action::None;
            }
            out.blocks.push(Block::Hero(card));
            let mut buttons = Vec::new();
            if actions.follow {
                buttons.push(follow_button(&data["uid"], yes(&data["following"])));
            }
            out.blocks.push(Block::Row {
                title: s(&data["uname"]).to_owned(),
                meta: format!("直播间 {}", num(&data["roomId"])),
                image: s(&data["avatarResourceId"]).into(),
                action: space_action(&data["uid"]),
                buttons,
            });
            if !s(&data["description"]).is_empty() {
                out.blocks.push(Block::Text(s(&data["description"]).into()));
            }
            return Ok(out);
        }
        LiveSource::Followed => "live.followed",
        LiveSource::Popular => "live.popular",
    };
    let mut out = page("直播");
    out.blocks.push(Block::Buttons(
        plan.tabs
            .into_iter()
            .map(|tab| Button::new(tab.label, filter(route, tab.params)).active(tab.active))
            .collect(),
    ));
    let (data, blocked, areas) = tokio::join!(
        call(host, method, p.clone()),
        Blocklist::read(host),
        async {
            match plan.areas {
                AreaSource::Reuse => Ok(json!({"items":cached_areas})),
                AreaSource::Skip => Ok(Value::Null),
                AreaSource::Fetch => call(host, "live.areas", json!({})).await,
            }
        }
    );
    let areas = match areas {
        Ok(mut areas) => areas.get_mut("items").map(Value::take).unwrap_or_default(),
        Err(error) => {
            unavailable(&mut out, "直播分区", error);
            Value::Null
        }
    };
    let mut data = data?;
    let blocked = blocked?;
    let flags: Vec<_> = items(&data["items"])
        .iter()
        .map(|room| blocked.hides(&room["uid"], s(&room["title"])))
        .collect();
    let selectors:Vec<_>=items(&areas).iter().map(|area|json!({
        "id":social_id(&area["id"]),
        "sub":items(&area["subAreas"]).iter().map(|v|social_id(&v["id"])).collect::<Vec<_>>(),
    })).collect();
    let view: LiveRows = owner
        .decide(json!({
            "type":"liveRows","parent":social_id(&p["parentAreaId"]),"area":social_id(&p["areaId"]),
            "areas":selectors,"blocked":flags,
        }))
        .await?;
    if let Some(list) = areas.as_array() {
        area_tabs(&mut out, route, list, &view);
        out.extra["areas"] = areas;
    }
    if let Some(rooms) = data["items"].as_array_mut() {
        *rooms = social::select(rooms, view.visible)?;
    }
    rooms(&mut out, &data);
    out.extra["items"] = data["items"].take();
    pager(&mut out, route, &data, owner).await?;
    Ok(out)
}

fn area_tabs(out: &mut Page, route: &Route, areas: &[Value], view: &LiveRows) {
    let mut parents = vec![
        Button::new(
            "全部分区",
            filter(route, json!({"parentAreaId":null,"areaId":null})),
        )
        .active(view.all_parents),
    ];
    for (i, item) in areas.iter().enumerate() {
        parents.push(
            Button::new(
                s(&item["name"]),
                filter(
                    route,
                    json!({"parentAreaId":num(&item["id"]),"areaId":null}),
                ),
            )
            .active(view.parent == i as isize),
        );
    }
    out.blocks.push(Block::Buttons(parents));
    if view.children
        && let Some(selected) = areas.get(view.parent as usize)
    {
        let mut sub = vec![
            Button::new("全部", filter(route, json!({"areaId":null}))).active(view.all_children),
        ];
        for (i, item) in items(&selected["subAreas"]).iter().enumerate() {
            sub.push(
                Button::new(
                    s(&item["name"]),
                    filter(route, json!({"areaId":num(&item["id"])})),
                )
                .active(view.child == i as isize),
            );
        }
        out.blocks.push(Block::Buttons(sub));
    }
}

fn rooms(out: &mut Page, data: &Value) {
    let cards = items(&data["items"]).iter().map(room_card).collect();
    grid(out, cards, "当前没有正在直播的房间");
}

pub(super) fn room_card(room: &Value) -> Card {
    let live = num(&room["liveStatus"]) == 1;
    Card {
        title: s(&room["title"]).to_owned(),
        meta: join(&[
            s(&room["uname"]),
            s(&room["areaName"]).if_empty(s(&room["cateName"])),
        ]),
        cover: s(&room["coverResourceId"])
            .if_empty(s(&room["coverUrl"]))
            .to_owned(),
        badge: if live {
            format!("直播中  {}", count(&room["online"]))
        } else {
            "未开播".into()
        },
        action: go("live", json!({"roomId":room["roomId"],"_search":room})),
    }
}
