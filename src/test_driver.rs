//! Owner-thread inputs for headless fixtures. Never synthesize product actions.
//! Use the mounted UI where possible, including the host's key and IME paths.
use super::{App, MiaoBiliHostApp};
use lim_host::HostDriver;
use lim_input::{
    ImeConnectionId, ImeEvent, ImeState, KeyEvent, KeyPhase, LogicalKey, Modifiers, PhysicalKey,
};
use lim_ui_core::UiEngine;
use serde_json::json;
use std::time::Instant;

type Driver = HostDriver<MiaoBiliHostApp>;

fn press(
    driver: &mut Driver,
    origin: Instant,
    physical: PhysicalKey,
    logical: LogicalKey,
    modifiers: Modifiers,
) {
    for phase in [KeyPhase::Down, KeyPhase::Up] {
        let ns = origin.elapsed().as_nanos().min(u64::MAX as u128) as u64;
        let result = driver
            .push_raw_key_event(KeyEvent::new(
                ns, 1, physical, logical, phase, modifiers, None,
            ))
            .expect("fixture keyboard input");
        assert!(
            phase == KeyPhase::Up || result.handled,
            "unhandled key {logical:?}"
        );
    }
}

pub enum PaletteItem {
    Settings,
    SystemTheme,
    Plugins,
    Bypass,
}

pub fn choose(driver: &mut Driver, origin: Instant, item: PaletteItem) {
    assert!(driver.app().app().expect("attached view").fixture);
    let query = match item {
        PaletteItem::Settings => "settings",
        PaletteItem::SystemTheme => "theme system",
        PaletteItem::Plugins => "plugins",
        PaletteItem::Bypass => "plugins bypass",
    };
    press(
        driver,
        origin,
        PhysicalKey::KEY_K,
        LogicalKey::KEY_K,
        Modifiers::CONTROL,
    );
    let (connection, _, _) = driver
        .app_mut()
        .input_connection()
        .expect("palette IME")
        .expect("open palette");
    assert!(
        driver
            .on_ime_event(ImeEvent::StateChanged {
                connection: ImeConnectionId(connection),
                state: ImeState::from_text_end(query),
            })
            .expect("filter palette")
            .handled
    );
    press(
        driver,
        origin,
        PhysicalKey::ENTER,
        LogicalKey::ENTER,
        Modifiers::empty(),
    );
}

pub fn search(driver: &mut Driver, origin: Instant) {
    assert!(driver.app().app().expect("attached view").fixture);
    press(
        driver,
        origin,
        PhysicalKey::KEY_F,
        LogicalKey::KEY_F,
        Modifiers::CONTROL,
    );
}

impl App {
    pub fn fixture_video_center(&mut self, engine: &mut UiEngine) -> (f64, f64) {
        assert!(self.fixture);
        let viewport = self.page_viewport();
        let hit = self
            .scene
            .visible_media(engine, "BV1FIXTURE001", viewport)
            .expect("first fixture cover");
        let point = hit.anchor.rect.center();
        (f64::from(point.x * self.dpr), f64::from(point.y * self.dpr))
    }

    pub fn fixture_assert_video(&self) {
        assert!(self.fixture);
        let video = self.media.route.as_ref().expect("fixture playback");
        assert_eq!(video.params["videoId"], "BV1FIXTURE001");
        assert_eq!(video.params["partId"], "1000");
    }

    // Locate controls by their existing bindings. Only the measured point
    // escapes. Hit testing and activation still happen on pointer down/up.
    pub fn fixture_panel_center(&mut self, engine: &mut UiEngine) -> (f64, f64) {
        use super::Action;
        assert!(self.fixture);
        if let Some(id) = self
            .scene
            .order
            .iter()
            .copied()
            .find(|node| match self.scene.actions.get(node) {
                Some(Action::Go(r)) => r.name == "plugin" && r.params["id"] == "org.test.panel",
                Some(Action::Run("extension.reload", target)) => {
                    target["id"] == "org.test.panel" && target["revision"] == "rev1"
                }
                _ => false,
            })
        {
            let point = self
                .scene
                .bounds(engine, id)
                .expect("panel control layout")
                .center();
            return (f64::from(point.x * self.dpr), f64::from(point.y * self.dpr));
        }

        // Pure TS Signals Plugins / Plugin detail pages register interactive nodes
        // directly in `InteractionRegistry` (no legacy `scene.actions`).
        let mut clickable = Vec::new();
        let mut stack = vec![self.scene.root];
        let reg = self.scene.script.interaction_registry().borrow();
        while let Some(node) = stack.pop() {
            if reg
                .node_capabilities(node)
                .contains(lim_app_interaction::NodeInteractionCapabilities::CLICK)
            {
                clickable.push(node);
            }
            if let Ok(children) = engine.children(node) {
                stack.extend(children.iter().rev().copied());
            }
        }
        drop(reg);

        let mut rects: Vec<lim_ui_core::skia_safe::Rect> = clickable
            .into_iter()
            .filter_map(|node| self.scene.bounds(engine, node))
            .filter(|r| r.width() > 0.5 && r.height() > 0.5)
            .collect();
        rects.sort_by(|a, b| a.top.total_cmp(&b.top).then_with(|| a.left.total_cmp(&b.left)));

        let rect = match self.screen.route.name {
            "plugins" => rects
                .into_iter()
                .find(|r| r.top >= 120. && r.width() >= 240. && r.height() >= 60.)
                .expect("mounted TS plugin catalog card"),
            "plugin" => rects
                .into_iter()
                .filter(|r| r.top >= 180. && r.width() >= 90. && r.width() <= 160. && r.height() >= 40. && r.height() <= 48.)
                .max_by(|a, b| a.top.total_cmp(&b.top))
                .expect("mounted TS plugin reload button"),
            other => panic!("unexpected route for fixture_panel_center: {other}"),
        };
        let point = rect.center();
        (f64::from(point.x * self.dpr), f64::from(point.y * self.dpr))
    }

    // The palette can bypass effects but has no restore shortcut. Exercise
    // the drawer command with the same TS validation and pending reply flow.
    pub fn fixture_restore_effects(&mut self, engine: &mut UiEngine) {
        assert!(self.fixture);
        self.run_command(engine, "player.pluginBypass", json!(false));
    }

    // Deliver a saved scene in storage format. Production restore resolves
    // the installed revision, checks trust and binds the current apply job.
    pub fn fixture_restore_scene(&mut self, engine: &mut UiEngine) {
        assert!(self.fixture);
        let job = self
            .plugin_decision(&json!({"type":"requestScene"}))
            .unwrap()
            .as_u64()
            .unwrap();
        self.receive(
            engine,
            super::navigation::Event::Scenes(
                self.generation,
                job,
                self.media.controller_epoch,
                "audioScenes.restore",
                Ok(json!({
                    "epoch": self.media.controller_epoch,
                    "nodes": [{
                        "pluginId": "org.test.a",
                        "configuration": {"mbxRevision": "rev1", "mbx": {"gain": 0.25}}
                    }]
                })),
            ),
        );
    }

    // These cases exercise native editor corrections even while occluded,
    // when there is no mounted emote grid to click.
    pub fn fixture_compose_reply(&mut self, engine: &mut UiEngine) {
        assert!(self.fixture);
        self.run_command(
            engine,
            "watch.compose",
            json!({"name": "同学", "payload": {"aid": 42, "root": 66, "parent": 68}}),
        );
    }

    pub fn fixture_insert_emote(&mut self, engine: &mut UiEngine) {
        assert!(self.fixture);
        self.run_command(engine, "watch.emote", json!({"text": "[妙啊]"}));
    }

    pub fn fixture_erase_emote(&mut self, engine: &mut UiEngine) {
        assert!(self.fixture);
        self.run_command(engine, "watch.erase", serde_json::Value::Null);
    }
}
