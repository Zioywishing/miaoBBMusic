## Android transition timing

From the repository root, use Python 3.10+ for offline analysis. A capture prefix names the related `-frames.txt`, `-cpu.txt`, `-mem.txt`, `-meta.txt` and optional `-logcat.txt` and `-display.txt` files. Compare several captures with the same package in one invocation.

```bash
tool=apps/lim/tools/android_perf.py
dir=artifacts/lim-migration/device
python3 "$tool" --package com.miaobili.lim.fixtures \
  "$dir/warm-gpu1" "$dir/warm-gpu2" \
  --json "$dir/transition.json" --csv "$dir/transition.csv"
```

### Capture one gesture

The Bash collector needs a local adb client and an authorized device. Manually foreground the desired LIM activity and choose a stable starting screen and safe coordinates. Supply the serial and coordinates at runtime. Each run needs a fresh local prefix.

```bash
capture=apps/lim/tools/android_capture.sh
pkg=com.miaobili.lim.fixtures
bash "$capture" "$SERIAL" "$pkg" "$dir/open-01" tap "$X" "$Y"
HOLD=0.45 bash "$capture" "$SERIAL" "$pkg" "$dir/scroll-01" swipe "$X1" "$Y1" "$X2" "$Y2" 500
python3 "$tool" --package "$pkg" "$dir/open-01" "$dir/scroll-01"
```

- Only `com.miaobili.lim` and `com.miaobili.lim.fixtures` are accepted for capture. The collector checks the focused package and PID before input and again afterward. It performs one gesture, waits `HOLD` seconds (default 0.90), and saves local measurements. It leaves gfxinfo counters and SurfaceFlinger history intact. The system totals and `retained` rows can include earlier activity. Use the input-relative windows for comparisons. `--emit-capture` still prints the standalone collector.
- The collector reads the main log buffer with `--pid` and keeps numeric `MiaoBiliLIM` timings only. It leaves logs intact, never captures screenshots and makes no tracing or system configuration changes. A tracing-enabled debug session must already be active to obtain native measurements. The app checks its `trace-frames` flag when constructing `LimView`.
- The analyzer checks the expected package and PID across the files. For older captures, `--confirmed-foreground PACKAGE` records independent operator verification. `--legacy` labels missing focus evidence as unverified. Conflicting identities always fail.

### Optional SurfaceFlinger presentation timing

Add `--sf` before the serial to sample the foreground activity layer once after the gesture. The analyzer automatically reads the matching `-display.txt`.

```bash
bash "$capture" --sf "$SERIAL" "$pkg" "$dir/open-sf-01" tap "$X" "$Y"
python3 "$tool" --package "$pkg" "$dir/open-sf-01"
```

The collector requires a single exact `PACKAGE/com.miaobili.lim.MainActivity#<digits>` in the SurfaceFlinger layer list before input and the same ID after sampling. Missing, ambiguous or changed layers and unsupported queries leave other measurements available. Check `sf_status` in the metadata. A recorded dump can still lack usable timestamps.

The first line of `-display.txt` is the layer name. The remaining lines contain raw `--latency` output with a refresh period in nanoseconds followed by timestamp triples. The analyzer uses the second column (actual present), discards invalid, pending and zero timestamps, and counts distinct presentation times in the inclusive [input_ns, input_ns + 320 ms] interval. It reports the first observed offset, median and nearest-rank p95 of adjacent intervals. It requires the app's monotonic input marker or an explicit `--input-ns`. Command uptime alone cannot establish this interval.

SurfaceFlinger keeps a finite history. `bracketed` means valid timestamps span both boundaries. Gaps can still occur. `partial` means a boundary is missing, so the count can be low and the first observed offset late. No overlap leaves the count unavailable. For continuously updating layers, shorten `HOLD` if the start rolls out of history and check coverage again. This also shortens the later HWUI windows. A presentation belongs to the activity layer and may reflect unrelated content. It cannot identify a particular EGL submission, decoded frame or the first response to a tap.

Run the offline tests and replay saved captures without foreground metadata with the following commands. The replay marks the samples as unverified.

```bash
python3 -B apps/lim/tools/test_android_perf.py
python3 "$tool" --package com.miaobili.lim.fixtures --legacy --event tap \
  "$dir"/{sf-first,traverse1,traverse2,traverse3,traverse4}
```

### Reading the measurements

- **Native completion** uses the app's `ACTION_UP` clock (`input_ns`, millisecond precision). The analyzer selects one release by explicit marker or the device command bracket in a PID-filtered threadtime log. Ambiguous or missing markers leave native counts unavailable. For swipes this is the release, while the HWUI action can start at command issuance.
- **Painted callbacks** count `painted=1` records whose `start_ns + total_ns` falls in the inclusive interval [0, 320] ms after release. This endpoint includes the GPU present call. Intervals are between consecutive selected completions, with nearest-rank p50/p95 and max. The gap from release to the first completion is separate. Without `painted`, the tool reports callbacks only. Missing log lines can undercount either metric.
- Optional `tick_ns`, `paint_ns` and `bridge_ns` on a separate log line attach to the following callback on the same thread. The JSON stores per-callback measurements and stage distributions. Rust paint time includes preparation. Java callback time includes work outside Rust. The stages are not GPU execution times.
- **HWUI** uses IntendedVsync and half-open windows [0, 320), [320, 800) and [800, end). FrameCompleted, reported deadlines and display timestamps describe the Android window. Native EGL swaps, TextureView updates and video frames can proceed independently. A swap return or video callback does not establish physical display time. `--hz` estimates empty slots only for a known fixed refresh rate. CPU and PSS apply to the capture as a whole.
- The collector records `command_uptime` and `return_uptime` in device uptime seconds. Without a tap marker these give a command proxy only. Never derive a tap from the first retained frame. For independently measured device monotonic timestamps, use `--input-ns`, `--first-swap-ns` and `--first-video-ns` or the equivalent `input_ns`, `first_swap_ns` and `first_video_ns` metadata keys. Check coverage for truncated frame buffers.
- JSON separates `native.completed_0_320ms`, `surfaceflinger.presented_0_320ms` and HWUI `windows`. In CSV, capture-level `native_0_320_*` and `sf_0_320_*` columns repeat on each HWUI row. Count them once per prefix. Compare equivalent devices, refresh modes, fixtures, build configurations and cache states.

### Profile motion across page boundaries

Use an optimized, debug-signed build for measurement. The regular build omits the scope recorder. In a local development session, install the generated APK on the target, then set the private marker and restart the activity. Use `com.miaobili.lim.fixtures` and a fixtures build for isolated data.

```bash
LIM_PROFILE=1 LIM_OPTIMIZED=1 apps/lim/build-android.sh debug
pkg=com.miaobili.lim
adb -s "$SERIAL" install -r apps/lim/android/app/build/outputs/apk/debug/app-debug.apk
adb -s "$SERIAL" shell run-as "$pkg" touch files/trace-frames
adb -s "$SERIAL" shell am start -S -n "$pkg/com.miaobili.lim.MainActivity"
```

Set `X` and `Y` to the position of a visible tile on the starting page. Choose a fresh capture prefix and an appropriate hold duration. Repeat with the back button, fullscreen, panel and tab controls, keeping cold and repeated trials separate.

```bash
dir=artifacts/lim-migration/device
mkdir -p "$dir"
HOLD=2.5 bash apps/lim/tools/android_capture.sh --sf "$SERIAL" "$pkg" "$dir/open" tap "$X" "$Y"
python3 -B apps/lim/tools/android_perf.py --package "$pkg" "$dir/open" --json "$dir/open.json"
python3 -B apps/lim/tools/motion_report.py --duration 320 "$dir/open.json"
python3 -B vendor/lim/tools/flame.py "$dir/open.json" -o "$dir/frames.html" --folded "$dir/frames.folded"
adb -s "$SERIAL" shell run-as "$pkg" rm -f files/trace-frames
adb -s "$SERIAL" shell am start -S -n "$pkg/com.miaobili.lim.MainActivity"
```

Use 160 ms for ordinary page and popup transitions and 320 ms for shared covers or fullscreen. Durations are relative to input release. Check startup, motion and the first continuous redraws after settling. SurfaceFlinger samples cover the first 320 ms only. An early system-layer present may predate the first app submission. Refresh rates can change within a run. Inspect the observed intervals as well as the reported period.

The [LIM profiler](../../../vendor/lim/tools/README.md) measures elapsed work on the UI thread. `GpuSubmit` includes any blocking inside the driver. The root self time includes JNI return and EGL swap. The media timings separate source resolution, track selection and the first decoded frame. Resume lookup and source resolution overlap. Keep these separate from UI response time.
