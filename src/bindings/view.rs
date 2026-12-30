//! Ordered, immutable layout instructions. No action payloads, host paths,
//! credentials, images or cursor lists are copied into the composition.
use serde::Deserialize;
use serde_json::Value;
use std::rc::Rc;

/// One read-only result per pure layout function. Keep the full input so that
/// even a change to a nested field invalidates it. Never cache command results.
pub(crate) struct Projection<T>(Option<(Value, Rc<T>)>);

impl<T> Default for Projection<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T> Projection<T> {
    pub(crate) fn read(
        &mut self,
        input: Value,
        build: impl FnOnce(&Value) -> anyhow::Result<T>,
    ) -> anyhow::Result<Rc<T>> {
        if let Some((key, result)) = &self.0
            && *key == input
        {
            return Ok(Rc::clone(result));
        }
        self.0 = None;
        let result = Rc::new(build(&input)?);
        self.0 = Some((input, Rc::clone(&result)));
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
