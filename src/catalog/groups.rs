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
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Groups {
    rows: Vec<Group>,
    member_group: isize,
    save: Option<Vec<String>>,
}
#[derive(Deserialize)]
struct Group {
    active: bool,
    toggle: Vec<String>,
    editable: bool,
}

fn signed(id: &Value) -> String {
    id.as_i64().map(|id| id.to_string()).unwrap_or_default()
}
fn ids(data: &Value) -> Vec<String> {
    items(data).iter().map(signed).collect()
}
fn numbers(ids: &[String]) -> Result<Vec<i64>> {
    ids.iter()
        .map(|id| id.parse().map_err(|_| "关注分组编号无效".to_owned()))
        .collect()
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
    let groups = groups?;
    let context = context?;
    let mut out = page("关注分组");
    let tags = items(&groups["items"]);
    out.extra["groups"] = groups["items"].clone();
    let view: Groups = owner
        .decide(json!({
            "type":"groupRows","tags":tags.iter().map(|t|signed(&t["tagId"])).collect::<Vec<_>>(),
            "tag":signed(&p["tagId"]),"stored":ids(&context["tagIds"]),
            "selected":p["selectedTagIds"].is_array().then(||ids(&p["selectedTagIds"])),
        }))
        .await?;
    if view.rows.len() != tags.len() {
        return Err("关注分组列表不完整".into());
    }
    if mode == Mode::Assignment {
        out.extra["mid"] = json!(mid);
        out.extra["name"] = route.params["name"].clone();
        assignment(&mut out, route, mid, tags, &context, &view)?;
    } else if mode == Mode::Members {
        let group = tags
            .get(view.member_group as usize)
            .ok_or_else(|| "此分组已被删除".to_owned())?;
        out.title = format!("{}  ·  {} 人", s(&group["name"]), count(&context["total"]));
        out.extra["group"] = group.clone();
        out.extra["total"] = context["total"].clone();
        out.extra["items"] = context["items"].clone();
        for user in items(&context["items"]) {
            let mut row = browse::user_row(user);
            if let Block::Row { buttons, .. } = &mut row {
                buttons.push(assign_button(user));
            }
            out.blocks.push(row);
        }
        if out.blocks.is_empty() {
            out.blocks.push(Block::Empty("这个分组还没有成员".into()));
        }
        pager(&mut out, route, &context, owner).await?;
    } else {
        out.blocks.push(Block::Buttons(vec![create_button()]));
        for (tag, row) in tags.iter().zip(&view.rows) {
            let Some(id) = tag["tagId"].as_i64() else {
                continue;
            };
            let name = s(&tag["name"]);
            let mut actions = Vec::new();
            if row.editable {
                actions.push(Button::new(
                    "重命名",
                    input(
                        "重命名分组",
                        name,
                        Action::Run("relation.renameTag", json!({"tagId":id,"name":"$input"})),
                    ),
                ));
                actions.push(Button::new(
                    "删除",
                    confirm(
                        format!("删除分组「{name}」？组内的 UP 主仍会保留关注。"),
                        Action::Run("relation.deleteTag", json!({"tagId":id})),
                    ),
                ));
            }
            out.blocks.push(Block::Row {
                title: name.to_owned(),
                meta: join(&[&format!("{} 人", count(&tag["count"])), s(&tag["tip"])]),
                image: String::new(),
                action: go("groups", json!({"tagId":id})),
                buttons: actions,
            });
        }
    }
    Ok(out)
}

pub(super) fn assign_button(user: &Value) -> Button {
    Button::new(
        "设置分组",
        go(
            "groups",
            json!({"mid":num(&user["mid"]),"name":user["name"]}),
        ),
    )
}

fn create_button() -> Button {
    Button::new(
        "新建分组",
        input(
            "分组名称（1 至 16 个字）",
            "",
            Action::Run("relation.createTag", json!({"name":"$input"})),
        ),
    )
}

fn assignment(
    out: &mut Page,
    route: &Route,
    mid: u64,
    groups: &[Value],
    saved: &Value,
    view: &Groups,
) -> Result<()> {
    let name = s(&route.params["name"]);
    out.title = if name.is_empty() {
        "设置分组".into()
    } else {
        format!("设置分组  ·  {name}")
    };
    out.extra["tagIds"] = saved["tagIds"].clone();
    let mut choices = Vec::new();
    for (group, row) in groups.iter().zip(&view.rows) {
        if group["tagId"].as_i64().is_none() {
            continue;
        }
        let toggled = numbers(&row.toggle)?;
        choices.push(
            Button::new(
                s(&group["name"]),
                Action::Run("ui.control", json!({"kind":"tagSelection","ids":toggled})),
            )
            .active(row.active),
        );
    }
    out.blocks.push(Block::Buttons(choices));
    let mut controls = vec![create_button()];
    if let Some(ids) = &view.save {
        let ids = numbers(ids)?;
        controls.push(
            Button::new(
                "保存",
                Action::Run("relation.setUserTags", json!({"fid":mid,"tagIds":ids})),
            )
            .active(true),
        );
        controls.push(Button::new(
            "取消",
            Action::Run("ui.control", json!({"kind":"tagSelection","ids":null})),
        ));
    } else {
        controls.push(Button::new("完成", Action::Back));
    }
    out.blocks.push(Block::Buttons(controls));
    Ok(())
}
