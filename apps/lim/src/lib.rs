mod catalog;
pub mod model;

mod icons;
mod images;
mod library;
mod motion;
#[cfg(not(target_os = "android"))]
mod playback;
mod thumbs;

pub mod app;
mod chrome;
mod components;
mod controls;
#[cfg(not(target_os = "android"))]
pub mod desktop;
mod glass;
mod library_ui;
mod me;
#[cfg(target_os = "android")]
#[path = "android_playback.rs"]
mod playback;
mod queue;
mod scene;
mod script;
mod search_ui;
mod settings_ui;
mod tabs;
mod tiles;
mod tracks;
mod ui;
mod watch;
#[cfg(target_os = "android")]
pub(crate) use app::android;
mod download_batch;
mod drawer;
#[cfg(any(target_os = "android", test))]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod extension_controller;
#[cfg(any(target_os = "android", test))]
mod extension_panel;
#[cfg(any(target_os = "android", test))]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod extensions;
mod live_chat;
mod menu_ui;
mod plugin_support;
mod social_ui;
mod tile_menu;

/// Use the same contrast and gamma as the original Chromium raster surfaces.
pub fn surface_props() -> skia_safe::SurfaceProps {
    skia_safe::SurfaceProps::new_with_text_properties(
        Default::default(),
        Default::default(),
        0.25,
        1.25,
    )
}
