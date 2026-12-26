use super::*;

pub(super) async fn load(host: &Host, route: &Route) -> Result<Page> {
    let data = call(host, "plugins.list", json!({})).await?;
    let items = list(&data["items"]);
    if route.name == "plugin" {
        if let Some(entry) = items
            .iter()
            .find(|item| item["manifest"]["id"] == route.params["id"])
        {
            return detail(host, entry, route.params["check"] == true).await;
        }
        let mut p = page("插件已卸载");
        p.blocks.push(Block::Buttons(vec![Button::new(
            "返回插件列表",
            Action::Back,
        )]));
        return Ok(p);
    }
    let mut p = page("插件");
    p.blocks.push(Block::Buttons(vec![
        Button::new(
            "导入插件包",
            prompt(
                "输入本地 .mbplugin 文件的完整路径",
                "",
                Action::Run("plugins.import", json!({"path":"$input"})),
            ),
        ),
        Button::new(
            "订阅 GitHub 仓库",
            prompt(
                "输入 owner/repository 或 GitHub 仓库地址",
                "",
                Action::Run("plugins.addRepository", json!({"repository":"$input"})),
            ),
        ),
    ]));
    if items.is_empty() {
        p.blocks.push(Block::Empty("还没有安装插件".into()));
    } else {
        p.blocks
            .push(Block::Section(format!("已安装 · {}", items.len())));
    }
    for entry in items {
        let manifest = &entry["manifest"];
        let id = s(&manifest["id"]);
        let state = match (
            entry["enabled"] == true,
            entry["pendingVersion"].is_string(),
        ) {
            (_, true) => "有待启用的更新",
            (true, _) => "已启用",
            _ => "已停用",
        };
        p.blocks.push(row(
            s(&manifest["name"]),
            strings(&[s(&manifest["version"]), state, s(&manifest["description"])]),
            "",
            go("plugin", json!({"id":id})),
            vec![enable_button(entry)],
        ));
    }
    p.extra = data;
    Ok(p)
}

fn enable_button(entry: &Value) -> Button {
    let active = entry["enabled"] == true;
    Button::new(
        if active { "停用" } else { "启用" },
        Action::Run(
            "plugins.setEnabled",
            json!({"id":entry["manifest"]["id"],"enabled":!active}),
        ),
    )
}

async fn detail(host: &Host, entry: &Value, check: bool) -> Result<Page> {
    let manifest = &entry["manifest"];
    let id = s(&manifest["id"]);
    let name = s(&manifest["name"]);
    let mut p = page(name);
    p.extra = entry.clone();
    p.blocks.push(Block::Text(strings(&[
        id,
        s(&manifest["version"]),
        s(&manifest["author"]),
    ])));
    if !s(&manifest["description"]).is_empty() {
        p.blocks
            .push(Block::Text(s(&manifest["description"]).into()));
    }
    let mut actions = vec![enable_button(entry)];
    if let Some(pending) = entry["pendingVersion"].as_str() {
        actions.push(Button::new(
            format!("启用 {pending}"),
            confirm(
                format!("切换到 {name} {pending}？"),
                "plugins.activatePending",
                json!({"id":id}),
            ),
        ));
    }
    actions.push(Button::new(
        "卸载",
        confirm(
            format!("卸载“{name}”？已保存的插件数据将保留。"),
            "plugins.uninstall",
            json!({"id":id,"deleteData":false}),
        ),
    ));
    p.blocks.push(Block::Buttons(actions));
    p.blocks.push(Block::Section("更新来源".into()));
    let source = &entry["source"];
    let mut repository = String::new();
    if source.is_object() {
        repository = format!("{}/{}", s(&source["owner"]), s(&source["repository"]));
        p.blocks.push(Block::Text(repository.clone()));
    }
    let mut controls = vec![Button::new(
        if source.is_object() {
            "更换仓库"
        } else {
            "设置仓库"
        },
        prompt(
            "输入 GitHub 仓库 owner/repository",
            &repository,
            Action::Run("plugins.subscribe", json!({"id":id,"repository":"$input"})),
        ),
    )];
    if source.is_object() {
        let locked = source["pinnedVersion"].is_string();
        let mut updated = source.clone();
        updated["pinnedVersion"] = if locked {
            Value::Null
        } else {
            manifest["version"].clone()
        };
        controls.push(
            Button::new(
                if locked {
                    "解除版本锁定"
                } else {
                    "锁定当前版本"
                },
                Action::Run("plugins.subscribe", json!({"id":id,"source":updated})),
            )
            .active(locked),
        );
        controls.push(Button::new(
            "检查更新",
            go("plugin", json!({"id":id,"check":true})),
        ));
    }
    p.blocks.push(Block::Buttons(controls));
    if check && source.is_object() {
        match call(host, "plugins.checkUpdate", json!({"id":id,"force":true})).await {
            Ok(result) if result["update"].is_object() => {
                let update = &result["update"];
                let version = s(&update["version"]);
                let meta = strings(&[s(&update["name"]), &bytes(number(&update["size"]))]);
                p.blocks.push(row(
                    format!("可更新至 {version}"),
                    meta,
                    "",
                    Action::None,
                    vec![Button::new(
                        "下载更新",
                        confirm(
                            format!("从 {repository} 下载版本 {version}？"),
                            "plugins.downloadUpdate",
                            json!({"id":id}),
                        ),
                    )],
                ));
            }
            Ok(_) => p.blocks.push(Block::Text("暂无可下载的更新。".into())),
            Err(_) => p.blocks.push(row(
                "无法检查更新",
                "请检查仓库地址和网络连接",
                "",
                Action::Refresh,
                vec![Button::new("重试", Action::Refresh)],
            )),
        }
    }
    let nodes = list(&manifest["nodes"]);
    let tasks = list(&manifest["tasks"]);
    let caps: Vec<_> = list(&manifest["capabilities"])
        .iter()
        .filter_map(Value::as_str)
        .collect();
    if !nodes.is_empty() || !tasks.is_empty() || !caps.is_empty() {
        p.blocks.push(Block::Section("插件功能".into()));
        for node in nodes.iter().filter(|node| node["internal"] != true) {
            p.blocks.push(row(
                s(&node["name"]),
                s(&node["interface"]),
                "",
                Action::None,
                vec![],
            ));
        }
        for task in tasks {
            p.blocks
                .push(row(s(&task["name"]), "后台任务", "", Action::None, vec![]));
        }
        if !caps.is_empty() {
            p.blocks
                .push(Block::Text(format!("声明的权限  {}", caps.join("、"))));
        }
    }
    if let Some(reason) = crate::plugin_support::unavailable(s(&manifest["id"])) {
        p.blocks.push(Block::Text(reason.into()));
    }
    Ok(p)
}

fn source(input: &str) -> Result<Value> {
    let input = input.trim().trim_end_matches('/');
    let input = input.strip_prefix("https://github.com/").unwrap_or(input);
    let valid = |s: &str| {
        !matches!(s, "" | "." | "..")
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
    };
    let Some((owner, repo)) = input
        .split_once('/')
        .filter(|(owner, repo)| valid(owner) && valid(repo))
    else {
        return Err("请输入 owner/repository 或完整的 GitHub 仓库地址".into());
    };
    Ok(json!({"owner":owner,"repository":repo,"includePrerelease":false,"pinnedVersion":null}))
}

pub(super) async fn repository(host: &Host, method: &str, payload: Value) -> Result<String> {
    if method == "plugins.subscribe" && payload["source"].is_object() {
        let installed = call(host, method, payload).await?;
        return Ok(if installed["source"]["pinnedVersion"].is_string() {
            "已锁定当前版本"
        } else {
            "已解除版本锁定"
        }
        .into());
    }
    let repo = source(s(&payload["repository"]))?;
    let data = call(host, method, json!({"id":payload["id"],"source":repo})).await?;
    Ok(format!("已订阅 {}", s(&data["manifest"]["name"])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repository_requires_exactly_two_components() {
        assert_eq!(
            source("me/plugin-name").unwrap(),
            source("https://github.com/me/plugin-name/").unwrap()
        );
        for invalid in [
            "",
            "a/",
            "a/b/c",
            "../x",
            "https://example.com/a/b",
            "a/b?tag=v1",
        ] {
            assert!(source(invalid).is_err(), "{invalid}");
        }
    }
}
