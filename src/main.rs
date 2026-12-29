#![forbid(unsafe_code)]

#[cfg(target_os = "android")]
fn main() {}

#[cfg(not(target_os = "android"))]
fn main() -> anyhow::Result<()> {
    cli::run()
}

#[cfg(not(target_os = "android"))]
mod cli {
    use anyhow::{Context, Result, anyhow, bail, ensure};
    use lim_host::{
        GpuImportContext, HeadlessHost, HostDriver, PlatformSettings, ViewMetrics,
    };
    use lim_ui_core::ViewportId;
    #[cfg(not(all(target_os = "macos", feature = "macos-metal")))]
    use miaobili_lim::desktop;
    use miaobili_lim::{
        LaunchOptions, MiaoBiliHostApp, model::Route, platform::HeadlessPlatform,
    };
    use serde_json::{Value, json};
    use skia_safe::{AlphaType, ColorType, Data, EncodedImageFormat, ImageInfo, images};
    use std::{
        env,
        ffi::OsString,
        fs,
        path::{Path, PathBuf},
        sync::{Arc, Condvar, Mutex},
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

    fn screenshot(
        mut launch: LaunchOptions,
        path: &Path,
        size: (i32, i32),
        wait: Duration,
    ) -> Result<()> {
        const TIMEOUT: Duration = Duration::from_secs(5);
        const GRACE: Duration = Duration::from_millis(80);

        let viewport = ViewportId(0);
        let physical = [u32::try_from(size.0)?, u32::try_from(size.1)?];
        let metrics = ViewMetrics::new(physical, 1.0);
        launch.raster_color_type = Some(ColorType::RGBA8888);
        launch.renderer_is_gpu = false;

        let platform = Box::new(HeadlessPlatform::new(&launch.data_dir));
        let mut host = HeadlessHost::new(viewport, metrics, 2)
            .map_err(|err| anyhow!("create HeadlessHost: {err}"))?;
        let mut driver = HostDriver::new(viewport, MiaoBiliHostApp::new(launch, platform));

        let wake_signal = Arc::new((Mutex::new(false), Condvar::new()));
        let wake_clone = Arc::clone(&wake_signal);
        let on_wakeup: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            let (lock, cvar) = &*wake_clone;
            if let Ok(mut woken) = lock.lock() {
                *woken = true;
                cvar.notify_one();
            }
        });

        driver
            .attach_view_with_wakeup(
                host.view_token(),
                metrics,
                &PlatformSettings::default(),
                Some(on_wakeup),
            )
            .map_err(|err| anyhow!("attach headless view: {err}"))?;

        let start = Instant::now();
        let draw_once = |driver: &mut HostDriver<MiaoBiliHostApp>,
                         host: &mut HeadlessHost,
                         now_ns: u64|
         -> Result<()> {
            driver
                .step_frame_at(now_ns)
                .map_err(|err| anyhow!("headless step_frame: {err}"))?;
            let mut gpu = GpuImportContext::raster(host.pump().gpu_generation());
            driver
                .run_gpu_import(&mut gpu)
                .map_err(|err| anyhow!("headless gpu import: {err}"))?;
            let bg = driver.background();
            host.draw_frame(driver.engine_mut(), bg)
                .map_err(|err| anyhow!("headless draw_frame: {err}"))?;
            Ok(())
        };

        // First layout schedules visible images even before async completions arrive.
        draw_once(&mut driver, &mut host, 0)?;

        let mut ready_at = TIMEOUT;
        let mut capture_at = None;
        loop {
            let elapsed = start.elapsed();
            let now_ns = elapsed.as_nanos().min(u64::MAX as u128) as u64;
            let mut hint = driver.schedule_hint();
            let mut needs_draw = hint.continuous_redraw || hint.has_ready_work;
            if hint.has_due_async_work(now_ns) {
                if driver
                    .step_async_at(now_ns)
                    .map_err(|err| anyhow!("headless step_async: {err}"))?
                {
                    needs_draw = true;
                }
                hint = driver.schedule_hint();
                needs_draw |= hint.continuous_redraw || hint.has_ready_work;
            }
            if needs_draw {
                draw_once(&mut driver, &mut host, now_ns)?;
                hint = driver.schedule_hint();
            }

            let elapsed = start.elapsed();
            if capture_at.is_none() {
                ready_at = if driver.app().is_settled() {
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

            let now_ns = elapsed.as_nanos().min(u64::MAX as u128) as u64;
            let sleep_for = if hint.continuous_redraw {
                remaining.min(Duration::from_millis(16))
            } else if hint.has_ready_work {
                Duration::ZERO
            } else if let Some(deadline_ns) = hint.next_deadline_ns {
                remaining.min(Duration::from_nanos(deadline_ns.saturating_sub(now_ns)))
            } else {
                // Zero polling: sleep on Condvar until WakeupHub signals or grace/wait expires.
                remaining
            };

            if !sleep_for.is_zero() {
                let (lock, cvar) = &*wake_signal;
                if let Ok(mut woken) = lock.lock() {
                    if !*woken {
                        let (mut guard, _) = cvar
                            .wait_timeout(woken, sleep_for)
                            .unwrap_or_else(|e| e.into_inner());
                        *guard = false;
                    } else {
                        *woken = false;
                    }
                }
            }
        }

        let rgba = host
            .read_presented_rgba()
            .map_err(|err| anyhow!("read headless RGBA pixels: {err}"))?;
        let info = ImageInfo::new(size, ColorType::RGBA8888, AlphaType::Premul, None);
        let row_bytes = usize::try_from(size.0)? * 4;
        let image = images::raster_from_data(&info, Data::new_copy(&rgba), row_bytes)
            .context("wrap headless RGBA pixels as Skia image")?;
        let png = image
            .encode(None, EncodedImageFormat::PNG, None)
            .context("Could not encode the screenshot as PNG")?;
        driver.on_close_requested();

        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).with_context(|| format!("Creating {}", parent.display()))?;
        }
        fs::write(path, png.as_bytes())
            .with_context(|| format!("Writing screenshot to {}", path.display()))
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
        let initial_route = if opts.route.is_some() || opts.params.is_some() {
            Some(Route::new(
                opts.route.unwrap_or("home"),
                opts.params.unwrap_or_else(|| json!({})),
            ))
        } else {
            None
        };
        let launch = LaunchOptions {
            data_dir: dir.clone(),
            fixture: opts.fixture,
            coarse: opts.coarse,
            reduced_motion: opts.reduced_motion,
            force_dark: opts.dark,
            initial_route,
            import_mbx: opts.mbx,
            raster_color_type: Some(ColorType::N32),
            renderer_is_gpu: cfg!(all(target_os = "macos", feature = "macos-metal")),
            avif_decoder: None,
            build_info: miaobili_lim::updater::BuildInfo::desktop(),
        };
        match opts.screenshot {
            Some(path) => screenshot(launch, &path, opts.size.unwrap_or((1280, 800)), opts.wait),
            None => {
                #[cfg(all(target_os = "macos", feature = "macos-metal"))]
                {
                    use lim_host::WindowConfig;
                    use miaobili_lim::platform::DesktopPlatform;
                    let platform = Box::new(DesktopPlatform::new(&dir));
                    let app = MiaoBiliHostApp::new(launch, platform);
                    let config = WindowConfig {
                        title: miaobb_native_host::app_name(opts.fixture).into(),
                        logical_size: [1440, 940],
                        viewport: ViewportId(0),
                        ..Default::default()
                    };
                    lim_host::macos::run_macos_app(config, app)
                        .map_err(|err| anyhow!("run macOS Metal host: {err}"))
                }
                #[cfg(not(all(target_os = "macos", feature = "macos-metal")))]
                {
                    desktop::run(launch)
                }
            }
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
