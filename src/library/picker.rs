//! Translate the native controls into membership projections, and keep
//! ephemeral route fields and arbitrary input text out of the controller.
use super::*;

#[derive(Default)]
pub(crate) struct Picker {
    pub tabs: Value,
    pub choices: Vec<(bool, Action)>,
    pub buttons: Option<(Action, Action)>,
}

impl Picker {
    pub(crate) fn tab(&self, tab: &str) -> Action {
        let mut params = self.tabs.clone();
        params["tab"] = json!(tab);
        replace("favorites", params)
    }
    pub(crate) fn read<'a>(
        vm: &Program,
        params: &Value,
        buttons: impl Iterator<Item = Option<&'a Button>>,
        pending: bool,
        loading: bool,
    ) -> Result<Self> {
        let input = project(params, &["pick"]);
        let mut choices = Vec::new();
        let mut rows = buttons
            .map(|button| {
                let Some(button) = button else {
                    return Value::Null;
                };
                let (scope, id) = match &button.action {
                    Action::Run("favorite.addVideo" | "favorite.removeVideo", body) => {
                        ("local", s(&body["folderId"]).to_owned())
                    }
                    Action::Run("cloudFavorites.deal", body) => {
                        let id = match (list(&body["addFolderIds"]), list(&body["delFolderIds"])) {
                            ([add], []) if !button.active => number(add),
                            ([], [remove]) if button.active => number(remove),
                            _ => return Value::Null,
                        };
                        (
                            "cloud",
                            if id == 0 {
                                String::new()
                            } else {
                                id.to_string()
                            },
                        )
                    }
                    _ => return Value::Null,
                };
                json!({"scope":scope,"id":id,"active":button.active})
            })
            .peekable();
        let mut plan = loop {
            let batch: Vec<_> = rows.by_ref().take(BATCH).collect();
            let plan: Value = decide(
                vm,
                json!({"op":"draft","p":input,"rows":batch,"pending":pending,"loading":loading,"final":rows.peek().is_none()}),
            )?;
            for choice in list(&plan["choices"]) {
                let action = if choice["patch"].is_object() {
                    Action::Run("ui.favorite", choice["patch"].clone())
                } else {
                    Action::None
                };
                choices.push((choice["checked"] == true, action));
            }
            if rows.peek().is_none() {
                break plan;
            }
        };
        let mut tabs = plan["tabs"].take();
        if let Some(id) = params.get("folderId") {
            tabs["folderId"] = id.clone();
        }
        let cancel = if plan["cancel"] == true {
            Action::Back
        } else {
            Action::None
        };
        let submit = if plan["submit"].is_object() {
            let mut data = plan["submit"].take();
            for field in ["addFolderIds", "delFolderIds"] {
                for value in data[field].as_array_mut().into_iter().flatten() {
                    *value = json!(s(value).parse::<u64>().map_err(|_| "收藏夹编号无效")?);
                }
            }
            Action::Run("favorite.applySelection", data)
        } else {
            Action::None
        };
        Ok(Self {
            tabs,
            choices,
            buttons: Some((cancel, submit)),
        })
    }
}
