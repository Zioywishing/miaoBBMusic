# Profiling a LIM frame

Enable the optional `profiling` feature on `lim-ui-core`. Start a recording at a frame boundary on the UI thread, then add named scopes in the host or a plugin.

```rust
let recording = lim_ui_core::profile::Recording::start();
{
    let _scope = lim_ui_core::profile::scope("Overlay");
    draw_overlay();
}
let frame = recording.map(|r| r.finish());
```

Keep guards lexically nested. Use constant, short labels with ASCII letters, digits, underscore or hyphen. Never put user input or a URL in a label. A recording merges repeated calls under the same parent, caps the tree at 64 nodes and signals truncation. Dropping an unfinished recording discards it. A nested recording request returns `None`. With the feature off, a scope is an inline no-op.

## Offline flame graph

Save one or more callbacks in this shape. The optional Android adapter also accepts `runs[].native.callbacks[]` from the MiaoBili collector.

```json
{"callbacks":[{"total_ns":13000000,"native_ns":11000000,"done_offset_ms":24,"painted":true,"scopes":[[0,"Draw",1,10000000],[1,"Layout",3,4000000],[1,"Replay",1,5000000]]}]}
```

Each scope holds the parent index, label, invocation count and inclusive nanoseconds. Parents precede children. Zero is the native root and one is the first recorded scope. Without a separate host bridge, omit `native_ns`. Preserve a monotonic time base for all durations.

```bash
python3 -B flame.py run.json -o frames.html --folded stacks.txt
python3 -B -m unittest discover
```

Open the self-contained HTML locally. Select a capture and a frame, then click a rectangle to inspect a subtree. Width represents elapsed time aggregated over the callback. Horizontal position groups siblings and does not establish execution order. The table and folded stacks subtract direct children, so summing self times counts each nanosecond once. An unrecorded wait inside a scope still contributes to its self time. A long GPU submission can include driver waits and does not establish when the display presented pixels.

If Android records only `tick_ns`, `paint_ns` and `bridge_ns` on a callback, the viewer labels it as phase-only and keeps it in peak detection. This matters if the bounded tree overflowed precisely on the slowest frame. Incomplete callbacks without either set of measurements are excluded and the count shows coverage.
