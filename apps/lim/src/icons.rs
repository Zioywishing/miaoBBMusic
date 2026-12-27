//! MiaoBili's 24-unit desktop icons, painted directly onto the LIM canvas.
//! The brand follows AppShell.vue. Other paths adapt the web app's Lucide
//! icons (@lucide/vue 1.41.0, license notices below).

use skia_safe::{
    AutoCanvasRestore, Canvas, Color, Paint, PaintCap, PaintJoin, PaintStyle, Path, Rect,
};

/// Draw an icon in a square with top-left corner (x, y), inheriting the caller's
/// clip, transform and color opacity. Unknown names leave the canvas untouched.
pub fn draw(canvas: &Canvas, name: &str, x: f32, y: f32, size: f32, color: Color) {
    if size <= 0.0 || !size.is_finite() || !x.is_finite() || !y.is_finite() || color.a() == 0 {
        return;
    }

    let canvas = AutoCanvasRestore::guard(canvas, true);
    let scale = size / 24.0;
    canvas.translate((x, y)).scale((scale, scale));

    let mut paint = Paint::default();
    paint
        .set_anti_alias(true)
        .set_color(color)
        .set_style(PaintStyle::Stroke)
        .set_stroke_width(1.5)
        .set_stroke_cap(PaintCap::Round)
        .set_stroke_join(PaintJoin::Round);

    // Skia paths are Send but not Sync. Each call site parses its static path
    // once per rendering thread, independent of icon size and theme.
    macro_rules! path {
        ($data:literal) => {{
            thread_local! {
                static PATH: Path = Path::from_svg($data).expect("valid MiaoBili icon path");
            }
            PATH.with(|path| {
                canvas.draw_path(path, &paint);
            });
        }};
    }

    match name {
        "brand" => {
            paint.set_stroke_width(1.75);
            path!("M7.5 4.2 9.9 6.6 M16.5 4.2 14.1 6.6");
            canvas.draw_round_rect(Rect::from_xywh(3.5, 6.75, 17.0, 13.0), 3.75, 3.75, &paint);
            paint.set_style(PaintStyle::Fill);
            path!("M10.4 10.65 14.85 13.25 10.4 15.85Z");
        }
        "home" => path!(
            "M3 10a2 2 0 0 1 .709-1.528l7-6a2 2 0 0 1 2.582 0l7 6A2 2 0 0 1 21 10\
             v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z M9 21v-8a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v8"
        ),
        "following" => {
            path!(
                "M16.247 7.761a6 6 0 0 1 0 8.478 M19.075 4.933a10 10 0 0 1 0 14.134\
                 M4.925 19.067a10 10 0 0 1 0-14.134 M7.753 16.239a6 6 0 0 1 0-8.478"
            );
            canvas.draw_circle((12.0, 12.0), 2.0, &paint);
        }
        "ranking" => path!(
            "M12 3q1 4 4 6.5t3 5.5a7 7 0 0 1-14 0a5 5 0 0 1 1-3a2.5 2.5 0 0 0 5 0\
             c0-2-1.5-3-1.5-5q0-2 2.5-4Z"
        ),
        "search" => {
            canvas.draw_circle((11.0, 11.0), 8.0, &paint);
            path!("M16.66 16.66 21 21");
        }
        "live" => {
            path!("M7 2 12 7 17 2");
            canvas.draw_round_rect(Rect::from_xywh(2.0, 7.0, 20.0, 15.0), 2.0, 2.0, &paint);
        }
        "messages" => path!(
            "M10.268 21a2 2 0 0 0 3.464 0 M3.262 15.326A1 1 0 0 0 4 17h16a1 1 0 0 0 .74-1.673\
             C19.41 13.956 18 12.499 18 8A6 6 0 0 0 6 8c0 4.499-1.411 5.956-2.738 7.326Z"
        ),
        "history" => {
            canvas.draw_circle((12.0, 12.0), 10.0, &paint);
            path!("M12 6v6l4 2");
        }
        "later" => {
            path!("M12 6v6l3.64 1.82 M16 19h6 M19 16v6 M21.92 13.267a10 10 0 1 0-8.653 8.653")
        }
        "favorites" => path!(
            "M17 3a2 2 0 0 1 2 2v15a1 1 0 0 1-1.496.868l-4.512-2.578a2 2 0 0 0-1.984 0\
             l-4.512 2.578A1 1 0 0 1 5 20V5a2 2 0 0 1 2-2Z"
        ),
        "downloads" => path!("M12 3v12 M7 10l5 5 5-5 M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"),
        "plugins" => path!(
            "M15.39 4.39a1 1 0 0 0 1.68-.474 2.5 2.5 0 1 1 3.014 3.015 1 1 0 0 0-.474 1.68\
             l1.683 1.682a2.414 2.414 0 0 1 0 3.414L19.61 15.39a1 1 0 0 1-1.68-.474 \
             2.5 2.5 0 1 0-3.014 3.015 1 1 0 0 1 .474 1.68l-1.683 1.682a2.414 2.414 0 0 1-3.414 0\
             L8.61 19.61a1 1 0 0 0-1.68.474 2.5 2.5 0 1 1-3.014-3.015 1 1 0 0 0 .474-1.68\
             l-1.683-1.682a2.414 2.414 0 0 1 0-3.414L4.39 8.61a1 1 0 0 1 1.68.474 \
             2.5 2.5 0 1 0 3.014-3.015 1 1 0 0 1-.474-1.68l1.683-1.682a2.414 2.414 0 0 1 3.414 0Z"
        ),
        "sliders" => {
            path!("M3 7H7 M13 7H21 M3 17H12 M18 17H21");
            canvas.draw_circle((10., 7.), 2.75, &paint);
            canvas.draw_circle((15., 17.), 2.75, &paint);
        }
        "settings" => {
            path!(
                "M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 \
                 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 \
                 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 \
                 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051\
                 a2.34 2.34 0 0 0 3.319-1.915Z"
            );
            canvas.draw_circle((12.0, 12.0), 3.0, &paint);
        }
        "login" => {
            canvas.draw_circle((12.0, 7.0), 4.0, &paint);
            path!("M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2");
        }
        "down" => path!("M5 9l7 7 7-7"),
        "up" => path!("M5 15l7-7 7 7"),
        "chevron" => path!("M9 5l7 7-7 7"),
        "back" => path!("M12 19 5 12 12 5 M5 12H19"),
        "menu" => path!("M4 5H20 M4 12H20 M4 19H20"),
        "refresh" => path!(
            "M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8 M21 3v5h-5 \
             M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16 M8 16H3v5"
        ),
        "play" => path!("M5 5a2 2 0 0 1 3.008-1.728l12 7a2 2 0 0 1 0 3.456l-12 7A2 2 0 0 1 5 19Z"),
        "pause" => {
            for left in [5.0, 14.0] {
                canvas.draw_round_rect(Rect::from_xywh(left, 3.0, 5.0, 18.0), 1.0, 1.0, &paint);
            }
        }
        "close" => path!("M6 6 18 18 M18 6 6 18"),
        "fullscreen" => path!(
            "M8 3H5a2 2 0 0 0-2 2v3 M21 8V5a2 2 0 0 0-2-2h-3 \
             M3 16v3a2 2 0 0 0 2 2h3 M16 21h3a2 2 0 0 0 2-2v-3"
        ),
        "exit-fullscreen" => path!(
            "M8 3v3a2 2 0 0 1-2 2H3 M21 8h-3a2 2 0 0 1-2-2V3 \
             M3 16h3a2 2 0 0 1 2 2v3 M16 21v-3a2 2 0 0 1 2-2h3"
        ),
        "expand" => path!("M15 3h6v6 M21 3l-7 7 M3 21l7-7 M9 21H3v-6"),
        "volume" | "muted" => {
            path!(
                "M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3\
                 a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384\
                 A.705.705 0 0 0 11 19.298Z"
            );
            if name == "volume" {
                path!("M16 9a5 5 0 0 1 0 6 M19.364 18.364a9 9 0 0 0 0-12.728");
            } else {
                path!("M16.5 14.5l5-5 M16.5 9.5l5 5");
            }
        }
        "forward" | "rewind" => {
            if name == "rewind" {
                canvas.translate((24.0, 0.0)).scale((-1.0, 1.0));
            }
            path!(
                "M12 6a2 2 0 0 1 3.414-1.414l6 6a2 2 0 0 1 0 2.828l-6 6A2 2 0 0 1 12 18Z \
                 M2 6a2 2 0 0 1 3.414-1.414l6 6a2 2 0 0 1 0 2.828l-6 6A2 2 0 0 1 2 18Z"
            );
        }
        "more" => {
            paint.set_style(PaintStyle::Fill);
            for center in [5.0, 12.0, 19.0] {
                canvas.draw_circle((center, 12.0), 1.75, &paint);
            }
        }
        "check" => path!("M20 6 9 17 4 12"),
        "arrow-right" => path!("M5 12H19 M12 5 19 12 12 19"),
        "image" => {
            canvas.draw_round_rect(Rect::from_xywh(3.0, 3.0, 18.0, 18.0), 2.0, 2.0, &paint);
            canvas.draw_circle((9.0, 9.0), 2.0, &paint);
            path!("M21 15l-3.086-3.086a2 2 0 0 0-2.828 0L6 21");
        }
        "retry" => path!("M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8 M3 3v5h5"),
        "pip" => {
            path!("M21 9V6a2 2 0 0 0-2-2H4a2 2 0 0 0-2 2v10a2 2 0 0 0 2 2h4");
            canvas.draw_round_rect(Rect::from_xywh(12.0, 13.0, 10.0, 7.0), 2.0, 2.0, &paint);
        }
        "sun" => {
            canvas.draw_circle((12.0, 12.0), 4.0, &paint);
            path!(
                "M12 2v2 M12 20v2 M2 12h2 M20 12h2 M4.93 4.93l1.41 1.41 M17.66 17.66l1.41 1.41 \
                 M6.34 17.66l-1.41 1.41 M19.07 4.93l-1.41 1.41"
            );
        }
        "moon" => path!(
            "M20.985 12.486a9 9 0 1 1-9.473-9.472c.405-.022.617.46.402.803\
             a6 6 0 0 0 8.268 8.268c.344-.215.825-.004.803.401Z"
        ),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skia_safe::surfaces;

    const ICONS: &[&str] = &[
        "brand",
        "home",
        "following",
        "ranking",
        "search",
        "live",
        "messages",
        "history",
        "later",
        "favorites",
        "downloads",
        "plugins",
        "settings",
        "sliders",
        "login",
        "back",
        "menu",
        "refresh",
        "play",
        "pause",
        "close",
        "fullscreen",
        "exit-fullscreen",
        "expand",
        "volume",
        "muted",
        "forward",
        "rewind",
        "more",
        "check",
        "arrow-right",
        "image",
        "retry",
        "pip",
        "sun",
        "moon",
    ];

    #[test]
    fn renders_each_icon_in_bounds_and_restores_the_canvas() {
        let mut surface = surfaces::raster_n32_premul((64, 64)).unwrap();
        let canvas = surface.canvas();
        canvas.translate((3.0, 2.0));
        let depth = canvas.save_count();
        let matrix = canvas.local_to_device();

        for &name in ICONS {
            for (size, color) in [(16, Color::BLACK), (36, Color::WHITE)] {
                canvas.clear(Color::TRANSPARENT);
                draw(canvas, name, 7.0, 9.0, size as f32, color);
                assert_eq!(canvas.save_count(), depth, "{name}");
                assert_eq!(canvas.local_to_device(), matrix, "{name}");

                let pixels = canvas.peek_pixels().unwrap();
                let mut painted = 0;
                for y in 0..pixels.height() {
                    for x in 0..pixels.width() {
                        let pixel = pixels.get_color((x, y));
                        if pixel.a() == 0 {
                            continue;
                        }
                        assert!(
                            (10..10 + size).contains(&x) && (11..11 + size).contains(&y),
                            "{name} at size {size} drew outside its box at ({x}, {y})"
                        );
                        assert_eq!(pixel.with_a(255), color, "{name}");
                        painted += 1;
                    }
                }
                assert!(painted >= size, "{name} at size {size} did not render");
            }
        }
    }

    #[test]
    fn brand_has_a_solid_play_mark_and_a_transparent_screen() {
        let mut surface = surfaces::raster_n32_premul((48, 48)).unwrap();
        let canvas = surface.canvas();
        canvas.clear(Color::TRANSPARENT);
        let tint = Color::WHITE.with_a(128);
        draw(canvas, "brand", 0.0, 0.0, 48.0, tint);
        let pixels = canvas.peek_pixels().unwrap();
        assert_eq!(pixels.get_color((24, 26)), tint);
        assert_eq!(pixels.get_color((14, 26)), Color::TRANSPARENT);
    }
}

/*
ISC License

Copyright (c) 2026 Lucide Icons and Contributors

Permission to use, copy, modify, and/or distribute this software for any
purpose with or without fee is hereby granted, provided that the above
copyright notice and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.

Feather icons included in Lucide (MIT License)

Copyright (c) 2013-present Cole Bemis

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
*/
