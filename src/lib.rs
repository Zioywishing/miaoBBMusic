mod bindings;
mod catalog;
mod media;
mod model;
pub mod platform;
pub mod updater;
pub mod wakeup;

mod icons;
mod image_view;
mod images;
mod library;
mod motion;
#[cfg(not(target_os = "android"))]
mod playback;
mod thumbs;

pub mod app;
pub use app::{LaunchOptions, MiaoBiliHostApp};
mod chrome_metrics;
mod components;
mod controls;
#[cfg(not(target_os = "android"))]
pub mod desktop;
mod gallery;
mod glass;
mod library_ui;
#[cfg(target_os = "android")]
#[path = "android_playback.rs"]
mod playback;
mod queue;
mod scene;
mod script;
mod search_ui;
mod tabs;
mod tiles;
mod tracks;
mod ui;
mod watch;
#[cfg(target_os = "android")]
pub(crate) use app::android;
mod download_batch;
mod drawer;
mod drawer_extensions;
mod extension_controller;
mod extension_panel;
mod extensions;
mod live_chat;
mod m2_projection;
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
