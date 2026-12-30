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
#[derive(Deserialize, Debug, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Header {
    Creators,
    Messages,
}
/// Handles are extracted using the active EngineHandle, never reconstructed
/// from integer indices. The Signals scope owns the viewport and scroll slot.
pub(crate) struct Mounted {
    pub media: Option<Rc<crate::watch::Plan>>,
    pub view: Composition,
    pub positions: std::collections::HashMap<String, lim_ui_core::Slot<skia_safe::Matrix>>,
    pub outlets: std::collections::HashMap<String, lim_ui_core::NodeId>,
    pub viewport: lim_ui_core::NodeId,
    pub offset: lim_ui_core::Slot<[f32; 2]>,
    pub backdrop: lim_ui_core::NodeId,
    pub foreground: lim_ui_core::NodeId,
    pub back: Option<lim_ui_core::NodeId>,
    pub header: Option<lim_ui_core::NodeId>,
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
    pub title: String,
    pub fade: bool,
    #[serde(default)]
    pub keyboard: bool,
    pub pinned: Option<Header>,
    #[serde(default)]
    pub catalog: Vec<crate::extensions::CatalogPart>,
    #[serde(default)]
    pub spacing: f32,
    #[serde(default, rename = "headerHeight")]
    pub header_height: f32,
    #[serde(rename = "searchControls")]
    pub search_controls: Option<crate::search_ui::Controls>,
    pub rows: Vec<Row>,
}
#[derive(Deserialize, Debug)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum Row {
    Profile(Profile),
    Shortcuts {
        height: f32,
        items: [Link; 4],
    },
    Links {
        height: f32,
        items: Vec<Link>,
    },
    Recent {
        pending: bool,
        columns: f32,
    },
    Gap {
        height: f32,
    },
    Tiles(Tiles),
    RankingSummary,
    TileGrid,
    FeedEnd {
        label: String,
    },
    Search {
        widget: crate::search_ui::Widget,
    },
    MessageGate(crate::library_ui::MessageGate),
    MessageNotice {
        text: String,
    },
    Inbox(crate::library_ui::Mailbox),
    Shelf(crate::library_ui::Shelf),
    SettingsAccount {
        account: crate::settings_ui::Hub,
    },
    SettingsLinks {
        group: String,
        height: f32,
        items: Vec<crate::settings_ui::Link>,
    },
    SettingControls {
        keys: Vec<String>,
        controls: Vec<crate::settings_ui::Setting>,
    },
    AppearanceChooser {
        choices: crate::settings_ui::Appearance,
    },
    KeyboardHelp {
        shortcuts: Vec<crate::settings_ui::ShortcutGroup>,
    },
    Diagnostics,
    Blocklist,
    AccountBadge(crate::settings_ui::Badge),
    AccountLinks {
        width: f32,
        #[serde(rename = "rowHeight")]
        row_height: f32,
        links: Vec<crate::settings_ui::LoginLink>,
    },
    AccountLogout(crate::settings_ui::Logout),
    QrCard(crate::settings_ui::QrCard),
    Extensions {
        width: f32,
    },
    PackageSection {
        part: crate::extensions::PackagePart,
        width: f32,
    },
    Activity,
    ProfileHeader {
        moderation: Option<Moderation>,
    },
    ProfileTabs,
    ProfileNotice {
        field: crate::social_ui::NoticeField,
        title: String,
        retry: String,
    },
    ProfileLogin,
    ProfileOrder {
        placeholder: String,
        label: String,
    },
    ProfilePrivacy {
        title: String,
        hint: String,
    },
    ProfilePosts {
        empty: String,
    },
    ProfileFolders {
        favorites: bool,
        empty: String,
        pending: bool,
        footer: String,
    },
    ProfileClips {
        order: bool,
        placeholders: usize,
        empty: String,
        footer: String,
        gap: f32,
    },
    CollectionVideos,
    Relations,
    FeedGate,
    Errors,
    GroupList {
        widget: GroupWidget,
        width: f32,
    },
    LiveTabs,
    LiveAreas {
        strip: AreaStrip,
    },
    LiveRooms,
    LiveGate,
    Lightbox {
        controls: crate::social_ui::PhotoControls,
    },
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
        panel: crate::social_ui::ChatPanel,
    },
    ArticleBody {
        #[serde(rename = "box")]
        rect: [f32; 4],
        offset: f32,
        edge: f32,
        #[serde(rename = "maxWidth")]
        max_width: f32,
    },
    DiscussionBar {
        #[serde(rename = "box")]
        rect: [f32; 4],
        title: String,
        menu: bool,
    },
    DiscussionRail {
        #[serde(rename = "box")]
        rect: [f32; 4],
        side: bool,
        pad: f32,
    },
    MobileThread {
        #[serde(rename = "box")]
        rect: [f32; 4],
        pad: f32,
    },
    MobileFlow {
        #[serde(rename = "box")]
        rect: [f32; 4],
        pad: f32,
        footer: f32,
    },
    ReplyBar {
        #[serde(rename = "box")]
        rect: [f32; 4],
        pad: f32,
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
#[derive(Deserialize, Debug)]
pub(crate) struct Profile {
    pub guest: bool,
    pub title: String,
    pub caption: String,
    pub height: f32,
    pub mid: String,
}
#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Tiles {
    pub play: Option<String>,
    pub plan: crate::catalog::FeedPlan,
    pub ranked: bool,
    pub gap: f32,
    pub content: Contents,
    pub sentinel: bool,

    pub empty_height: f32,
}
#[derive(Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Contents {
    Grid,
    Pending,
    Empty,
    Next,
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
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum Moderation {
    Block { label: String, confirm: String },
    Unblock { label: String, message: String },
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

#[derive(Deserialize, Debug)]
pub(crate) struct GroupEntry {
    pub id: String,
    pub active: bool,
    pub editable: bool,
}
#[derive(Deserialize, Debug)]
pub(crate) struct CreateGroup {
    pub label: String,
    pub prompt: String,
}
#[derive(Debug, Deserialize)]
#[serde(tag = "part", rename_all = "camelCase")]
pub(crate) enum GroupWidget {
    AssignmentHeading {
        label: String,
        named: String,
        hint: String,
    },
    MembersHeading {
        fallback: String,
        unit: String,
    },
    AssignmentPlaceholder,
    TagsPlaceholder,
    PeoplePlaceholder,
    Empty {
        message: String,
    },
    Switches {
        rows: Vec<GroupEntry>,
        unit: String,
    },
    Submit {
        create: CreateGroup,
        save: Option<Vec<String>>,
        commit: String,
        reset: String,
        done: String,
    },
    People {
        assign: String,
    },
    Append {
        label: String,
    },
    Create {
        label: String,
        prompt: String,
    },
    Tags {
        rows: Vec<GroupEntry>,
        unit: String,
        rename: String,
        prompt: String,
        remove: String,
        confirm: String,
    },
}
