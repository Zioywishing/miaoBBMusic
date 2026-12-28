//! Pure-Rust Android SAF document result hygiene helpers (zero JNI).
//!
//! Document picker commands flow out via `PlatformCommand::OpenDocument` /
//! `PlatformCommand::SaveDocument` and results return asynchronously via
//! `PlatformEvent::DocumentResult`. When a late import arrives for an expired
//! or cancelled request, clean up its temporary cache file safely on Rust side.

#![forbid(unsafe_code)]

use std::path::Path;

/// Removes a temporary imported document created by `LimDocuments.java` if its
/// request is no longer active in `App::document`. Only deletes files that look
/// like app-private temporary imports so user-chosen or unrelated paths are never touched.
pub(crate) fn cleanup_stale_import(path: &Path) {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return;
    };
    let in_subtitles_cache = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        == Some("lim-subtitles");
    if name.starts_with("lim-import-") || in_subtitles_cache {
        let _ = std::fs::remove_file(path);
    }
}
