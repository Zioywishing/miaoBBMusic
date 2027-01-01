//! Pure non-drawing glass material tier classification and tint lookup.
//! All liquid-glass backdrop shader rendering lives in TS Signals via
//! `lim-liquid-glass-rquickjs` (`app/components/GlassSurface.ts`, `app/layouts/NavigationBar.ts`).

#![forbid(unsafe_code)]

use skia_safe::Color;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Liquid,
    Performance,
    Blur,
    Tint,
}

pub(crate) fn mode(pref: Option<&str>, gpu: bool, pixels: f32) -> Mode {
    match pref {
        Some("liquid") => Mode::Liquid,
        Some("liquidPerformance") => Mode::Performance,
        Some("blur") => Mode::Blur,
        Some("tint") => Mode::Tint,
        _ if gpu => Mode::Liquid,
        _ if pixels <= 180_000. => Mode::Blur,
        _ => Mode::Tint,
    }
}

#[allow(dead_code)]
pub(crate) fn tint(tier: Mode, light: bool) -> Color {
    match (tier, light) {
        (Mode::Tint, true) => Color::from_argb(212, 255, 255, 255),
        (Mode::Blur, true) => Color::from_argb(148, 255, 255, 255),
        (_, true) => Color::from_argb(120, 255, 255, 255),
        (Mode::Tint, false) => Color::from_argb(171, 23, 25, 31),
        (Mode::Blur, false) => Color::from_argb(81, 23, 25, 31),
        (_, false) => Color::from_argb(8, 23, 25, 31),
    }
}
