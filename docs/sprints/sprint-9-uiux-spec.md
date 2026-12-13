# MiaoMusic Sprint 9 Multi-Device UI/UX Design Specification (Pre-Planning Draft)

- **Document Status**: Pre-Planning Scratch Draft *(to be moved to `docs/sprints/sprint-9-uiux-spec.md` once `sprint/9-...` branches from `main`)*
- **Owner**: Lead UI/UX Designer (`studio-uiux-designer`)
- **Review Gate**: Independent UX Officer (`studio-uxo`) + Product Director (`studio-pm`) + Chief Architect (`studio-architect`)
- **Aligned Docs**: `docs/sprints/product-principles.md` (v2.0 — All 5 Charter Laws) · `scratch/sprint-9-prd-draft.md` · `ui-reference.png` (`A · 纯白` Frames `01–08`)
- **Target Matrix**: **Desktop (`1440×900`, `1280×800`)** · **Xiaomi Pad 5 Pro (`1138×710` Landscape & `710×1138` Portrait)** · **Phone (`390×844`, `360×800`, `320×640`)** × **Light (`#ffffff`) & Dark (`#141414`)**

---

## 0. Five-Law Charter Enforcement & Zero-Clutter Guardrails

| Permanent Charter Law | Sprint 9 Design Enforcement |
| :--- | :--- |
| **Law 1 — Plugin-First** | Audio Chain Scenes (`PlayerPluginList.vue`) are **100% Plugin-Agnostic** — zero hardcoded `org.miaobb.*` preset IDs or DSP knobs in Core; serializes/restores generic `ProcessingNodeSelection[]` via `player.getGraph` / `player.setGraph`. |
| **Law 2 — `A · 纯白` & `#141414` Mirror** | Borderless hairline scene strip, whisper-quiet `1px` white seekbar chapter ticks (zero neon/colored segments), pure `#0a0a0a` Lightbox (zero `backdrop-filter`), zero box-in-box cards, zero badge soup. |
| **Law 3 — Multi-Device First-Class** | `>= 40px` (`2.5rem`) hit targets on Desktop/Pad, `>= 44px` (`2.75rem`) on Phone (`<= 600px`), explicit `:active` tactile feedback, mathematically verified `0px` overflow down to `320×640`. |
| **Law 4 — Radical Subtraction** | **ZERO** new visible buttons on Home, Search, Video Canvas, Topbar, or Watch Primary Interact Bar. Single-image comments show zero Lightbox arrows/counter; videos with 0 chapters show **`0 DOM`**. |
| **Law 5 — User Choice & Default OFF** | `showVideoChapters` defaults **`false`** (`0 DOM`, `0` `/x/player/wbi/v2` requests when OFF); `.lrc`/`.srt` import/export is strictly gated under `showSubtitles === true` (`0 DOM` when OFF). |

- **Strict Code Hygiene**: **ZERO `box-sizing`** outside `packages/ui/src/styles.css`, **ZERO `v-html`**, **ZERO `backdrop-filter`** on scrolling layers or Lightbox, `rAF p99 <= 20ms`, `0` Long Tasks `> 50ms`, `< 0.1px` `.media-entry` stability, full `prefers-reduced-motion: reduce` fidelity.

---

## 1. Plugin-Agnostic Audio Chain Scenes (`PlayerPluginList.vue` Inside `[···] → 插件`)

Lives cleanly as a quiet Frame-08 top hairline strip inside the existing `插件` tab (`352px` Pad Split-View dock, `320px–390px` Phone Bottom Sheet, Desktop sidebar) — **zero new main-screen buttons, zero chunky card chips!**

### 1.1 Layout & Progressive Inline Save

```text
Default Top Hairline Bar Inside [···] → 插件:
  声效场景                                                          管理*  (*仅已有保存场景时)
  全部直通    深夜听歌    KTV 练唱    + 保存场景
  ────────
  ───────────────────────────────────────────────────────────────────────
  人声分离                                                    使用中   >
  ───────────────────────────────────────────────────────────────────────
  均衡器与声场                                                使用中   >

After tapping 「+ 保存场景」 (inline — zero modal bounce!):
  场景名，如 深夜听歌_____________________________                 保存  ×
  ───────────────────────────────────────────────────────────────────────
```

#### Exact Ergonomics & `320px` Zero-Overflow Guarantee
1. **Self-Contained Horizontal Scroll Strip (`.scene-strip`)**:
   - `display: flex; align-items: center; gap: 0.9rem; overflow-x: auto; overscroll-behavior-x: contain; scrollbar-width: none; border-bottom: 1px solid var(--line); min-width: 0; max-width: 100%;`
   - **Items (Borderless Underline Text Buttons — ZERO Boxes!)**:
     - **`全部直通`** (always index `0`): `min-height: 2.5rem` Pad / **`2.75rem` (`44px`)** Phone; active (`activeNodes.length === 0`) shows `color: var(--ink); font-weight: 600;` + `1.5px solid var(--ink)` centered bottom hairline (`::after`). 1 tap clears all active audio nodes (0ms audio dropout).
     - **User Saved Scenes** (max `20`, sorted newest or saved order): same borderless underline grammar (`white-space: nowrap; flex-shrink: 0;`), active underline lights up when current node graph matches snapshot.
     - **`+ 保存场景`** *(rendered ONLY when `activeNodes.length > 0 && scenes.length < 20`)*: quiet ghost text button (`color: var(--muted)`, hover `var(--ink)`). Tapping expands a single bottom-hairline input directly beneath the strip (`maxlength="32"`, Enter saves, `Esc` / `×` collapses cleanly — zero dialog jump!).
2. **Accident-Proof Scene Deletion (`管理` / `完成` Toggle)**:
   - Default browsing state shows **ZERO** tiny `×` delete dots beside scene names (preventing accidental deletions on `320px` touch screens!).
   - When `scenes.length > 0`, a quiet right-aligned header link **`管理`** flips to **`完成`** and displays a clean vertical hairline list of saved scenes (`场景名 · 3 个插件` + right `40×40px` / `44×44px` Phone ghost `Trash2` delete button) right above the plugin rows!
3. **Graceful Missing-Plugin Degradation**:
   - If a saved scene references an uninstalled/disabled plugin, applies all available nodes cleanly and shows a quiet non-blocking inline status line (`已应用「深夜听歌」（1 个已停用插件已跳过）`, auto-clears after `3s`).
4. **`Ctrl+K` Integration**: When `player.session` exists, `CommandPalette` surfaces `声效场景：{name}` and `全部直通` with zero extra UI chrome.

---

## 2. External `.lrc` / `.srt` Import & `.lrc` Export (`SubtitleLyricsPanel.vue`)

- **Strict Law 5 Gate**: When `settings.showSubtitles === false` (DEFAULT), **`0 DOM` rendered**!

### 2.1 Whisper-Quiet File Utility Row (`320px` Safe, Zero Crowding!)

```text
  关闭   中文   本地歌词   English                                 2 / 48   ← Row 1: Primary tracks
  ───────────────────────────────────────────────────────────────────────
  双语  English ▾                                偏移  −0.5s  0.0s  +0.5s   ← Row 2: Bilingual + Offset
  ───────────────────────────────────────────────────────────────────────
  导入歌词    导出 .lrc                                             移除*    ← Row 3: Quiet text tools
  ───────────────────────────────────────────────────────────────────────
```

- **Why a Dedicated Ultra-Slim Text Row Beats Cramming Row 2**:
  - At `320px` (`288px` inner) and inside the `352px` Pad Split-View dock, Row 2 (`双语` + `偏移 −0.5s 0.0s +0.5s`) already uses full horizontal width. Placing `导入歌词` and `导出 .lrc` on a quiet, borderless hairline strip (`min-height: 2.5rem` Pad / **`2.75rem`** Phone; `font-size: 0.76rem; color: var(--muted); gap: 1rem;`) preserves spacious `44px` tap targets with **0px overflow** and **zero boxy button clutter**!
  - `导出 .lrc` appears ONLY when `cues.length > 0`.
  - `移除` appears flush-right (semantic error hover `#b44137` / `#e07a70`) ONLY when a locally imported lyric track is active.
- **Zero-Subtitle Empty State Integration**:
  - When a cover/live video has **0** Bilibili CC tracks, the calm empty state (`当前视频暂无官方字幕`) presents a single clean borderless/hairline **`导入本地歌词 (.lrc / .srt)`** action right underneath (`min-height: 2.5rem` / `2.75rem` Phone) — turning dead-end empty states into 1-tap joy!
- **Parse Error & File Guard Feedback**:
  - Files `> 1 MB`, `> 5000` lines, or without valid timestamps display calm inline copy (`无法解析歌词文件，请检查 UTF-8 .lrc / .srt 格式`, `color: var(--error, #b44137)`) without disrupting playback.

---

## 3. Bilibili Official Video Chapters (`view_points`) + `showVideoChapters: false`

### 3.1 Settings Switch (`SettingsPageView.vue` → `界面精简`)
- Flat `.setting-row` + `<UiSwitch>`:
  - Label: **`视频章节分段`** (`showVideoChapters`, **DEFAULT `false`**)
  - Hint: `在带章节的长视频上显示进度条刻度与章节目录`
- **OFF State (Default)**: **`0 DOM`**, **`0` seekbar ticks**, **`0` `/x/player/wbi/v2` requests** (when `showSubtitles` is also OFF)!
- **ON State on Videos Without Chapters (`chapters.length === 0`)**: still strictly **`0 DOM`**!

### 3.2 Ultra-Restrained Seekbar Ticks & Scrubbing Preview (`PlayerView.vue`)

```text
                                 ┌───────────────────┐
                                 │  04:50 · 夜曲      │   ← Shown ONLY while hovering/scrubbing
                                 └───────────────────┘
  ━━━━━━━━━━━━━━●────────────────│──────────│───────────  ← 1px rgba(255,255,255,.55) ticks!
```

- **Chapter Ticks (`.timeline-chapter-tick`)**:
  - `position: absolute; top: 50%; width: 1px; height: 0.375rem; transform: translate(-50%, -50%); background: rgba(255, 255, 255, 0.55); pointer-events: none;`
  - Placed at `(chapter.fromMs / durationMs) * 100%` (omitting `fromMs <= 0`).
  - **ZERO** colorful track segments, **ZERO** gap cuts, **ZERO** glowing dots!
- **Scrubbing Chapter Title Preview**:
  - Rendered **ONLY** while pointer is hovering `.timeline` or actively dragging (`seekPhase === 'dragging'`).
  - Dark-anchored compact plate (`background: rgba(14, 14, 14, 0.84); color: #f5f5f5; border: 1px solid rgba(255, 255, 255, 0.14); border-radius: .25rem; padding: 0.2rem 0.55rem; font-size: 0.74rem; font-variant-numeric: tabular-nums; max-width: min(16rem, 72%); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; pointer-events: none;`), clamped horizontally inside `[8px, stageWidth - pillW - 8px]` so edges never clip!

### 3.3 Borderless `章节` Tab & 1-Tap `循环此章节` (`WatchQueuePanel` & `PlayerQueuePanel`)
- Appears as a clean borderless underline tab **`章节`** (`章节 (8)`) alongside `分 P` / `合集` / `播放队列` ONLY when `showVideoChapters && chapters.length > 0`.
- Pure Frame-07 hairline rows (`min-height: 3rem` Pad / **`3.25rem`** Phone; `border-bottom: 1px solid var(--line); border-left: 2px solid transparent;`):
  - Left button (`flex: 1; min-width: 0;`): tabular `04:50` (`0.74rem var(--muted)`) + chapter title (`0.84rem var(--ink)`, 1-line ellipsis). Active chapter highlighted by `2px solid var(--ink)` left edge + `var(--soft)` fill + `font-weight: 600`.
  - Right button (`@click.stop`, **`40×40px` Pad / `44×44px` Phone**): quiet ghost **`循环此章节`** (`<Repeat />`, hover-reveal on desktop pointer, calm `0.45` opacity on touch, `opacity: 1` when active; 1st tap loops `[chapter.fromMs, chapter.toMs]`, 2nd tap clears loop!).

---

## 4. Long-Pause CDN Auto-Healing Status + Multi-Image Comment Gallery Lightbox

### 4.1 Non-Blocking CDN Auto-Healing Micro-Status (`PlayerView.vue`)
- **ZERO blocking modal popups, ZERO black error flashes during silent refresh!**
- Reuses the calm top-safe `.hud-toast` (`top: max(1rem, env(safe-area-inset-top))`, dark-anchored `rgba(14,14,14,.82)`, `0.78rem`, `pointer-events: none`):
  1. Refreshing expired `403/410` URL or reconnecting on `window 'online'`: `正在刷新播放源…`
  2. Seamless resume at exact `positionMs`: `连接已恢复` (auto-fades in `1.6s`)
  3. Exhausted window cap: falls back calmly to existing `.playback-error` hairline bar with 1-tap `重试`.

### 4.2 Multi-Image Comment Gallery Lightbox (`CommentSection.vue`)

```text
  Pure #0a0a0a Backdrop (ZERO backdrop-filter!)
┌─────────────────────────────────────────────────────────────────────────┐
│  1 / 4                                                       ⊕    ×    │  Top bar: 44px hits
│                                                                         │
│   ‹                         [ Guitar Chord Sheet ]                  ›   │  ‹ › Desktop hover only!
│                               (Double-tap -> 2×)                        │  (Hidden on touch/1-img)
│                                                                         │
└─────────────────────────────────────────────────────────────────────────┘
```

- **Zero Changes to Comment Feed**: Thumbnails in `CommentItem.vue` stay untouched (no carousel dots, no noisy borders).
- **Pure Opaque Dark Canvas**: `background: rgba(10, 10, 10, 0.94);` (**ZERO `backdrop-filter`** — 60fps smooth swipe!).
- **Top Control Bar** (`padding: max(0.75rem, env(safe-area-inset-top)) 1rem;`):
  - Left *(rendered ONLY when `images.length > 1`)*: stark tabular counter **`1 / 4`** (`0.84rem rgba(255,255,255,.88) font-variant-numeric: tabular-nums;`).
  - Right: **`2×` Zoom Toggle** (`<ZoomIn />` / `<ZoomOut />`, `44×44px`, toggles `1× ↔ 2×` smoothly; also toggled via double-click / double-tap on image) + **`×` Close** (`44×44px`).
- **Multi-Device Navigation**:
  - **Desktop (`@media (hover: hover) and (pointer: fine)` & `images.length > 1`)**: subtle left/right monochrome chevrons (`<ChevronLeft />` / `<ChevronRight />`, `44×44px`, `rgba(255,255,255,.78)`, dimmed at bounds) + keyboard `ArrowLeft` / `ArrowRight` / `Escape`.
  - **Pad & Phone (`@media (hover: none)` or `< 640px`)**: hides side chevrons so image spans full width cleanly; horizontal swipe (`>= 45px`, axis-locked `|dx| > |dy| * 1.3`, active only when `zoom === 1`) flips smoothly to prev/next photo; when `zoom === 2`, touch drag pans the zoomed chord sheet smoothly!
  - **Single Image (`images.length === 1`)**: hides counter AND hides all navigation chevrons — pure image + `2×` zoom + `×` close!
  - **Focus & Reduced Motion**: Backdrop click or `Esc` closes cleanly and restores focus to the exact clicked thumbnail; `prefers-reduced-motion: reduce` switches slide/zoom animations to instant `0s`.

---

## 5. Measurable UXO Acceptance Matrix (Sprint 9 Gate)

Verified across **Desktop (`1440×900`, `1280×800`)**, **Pad (`1138×710`, `710×1138`)**, and **Phone (`390×844`, `360×800`, `320×640`)** in **Light (`#ffffff`) & Dark (`#141414`)**:

| Gate | Verifiable Assertion | Threshold |
| :--- | :--- | :--- |
| **Plugin-Agnostic Scenes** | Zero `org.miaobb.*` strings in Core scene code; scrollable hairline scene strip + `管理/完成` safe delete; `>= 40px/44px` hits in `352px` Pad & `320px` Phone sheet | `0px` overflow, `0ms` audio dropout on scene apply |
| **External `.lrc`/`.srt` Gating** | `showSubtitles === false` → **`0 DOM`**; ON → clean hairline `导入歌词 / 导出 .lrc / 移除` strip (`>= 44px` Phone) without crowding `双语` & `偏移` | `0px` overflow at `320px`, `0` crashes on malformed files |
| **Chapters (`view_points`)** | `showVideoChapters` default **`false`** (`0 DOM`, `0` `/x/player/wbi/v2` calls); ON → `1px` white seekbar ticks, clamped scrub preview, `章节` list + `44px` `循环此章节` | `0` colored seekbar segments, `0 DOM` on chapterless videos |
| **Auto-Heal & Multi-Image Lightbox** | Non-blocking `.hud-toast` status (`正在刷新播放源…` / `连接已恢复`); Lightbox `0` `backdrop-filter`, `44×44px` controls, swipe/keyboard `←/→/Esc`, `2×` zoom, `0` extra chrome on 1-image comments | **`rAF p99 <= 20ms`**, `0` Long Tasks `> 50ms`, `0` non-`border-box` |
