//! Non-blocking macOS `NSOpenPanel` / `NSSavePanel` helpers using `beginWithCompletionHandler:`.
//!
//! Never calls `runModal()`, so the AppKit main loop is never blocked. Must be invoked on the
//! macOS main thread; calling from a background thread (such as headless unit tests) cleanly
//! returns `Err(FsError::Unsupported(...))`.

use std::path::PathBuf;

use block2::RcBlock;
use objc2_app_kit::{NSModalResponseOK, NSOpenPanel, NSSavePanel};
use objc2_foundation::{MainThreadMarker, NSString};

use crate::{FilePickerOptions, FsError, SavePickerOptions};

/// Launches a non-blocking macOS `NSOpenPanel` on the main thread and invokes `on_done`
/// with `Ok(Some(paths))` if the user confirmed, or `Ok(None)` if cancelled.
pub(crate) fn launch_open_panel(
    opts: FilePickerOptions,
    on_done: impl Fn(Option<Vec<PathBuf>>) + 'static,
) -> Result<(), FsError> {
    let Some(mtm) = MainThreadMarker::new() else {
        return Err(FsError::Unsupported(
            "macOS NSOpenPanel requires the AppKit main thread",
        ));
    };

    // SAFETY: `mtm` proves we are executing on the macOS main thread; AppKit panel creation and
    // configuration are main-thread APIs and the completion block retains `panel` until resolved.
    #[allow(unsafe_code)]
    unsafe {
        let panel = NSOpenPanel::openPanel(mtm);
        if let Some(title) = opts.title.as_deref() {
            let ns_title = NSString::from_str(title);
            panel.setTitle(Some(&ns_title));
        }
        panel.setCanChooseFiles(!opts.directories);
        panel.setCanChooseDirectories(opts.directories);
        panel.setAllowsMultipleSelection(opts.multiple);

        let panel_clone = panel.clone();
        let block = RcBlock::new(move |response: isize| {
            if response == NSModalResponseOK {
                let urls = panel_clone.URLs();
                let mut paths = Vec::with_capacity(urls.len());
                for i in 0..urls.len() {
                    let url = urls.objectAtIndex(i);
                    if let Some(p) = url.path() {
                        paths.push(PathBuf::from(p.to_string()));
                    }
                }
                on_done(Some(paths));
            } else {
                on_done(None);
            }
        });
        panel.beginWithCompletionHandler(&block);
    }

    Ok(())
}

/// Launches a non-blocking macOS `NSSavePanel` on the main thread and invokes `on_done`
/// with `Some(path)` if the user confirmed, or `None` if cancelled.
pub(crate) fn launch_save_panel(
    opts: SavePickerOptions,
    on_done: impl Fn(Option<PathBuf>) + 'static,
) -> Result<(), FsError> {
    let Some(mtm) = MainThreadMarker::new() else {
        return Err(FsError::Unsupported(
            "macOS NSSavePanel requires the AppKit main thread",
        ));
    };

    // SAFETY: `mtm` proves main-thread execution; `panel_clone` stays alive until handler runs.
    #[allow(unsafe_code)]
    unsafe {
        let panel = NSSavePanel::savePanel(mtm);
        if let Some(title) = opts.title.as_deref() {
            let ns_title = NSString::from_str(title);
            panel.setTitle(Some(&ns_title));
        }
        if let Some(name) = opts.suggested_name.as_deref() {
            let ns_name = NSString::from_str(name);
            panel.setNameFieldStringValue(&ns_name);
        }

        let panel_clone = panel.clone();
        let block = RcBlock::new(move |response: isize| {
            if response == NSModalResponseOK {
                let path = panel_clone
                    .URL()
                    .and_then(|u| u.path())
                    .map(|p| PathBuf::from(p.to_string()));
                on_done(path);
            } else {
                on_done(None);
            }
        });
        panel.beginWithCompletionHandler(&block);
    }

    Ok(())
}
