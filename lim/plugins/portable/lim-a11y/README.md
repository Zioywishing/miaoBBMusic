# `lim-a11y` — Cross-Platform Zero-Hot-Path Accessibility Plugin for LIM

`lim-a11y` is a portable, `#![forbid(unsafe_code)]` accessibility plugin for LIM backed directly by **AccessKit** (`accesskit` + `accesskit_consumer`). It projects `lim-ui-core`'s live visual tree (`SpatialSnapshot` + `UiEngine`) into native OS assistive technology trees (macOS VoiceOver, Android TalkBack, Web ARIA DOM overlay, and future iOS/Windows/Linux adapters) with **zero kernel modifications** and **zero horizontal dependencies** on other portable plugins.

---

## Architecture & Performance Guarantees

| Mechanism | Design & Runtime Cost |
|---|---|
| **Lazy Activation** | When assistive technology is inactive (`is_active() == false`), `take_update()` and `take_update_at()` return `Ok(None)` in **O(1)** with zero tree traversal, zero allocations, and zero JS calls. |
| **Zero Kernel Pollution** | Reads geometry and visual topology strictly via public `UiEngine` / `SpatialSnapshot` APIs. Semantic metadata lives in an external side table (`HashMap<NodeId, SemanticNode>`), never inflating `lim-ui-core` layout/paint hot structs. |
| **Zero-Child-Diff Scrolling** | `Role::ScrollView` nodes read live scroll offsets directly from `VisualSpec::scroll` (`Slot<[f32; 2]>`) and emit a single synthetic `GenericContainer` content wrapper carrying `Affine::translate(-scroll_x, -scroll_y)`. Scrolling a 1,000-item list emits **only 2 changed AccessKit nodes** (0 child diffs). |
| **Scroll Sync Throttling** | `take_update_at(engine, dpr, now_ns)` throttles continuous spatial-only updates (default `80ms` / ~12.5Hz) during 120Hz inertial scrolling while keeping semantic, focus, and modal updates **immediate (0ms delay)**. |
| **Automatic Offscreen Culling** | Because `ScrollView` sets `clips_children = true` and maintains stationary viewport bounds, `accesskit_consumer::common_filter` automatically culls far-offscreen descendants while preserving the immediately adjacent offscreen sibling so screen readers can trigger `Action::ScrollIntoView`. |
| **Zero-Recompile Focus Ring** | `move_focus()` and `focused_rect()` return exact logical viewport bounds `[x, y, w, h]` so host/app layers draw keyboard focus rings via a `<LimPortal>` + `Slot` overlay (localized `Damage::Rect`, **never** calling `set_visual` on target nodes). |

---

## What the Framework Handles Automatically (Zero Business Boilerplate)

1. **Visual Tree & `<LimPortal>` Projection**: Respects `Portal` reparenting, `VisualSpec::z_index` painting order, and `taffy::Display::None` exclusion automatically.
2. **Modal Isolation & Keyboard Focus Trap**: Marking an overlay `modal: true` isolates screen readers AND traps keyboard `Tab` / `Shift+Tab` traversal strictly inside the topmost active modal.
3. **Automatic Descendant Text Merging (`merge_descendants`)**: Atomic interactive roles (`Button`, `DefaultButton`, `Tab`, `Switch`, `CheckBox`, `RadioButton`, `Link`, `MenuItem*`) automatically merge pure display text (`Label`, `Paragraph`, `Heading`) inside their visual subtree:
   - If the interactive node omits `label`, descendant text is joined automatically (`", "`) as its accessible label.
   - Pure display descendants are absorbed so screen readers never read the same text twice (no manual `a11yHidden` flags needed).
   - Nested interactive controls inside the subtree remain preserved.
4. **Live Scroll Sync & `ScrollIntoView` Geometry**:
   - `Role::ScrollView` nodes automatically inherit live scroll offsets from `VisualSpec::scroll`, inject `Action::ScrollIntoView` onto descendants, and provide `compute_scroll_into_view_delta()` for exact minimal scroll deltas.
5. **Keyboard Focus Traversal**: `move_focus(engine, forward)` traverses focusable nodes in visual/modal order even when no screen reader is running.

---

## Required Business-Layer Responsibilities (Irreducible Semantic Burden)

No UI engine or assistive framework (Web, iOS, Android, Flutter, or LIM) can infer product intent from raw geometry or pixels alone. Application and component authors **must explicitly supply** the following three categories of semantics:

1. **Non-Text Controls & Media Descriptions (`label` / `description`)**:
   - Icon-only buttons (e.g., search magnifier, close `×`, play/pause icon) and images/photos (`Role::Image`) contain no readable text nodes and **must** provide a concise, human-meaningful `label` (alt text).
2. **Document Structure & Overlay Semantics (`Heading` / `level` / `modal`)**:
   - Section and page titles should declare `Role::Heading` with `level` (`1..=6`) so screen-reader users can jump between landmarks/headings.
   - Blocking dialogs, drawers, or overlays must set `modal: true` when open (and `hidden: true` when mounted offscreen/closed) so focus and screen-reader navigation stay trapped inside the overlay.
3. **Custom Numeric / Gestural Controls & High-Frequency Throttling**:
   - Custom canvas-drawn sliders, scrubbers, or steppers must declare `Role::Slider` (or `SpinButton` / `ProgressIndicator`) along with `numeric_value`, `min_numeric_value`, `max_numeric_value`, `numeric_value_step`, and `Increment` / `Decrement` / `SetValue` action handlers.
   - **Performance Rule**: Never push 60–120Hz continuously changing values (such as video playback timestamps or spring positions) into `set_node()` every frame; quantize or throttle semantic value updates (e.g., per whole percent or every `0.5–1.0s`).
   - **Layout Rule for Dynamic Type (`font_scale`)**: Avoid hard-coding tight fixed heights around scalable text; prefer `min_size.height` so text scaled up to 200% wraps cleanly without clipping.

---

## Dependency Boundaries (`AGENTS.md`)

- `lim-a11y` depends **only** on `lim-ui-core`, `accesskit`, and `accesskit_consumer`.
- Zero dependency on `lim-text`, `lim-scroll`, `lim-input-router`, `lim-host`, or any script VM.
- Cross-capability wiring (`ScrollIntoView` → `lim-scroll`, `SkParagraph` → `TextRunSpec`, keyboard `Tab` → `<LimFocusRing>`) happens strictly at the application assembly entrypoint.
