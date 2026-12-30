//! Ordered, immutable layout instructions. No action payloads, host paths,
//! credentials, images or cursor lists are copied into the composition.
use serde::Deserialize;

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
    pub spacing: f32,
    pub rows: Vec<Row>,
}
#[derive(Deserialize, Debug)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum Row {
    Profile(Profile),
    Shortcuts { items: [Link; 4] },
    Links { items: Vec<Link> },
    Recent { pending: bool, columns: f32 },
    Gap { height: f32 },
    Tiles(Tiles),
    SearchField,
    Inbox,
    Library,
    Preferences { group: Group },
    LoginQr,
    Extensions,
    Activity,
    Community,
    Blocks,
}
#[derive(Deserialize, Debug)]
pub(crate) struct Link {
    pub dest: Destination,
    pub label: String,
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
    pub ranked: bool,
    pub gap: f32,
    pub content: Contents,
    pub sentinel: bool,
    pub end: bool,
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
#[derive(Deserialize, Debug)]
#[serde(tag = "type", rename_all = "camelCase")]
pub(crate) enum Group {
    Controls { keys: Vec<String> },
    Appearance,
    Shortcuts,
    Diagnostics,
    Blocklist,
    Hub,
}
