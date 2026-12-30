//! Follow groups use signed IDs. The built-in special group is -10 and the
//! default group (0) is exclusive of all other selections.
use super::*;
use crate::bindings::Program;

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(super) enum Mode {
    Assignment,
    Members,
    List,
}
fn signed(id: &Value) -> String {
    id.as_i64().map(|id| id.to_string()).unwrap_or_default()
}
pub(super) fn plan(program: &Program, route: &Route) -> Result<Mode> {
    let p = &route.params;
    program
        .social(&json!({"type":"groups","mid":comments::id(&p["mid"]),"tag":signed(&p["tagId"])}))
        .map_err(|_| "关注分组请求生成失败，请重试".into())
}
pub(super) async fn load(
    host: &Host,
    route: &Route,
    mode: Mode,
    owner: &impl CatalogOwner,
) -> Result<Page> {
    let p = &route.params;
    let mid = num(&p["mid"]);
    let context = async {
        match mode {
            Mode::Assignment => call(host, "relation.userTags", json!({"fid":mid})).await,
            Mode::Members => call(host, "relation.tagMembers", p.clone()).await,
            Mode::List => Ok(Value::Null),
        }
    };
    let (groups, context) = tokio::join!(call(host, "relation.tags", json!({})), context);
    let mut groups = groups?;
    let mut context = context?;
    let mut out = page("关注分组");
    out.extra["groups"] = groups["items"].take();
    match mode {
        Mode::Assignment => {
            out.extra["mid"] = json!(mid);
            out.extra["name"] = p["name"].clone();
            out.extra["tagIds"] = context["tagIds"].take();
            let name = s(&p["name"]);
            out.title = if name.is_empty() {
                "设置分组".into()
            } else {
                format!("设置分组  ·  {name}")
            };
        }
        Mode::Members => {
            let group = items(&out.extra["groups"])
                .iter()
                .find(|tag| tag["tagId"].is_i64() && tag["tagId"] == p["tagId"])
                .ok_or_else(|| "此分组已被删除".to_owned())?;
            out.title = format!("{}  ·  {} 人", s(&group["name"]), count(&context["total"]));
            out.extra["group"] = group.clone();
            pager(&mut out, route, &context, owner).await?;
            out.extra["total"] = context["total"].take();
            out.extra["items"] = context["items"].take();
        }
        Mode::List => {}
    }
    Ok(out)
}
