use super::*;

#[derive(Deserialize)]
pub(super) struct InlineDownload {
    quality: String,
    options: Vec<Quality>,
    commands: Vec<Command>,
    list: String,
    close: Control,
}

#[derive(Deserialize)]
struct Quality {
    label: String,
    value: String,
    active: bool,
}

#[derive(Deserialize)]
struct Command {
    label: String,
    mode: Mode,
}

#[derive(Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
enum Mode {
    Audio,
    Video,
}

impl InlineDownload {
    pub(super) fn paint(&self, watch: &Watch<'_>, ui: &mut Ui<'_>, mut y: f32, width: f32) -> f32 {
        let Some(part) = watch
            .parts
            .iter()
            .find(|p| p["id"] == watch.extra["partId"])
        else {
            return y;
        };
        let d = watch.detail;
        let options: Vec<_> = self
            .options
            .iter()
            .map(|q| {
                Button::new(
                    &q.label,
                    crate::catalog::filter(ui.route, json!({"quality":q.value})),
                )
                .active(q.active)
            })
            .collect();
        y += ui.buttons(&options, 0., y, width) + 14.;
        let Ok(quality) = self.quality.parse::<u64>() else {
            ui.scene.error = Some(anyhow::anyhow!("invalid download quality"));
            return y;
        };
        let buttons:Vec<_>=self.commands.iter().map(|option|Button::new(&option.label,Action::Run("downloads.start",json!({
            "videoId":watch.extra["videoId"],"partId":part["id"],"mode":option.mode,"quality":quality,
            "title":d["title"],"durationMs":part["durationMs"],"creator":d["creator"],
            "partTitle":part["title"],"authorId":d["authorId"],"aid":d["aid"],"coverUrl":d["coverResourceId"]
        })))).collect();
        let name = s(&part["title"]);
        let title = if name.is_empty() {
            s(&d["title"])
        } else {
            name
        };
        y += ui.action_row(
            title,
            &timestamp(n(&part["durationMs"])),
            "",
            &Action::None,
            &buttons,
            0.,
            y,
            width,
        );
        y += ui.buttons(
            &[Button::new(
                &self.list,
                Action::Go(Route::root("downloads")),
            )],
            0.,
            y,
            width,
        ) + 14.;
        y + ui.buttons(&[watch.button(ui, &self.close)], 0., y, width)
    }
}
