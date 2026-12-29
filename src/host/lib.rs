#[cfg(feature = "test-fixtures")]
pub mod fixture;
pub mod host;
pub mod offline_downloads;
pub mod source;

pub use host::{HostConfig, NativeHost};
pub use source::{BilibiliSource, LoginState, SourceAdapter, SourceUser};

mod session_health;

/// Branding is independent of the account, data directory and network source.
pub fn test_branding(fixture: bool) -> bool {
    fixture || cfg!(debug_assertions) || option_env!("MIAOBILI_ANDROID_VARIANT") == Some("debug")
}

pub fn app_name(fixture: bool) -> &'static str {
    if option_env!("MIAOBILI_ANDROID_VARIANT") == Some("beta") {
        "bilimili beta"
    } else if test_branding(fixture) {
        "bilimili test"
    } else {
        "bilimili"
    }
}
