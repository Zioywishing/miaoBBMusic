# Sprint 3 Merge Gate — Multi-Device UXO Verification & Editorial v2 Sign-Off

- **Branch**: `sprint/3-practice-studio-subtitles`
- **Build Target**: `apps/web/dist` (real headless Chromium + FFmpeg H.264/AAC MP4 HTTP 206 Range streaming + real bundled `org.miaobb.equalizer` plugin)
- **Matrix Tested**: **7 Viewports** (`1440×900`, `1280×800`, `1138×710` Pad Landscape, `710×1138` Pad Portrait, `390×844` Phone, `360×800` Phone, `320×640` Phone) × **2 Themes** (Light `#ffffff` & Dark `#141414`) × **7 Routes** (`/home`, `/search`, `/video/video-1?part=video-1-p2`, `/favorites`, `/history`, `/space/10001`, `/settings`) = **98 Route Sweeps** + Interactive Functional + 20-Hop Chaos + Visual Screenshot Inspection.
- **Gate Verdict (Round 1)**: UX REJECTED (3 P1 fixes)
- **Final Gate Verdict (Round 2 Post-Hotfix)**: **UX APPROVED**

---

## Executive Summary

The Editorial v2 Overhaul + Sprint 3 Practice Studio implementation is **extraordinarily strong** structurally and performance-wise:
- **98 / 98** viewport × theme × route sweeps passed with **0px horizontal overflow**, **0 non-`border-box` elements** (`check:ui-rules` passed for 149 files), and **0 console / uncaught page errors**.
- **WCAG AA Contrast**: Light (`#ffffff`) ink **17.93:1**, muted **5.10:1**; Dark (`#141414`) ink **15.88:1**, muted **6.55:1**.
- **Performance Smashed Targets**:
  - Home category switching (18 rapid switches, Pad `1138×710`): **`rAF p50 = 16.7ms / p95 = 16.7ms / p99 = 16.8ms`** (down from baseline `33.4ms`, target `<= 20ms`), **`0` Long Tasks `> 50ms`**.
  - Continuous scroll with `MiniPlayerBar` active (`backdrop-filter: none`): **`rAF p50 = 16.7ms / p95 = 16.8ms / p99 = 16.8ms / max = 16.8ms`**, **`0` Long Tasks `> 50ms`**.
  - `m-segmented` DOM node reuse: **verified (`3/3` button DOM refs preserved)**.
  - 20-hop rapid navigation chaos with `MiniPlayerBar` active: **`domBefore = 365 -> domAfter = 365` (`domDelta = 0`)**, `0` stuck `.media-transition`, `0` hidden `MediaCover`s, `0` errors.
- **All 8 Equalizer Plugin Checks Passed** (`node tool/plugin-pipeline/check-equalizer.mjs` 8/8 PASS) and live bundled `org.miaobb.equalizer` activated cleanly via `··· -> 音效与音频插件`, lighting up the `.hub-trigger.is-active::after` `4px × 4px` white dot with `0` hardcoded EQ buttons anywhere in `PlayerView` or `MiniPlayerBar`.

However, visual screenshot inspection + full-DOM touch audit + real `Ctrl+K` interaction exposed **3 concrete, fast-to-fix P1 UX defects** that MUST be resolved before merging Sprint 3.

---

## Must-Fix Blockers (Round 1 — 3 Surgical P1 Issues)

### `[S3-UXO-1]` Short-Stage `SubtitleOverlay` Bleeds Sliced Top of Line 2 into Bottom Padding (Visual Clipping Bug)
- **Evidence**: Observed visually on Phone `320×640` (`playerH = 164.7px`) with active cue `"故事的小黄花 从出生那年就飘着 童年的荡秋千随记忆一直晃到现在"`.
- **Root Cause**: `apps/web/src/components/player/SubtitleOverlay.vue` sets `-webkit-line-clamp: 1` directly on `.subtitle-pill`, which also carries `padding: 0.22rem 0.6rem`. In Chromium, `-webkit-line-clamp` sizes the content box to 1 line while `overflow: hidden` clips at the **padding box**, allowing the top ~4px of line 2 glyphs to visibly bleed into the bottom padding strip inside the dark capsule.
- **Exact Fix (`apps/web/src/components/player/SubtitleOverlay.vue`)**:
  In `@container player (max-height: 260px) { .subtitle-overlay.is-lifted .subtitle-pill { ... } }`, replace `-webkit-line-clamp: 1` with standard single-line ellipsis so line 2 can never wrap beneath line 1:
  ```css
  .subtitle-overlay.is-lifted .subtitle-pill {
    display: block;
    white-space: nowrap;
    text-overflow: ellipsis;
    overflow: hidden;
    -webkit-line-clamp: unset;
    padding: 0.22rem 0.6rem;
    font-size: 0.78rem;
    line-height: 1.35;
  }
  ```

### `[S3-UXO-2]` Sub-40px Touch Targets on Settings Plugin Link (`20.4px`) & Related Video Author (`28px`)
- **Evidence**: Full-DOM touch target sweep across Pad (`1138×710`, `710×1138`, floor `40px`) and Phone (`390×844`, `360×800`, `320×640`, floor `44px`):
  1. `apps/web/src/pages/settings/components/SettingsPageView.vue` `.row-link` (`管理插件与插件数据`): **`122.3 × 20.4px`** on Pad & Phone (less than half the `40px` floor).
  2. `apps/web/src/components/video/RelatedVideosList.vue` `.author-trigger`: **`h = 28.0px`** (`min-height: 1.75rem`) on Pad & Phone; `.title-trigger` has `min-height: 0` yielding `18.9px` height on single-line titles (`710px` Pad Portrait).
  3. *(Recommended alongside)* Mobile `<= 600px` primary page action buttons (`FavoritesPageView.vue` `.queue-action` / `.ghost-action`, `SpacePageView.vue` `.follow-btn`, `HistoryPageView.vue` `.clear-btn`, `SearchPageView.vue` `.clear-history-btn`) sit at `40px` (`2.5rem`) instead of `44px` (`2.75rem`).
- **Exact Fix**:
  - `SettingsPageView.vue`: give `.row-link` `display: inline-flex; align-items: center; min-height: 2.5rem; padding: .25rem 0;` (and `min-height: 2.75rem;` inside `@media (max-width: 600px)`).
  - `RelatedVideosList.vue`: raise `.author-trigger` to `min-height: 2.5rem; margin: -.55rem 0;` (and `2.75rem` on `<= 600px` or `pointer: coarse`), and give `.title-trigger` `min-height: 2.5rem;` when coarse/touch (or ensure the row container itself routes clicks cleanly while keeping `author-trigger` `>= 40px`).

### `[S3-UXO-3]` `CommandPalette` (`Ctrl+K`) Prepends Generic Search Fallbacks Above Matched Commands
- **Evidence**: Pressing `Ctrl+K`, typing `"深色"` (or `"外观 深色"`), and pressing `Enter` executed row 0 (`搜索视频：「深色」`) and navigated away to `/search`, instead of applying `"外观：深色"` (row 2).
- **Root Cause**: `apps/web/src/components/command/commandRegistry.ts:62-88` pushes `search:video` and `search:user` at the **start** of `buildCommandItems()`, and `filterCommands()` unconditionally retains `group === 'search'`. Thus EVERY typed command query places two generic search rows ahead of exact command matches, breaking `Ctrl+K -> type command -> Enter` muscle memory.
- **Exact Fix (`apps/web/src/components/command/commandRegistry.ts`)**:
  Move the `if (trimmed) { items.push(search:video, search:user) }` block to the **end** of `buildCommandItems()` (after `navigation`, `playback`, `appearance`), so matching commands always rank first for immediate `Enter` execution while video/UP search remains right below as a seamless fallback when typing arbitrary song/artist keywords.

---

## Detailed Verification Ledger

### 1. All 8 Pre-Build UXO Amendments

| # | Amendment | Measured Evidence | Status |
|---|---|---|---|
| **#1** | Phone inline Teleport Bottom Sheet (`<= 72dvh`) | `390×844`: `parentTag=BODY`, `position=fixed`, `607.7px <= 609.7px`, `top=236.3`, `bottom=844`, `panelOverflowX=0`; `320×640`: `parentTag=BODY`, `460.8px <= 462.8px`, `panelOverflowX=0`; Esc closes cleanly | **PASS** |
| **#2** | `MiniPlayerBar` zero blur + `<= 420px` layout + `<0.1px` drift | `backdropFilter: "none"` on all 5 viewports; `<= 420px` hides `.mini-next-btn` & surfaces `.drawer-next-btn` (`true`); title width `170px` (390) / `140px` (360) / `108.8px` (320); buttons `44×44px` Phone / `40×40px` Pad; PageFrame clearance `121–151px`; `.media-entry` drift **`0.000px`** | **PASS** |
| **#3** | Borderless affordances, `:active`, Search history, BV copy, Comment `<form>:focus-within`, `···` dot | `44` `:active` CSS rules; Search history `border: 0px`, `--soft` bg, `×` removes single chip without triggering search; BV copy `<svg>` + `40/44px` + `.is-copied`; Comment direct click on `发送` succeeds without blur collapse; `org.miaobb.equalizer` lights `.hub-trigger.is-active::after` (`4px × 4px`, `#fff`) | **PASS** |
| **#4** | `320px` overflow math (`.overlay-top` pills, 4-tab bar, Home `换一换`) | `.overlay-top` shows `A-B` & `终` (`pill-full: none`) with `0px` overflow on `320px`; Phone 4-tab bar (`简介 / 评论 12.8万 / 选集 / 字幕 •`) strictly **1 row** (`barOverflowPx: 0`, `scrollOverflow: 0` per tab, `44px` tall) down to `320px`; Home `换一换` collapses to `44×44px` icon-only at `<= 360px`; `.control-row` `0px` overflow across all 7 widths | **PASS** |
| **#5** | `SubtitleOverlay` clearances (`>= 12px` wide, zero top collision short) | Wide/FS gap above composer/timeline: `20.0px` (1440/FS), `22.4px` (1280), `43.0px` (1138); Short phone gap below `纯听`: `+47.8px` (390) / `+31.0px` (360) / `+8.5px` (320), `+22.2px` above timeline — **FAIL visually due to `[S3-UXO-1]` line-2 glyph bleed into bottom padding** | **FAIL (`[S3-UXO-1]`)** |
| **#6** | Touch target floor (`>= 40px` Pad / `>= 44px` Phone) | All 5 amended targets passed (`bvid` 40/44px, top pills 40px, UP `关注` 40/44px, search `×` 40/44px, `回到当前句` 40/44px) — **FAIL on Settings `.row-link` (`20.4px`) & Related `.author-trigger` (`28px`) (`[S3-UXO-2]`)** | **FAIL (`[S3-UXO-2]`)** |
| **#7** | `AudioFocusStage` static `blur(28px)` + `0` rAF + `0` shift | `filter: blur(28px) saturate(0.14) brightness(0.24)`, `contain: strict`, `entryDriftPx: 0`, `stillPlaying: true`, `subtitleOverlayHidden: true`, `stageAttrMutationsDuringIdle500ms: 0` | **PASS** |
| **#8** | Zero hardcoded EQ in `PlayerView` & `MiniPlayerBar` | `0` hardcoded EQ buttons across all 7 viewports; `org.miaobb.equalizer` 8/8 checks pass & loads via `··· -> 音效与音频插件` | **PASS** |

### 2. Multi-Device × Dual-Theme Matrix (98 Sweeps)

| Viewport | Themes | Route Overflows (`7` routes) | Non-`border-box` | `.control-row` Overflow | `?` Help Button | Console/Page Errors |
|---|---:|---:|---:|---:|---|---:|
| `1440×900` Desktop | Light & Dark | `0px` | `0` | `0px` | `flex` | `0` |
| `1280×800` Laptop | Light & Dark | `0px` | `0` | `0px` | `flex` | `0` |
| `1138×710` Pad Land | Light & Dark | `0px` | `0` | `0px` | `flex` | `0` |
| `710×1138` Pad Port | Light & Dark | `0px` | `0` | `0px` | `flex` | `0` |
| `390×844` Phone | Light & Dark | `0px` | `0` | `0px` | `none` (hidden) | `0` |
| `360×800` Phone | Light & Dark | `0px` | `0` | `0px` | `none` (hidden) | `0` |
| `320×640` Phone | Light & Dark | `0px` | `0` | `0px` | `none` (hidden) | `0` |

### 3. Sprint 3 New Features & Polish Notes
- **`SubtitleLyricsPanel`**: Track switch (`中文（简体）` <-> `中文（自动生成）`), `循环此句` (`.is-looping`), manual scroll -> `回到当前句` (`40px` Desktop / `44px` Phone), unauthenticated `needLogin` prompt -> **PASS**.
- **`LoopPanel` SQLite Bookmarks**: Save `"副歌高潮"`, apply/restore range, delete bookmark -> **PASS**.
- **`SleepTimerPanel`**: Preset selection, `终` pill on `<= 480px`, cancel -> **PASS**.
- **`CommandPalette` (`Ctrl+K`)**: Opens & focuses `.command-input`, isolates player shortcuts (`Space`/`f`/`a`/`d`), `Escape` restores focus to exact trigger (`.bvid-copy-btn`) -> **FAIL (`[S3-UXO-3]` search rows ranked above matched commands)**.
- **Non-blocking P2 Polish**: On Phone `320–390px` Watch Page metadata row, when `BV1...` wraps to line 2, the trailing `·` separator stays dangling at the end of line 1 (`32.8万播放 · 1420弹幕 · 2024-03-10 ·`).

---

## Re-Verification Gate Criteria

Once `[S3-UXO-1]`, `[S3-UXO-2]`, and `[S3-UXO-3]` are fixed and rebuilt into `apps/web/dist`, UXO will run a fast targeted re-verification (including re-shooting `320×640` subtitle pill, checking Settings/Related touch heights `>= 40px`, and confirming `Ctrl+K -> "深色" -> Enter` switches theme immediately) to issue final **UX APPROVED**.


---

## Round 2 Post-Hotfix Re-Verification — FINAL VERDICT: **UX APPROVED**

Re-verified against freshly built `apps/web/dist` in real headless Chromium (dedicated port `4175`) + visual pixel inspection of `320×640` Dark & `390×844` Light screenshots:

| Check | Measured Post-Hotfix Result | Status |
|---|---|---|
| **`[S3-UXO-1]` `320×640` `SubtitleOverlay` (`is-lifted`)** | `display: block; white-space: nowrap; text-overflow: ellipsis; overflow: hidden; lineClamp: none`, `height: 25.9px`, `+8.5px` below top `纯听`, `+22.2px` above timeline, **0px line-2 bleed** visually confirmed in screenshot | **PASS** |
| **`[S3-UXO-2]` Pad Touch Targets (`1138×710` & `710×1138`, `>= 40px`)** | Settings `.row-link`: **40px**; Related `.author-trigger`: **44px** / `.title-trigger`: **44px**; Favorites `.queue-action`/`.ghost-action`: **40px**; Space `.follow-btn`: **40px**; History `.clear-btn`: **40px**; Search `.clear-history-btn`: **40px**; `VideoInteractBar`: **40px** single row | **PASS** |
| **`[S3-UXO-2]` Phone Touch Targets (`390×844` & `320×640`, `>= 44px`)** | Settings `.row-link`: **44px**; Related `.author-trigger`: **44px** / `.title-trigger`: **44–45.7px**; Favorites `.queue-action`/`.ghost-action`: **44px**; Space `.follow-btn`: **44px**; History `.clear-btn`: **44px**; Search `.clear-history-btn`: **44px**; `VideoInteractBar`: **44px** (**5 actions 1 single row at 390px**, `0px` overflow at `320px`) | **PASS** |
| **`[S3-UXO-3]` `CommandPalette` (`Ctrl+K` -> `"深色"` -> `Enter`)** | `rows[0] = "外观：深色"` ranked above `search:video` / `search:user`; pressing `Enter` immediately sets `data-appearance="dark"`, closes palette, and stays on Watch Page (`0` errors) | **PASS** |
| **Blocker #3 Teleported Sheet Route Cleanup** | Opening Phone `320×640` Bottom Sheet (`body > .plugin-panel.is-sheet = 1`, backdrop `= 1`) and navigating to `#/home` leaves **0 stuck sheets**, **0 stuck backdrops**, `MiniPlayerBar` visible, `0` errors | **PASS** |
| **Multi-Device Sweep (`320 / 390 / 710 / 1138 / 1280 / 1440` × Light & Dark) + Perf** | **12/12 `maxOverflowPx = 0`**, **`0` console/page errors**; Pad `1138×710` category switch **`rAF p95 = 16.8ms / p99 = 16.8ms`**, **`0` Long Tasks `> 50ms`** | **PASS** |

**Signed off by Chief Experience Officer (`studio-uxo`) — Sprint 3 is cleared to merge.**
