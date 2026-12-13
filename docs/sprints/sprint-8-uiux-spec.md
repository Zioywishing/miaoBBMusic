# MiaoMusic Sprint 8 Multi-Device UI/UX Design Specification (Pre-Planning Draft)

- **Document Status**: Pre-Planning Scratch Draft *(to be moved to `docs/sprints/sprint-8-uiux-spec.md` once `sprint/8-...` branches from `main`)*
- **Owner**: Lead UI/UX Designer (`studio-uiux-designer`)
- **Review Gate**: Independent UX Officer (`studio-uxo`) + Product Director (`studio-pm`) + Chief Architect (`studio-architect`)
- **Aligned Docs**: `docs/sprints/product-principles.md` (v2.0 — All 5 Charter Laws) · `scratch/sprint-8-prd-draft.md` · `plugins/reverb/panel.html` · `ui-reference.png` (`A · 纯白` Frames `01–08`)
- **Target Matrix**: **Desktop (`1440×900`, `1280×800`)** · **Xiaomi Pad 5 Pro (`1138×710` Landscape & `710×1138` Portrait)** · **Phone (`390×844`, `360×800`, `320×640`)** × **Light (`#ffffff`) & Dark (`#141414`)**

---

## 0. Five-Law Charter Enforcement & Zero-Noise Guardrails

| Permanent Charter Law | Sprint 8 Design Enforcement |
| :--- | :--- |
| **Law 1 — Plugin-First** | Night-Mode DRC, Bauer BS2B Crossfeed & Vocal Clarity live 100% inside `plugins/dynamics/` (`org.miaobb.dynamics`, `stage: 325`). **0** Core DSP lines, **0** Core buttons. |
| **Law 2 — `A · 纯白` & `#141414` Mirror** | Pure `#ffffff` / `#141414` surfaces, `1px solid var(--line)` hairlines, borderless bottom-line filters, zero box-in-box cards, zero badge soup, zero fake VU meters/knobs, **100% pure cover photography site-wide** (removing the final local favorites cover delete overlay!). |
| **Law 3 — Multi-Device First-Class** | `>= 40px` (`2.5rem`) hit targets on Desktop/Pad, `>= 44px` (`2.75rem`) on Phone (`<= 600px`), explicit `:active` tactile feedback, mathematically verified `0px` overflow down to `320×640`. |
| **Law 4 — Radical Subtraction** | **ZERO** new visible buttons on video canvas, Home, topbar, or Watch primary bar. Threshold-gated filters (`>= 12` favorites, `>= 15` parts/season episodes) render **`0 DOM`** on small lists. Floating `?` stays permanently OFF the video canvas! |
| **Law 5 — User Choice & Default OFF** | Bilingual secondary subtitle defaults `关闭` and is strictly gated inside `showSubtitles === true` (**`0 DOM` & `0` network fetches** when OFF); `org.miaobb.dynamics` defaults OFF bit-exact bypass. |

- **Strict Code Hygiene**: **ZERO `box-sizing`** outside `packages/ui/src/styles.css` (including `plugins/dynamics/panel.html`!), **ZERO `v-html`**, **ZERO scroll `backdrop-filter`**, `rAF p99 <= 20ms`, `0` Long Tasks `> 50ms`, `< 0.1px` `.media-entry` stability, full `prefers-reduced-motion: reduce` fidelity.

---

## 1. Universal Plugin #5: `plugins/dynamics/panel.html` (`org.miaobb.dynamics`, `stage: 325`)

Modeled 1:1 on `plugins/reverb/panel.html` (`__PLUGIN_UI_STYLES__`, `@miaomusic/ui` custom elements), inheriting dark-glass Player Practice Drawer tokens in `#playback` mode and pure `#ffffff` / `#141414` tokens in `#settings` mode automatically — including `#status.error { color: var(--error, #b44137); }`.

### 1.1 Playback Panel (`#playback` — Dark Player Practice Drawer `插件` Tab)

```text
  平滑深夜听歌动态并柔和耳机声像，长时间佩戴更轻松。

  深夜动态与耳机声场                                   [   ●]
  ──────────────────────────────────────────────────────────
  声学预设                                            自定义*  (*仅手动调整后轻显)
  直通      深夜护耳      耳机自然      人声清澈
            ────────
  ──────────────────────────────────────────────────────────
  动态压缩强度                                          65%
  ─────────────────────────●────────────────────────────────
  耳机自然声场                                          40%
  ───────────────●──────────────────────────────────────────
  人声清澈                                              25%
  ─────────●────────────────────────────────────────────────
  ──────────────────────────────────────────────────────────
  防削波软限幅                                        [   ●]
  ──────────────────────────────────────────────────────────
                                                [ 恢复默认 ]
```

#### Exact Craft & `320px` Single-Row Preset Proof (ZERO `box-sizing`, ZERO VU Meters!)
1. **4 Quiet Borderless Underline Presets (`.preset-tabs`)**:
   - Exact labels: `直通` (`bypass`), `深夜护耳` (`night`), `耳机自然` (`headphone`), `人声清澈` (`vocal`).
   - Styling: identical `.preset-tabs` hairline strip from `plugins/reverb/panel.html` (`border-bottom: 1px solid var(--line)`, active `1.5px solid var(--ink)` bottom `::after`, `:active { opacity: 0.65; }`).
   - **`320px` Single-Row Width Proof** (`280px` inner drawer width):
     `直通` (`26px`) + `深夜护耳` (`52px`) + `耳机自然` (`52px`) + `人声清澈` (`52px`) + `3 × 18px` gaps = **`236px <= 280px`** (**+44px spare room** — strictly 1 crisp single row without scrolling, `min-height: 2.5rem` Pad / `2.75rem` Phone!).
   - Manual slider edit clears preset underline and surfaces quiet muted `自定义` text (`0.72rem var(--muted)`, zero pill box).
2. **3 Minimal Hairline Sliders (`.control-block`, clickable `<button class="value-reset">` baseline reset!)**:
   - **`动态压缩强度`** (`compression`: `0%–100%`, step `1%`)
   - **`耳机自然声场`** (`crossfeed`: `0%–100%`, step `5%`)
   - **`人声清澈`** (`clarity`: `0%–100%`, step `5%`)
   - Clicking any value readout (`65%`, `40%`, `25%`) resets that parameter cleanly to the active preset's baseline (`min-height: 2.5rem` Pad / `2.75rem` Phone, `tabular-nums`).
   - **NO** flickering gain-reduction meters, **NO** rotary knobs!
3. **Safety Switch & Footer**: `.ui-setting-row` `防削波软限幅` (`<m-switch id="limiter">`) + right-aligned ghost `恢复默认` (`class="ui-button text-button"`).

### 1.2 Settings Panel (`#settings` — Pure `A · 纯白` / `#141414` Plugin Detail Page)
1. Intro: `配置深夜动态与耳机声场的默认预设与保护策略。`
2. `.ui-setting-row`: `默认声学预设` + borderless right-aligned `<m-select id="default-preset">` (`直通 / 深夜护耳 / 耳机自然 / 人声清澈`).
3. `.ui-setting-row`: `防削波软限幅` (hint: `动态增益补足后自动柔化峰值，防止破音`) + `<m-switch id="default-limiter">`.
4. Right-aligned hairline `恢复默认参数` button (`min-height: 2.5rem` / `2.75rem` Phone).

### 1.3 P1 5-Stage Audio Chain Line (`PluginsPage` Footer)
Quiet muted single line below the plugin list (`0.74rem var(--muted)`):
`音频处理链顺序：人声分离 → 升降调 → 均衡器 → 深夜动态 → 空间混响` — zero boxes, zero diagrams.

---

## 2. Large Library Search, Sort & 100% Pure Covers (`FavoritesPageView` & `CloudFavoritesView`)

### 2.1 Threshold-Gated Local Favorites Search & Sort (`FavoritesPageView.vue`)

- **Strict Law 4 Threshold (`selectedVideos.length >= 12 || query.length > 0`)**:
  - Folders with `< 12` videos render **`0 DOM`** for the search/sort row — pure Frame-06 serenity!
- **Large Folder Layout (`>= 12` videos)**:
  ```text
  Desktop / Pad (>= 520px):
    🔍 搜收藏夹…                                                    ×   │   默认顺序 ▾
    ──────────────────────────────────────────────────────────────────────────────────

  Phone (< 520px, 320px & 390px):
    🔍 搜收藏夹…                                                    ×       默认顺序 ▾
    ──────────────────────────────────────────────────────────────────────────────────
  ```
  - **Search Field**: Borderless bottom-hairline input (`flex: 1; min-width: 0; min-height: 2.5rem` Pad / `2.75rem` Phone; `border: 0; background: transparent;`, shared parent `border-bottom: 1px solid var(--line)` focuses smoothly to `var(--ink)`). Instant client-side filter by title or author name; clear `×` (`40×40px` / `44×44px` Phone) shown only when non-empty.
  - **Sort Selector**: Right-aligned borderless `<UiSelect>` (`默认顺序 / 标题 / UP 主 / 时长`, `min-height: 2.5rem` Pad / `2.75rem` Phone, `color: var(--muted)`, compact `min-width: 5.25rem`).
  - **320px Width Proof**: `293px` inner width − `92px` (`默认顺序 ▾`) − `8px` gap = **`193px`** crisp search field width (single row even at `320px`, zero wrap, zero overflow!).
  - **Zero-Match State**: Calm centered text `当前收藏夹中没有匹配「{query}」的视频` + underlined ghost `清除筛选` (`min-height: 2.5rem` / `2.75rem` Phone).

### 2.2 Pure Covers Final Milestone (Local Favorites)
- **DELETE** `<template #actions>` cover delete button (`Trash2`) from `FavoritesPageView.vue`!
- Removal lives cleanly in the existing singleton `···` `VideoTileContextMenu` (`从收藏夹移除`, semantic error tint, optimistic remove + rollback).
- **Result**: 100% of video cards across the ENTIRE app (Home, Following, Search, Local Favorites, Cloud Favorites, Watch Later, History, Space) now present pure, unobstructed photography covers!

### 2.3 Cloud Favorites In-Folder Search (`CloudFavoritesView.vue`)
- **Strict Threshold (`selectedFolder.mediaCount >= 12 || cloudKeyword.length > 0`)**: **`0 DOM`** on small cloud folders (`< 12` items)!
- Renders a single clean bottom-hairline input (`<Search /> 搜夹内视频…`, `300ms` debounce, inline `14px` muted spinner while fetching Bilibili `/x/v3/fav/resource/list?keyword=...`, clear `×` `40px/44px`, infinite scroll on paginated results).

---

## 3. Bilingual Dual-Line Subtitles & `±5.0s` Offset (`showSubtitles === true` Gated!)

- **Strict Law 5 Gate**: When `settings.showSubtitles === false` (DEFAULT), ALL bilingual selectors, offset steppers, secondary track state, and secondary network fetches stay **`0 DOM` & `0` network calls**!

### 3.1 Clean Controls Inside `SubtitleLyricsPanel.vue` (`320px` Safe!)

```text
  关闭   中文   English                                           2 / 48
  ───────────────────────────────────────────────────────────────────────
  双语  English ▾                               偏移  −0.5s  0.0s  +0.5s   (>= 440px: 1 row)
  ───────────────────────────────────────────────────────────────────────
```

- **Secondary Track Picker** *(rendered ONLY when `tracks.length >= 2`)*:
  - Compact label `双语` (`0.76rem var(--muted)`) + borderless `<UiSelect>` (`关闭` default | all non-primary available tracks, `min-height: 2.5rem` Pad / `2.75rem` Phone). Selecting a track triggers on-demand `subtitle.fetch`.
- **Offset Stepper (`-5.0s` to `+5.0s`, step `0.5s`)**:
  - Compact inline group matching `plugins/pitch` stepper grammar:
    - Label `偏移` (`0.76rem var(--muted)`)
    - **`−0.5s`** ghost button (`min-height: 2.5rem` Pad / `2.75rem` Phone, disabled at `-5.0s`)
    - **Clickable Reset Readout (`0.0s` / `+1.0s` / `-0.5s`)**: `<button type="button">` (`min-width: 3.1rem; min-height: 2.5rem` / `2.75rem` Phone, `tabular-nums`, `var(--muted)` at `0.0s`, bold `var(--ink)` when shifted; 1 tap snaps cleanly to `0.0s`!)
    - **`+0.5s`** ghost button (disabled at `+5.0s`).
  - **Responsive Wrap at `320px`**: Uses `display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.25rem 0.75rem;` — stays 1 sleek row on Watch desktop rail & Pad (`>= 340px` panel width), and breaks cleanly into two balanced rows on narrow `320px` Phone without squeezing any `44px` tap target!
  - Auto-resets to `0.0s` when switching video or part; applies transparently to `SubtitleOverlay`, `SubtitleLyricsPanel`, `AudioFocusStage`, and `循环此句` range calculation!

### 3.2 Harmonious 2-Line Bilingual Typography (ZERO Boxy Pill Walls!)

| Surface | Primary Line | Secondary Line | Restraint Rule |
| :--- | :--- | :--- | :--- |
| **`SubtitleOverlay.vue`** (Video) | `clamp(0.84rem, 1.8cqi, 1.04rem)`, `#ffffff`, `font-weight: 500`, `line-height: 1.4` | `0.85em` (`clamp(0.74rem, 1.5cqi, 0.88rem)`), `rgba(255,255,255,0.78)`, `font-weight: 400`, `line-height: 1.35`, `margin-top: 0.16rem` | **Single unified dark plate** (`rgba(12,12,12,.76)`, `1px solid rgba(255,255,255,.14)`) — NEVER two stacked pill boxes! Still clears `.overlay-controls` by `>= 12px` (clamps secondary to 1 line on `max-height: 260px` Phone inline stage!). |
| **`SubtitleLyricsPanel.vue`** (Sheet) | `1.0em` (`0.86rem`), `var(--ink)` (`font-weight: 600` when active), top-baseline aligned with timestamp | `0.85em` (`0.74rem`), `var(--muted)`, `line-height: 1.45`, `margin-top: 0.14rem` | Stacked cleanly inside the same `.lyric-text` column; right-aligned `循环此句` icon remains vertically centered (`40px/44px`). |
| **`AudioFocusStage.vue`** (Pure Audio) | `1.05rem` (`1.2rem` Fullscreen), `#ffffff`, `font-weight: 500` | `0.85em` (`0.88rem`), `rgba(255,255,255,0.68)`, `margin-top: 0.28rem` | Calm centered dual-line lyric lockup with gentle opacity fade (`0s` in `prefers-reduced-motion`). |

---

## 4. Long Multi-Part/Season Filter (`>= 15`), `SleepTimer` `end-of-queue`, & `ShortcutHelpDialog`

### 4.1 Threshold-Gated Part / Season Filter (`WatchQueuePanel` & `PlayerQueuePanel`)
- **Strict Threshold (`parts.length >= 15` OR `activeSection.episodes.length >= 15`)**: **`0 DOM`** on ordinary videos (`1–14` parts/episodes)!
- Renders one quiet bottom-hairline input directly above the list (`<Search /> 筛分 P…` or `筛合集…`, `min-height: 2.5rem` Pad / `2.75rem` Phone, clear `×` `40px/44px`, instant filter matching index like `P12`/`12` or title substring).
- Empty filter result: quiet `未找到匹配的分集` (`0.8rem var(--muted); padding: 1.25rem 0;`).

### 4.2 `SleepTimerPanel.vue` — `播完当前队列` (`end-of-queue`)
- Rendered **ONLY when `queueItems.length >= 2`** (`0 DOM` for single-track sessions!), positioned cleanly as the final flat hairline row directly beneath `播完当前视频停止`:
  - Row: `播完当前队列` (`min-height: 3.1rem; border-bottom: 1px solid var(--line);`, right `<Check />` when active, `:active { background: var(--soft); opacity: 0.72; }`).
  - Active header status: `当前队列播完后自动停止` + right ghost `取消`.
  - `MiniPlayerBar` plain inline text: `{authorName} · ⏱ 队列后停` (zero badge box!).

### 4.3 Minimalist Frame-07 `ShortcutHelpDialog.vue` (Never Floating `?` on Video!)
- **Entry Points**: `Ctrl/Cmd + K` → `查看快捷键说明`, and Settings → `快捷键说明`. **ZERO floating `?` button on video canvas!**
- **Layout & Responsive Columns**:
  - Modal width: `width: min(38rem, calc(100% - 2rem)); max-height: 82dvh;` (opaque `var(--surface)`, `1px solid var(--line)`, subtle monochrome elevation shadow, zero `backdrop-filter`).
  - **Desktop & Pad (`>= 640px`)**: clean **2-column group grid** (`grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 1.5rem 2.25rem;`) organizing all Sprint 1–7 shortcuts across 4 crisp groups (`播放控制`, `声音与画面`, `唱练与队列` incl. `Alt+↑/↓`, `导航与效率` incl. `Ctrl/Cmd+K`, `Ctrl/Cmd+Shift+M`, `R`).
  - **Phone (`< 640px`, `390px` & `320px`)**: cleanly collapses to **1-column grid** (`grid-template-columns: 1fr; gap: 1.25rem;`), `0px` horizontal overflow down to `320px`!
  - **Typography**: Each row is a flat hairline pair (`min-height: 2.35rem; border-bottom: 1px solid var(--line);`) with crisp left action label (`0.82rem var(--ink)`) and right muted monospace shortcut (`0.74rem var(--muted)` inside whisper-light `var(--soft)` pill or bare mono — clean scanline rhythm matching Frame `07`!).

---

## 5. Measurable UXO Acceptance Matrix (Sprint 8 Gate)

Verified across **Desktop (`1440×900`, `1280×800`)**, **Pad (`1138×710`, `710×1138`)**, and **Phone (`390×844`, `360×800`, `320×640`)** in **Light (`#ffffff`) & Dark (`#141414`)**:

| Gate | Verifiable Assertion | Threshold |
| :--- | :--- | :--- |
| **Plugin #5 (`org.miaobb.dynamics`)** | Frame-08 parity (`var(--error)` included); 4 underline presets fit 1 row at `320px` (`236px <= 280px`); 3 hairline sliders + baseline reset; zero VU/knobs; `0` Core DSP | `<= 2ms` / 4096 frames, `0` non-`border-box`, `0px` overflow |
| **Library Search, Sort & Pure Covers** | `< 12` folders render **`0 DOM`**; `>= 12` renders hairline search + `<UiSelect>` sort (`0px` overflow at `320px`); **0** cover delete badges on Local Favorites | **100%** unobstructed covers site-wide |
| **Bilingual Subtitles & `±5.0s` Offset** | `showSubtitles === false` renders **`0 DOM` & `0` fetches**; unified single-plate 2-line `SubtitleOverlay` (`>= 12px` control clearance); `±0.5s` stepper `>= 40px/44px` | `0` boxy double-pills, `0px` overflow at `320px` |
| **Filter / `end-of-queue` / Shortcuts** | `< 15` parts/episodes **`0 DOM`**; `end-of-queue` hidden when `queue < 2`; 2-col Desktop / 1-col Phone `ShortcutHelpDialog` (`0` floating `?` on video!) | **`rAF p99 <= 20ms`**, `0` Long Tasks `> 50ms`, `0` scroll `backdrop-filter` |
