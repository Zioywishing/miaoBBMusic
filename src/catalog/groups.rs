//! Follow groups use signed IDs. The built-in special group is -10 and the
//! default group (0) is exclusive of all other selections.
use super::*;
use std::collections::BTreeSet;

pub(super) async fn load(host: &Host, route: &Route) -> Result<Page> {
    let p = &route.params;
    let mid = num(&p["mid"]);
    let tag_id = p["tagId"].as_i64();
    let context = async {
        if mid != 0 {
            call(host, "relation.userTags", json!({"fid":mid})).await
        } else if tag_id.is_some() {
            call(host, "relation.tagMembers", p.clone()).await
        } else {
            Ok(Value::Null)
        }
    };
    let (groups, context) = tokio::join!(call(host, "relation.tags", json!({})), context);
    let groups = groups?;
    let context = context?;
    let mut out = page("关注分组");
    let tags = items(&groups["items"]);
    out.extra["groups"] = groups["items"].clone();
    if mid != 0 {
        out.extra["mid"] = json!(mid);
        out.extra["name"] = route.params["name"].clone();
        assignment(&mut out, route, mid, tags, &context);
    } else if let Some(id) = tag_id {
        let group = tags
            .iter()
            .find(|v| v["tagId"] == id)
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
        pager(&mut out, route, &context);
    } else {
        out.blocks.push(Block::Buttons(vec![create_button()]));
        for tag in tags {
            let Some(id) = tag["tagId"].as_i64() else {
                continue;
            };
            let name = s(&tag["name"]);
            let mut actions = Vec::new();
            if id > 0 {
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

fn assignment(out: &mut Page, route: &Route, mid: u64, groups: &[Value], saved: &Value) {
    let name = s(&route.params["name"]);
    out.title = if name.is_empty() {
        "设置分组".into()
    } else {
        format!("设置分组  ·  {name}")
    };
    let incoming = &route.params["selectedTagIds"];
    let read_ids = |ids: &Value| -> BTreeSet<i64> {
        items(ids)
            .iter()
            .filter_map(Value::as_i64)
            .filter(|&id| id != 0)
            .collect()
    };
    let stored = read_ids(&saved["tagIds"]);
    let selected = if incoming.is_array() {
        read_ids(incoming)
    } else {
        stored.clone()
    };
    out.extra["tagIds"] = saved["tagIds"].clone();
    let mut choices = Vec::new();
    for group in groups {
        let Some(id) = group["tagId"].as_i64() else {
            continue;
        };
        let mut toggled = selected.clone();
        let active = if id == 0 {
            toggled.clear();
            selected.is_empty()
        } else if toggled.remove(&id) {
            true
        } else {
            toggled.insert(id);
            false
        };
        choices.push(
            Button::new(
                s(&group["name"]),
                Action::Run("ui.params", json!({"selectedTagIds":toggled})),
            )
            .active(active),
        );
    }
    out.blocks.push(Block::Buttons(choices));
    let mut controls = vec![create_button()];
    if selected != stored {
        let ids = if selected.is_empty() {
            json!([0])
        } else {
            json!(selected)
        };
        controls.push(
            Button::new(
                "保存",
                Action::Run("relation.setUserTags", json!({"fid":mid,"tagIds":ids})),
            )
            .active(true),
        );
        controls.push(Button::new(
            "取消",
            Action::Run("ui.params", json!({"selectedTagIds":null})),
        ));
    } else {
        controls.push(Button::new("完成", Action::Back));
    }
    out.blocks.push(Block::Buttons(controls));
}
