//! Ordered, immutable layout instructions. No action payloads, host paths,
//! credentials, images or cursor lists are copied into the composition.
use serde::Deserialize;
use serde_json::Value;
use std::rc::Rc;

/// Immutable UI projection of the settings owner. No raw preferences, edits,
/// or native write handles are carried by the widgets.
#[derive(Clone, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Presentation {
    pub queue: bool,
    pub keep_queue: bool,
    pub chapters: bool,
    pub keep_chapters: bool,
    pub mini: bool,
    pub history: bool,
    pub auto: bool,
    pub aspect: String,
    pub mirror: bool,
    pub subtitles: bool,
    pub comments: bool,
    pub default_comments: bool,
    pub danmaku: bool,
    pub language: String,
    pub style: Value,
}

/// One read-only result per pure layout function. Keep the full input so that
/// even a change to a nested field invalidates it. Never cache command results.
pub(crate) struct Projection<T>(Option<(Value, Rc<T>)>, bool);

impl<T> Default for Projection<T> {
    fn default() -> Self {
        Self(None, false)
    }
}

impl<T> Projection<T> {
    pub(crate) fn invalidate(&mut self) {
        self.1 = true;
    }
    pub(crate) fn peek(&self) -> Option<&T> {
        self.0.as_ref().map(|(_, value)| value.as_ref())
    }
    pub(crate) fn read(
        &mut self,
        input: Value,
        build: impl FnOnce(&Value) -> anyhow::Result<T>,
    ) -> anyhow::Result<Rc<T>> {
        if let Some((key, result)) = &self.0
            && !self.1
            && *key == input
        {
            return Ok(Rc::clone(result));
        }
        self.0 = None;
        let result = Rc::new(build(&input)?);
        self.0 = Some((input, Rc::clone(&result)));
        self.1 = false;
        Ok(result)
    }
}

#[derive(Deserialize, Debug, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Surface {
    Scroll,
    Stage,
    Stream,
    Discussion,
}
/// Handles are extracted using the active EngineHandle, never reconstructed
/// from integer indices. The Signals scope owns the viewport and scroll slot.
pub(crate) struct Mounted {
    pub media: Option<Rc<crate::watch::Plan>>,
    pub view: Composition,
    pub outlets: std::collections::HashMap<String, lim_ui_core::NodeId>,
    pub viewport: lim_ui_core::NodeId,
    pub offset: lim_ui_core::Slot<[f32; 2]>,
    pub backdrop: lim_ui_core::NodeId,
    pub foreground: lim_ui_core::NodeId,
    pub failure: Option<Failure>,
    pub children: Vec<lim_ui_core::NodeId>,
}
#[derive(Debug)]
pub(crate) struct Failure {
    pub button: lim_ui_core::NodeId,
    pub message: lim_ui_core::NodeId,
    pub offset: lim_ui_core::Slot<skia_safe::Matrix>,
}
impl std::ops::Deref for Mounted {
    type Target = Composition;
    fn deref(&self) -> &Self::Target {
        &self.view
    }
}
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct Composition {
    pub surface: Surface,
    #[allow(dead_code)]
    pub title: String,
    #[allow(dead_code)]
    pub fade: bool,
    #[serde(default)]
    pub keyboard: bool,
    #[allow(dead_code)]
    #[serde(default)]
    pub pinned: Option<Value>,
    #[allow(dead_code)]
    #[serde(default)]
    pub spacing: f32,
    #[allow(dead_code)]
    #[serde(default, rename = "headerHeight")]
    pub header_height: f32,
    pub rows: Vec<Row>,
}
#[derive(Deserialize, Debug)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum Row {
    Gap {
        height: f32,
    },
    LiveTabs,
    LiveAreas {
        strip: AreaStrip,
    },
    LiveRooms,
    LiveGate,
    VideoAnchor {
        #[serde(rename = "box")]
        rect: [f32; 4],
        safe: bool,
        back: bool,
    },
    VideoError,
    Reading(crate::watch::Reading),
    VideoThread {
        #[serde(rename = "box")]
        rect: [f32; 4],
        pad: f32,
        bottom: f32,
    },
    VideoReply {
        #[serde(rename = "box")]
        rect: [f32; 4],
        pad: f32,
        skeleton: bool,
    },
    RoomStage {
        #[serde(rename = "box")]
        rect: [f32; 4],
        online: bool,
        back: bool,
        safe: bool,
        offline: String,
        refresh: String,
        author: String,
    },
    RoomChat {
        #[serde(rename = "box")]
        rect: [f32; 4],
        panel: crate::live_ui::ChatPanel,
    },
}
#[derive(Deserialize, Debug)]
pub(crate) struct Link {
    pub label: String,
    pub dest: Destination,
}
#[derive(Debug)]
pub(crate) struct Destination(pub &'static str);
impl<'de> Deserialize<'de> for Destination {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let name = String::deserialize(d)?;
        super::routes::route_name(&name)
            .map(Self)
            .map_err(D::Error::custom)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn projections_only_reuse_identical_inputs_and_retry_failed_changes() {
        let mut view = Projection::default();
        let a = json!({"section":"hub","account":{"id":"9007199254740992"}});
        let b = json!({"section":"hub","account":{"id":"9007199254740993"}});
        let first = view.read(a.clone(), |_| Ok(1)).unwrap();
        let same = view
            .read(a.clone(), |_| panic!("duplicate projection"))
            .unwrap();
        assert!(Rc::ptr_eq(&first, &same));
        assert!(view.read(b.clone(), |_| anyhow::bail!("busy")).is_err());
        assert_eq!(*view.read(b.clone(), |_| Ok(2)).unwrap(), 2);
        assert_eq!(*view.read(a, |_| Ok(3)).unwrap(), 3);
        assert_eq!(*first, 1);
        view = Projection::default();
        assert_eq!(*view.read(b, |_| Ok(4)).unwrap(), 4);
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum PostLink {
    None,
    Video,
    Dynamic,
    VideoComments,
    TypedComments,
    AidComments,
}
#[derive(Clone, Copy, Debug, Deserialize)]
pub(crate) struct PostBinding {
    pub card: PostLink,
    pub discussion: PostLink,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AreaStrip {
    pub label: String,
    pub parent: isize,
    pub all_parents: bool,
    pub children: bool,
    pub all_children: bool,
    pub child: isize,
}
