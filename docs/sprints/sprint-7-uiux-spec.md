# MiaoMusic Sprint 7 Multi-Device UI/UX Design Specification (Pre-Planning Draft)

- **Document Status**: Pre-Planning Scratch Draft *(to be moved to `docs/sprints/sprint-7-uiux-spec.md` once `sprint/7-...` branches from `main`)*
- **Owner**: Lead UI/UX Designer (`studio-uiux-designer`)
- **Review Gate**: Independent UX Officer (`studio-uxo`) + Product Director (`studio-pm`) + Chief Architect (`studio-architect`)
- **Aligned Docs**: `docs/sprints/product-principles.md` (v2.0 — All 5 Charter Laws) · `scratch/sprint-7-prd-draft.md` · `plugins/pitch/panel.html` · `ui-reference.png` (`A · 纯白` Frames `01–08`)
- **Target Matrix**: **Desktop (`1440×900`, `1280×800`)** · **Xiaomi Pad 5 Pro (`1138×710` Landscape & `710×1138` Portrait)** · **Phone (`390×844`, `360×800`, `320×640`)** × **Light (`#ffffff`) & Dark (`#141414`)**

---

## 0. Five-Law Charter Compliance & Zero-Regression Guardrails

| Permanent Charter Law | Sprint 7 Design Enforcement |
| :--- | :--- |
| **Law 1 — Plugin-First** | Spatial Reverb (`org.miaobb.reverb`, `stage: 350`) lives 100% inside `plugins/reverb/`. **0** Core DSP lines, **0** Core reverb buttons. |
| **Law 2 — `A · 纯白` & `#141414` Mirror** | Flat `1px solid var(--line)` hairlines, borderless underline tabs/presets, zero box-in-box cards, zero badge soup, zero fake rotary knobs or VU meters, zero scroll `backdrop-filter`. |
| **Law 3 — Multi-Device First-Class** | `>= 40px` (`2.5rem`) hit targets on Desktop/Pad, `>= 44px` (`2.75rem`) on Phone (`<= 600px`), explicit `:active` tactile feedback, mathematically proven `0px` overflow down to `320×640`. |
| **Law 4 — Radical Subtraction** | **ZERO** new visible buttons on the video canvas, Home, topbar, or Watch primary interact strip. All new Sprint 7 power lives quietly inside `···`, Settings, or conditional opt-in surfaces. |
| **Law 5 — User Choice & Default OFF** | `restoreQueueOnLaunch` defaults **`false`**; `preferredVideoQuality` & `preferredAudioQuality` default **`auto`**; lyrics search renders **0 DOM** unless `showSubtitles === true && cues.length >= 15`. |

- **Strict Code Hygiene**: **ZERO `box-sizing` declarations** outside `packages/ui/src/styles.css` (including `plugins/reverb/panel.html`!); **ZERO `v-html`** (lyrics highlight uses safe Vue text segments); `rAF p99 <= 20ms`; `0` Long Tasks `> 50ms`; `< 0.1px` `.media-entry` stability; full `prefers-reduced-motion: reduce` fidelity.

---

## 1. Universal Plugin #4: `plugins/reverb/panel.html` (`org.miaobb.reverb` v1.0.0)

Modeled 1:1 on `plugins/pitch/panel.html` and `ui-reference.png` Frame `08`, sharing `__PLUGIN_UI_STYLES__` and `@miaomusic/ui` custom elements. Inherits dark-glass Player Drawer tokens in `#playback` mode and pure `#ffffff` / `#141414` tokens in `#settings` mode automatically, including `color: var(--error, #b44137);` (`#e07a70` Dark).

### 1.1 Playback Panel (`#playback` — Dark Player Practice Drawer `插件` Tab)

```text
  为当前播放叠加细腻自然的立体声空间氛围。

  空间混响与氛围                                      [   ●]
  ──────────────────────────────────────────────────────────
  空间预设                                            自定义*  (*仅手动偏离预设时轻显)
  直通    录音棚    Livehouse    音乐厅    KTV 练唱
          ──────
  ──────────────────────────────────────────────────────────
  湿声比例                                              24%
  ─────────●────────────────────────────────────────────────
  空间大小                                              58%
  ─────────────────────●────────────────────────────────────
  高频阻尼                                              45%
  ────────────────●─────────────────────────────────────────
  预延迟                                               18 ms
  ──────────●───────────────────────────────────────────────
  声场宽度                                              80%
  ───────────────────────────────●──────────────────────────
                                                [ 恢复默认 ]
```

#### Exact Craft & Ergonomics (ZERO `box-sizing`, ZERO Knobs/VU Meters!)
1. **5 Quiet Borderless Underline Presets (`.preset-tabs`)**:
   - Options: `直通` (`bypass`), `录音棚` (`studio`), `Livehouse` (`livehouse`), `音乐厅` (`hall`), `KTV 练唱` (`ktv`).
   - Styling: single horizontal borderless strip (`display: flex; align-items: center; gap: 0.9rem; border-bottom: 1px solid var(--line); overflow-x: auto; scrollbar-width: none;`).
   - Active preset: `color: var(--ink); font-weight: 600;` + `1.5px solid var(--ink)` centered bottom hairline (`::after`). Inactive: `color: var(--muted); font-weight: 450;`.
   - `:active`: `opacity: 0.65;`.
   - **Width Math (`320px` Phone Sheet = `280px` inner width)**: `直通` (`26px`) + `录音棚` (`39px`) + `Livehouse` (`58px`) + `音乐厅` (`39px`) + `KTV 练唱` (`54px`) + `4 × 14px` gaps = **`272px <= 280px`** — fits on 1 crisp row even at `320px` (`min-height: 2.5rem` Pad / `2.75rem` Phone)!
   - When the user tweaks any slider manually away from the selected preset, the active underline clears smoothly and a whisper muted word `自定义` (`0.72rem var(--muted)`, **zero bordered pill!**) appears right-aligned in the `空间预设` header row.
2. **5 Minimal Hairline Sliders (`.control-block`, exact `plugins/pitch/panel.html` rhythm)**:
   - Each slider row: left Chinese label (`0.84rem var(--ink)`), right clickable tabular readout (`0.8rem var(--muted) tabular-nums`, 1 tap resets that parameter to the active preset's baseline!), full-width `<m-slider>` (`min-height: 2.5rem` Pad / `2.75rem` Phone):
     1. **`湿声比例`** (`mix`: `0%–80%`, step `1%`) — `0%` = bit-exact bypass
     2. **`空间大小`** (`room`: `20%–92%`, step `1%`)
     3. **`高频阻尼`** (`damping`: `10%–85%`, step `1%`)
     4. **`预延迟`** (`preDelay`: `0–60 ms`, step `2 ms`)
     5. **`声场宽度`** (`width`: `0%–100%`, step `5%`)
   - Compact `0.55rem` block gap + subtle bottom hairline after the 5th slider keeps total panel height sleek (~`420px`) with zero clutter.
   - When `#enabled` is OFF or preset is `直通`, sliders reflect bypass state cleanly (editing a slider from `直通` auto-switches to `自定义` and brings reverb alive smoothly with zero pop!).
3. **Footer**: Right-aligned borderless ghost `恢复默认` (`class="ui-button text-button"`, `min-height: 2.5rem` / `2.75rem` Phone) + `<p id="status" role="status" aria-live="polite">` (`#status.error { color: var(--error, #b44137); }`).

### 1.2 Settings Panel (`#settings` — Pure `A · 纯白` / `#141414` Plugin Detail Page)

1. Intro: `配置空间混响启用时的默认声场预设与峰值保护。`
2. `.ui-setting-row`: `默认声场预设` + borderless right-aligned `<m-select id="default-preset">` (`直通 / 录音棚 / Livehouse / 音乐厅 / KTV 练唱`).
3. `.ui-setting-row`: `防削波软限幅` (hint: `混响叠加后自动柔化峰值，避免破音`) + `<m-switch id="limiter">`.
4. Right-aligned hairline `恢复默认参数` button (`min-height: 2.5rem` / `2.75rem` Phone).

### 1.3 P1 Active Audio Chain Readout (`PlayerPluginList` Footer)

When `>= 1` audio plugin is active, render one whisper-quiet muted line beneath the plugin list (`padding-top: 0.75rem; font-size: 0.74rem; color: var(--muted);`):
`当前处理链：人声分离 → 升降调 → 均衡器 → 空间混响` — zero boxes, zero badges, zero extra buttons.

---

## 2. Settings `播放偏好` & Player `···` Read-Only `媒体信息`

### 2.1 `SettingsPageView.vue` — `播放体验` Additions (Flat Frame-07 Hairlines)

Integrate seamlessly inside the existing `播放体验` flat hairline group (ZERO new boxes, ZERO `UiSegmented` bricks!):

```text
  播放体验
  ──────────────────────────────────────────────────────────────────────
  首选画质                                                      自动 ▾
  自动匹配当前网络与设备支持的最高清晰度
  ──────────────────────────────────────────────────────────────────────
  首选音质                                                  自动最高 ▾
  设备或视频不支持无损时自动平滑回落
  ──────────────────────────────────────────────────────────────────────
  启动时恢复上次播放队列                                        [●   ]  默认关
  重新打开应用时保留上次播放列表，不自动出声
  ──────────────────────────────────────────────────────────────────────
```

- **`首选画质` (`preferredVideoQuality`, default `'auto'`)**:
  - Right-aligned borderless `<UiSelect>` (matching `ui-reference.png` Frame `07/08` & Plugin Settings dropdowns — guaranteed **0px wrap/overflow down to `320px`**!):
    `自动` · `4K 超清` · `1080P 60帧` · `1080P 高清` · `720P 高清` · `480P 清晰`.
- **`首选音质` (`preferredAudioQuality`, default `'auto'`)**:
  - Right-aligned borderless `<UiSelect>`:
    `自动最高` · `Hi-Res 无损` · `高品质` · `标准`.
- **`启动时恢复上次播放队列` (`restoreQueueOnLaunch`, strictly default `false`!)**:
  - Full-row tappable `.setting-row` + `<UiSwitch>` (`min-height: 4.25rem` Pad / `4.5rem` Phone, `:active { opacity: 0.78; }`).
  - Persists exclusively via `services.settings.update(...)` → SQLite `AppSettings.extra` (0 `localStorage`).

### 2.2 Player `···` Read-Only `媒体信息` (`MediaInfoPanel.vue`)

- **Strict Charter Law 4 Guard**: **ZERO** floating stats overlay or Nerd-Stats HUD on the video canvas!
- **Entry**: Single quiet hairline row `媒体信息 >` at the bottom of `PlayerView` `···` (`播放与弹幕` section).
- **Read-Only Key-Value List (Dark Drawer Frame-07/08 Rhythm)**:
  - Each row: `display: flex; align-items: baseline; justify-content: space-between; gap: 1rem; min-height: 2.85rem; padding: 0.65rem 0; border-bottom: 1px solid rgba(255,255,255,.10);`
  - Left label: `0.8rem`, `color: var(--muted)` (`rgba(255,255,255,.62)`), `flex-shrink: 0`.
  - Right value: `0.8rem`, `color: var(--ink)` (`#f5f5f5`), `text-align: right; font-variant-numeric: tabular-nums; overflow-wrap: anywhere;`:
    1. `视频规格` → `1920 × 1080 · 60fps` *(or `—` if audio-only)*
    2. `视频编码` → `H.264 · 4.2 Mbps`
    3. `音频规格` → `Hi-Res FLAC · 48 kHz · 立体声` *(or `AAC · 192 kbps · 立体声`)*
    4. `解码路径` → `视频运行中` *(or `纯听模式 · 视频解码已暂停`)*
    5. `活跃插件链` → `人声分离 → 升降调 → 均衡器 → 空间混响` *(or `直通（未启用插件）`)*
- Zero animated charts, zero ticking FPS timers (zero `rAF` overhead!).

---

## 3. Queue Reorder (`PlayerQueuePanel.vue`) — Zero-Conflict Desktop & Touch UX

### 3.1 Dual-Mode Ergonomics (Clutter-Free at Rest!)

```text
Default Queue View (Desktop / Pad / Phone):           Phone / Pad after tapping 「排序」:
┌────────────────────────────────────────┐           ┌────────────────────────────────────────┐
│ 播放队列 (6)                 排序  清空 │           │ 播放队列 (6)                       完成 │
├────────────────────────────────────────┤           ├────────────────────────────────────────┤
│┃ 晴天 · 乐队不插电现场版          [🗑] │           │┃ 晴天 · 乐队不插电现场版        [↑] [↓]│
│  深夜音乐现场 · 04:28                   │           │  深夜音乐现场 · 04:28                   │
├────────────────────────────────────────┤           ├────────────────────────────────────────┤
│⋮ 夜曲 · 钢琴与大提琴室内乐        [🗑] │           │  夜曲 · 钢琴与大提琴室内乐      [↑] [↓]│
│  (⋮ 仅桌面悬停显现)                     │           │  城市留声机 · 03:58                     │
└────────────────────────────────────────┘           └────────────────────────────────────────┘
```

1. **Desktop Pointer (`@media (hover: hover) and (pointer: fine)`)**:
   - Hovering or focusing a queue row reveals a subtle `GripVertical` (`14px`, `color: var(--muted)`) handle flush-left (`opacity: 0 → 0.72`, `cursor: grab`; `cursor: grabbing` while dragging).
   - Dragging sets `opacity: 0.42` on the moving row and marks the exact drop slot with a crisp **`2px solid var(--ink)` horizontal insertion line** (`border-top: 2px solid var(--ink)` above target or `border-bottom: 2px solid var(--ink)` below last row) — zero shaky transform swaps!
   - **Keyboard Reorder**: Focusing any queue row supports **`Alt + ArrowUp`** / **`Alt + ArrowDown`** (`event.preventDefault()`) to swap cleanly with the adjacent item and preserve keyboard focus on the moved row (announcing `已移至第 N 位` via `aria-live="polite"`).
2. **Pad & Phone (`排序` Edit Toggle — Zero Bottom-Sheet Swipe Conflict!)**:
   - **Normal State**: Rows stay 100% uncluttered — zero permanent arrows!
   - **Header Toggle**: Quiet borderless text button **`排序`** (`min-height: 2.5rem` Pad / `2.75rem` Phone, hidden when `queueItems.length < 2`, positioned calmly left of `清空`).
   - **Active Reorder State (`reordering === true`)**:
     - Header button switches to bold underlined **`完成`** (`color: var(--ink); font-weight: 600;`) and temporarily hides `清空` to prevent accidental wipes while reordering!
     - Each row replaces its right `Trash2` icon with a crisp horizontal pair of ghost buttons: **`↑` (`ArrowUp`)** and **`↓` (`ArrowDown`)**:
       - Desktop/Pad: `40×40px` (`2.5rem`), Phone (`<= 600px`): **`44×44px` (`2.75rem`)**!
       - `↑` disabled (`opacity: 0.3`) on index `0`; `↓` disabled on `items.length - 1`.
       - Explicit `:active:not(:disabled) { background: var(--soft); opacity: 0.72; transform: scale(0.94); }` (`transform: none` in `prefers-reduced-motion`).
     - Zero touch-drag listeners means vertical list scrolling AND Phone bottom-sheet swipe-down (`>= 60px`) remain 100% conflict-free!
   - **Zero-Dropout Audio Continuity**: Reordering calls `queueStore.moveItem(from, to)` keeping `currentIndex` locked onto the active playing track with **0ms audio interruption**.
   - **320px Width Proof (Reorder Active)**: Inner width `288px` − `88px` (`2 × 44px` arrows) − `8px` gap = **`192px` clean title width** (zero wrap, zero overflow!).

---

## 4. Practice Micro-Speed (`LoopPanel.vue`) & Lyrics Quick-Search (`SubtitleLyricsPanel.vue`)

### 4.1 Practice Micro-Speed (`LoopPanel.vue` & `[ ··· ] → 播放速度`)

Replaces the coarse 6-rate strip with exact micro-stepping + complete practice presets, sharing the exact stepper grammar of `plugins/pitch/panel.html`:

```text
  练唱倍速                               [ −0.05 ]  0.85×  [ +0.05 ]
  ──────────────────────────────────────────────────────────────────
     0.5×        0.6×        0.75×       0.8×
     0.9×        1.0×        1.25×       1.5×
                 ────
```

- **Micro-Stepper Header (`.speed-stepper-row`)**:
  - Left: `练唱倍速` (`0.78rem var(--muted)`).
  - Right:
    - **`−0.05`** ghost button (`min-width: 2.75rem; min-height: 2.5rem;` Pad / `2.75rem` Phone, disabled at `0.50×`, `font-size: 0.74rem; tabular-nums;`).
    - **Clickable Reset Readout (`0.85×`)**: `<button type="button">` (`min-width: 3.4rem; min-height: 2.5rem` / `2.75rem` Phone, `font-size: 0.84rem; font-weight: 600; tabular-nums;`) — 1 tap resets instantly to `1.00×`!
    - **`+0.05`** ghost button (`disabled` at `2.00×`).
- **2×4 Tabular Preset Grid (`.speed-grid`)**:
  - `display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 0.15rem 0.25rem;`
  - 8 crisp borderless buttons: `0.5×`, `0.6×`, `0.75×`, `0.8×`, `0.9×`, `1.0×`, `1.25×`, `1.5×`.
  - Every cell: `min-height: 2.5rem` Pad / `2.75rem` Phone, `font-variant-numeric: tabular-nums; font-size: 0.8rem; border: 0; background: transparent;`.
  - Active preset (`Math.abs(rate - speed) < 0.005`): `color: var(--ink); font-weight: 600;` + centered `1.5px solid var(--ink)` bottom hairline (`::after`).
  - **320px Width Proof**: `288px / 4 = 72px × 44px` per cell — exact vertical tabular alignment across Desktop, Pad, and Phone with zero bordered boxes!

### 4.2 Lyrics Quick-Search (`SubtitleLyricsPanel.vue`) — Conditional `0 DOM` When Off

- **Strict Visibility Gate**: Mounted **ONLY** when `showSubtitles === true && cues.length >= 15`. When `showSubtitles === false` (DEFAULT) or short tracks (`< 15` cues): **`0` DOM nodes, `0` listeners!**
- **Borderless Hairline Search Row (`.lyrics-search-row`)**:
  - Placed quietly directly beneath the track selector hairline (`padding: 0.25rem 0; border-bottom: 1px solid var(--line); display: flex; align-items: center; gap: 0.4rem;`):
  ```text
  关闭   中文（AI 歌词）   English                                 2 / 48
  ───────────────────────────────────────────────────────────────────────
  🔍  搜歌词…                                                2/7   ↑ ↓  ×
  ───────────────────────────────────────────────────────────────────────
  ```
  - Left `<Search />` (`0.9rem var(--muted)`), borderless `<input type="text" placeholder="搜歌词…">` (`min-height: 2.5rem` Pad / `2.75rem` Phone, `font-size: 0.82rem; background: transparent; border: 0;`, focuses row bottom border to `var(--ink)`).
  - Right controls *(rendered ONLY when `searchQuery.trim().length > 0`)*:
    - Match counter: `2/7` (or `0/0`) in `0.72rem var(--muted) tabular-nums`.
    - Ghost **`↑`** / **`↓`** match-jump buttons (`min-width: 2.25rem; min-height: 2.5rem;` Desktop/Pad; `2.75rem × 2.75rem` Phone; `Enter` jumps next match, `Shift+Enter` jumps previous match, `Esc` clears search cleanly!).
    - Ghost **`×`** clear button (`min-width: 2.5rem` / `2.75rem` Phone).
- **Safe Non-`v-html` Match Rendering**:
  - Splits each matched cue into safe `{ text, hit }[]` parts rendered via `v-for` (`<span :class="{ 'is-match': seg.hit }">{{ seg.text }}</span>` where `.is-match { color: var(--ink); font-weight: 650; text-decoration: underline; text-underline-offset: 0.2em; }` — **ZERO `v-html`**, **ZERO neon yellow highlight box!**).
  - Clicking a matched row immediately seeks to `cue.fromMs`; the right-aligned `循环此句` ghost icon stays 100% functional!
  - Zero-match state: quiet single line `未找到包含「{query}」的歌词` (`0.8rem var(--muted); padding: 1.5rem 0; text-align: center;`).

---

## 5. Measurable UXO Acceptance Matrix (Sprint 7 Gate)

Verified across **Desktop (`1440×900`, `1280×800`)**, **Pad (`1138×710`, `710×1138`)**, and **Phone (`390×844`, `360×800`, `320×640`)** in **Light (`#ffffff`) & Dark (`#141414`)**:

| Gate | Verifiable Assertion | Threshold |
| :--- | :--- | :--- |
| **Plugin #4 (`org.miaobb.reverb`) Fidelity** | Frame-08 dark-glass & `#ffffff`/`#141414` token parity (incl. `var(--error)`); 5 underline presets fit 1 row at `320px`; 5 minimal sliders (zero VU/knobs); `0` Core DSP leaks | `<= 8ms` / 4096 frames, `0` non-`border-box`, `0px` overflow |
| **Settings & `媒体信息` Subtraction** | `首选画质` / `首选音质` `<UiSelect>` + `restoreQueueOnLaunch` (default OFF); read-only `媒体信息` strictly inside `···` | **`0`** floating HUD on video canvas, **`0`** `localStorage` |
| **Queue Reorder Ergonomics** | Desktop hover drag (`2px solid var(--ink)` drop line) + `Alt+↑/↓`; Pad/Phone uncluttered default + `排序` toggle revealing `>= 40px/44px` `↑/↓` | **`0ms`** audio dropout, **`0`** bottom-sheet swipe conflict |
| **Micro-Speed & Lyrics Search** | `±0.05×` stepper + 2×4 tabular speed grid (`72×44px` at `320px`); `搜歌词…` renders **`0` DOM** when `showSubtitles === false` or `< 15` cues; safe non-`v-html` highlight | `0px` overflow, **`rAF p99 <= 20ms`**, `0` Long Tasks `> 50ms` |
