#[cfg(target_os = "android")]
fn main() {}

#[cfg(not(target_os = "android"))]
fn main() -> anyhow::Result<()> {
    cli::run()
}

#[cfg(not(target_os = "android"))]
mod cli {
    use anyhow::{Context, Result, bail, ensure};
    use miaobili_lim::{app::App, desktop, model::Route};
    use serde_json::{Value, json};
    use skia_safe::{EncodedImageFormat, surfaces};
    use std::{
        env,
        ffi::OsString,
        fs,
        path::{Path, PathBuf},
        thread,
        time::{Duration, Instant},
    };

    const ROUTES: &str = "home ranking search live following groups dynamic article space collection \
                          detail comments image player favorites history later messages me downloads \
                          settings plugins plugin login";

    #[derive(Default)]
    struct Options {
        fixture: bool,
        data_dir: Option<PathBuf>,
        screenshot: Option<PathBuf>,
        mbx: Option<PathBuf>,
        route: Option<&'static str>,
        params: Option<Value>,
        size: Option<(i32, i32)>,
        coarse: bool,
        reduced_motion: bool,
        dark: bool,
        wait: Duration,
    }

    fn route_name(name: &str) -> Result<&'static str> {
        // The catalog and Signals shell open full articles in the dynamic drawer.
        if name == "article" {
            return Ok("dynamic");
        }
        ROUTES
            .split_ascii_whitespace()
            .find(|&route| route == name)
            .with_context(|| format!("Unknown route {name:?}. Choose from {ROUTES}"))
    }

    fn size(text: &str) -> Result<(i32, i32)> {
        let (w, h) = text
            .split_once('x')
            .context("--size expects WIDTHxHEIGHT")?;
        let w: i32 = w.parse().context("Invalid --size width")?;
        let h: i32 = h.parse().context("Invalid --size height")?;
        ensure!(w > 0 && h > 0, "--size dimensions must be positive");
        ensure!(
            w.checked_mul(h).and_then(|n| n.checked_mul(4)).is_some(),
            "Raster too large for --size {text}"
        );
        Ok((w, h))
    }

    fn parse(mut args: impl Iterator<Item = OsString>) -> Result<Option<Options>> {
        let mut opts = Options::default();
        while let Some(arg) = args.next() {
            let flag = arg.to_str().context("Expected a UTF-8 option name")?;
            let mut value = || {
                args.next()
                    .filter(|v| !v.is_empty() && !v.as_encoded_bytes().starts_with(b"--"))
                    .with_context(|| format!("{flag} requires a value"))
            };
            let mut text = || {
                value()?
                    .into_string()
                    .ok()
                    .with_context(|| format!("{flag} expects UTF-8"))
            };
            match flag {
                "-h" | "--help" => return Ok(None),
                "--fixture" => opts.fixture = true,
                "--data-dir" => opts.data_dir = Some(value()?.into()),
                "--screenshot" => opts.screenshot = Some(value()?.into()),
                "--import-mbx" => opts.mbx = Some(value()?.into()),
                "--route" => opts.route = Some(route_name(&text()?)?),
                "--params" => {
                    let params: Value =
                        serde_json::from_str(&text()?).context("Invalid JSON in --params")?;
                    ensure!(
                        params.is_object() || params.is_null(),
                        "--params expects a JSON object or null"
                    );
                    opts.params = Some(params);
                }
                "--size" => opts.size = Some(size(&text()?)?),
                "--coarse" => opts.coarse = true,
                "--reduced-motion" => opts.reduced_motion = true,
                "--dark" => opts.dark = true,
                "--wait-ms" => {
                    let ms = text()?
                        .parse()
                        .context("--wait-ms expects a nonnegative integer")?;
                    opts.wait = Duration::from_millis(ms);
                }
                _ => bail!("Unknown option {flag:?}. Run miaobili-lim --help for usage"),
            }
        }
        ensure!(
            !opts.fixture || cfg!(feature = "fixtures"),
            "--fixture requires a build with --features fixtures"
        );
        Ok(Some(opts))
    }

    fn default_data_dir(fixture: bool) -> Result<PathBuf> {
        let base = env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| env::home_dir().map(|home| home.join(".local/share")))
            .context("Cannot locate your data directory. Specify --data-dir DIR")?;
        Ok(base.join(if fixture {
            "miaobili-lim-fixtures"
        } else {
            "miaobili-lim"
        }))
    }

    fn screenshot(app: &mut App, path: &Path, size: (i32, i32), wait: Duration) -> Result<()> {
        const TIMEOUT: Duration = Duration::from_secs(5);
        const GRACE: Duration = Duration::from_millis(80);

        let mut surface = surfaces::raster(
            &skia_safe::ImageInfo::new_n32_premul(size, None),
            None,
            Some(&miaobili_lim::surface_props()),
        )
        .context("Could not allocate Skia raster")?;
        app.resize(size.0 as f32, size.1 as f32, 1.0);
        let canvas = surface.canvas();
        let start = Instant::now();
        // The first layout schedules the visible images even when tick reports no changes.
        app.draw(canvas)?;
        let mut ready_at = TIMEOUT;
        let mut capture_at = None;
        loop {
            if app.tick() {
                app.draw(canvas)?;
            }
            let elapsed = start.elapsed();
            // Restart the grace period when another image or transition starts.
            // Once ready, keep pumping frames for the requested extra delay.
            if capture_at.is_none() {
                ready_at = if app.settled() {
                    ready_at.min(elapsed + GRACE)
                } else {
                    TIMEOUT
                };
                if elapsed >= ready_at {
                    capture_at = Some(elapsed + wait);
                }
            }
            let remaining = capture_at.unwrap_or(ready_at).saturating_sub(elapsed);
            if remaining.is_zero() {
                break;
            }
            thread::sleep(remaining.min(Duration::from_millis(16)));
        }

        let png = surface
            .peek_pixels()
            .context("Could not read the Skia raster")?
            .encode(EncodedImageFormat::PNG, None)
            .context("Could not encode the screenshot as PNG")?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).with_context(|| format!("Creating {}", parent.display()))?;
        }
        fs::write(path, png).with_context(|| format!("Writing screenshot to {}", path.display()))
    }

    pub(super) fn run() -> Result<()> {
        let Some(opts) = parse(env::args_os().skip(1))? else {
            println!(
                "miaobili-lim [--fixture] [--data-dir DIR] [--import-mbx FILE] [--route NAME] [--params JSON]
             [--coarse] [--reduced-motion] [--dark]
             [--screenshot PATH [--size 1280x800] [--wait-ms N]]

--fixture requires --features fixtures and uses a separate default data directory.
--screenshot saves a PNG without opening a window. --wait-ms adds a delay before capture.
Available routes include {ROUTES}."
            );
            return Ok(());
        };
        let dir = match opts.data_dir {
            Some(path) => path,
            None => default_data_dir(opts.fixture)?,
        };
        let mut app = App::new(dir, opts.fixture)?;
        if let Some(file) = opts.mbx.as_deref() {
            app.import_mbx(file)?;
        }
        app.set_coarse(opts.coarse);
        if opts.dark {
            app.force_dark();
        }
        app.set_reduced_motion(opts.reduced_motion);
        // App::new already loads home with the user's saved category.
        if opts.route.is_some() || opts.params.is_some() {
            let route = Route::new(
                opts.route.unwrap_or("home"),
                opts.params.unwrap_or_else(|| json!({})),
            );
            app.navigate(route, true);
        }
        match opts.screenshot {
            Some(path) => screenshot(&mut app, &path, opts.size.unwrap_or((1280, 800)), opts.wait),
            None => desktop::run(app),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn options(args: &[&str]) -> Result<Options> {
            parse(args.iter().map(OsString::from))?.context("Unexpected help")
        }

        #[test]
        fn parses_article_capture_and_gates_fixtures() {
            let opts = options(&[
                "--route",
                "article",
                "--params",
                r#"{"dynamicId":"42"}"#,
                "--screenshot",
                "page.png",
                "--size",
                "390x844",
                "--wait-ms",
                "50",
            ])
            .unwrap();
            assert_eq!(opts.route, Some("dynamic"));
            assert_eq!(opts.params.unwrap()["dynamicId"], "42");
            assert_eq!(opts.size, Some((390, 844)));
            assert_eq!(opts.wait, Duration::from_millis(50));
            assert!(!opts.fixture);
            assert_eq!(options(&["--fixture"]).is_ok(), cfg!(feature = "fixtures"));
        }

        #[test]
        fn rejects_invalid_options_before_opening_the_data_directory() {
            for args in [
                ["--route", "unknown"],
                ["--params", "{"],
                ["--params", "[]"],
                ["--size", "0x900"],
                ["--size", "900x"],
                ["--wait-ms", "-1"],
                ["--screenshot", "--dark"],
                ["--fixtures", "true"],
            ] {
                assert!(options(&args).is_err(), "{args:?}");
            }
        }
    }
}
