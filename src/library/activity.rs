use super::*;

pub(super) async fn load(
    host: &Host,
    params: &Value,
    ctl: &Controller,
    plan: Value,
) -> Result<Page> {
    let data = match s(&plan["kind"]) {
        "later" => call(host, "watchLater.list", json!({})).await?,
        "downloads" => call(host, "downloads.list", json!({})).await?,
        "history" | "me" => call(host, "history.list", json!({})).await?,
        kind => {
            let method = match kind {
                "cursor" => "history.cloudList",
                "search" => "history.cloudSearch",
                _ => return Err("未知记录类型".into()),
            };
            let request = json!({"business":plan["business"],"keyword":plan["keyword"],"page":number(&plan["page"]),
                "max":params["max"],"viewAt":params["viewAt"],"cursorBusiness":params["cursorBusiness"]});
            let (history, shadow) = tokio::join!(
                call(host, method, request),
                call(host, "history.cloudShadowGet", json!({}))
            );
            let mut data = history?;
            match shadow {
                Ok(status) => data["paused"] = json!(status["paused"] == true),
                Err(_) => data["shadowError"] = json!(true),
            }
            data
        }
    };
    let params = params.clone();
    ctl.owner(move |vm| present(vm, &params, &plan, data)).await
}

fn progress(item: &Value, target: &Value) -> (String, Action) {
    let mut label = s(&target["label"]).to_owned();
    // The progress prefix includes a trailing space.
    if number(&target["time"]) > 0 {
        if !label.is_empty() {
            label.push(' ');
        }
        label.push_str(&clock(number(&target["time"])));
    }
    let open = match s(&target["type"]) {
        "article" => Action::Run("history.articleNotice", Value::Null),
        "live" => go("live", json!({"roomId":number(&target["room"])})),
        "detail" => go(
            "detail",
            json!({"videoId":target["video"],"partId":item["partId"],"startMs":number(&target["start"])}),
        ),
        _ => Action::None,
    };
    (label, open)
}

fn project_progress(item: &Value, search: bool) -> Value {
    let mut data = project(
        item,
        &[
            "videoId",
            "bvid",
            "id",
            "kid",
            "business",
            "badge",
            "roomId",
            "liveStatus",
            "epId",
            "seasonId",
            "invalid",
            "durationMs",
            "positionMs",
            "progressMs",
            "watched",
            "finished",
            "watchedAt",
        ],
    );
    if search {
        data["title"] = json!(s(&item["title"]));
        data["authorName"] = json!(s(&item["authorName"]));
    }
    data
}

// Native execution of a bounded column predicate. The library controller
// chooses all columns, operands and ordering, never the storage representation.
#[derive(serde::Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
enum Predicate {
    All,
    Contains { keys: Vec<String>, term: String },
    Include { key: String, value: Value },
    Exclude { key: String, value: Value },
}
impl Predicate {
    fn matches(&self, item: &Value) -> bool {
        match self {
            Self::All => true,
            Self::Contains { keys, term } => keys.iter().any(|key| {
                s(&item[key.as_str()])
                    .to_lowercase()
                    .contains(term.as_str())
            }),
            Self::Include { key, value } => &item[key.as_str()] == value,
            Self::Exclude { key, value } => &item[key.as_str()] != value,
        }
    }
}

pub(super) fn present(vm: &Program, params: &Value, plan: &Value, mut data: Value) -> Result<Page> {
    let kind = s(&plan["kind"]);
    let mut done = 0;
    let mut running = false;
    let predicate = plan
        .get("predicate")
        .map(|rule| serde_json::from_value::<Predicate>(rule.clone()))
        .transpose()
        .map_err(|_| "本地筛选条件无效")?;
    if let Some(items) = data["items"].as_array_mut() {
        if kind == "me" {
            items.truncate(number(&plan["recentLimit"]) as usize);
        }
        for chunk in items.chunks_mut(BATCH) {
            if let Some(filter) = &predicate
                && chunk.iter().all(|item| item["_library"].is_object())
            {
                for item in chunk {
                    let visible = filter.matches(item);
                    let policy = &mut item["_library"];
                    policy["visible"] = json!(visible);
                    done += usize::from(policy["operation"] == "play" || policy["watched"] == true);
                    running |= policy["running"] == true;
                }
                continue;
            }
            let event = if kind == "downloads" {
                json!({"op":"downloads","p":project(params,&["tab"]),"status":chunk.iter().map(|i|s(&i["status"])).collect::<Vec<_>>()})
            } else {
                let search = kind == "history" && !s(&plan["keyword"]).is_empty();
                let rows: Vec<_> = chunk
                    .iter()
                    .map(|i| {
                        let mut row = project_progress(i, search);
                        if kind == "later" {
                            row["resource"] = resource_facts(i);
                        }
                        row
                    })
                    .collect();
                json!({"op":"activity","kind":kind,"p":project(params,&["pending","filter","keyword","query"]),"items":rows})
            };
            let policies: Vec<Value> = decide(vm, event)?;
            if policies.len() != chunk.len() {
                return Err("媒体库条目数量不一致".into());
            }
            for (i, policy) in chunk.iter_mut().zip(policies) {
                done += usize::from(policy["operation"] == "play" || policy["watched"] == true);
                running |= policy["running"] == true;
                i["_library"] = policy;
            }
        }
    }
    let items = list(&data["items"]);
    if kind == "me" {
        let mut p = page("我的");
        p.extra = json!({"recent":data["items"].take()});
        return Ok(p);
    }
    let summary: Value = decide(
        vm,
        json!({"op":"summary","kind":kind,"p":controller::params(params),"count":items.len(),"done":done,"running":running}),
    )?;
    let mut p = match kind {
        "downloads" => Page {
            refresh_ms: summary["refresh"].as_u64(),
            ..Page::default()
        },
        "later" => page("稍后再看"),
        _ => {
            let mut p = page("观看历史");
            next_page(vm, &mut p, "history", params, &data, kind)?;
            p
        }
    };
    if kind != "downloads" {
        p.activity = items.iter().map(ActivityBinding::new).collect();
    }
    let count = items.len();
    data["_library"] = summary;
    data["_library"]["count"] = json!(count);
    data["_library"]["done"] = json!(done);
    p.extra = data;
    Ok(p)
}

// Shares the native item index, including entries hidden by the current
// predicate. Labels and controls come from the TS projection; no sparse mirror.
#[derive(Debug, Clone)]
pub(crate) struct ActivityBinding {
    pub open: Action,
    pub remove: [Button; 1],
}
impl ActivityBinding {
    fn new(item: &Value) -> Self {
        let policy = &item["_library"];
        let remove = match s(&policy["remove"]) {
            "later" => Action::Run(
                "watchLater.remove",
                json!({"videoId":video_id(item),"aid":item["aid"]}),
            ),
            "local" => Action::Run("history.remove", json!({"videoId":item["videoId"]})),
            "cloud" => confirm(
                s(&policy["prompt"]),
                "history.cloudRemove",
                json!({"kid":item["kid"],"videoId":item["videoId"],"aid":item["aid"]}),
            ),
            _ => Action::None,
        };
        Self {
            open: progress(item, &policy["target"]).1,
            remove: [Button::new(s(&policy["removeLabel"]), remove)],
        }
    }
}
pub(crate) fn activity_rows(page: &Page) -> impl Iterator<Item = (&Value, &ActivityBinding)> {
    list(&page.extra["items"])
        .iter()
        .zip(&page.activity)
        .filter(|(item, _)| item["_library"]["visible"] != false)
}
pub(crate) struct MeRecentItem {
    pub id: String,
    pub title: String,
    pub cover_url: String,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub target: Value,
}

pub(crate) fn me_recent_items(page: &Page) -> Vec<MeRecentItem> {
    list(&page.extra["recent"])
        .iter()
        .enumerate()
        .map(|(idx, item)| {
            let t = &item["_library"]["target"];
            let target = match s(&t["type"]) {
                "article" => json!({"kind": "articleNotice"}),
                "live" => json!({"kind": "live", "roomId": number(&t["room"])}),
                "detail" => {
                    let mut obj = json!({
                        "kind": "detail",
                        "videoId": s(&t["video"]),
                        "startMs": number(&t["start"]),
                    });
                    if let Some(p) = item["partId"].as_str() {
                        obj["partId"] = json!(p);
                    } else if let Some(p) = item["partId"].as_u64() {
                        obj["partId"] = json!(p);
                    }
                    obj
                }
                _ => json!({"kind": "none"}),
            };
            let raw_id = s(&item["id"]);
            let id = if !raw_id.is_empty() {
                raw_id.to_owned()
            } else if !s(&item["kid"]).is_empty() {
                s(&item["kid"]).to_owned()
            } else if !s(&item["videoId"]).is_empty() {
                format!("{}:{idx}", s(&item["videoId"]))
            } else {
                format!("recent:{idx}")
            };
            MeRecentItem {
                id,
                title: s(&item["title"]).to_owned(),
                cover_url: cover(item).to_owned(),
                position_ms: item["positionMs"]
                    .as_u64()
                    .unwrap_or_default()
                    .max(item["progressMs"].as_u64().unwrap_or_default()),
                duration_ms: item["durationMs"].as_u64().unwrap_or_default(),
                target,
            }
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;

    fn progress(i: &Value) -> (String, Action) {
        let vm = crate::script::Script::new().unwrap().program();
        let policies: Vec<Value> = decide(
            &vm,
            json!({"op":"activity","kind":"history","p":{},"items":[project_progress(i,false)]}),
        )
        .unwrap();
        super::progress(i, &policies[0]["target"])
    }

    #[test]
    fn history_uses_the_original_target_for_each_media_type() {
        let (_, article) = progress(&json!({"kid":"article_123","videoId":"cv123"}));
        assert!(matches!(article, Action::Run("history.articleNotice", _)));
        let (_, live) = progress(&json!({"business":"live","kid":"live_9876"}));
        assert!(matches!(live,Action::Go(r) if r.name=="live" && r.params["roomId"]==9876));
        let (_, show) = progress(
            &json!({"business":"pgc","seasonId":1234,"videoId":"BV1FIXTURE002","positionMs":5000}),
        );
        assert!(
            matches!(show,Action::Go(r) if r.params["videoId"]=="ss1234" && r.params["startMs"]==0)
        );
    }
}
