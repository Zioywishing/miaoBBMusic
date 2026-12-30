//! Fixture-only transport for the ADB lim-fixture-tree request.
#![forbid(unsafe_code)]

use super::AndroidHostState;

pub(super) fn snapshot(state: &mut AndroidHostState) -> String {
    let (engine, host) = state.driver.driver_mut().engine_and_app_mut();
    host.app()
        .and_then(|app| app.fixture_tree(engine))
        .map_or_else(|| "{}".to_owned(), |tree| tree.to_string())
}
