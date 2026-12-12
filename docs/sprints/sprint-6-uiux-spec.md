# MiaoMusic Sprint 6 Multi-Device UI/UX Design Specification

- **Document Version**: v1.0 (Universal Plugin #3 `org.miaobb.pitch`, Music Charts & Radio, Portability, Power Utilities)
- **Owner**: Lead UI/UX Designer (`studio-uiux-designer`)
- **Review Gate**: Independent UX Officer (`studio-uxo`) + Product Director (`studio-pm`) + Chief Architect (`studio-architect`)
- **Aligned Docs**: [`product-principles.md`](./product-principles.md) · [`uiux-redesign-v2.md`](./uiux-redesign-v2.md) · [`sprint-5-uiux-spec.md`](./sprint-5-uiux-spec.md) · [`sprint-6-prd.md`](./sprint-6-prd.md) · [`sprint-6-tech-spec.md`](./sprint-6-tech-spec.md) · `plugins/equalizer/panel.html`
- **Design North Star**: `A · 纯白` (`#ffffff` Light) & Deep Charcoal (`#141414` Dark) Editorial Minimalism (`ui-reference.png` Frames `01–08`)
- **Target Matrix**: **Desktop (`1440×900`, `1280×800`)** · **Xiaomi Pad 5 Pro (`1138×710` Landscape & `710×1138` Portrait)** · **Phone (`390×844`, `360×800`, `320×640`)** × **Light & Dark**

---

## 0. Non-Negotiable Charter & UXO Guardrails

1. **Charter Iron Law #1 (Strict Plugin Boundary)**: `org.miaobb.pitch` (`plugins/pitch/`) is 100% self-contained as Universal Plugin #3 — **ZERO** pitch/loudness UI controls or DSP code inside Core `PlayerView.vue`, `MiniPlayerBar.vue`, or `WebPipeline.ts`. It mounts natively inside the Practice Drawer `插件` tab (`stage: 250`, cleanly between `separation: 200` and `equalizer: 300`) and Settings → Plugins.
2. **Charter Iron Law #2 (`A · 纯白` & `#141414` Mirror Purity)**: Zero box-in-box cards, zero badge soup (chart ranks use bare `tabular-nums` `01–20` typography — **no gold/silver/bronze medals**), zero gaudy VU meters or rotary knobs, zero `backdrop-filter` scroll blur tax.
3. **Touch & Responsive Math**: `>= 40px` (`2.5rem`) on Desktop/Pad, `>= 44px` (`2.75rem`) on Phone (`<= 600px`), explicit `:active` tactile feedback on every interactive element, mathematically proven `0px` horizontal overflow down to `320×640`, **ZERO `box-sizing` declarations** outside `packages/ui/src/styles.css` (including `plugins/pitch/panel.html`!), and full `prefers-reduced-motion: reduce` fidelity.

---

## 1. Universal Plugin #3: `plugins/pitch/panel.html` (`org.miaobb.pitch` v1.0.0)

Modeled directly on `plugins/equalizer/panel.html` and `ui-reference.png` Frame `08`, sharing `__PLUGIN_UI_STYLES__` and `@miaomusic/ui` custom elements (`<m-switch>`, `<m-slider>`, `<m-select>`). Inherits dark player drawer tokens in `#playback` mode and pure `#ffffff` / `#141414` page tokens in `#settings` mode automatically — with tight content-fitted height (zero empty iframe chasm!).

### 1.1 Playback Panel (`#playback` — Dark Player Drawer / Practice Studio `插件` Tab)

```text
  实时保速调节音高并平滑不同视频间的响度落差。

  升降调与音量均衡                                   [ ●  ]
  ──────────────────────────────────────────────────────────
  升降调                                 [ − ]  原调  [ + ]
  ───────────────●──────────────────────────────────────────
  -12                       原调                        +12

  精细调音                                               0¢
  ───────────────●──────────────────────────────────────────

  智能音量均衡                                       [   ●]
  平滑不同视频间的音量落差
  ──────────────────────────────────────────────────────────
  防削波软限幅                                       [   ●]
  高电平瞬间自动柔化峰值，避免破音
  ──────────────────────────────────────────────────────────
                                                [ 恢复默认 ]
```

#### Exact Markup & CSS Discipline (ZERO `box-sizing` Overrides!)
- **Semitone Stepper Header (`.stepper-row`)**:
  - Left: `升降调` (`0.84rem var(--ink)`).
  - Right (`.stepper-controls`): `display: inline-flex; align-items: center; gap: 0.2rem;`
    - **`−` Button (`id="semi-down"`)**: borderless ghost button (`min-width: 2.5rem; min-height: 2.5rem;` / `2.75rem` on `<= 600px`; `border: 0; background: transparent; color: var(--ink); font-size: 1rem;`), disabled at `-12`, `:active { background: var(--soft); opacity: 0.7; }`.
    - **Clickable Zero-Reset Value (`id="semi-reset"`)**: `<button type="button" class="stepper-value" aria-label="重置为原调">` (`min-width: 4.75rem; min-height: 2.5rem; border: 0; background: transparent; font-size: 0.84rem; font-weight: 550; font-variant-numeric: tabular-nums;`). Displays `原调` (muted when `0`) or `+2 半音` / `-3 半音` (`var(--ink)` when non-zero; 1 tap resets instantly to `0`!).
    - **`+` Button (`id="semi-up"`)**: identical `40×40px` / `44×44px` ghost button, disabled at `+12`.
  - Directly below: full-width `<m-slider id="semitones" min="-12" max="12" step="1" value="0">` + quiet 3-point scale row (`-12` / `原调` / `+12` in `0.68rem var(--muted) tabular-nums`, `display: flex; justify-content: space-between;`).
- **Fine-Tune Cents Row (`.slider`)**:
  - `精细调音` on left + clickable resettable output (`0¢`, `+15¢`, `-25¢` in `0.8rem tabular-nums`, 1 tap resets to `0¢`) + `<m-slider id="cents" min="-50" max="50" step="5" value="0">`.
  - Zero rotary knobs, zero flickering peak meters!
- **Toggle Rows (`.ui-setting-row`)**:
  - `智能音量均衡` (hint: `平滑不同视频间的音量落差`) + `<m-switch id="leveling">` (maps to DSP slot `2`).
  - `防削波软限幅` (hint: `高电平瞬间自动柔化峰值，避免破音`) + `<m-switch id="limiter">` (maps to DSP slot `5`).
- **Disabled / Bypass State**: When `#enabled` is OFF, sliders and stepper buttons cleanly set `disabled` (`opacity: 0.45`) so visual state mirrors bit-exact bypass (`maxAbsError === 0`).
- **Footer**: Right-aligned subtle `恢复默认` button (`class="ui-button text-button"`, resets `semitones = 0, cents = 0, leveling = false, limiter = true`).

### 1.2 Settings Panel (`#settings` — Pure `A · 纯白` / `#141414` Plugin Detail Page)

Exact `ui-reference.png` `08` flat hairline cadence:
1. Intro copy: `配置升降调与响度均衡的默认目标电平与保护策略。`
2. `.ui-setting-row`: `默认目标响度` + borderless `<m-select id="target-lufs">` (`-14 LUFS（响亮）` / `-16 LUFS（标准）` / `-18 LUFS（柔和）`, maps to slot `3`).
3. `.ui-setting-row`: `启用时默认开启音量均衡` + `<m-switch id="default-leveling">`.
4. `.ui-setting-row`: `防削波软限幅` (hint: `自动限制峰值不超过 -1 dBFS，防止破音`) + `<m-switch id="default-limiter">`.
5. Right-aligned hairline `恢复默认参数` button (`min-height: 2.5rem`).

---

## 2. Music Charts (`热门` Sub-Filter) & Smart "Similar Radio"

### 2.1 `热门` Hairline Sub-Switcher (`HomePageView.vue`) — Zero New Topbar Tabs!

Renders **ONLY when `activeCategory ∈ { popular, weekly, rank_music, rank_cover }`** directly underneath the main Home underline tab hairline:

```text
Desktop / Pad (>= 560px):
  推荐   热门   音乐   翻唱   演奏   现场                                   ↻ 换一换
         ────
  ──────────────────────────────────────────────────────────────────────────────────
  全站热门   每周必看   音乐榜   翻唱榜   · 2026第403期                     ▷ 播放榜单
  ──────────────────────────────────────────────────────────────────────────────────

Phone (< 560px, 320px & 390px):
  推荐   热门   音乐   翻唱   演奏   现场                                         ↻
         ────
  ──────────────────────────────────────────────────────────────────────────────────
  全站热门   每周必看   音乐榜   翻唱榜
  2026第403期                                                             ▷ 播放榜单
  ──────────────────────────────────────────────────────────────────────────────────
```

- **Visual Hierarchy (Lighter Than Primary Tabs)**:
  - Sub-filter links (`role="tab"`): borderless text buttons (`min-height: 2.5rem` Desktop/Pad, `2.75rem` Phone; `padding: 0.35rem 0.1rem; font-size: 0.8rem; color: var(--muted); white-space: nowrap;`).
  - Active sub-tab: `color: var(--ink); font-weight: 600;` (subtle `1px solid var(--ink)` underline or bold ink with no gray box — visually subordinate to the primary `1.5px` tab strip above!).
  - `:active`: `opacity: 0.65;`.
  - `chartLabel` (e.g., `2026第403期` on `weekly`): quiet muted inline text (`0.74rem var(--muted) tabular-nums`).
  - **`播放榜单` Action**: Borderless ghost button (`<Play />` + `播放榜单`, `color: var(--ink); font-weight: 550; font-size: 0.8rem; min-height: 2.5rem` Pad / `2.75rem` Phone, hover `var(--soft)`, `:active { opacity: 0.7; }`). Loads top 20 chart tracks into `queueStore` and starts track 1 immediately!
- **320px Width Proof**: `全站热门` (`51px`) + `每周必看` (`51px`) + `音乐榜` (`39px`) + `翻唱榜` (`39px`) + `3 × 14px` gaps = **`222px <= 293px`** (+71px spare room; single row, zero horizontal clip!).

### 2.2 Stark Editorial Chart Rank Numerals (`VideoTile.vue` — Zero Medals!)

When `rankIndex` (`1..20`) is provided on chart cards:
- **BANNED**: Gold/silver/bronze badges, colored corner ribbons, floating cover stickers, bordered number boxes!
- **Editorial Typographic Prefix**: Placed flush-left in `.caption-head` directly inline before the 2-line title (`display: inline-block; margin-right: 0.45rem; font-variant-numeric: tabular-nums;`):
  - Top 3 (`01`, `02`, `03`): `font-size: 0.88rem; font-weight: 650; color: var(--ink);`
  - Ranks `04`–`20`: `font-size: 0.84rem; font-weight: 450; color: var(--muted);`
- Cover image stays 100% pure and unobstructed; zero layout shift during `MediaCover` morphs!

### 2.3 Smart "Similar Radio" (`相似电台`) — Calm Zero-Badge UX

- **Entry Points**:
  1. `WatchQueuePanel.vue` & `PlayerQueuePanel.vue` header toolbar: borderless ghost trigger `<Radio /> 相似电台` (`min-height: 2.5rem` Pad / `2.75rem` Phone, `color: var(--muted)`, hover/active `var(--ink)` + `var(--soft)`).
  2. `CommandPalette.vue` (`Ctrl/Cmd + K`): `开启相似电台` / `退出相似电台` when a playback session exists.
- **Active Radio State Inside Queue Panels**:
  - Flat hairline status strip directly beneath header (`display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; padding: 0.45rem 0; border-bottom: 1px solid var(--line); background: transparent;`):
    - Left: `<Radio />` (`0.9rem var(--ink)`) + `相似电台 · 自动续播相关推荐` (`0.78rem var(--muted)`).
    - Right: borderless underlined ghost button `退出电台` (`0.78rem var(--ink); min-height: 2.5rem` / `2.75rem` Phone).
- **Active Radio State in `MiniPlayerBar.vue` (ZERO Badge Soup!)**:
  - Appends quiet dot-separated plain text in `.mini-sub`: `{authorName} · 相似电台` (or `{authorName} · 电台 · ⏱ 14:52` when Sleep Timer is also running) in `0.73rem var(--muted)` — zero boxed pills, zero title crowding on `320px`!

---

## 3. Cross-Device Portability (`.miaomusic.json` & `.m3u8`)

### 3.1 `SettingsPageView.vue` — `备份与迁移` Flat Hairline Row

Fits natively into `ui-reference.png` Frame `07`'s flat hairline stack right above `清理缓存`:

```text
  备份与迁移                                      导入备份   [ 导出备份 ]
  备份或合并导入本地收藏夹与练唱书签 (.miaomusic.json)
  ──────────────────────────────────────────────────────────────────────
  已导入 3 个收藏夹、48 个视频、12 条练唱书签（跳过 2 条重复）
```

- **Row Geometry**: Standard `.setting-row` (`min-height: 4.75rem; border-bottom: 1px solid var(--line);`, wraps cleanly to 2 rows on `<= 600px` with `44px` tap targets!).
- **Action Hierarchy**:
  - `导入备份`: borderless ghost text button (`class="text-button"`, `color: var(--ink)`, `min-height: 2.5rem` / `2.75rem` Phone, shows inline spinner while parsing/merging).
  - `导出备份`: crisp hairline outline button (`UiButton`, matching `清理缓存` right below — NOT a heavy black primary brick!).
- **Calm Inline Feedback** (`role="status"` / `role="alert"` directly beneath row):
  - Export success: `已导出备份（3 个收藏夹、48 个视频、12 条书签）` (`0.78rem var(--muted)`).
  - Import merge success: `已合并导入 3 个收藏夹、48 个视频、12 条书签（跳过 2 条重复）` (`0.78rem var(--ink)`).
  - Malformed / oversized (`> 5 MB`) file: `无法识别该备份文件（支持 <= 5 MB 的 .miaomusic.json），原有数据未更改` (`0.78rem #b44137` Light / `#e07a70` Dark).

### 3.2 `FavoritesPageView.vue` — Local Folder Overflow Menu (`⋯`)

Zero extra buttons added to the Local Favorites toolbar! Extends the existing `⋯` `<UiPopover>` (opaque `var(--surface)`, `1px solid var(--line)`, zero `backdrop-filter`):
1. `重命名收藏夹` *(non-root only)*
2. `删除收藏夹` *(non-root only)*
3. *(Hairline divider `1px solid var(--line)`)*
4. `导出当前歌单 (.m3u8)` → saves `#EXTM3U` playlist for active folder + quiet notice `已导出 {folderName}.m3u8（N 首）`
5. `导出全部备份 (.json)` → full backup of tree + videos + loop bookmarks
6. `导入备份 (.json)` → non-destructive merge + inline calm summary strip above grid (`border-bottom: 1px solid var(--line)`, dismissible `×`)

- Every menu row enforces `min-height: 2.5rem` Desktop/Pad, `2.75rem` Phone, and `:active { background: var(--soft); opacity: 0.72; }`.

---

## 4. Paste URL Jump, Timestamp Share, UP-Only Comments & `-101` Session Expiry

### 4.1 Paste URL / BV / AV Quick-Jump (`SearchPageView` & `CommandPalette`)

Whenever `parseBilibiliVideoInput(query)` detects a BV号, AV号, or full Bilibili URL (including `?p=2&t=83` or `t=1m23s`):
- **`SearchPageView.vue`**: Renders a single calm hairline quick-jump row immediately under the bottom-hairline search field:
  ```text
  ┃ ↗  打开视频 BV1xx411c7mD   P2 · 跳至 01:23                       回车直达
  ────────────────────────────────────────────────────────────────────────────
  ```
  - Styling: `display: flex; align-items: center; gap: 0.6rem; min-height: 3rem;` (`3.25rem` Phone) `padding: 0.5rem 0.65rem; border: 0; border-bottom: 1px solid var(--line); border-left: 2px solid var(--ink); background: var(--soft); text-align: left;`.
  - Left `<ArrowUpRight />`, primary text `打开视频 {videoId}`, muted tabular detail `P2 · 跳至 01:23`, desktop-only subtle `回车直达` hint on right.
  - Pressing `Enter` when the query is a full `bilibili.com/video/...` URL jumps straight to `/video/:id?p=...&t=...` in 1 keystroke!
- **`CommandPalette.vue` (`Ctrl/Cmd + K`)**: Pins the identical quick-jump item at index `0` (auto-selected) so `Ctrl+K` → `Ctrl+V` → `Enter` opens any Bilibili timestamp URL in 0.5 seconds!

### 4.2 Copy Timestamp Share Link (`VideoInteractBar.vue`)

Clicking the subtle inline `BV1xxxx 📋` trigger inside `.meta-strip` opens a minimal **opaque monochrome popover** (`min-width: 13rem`, `max-width: calc(100vw - 16px)`, `background: var(--surface)`, `border: 1px solid var(--line)`, zero `backdrop-filter`, `8px` viewport clamp):
1. `<Link2 />` `复制视频链接` → `https://www.bilibili.com/video/{bvid}`
2. `<Clock />` `复制当前进度链接（01:23）` → `https://www.bilibili.com/video/{bvid}?t={sec}` *(shown whenever playback position `> 0`)*
3. `<Copy />` `仅复制 BV 号` → `{bvid}`

- Every option `min-height: 2.5rem` Desktop/Pad, `2.75rem` Phone, `:active { background: var(--soft); opacity: 0.72; }`.
- Upon click: popover closes immediately and inline `.bvid-copy-btn` smoothly reads `已复制 01:23 进度链接` (or `已复制链接`) for `1.8s` without layout jump.

### 4.3 Comment `只看 UP 主` Borderless Toggle (`CommentSection.vue`)

Extends the serene comment header hairline (`padding-bottom: 0.5rem; border-bottom: 1px solid var(--line);`) with **ZERO gray boxes**:

```text
  评论 3.2k                                       按热度   按时间  │  只看 UP 主
                                                  ──────              ──────────
  ──────────────────────────────────────────────────────────────────────────────
```

- **Controls Cluster**: `display: flex; align-items: center; gap: 0.85rem; flex-shrink: 0;` (`gap: 0.55rem` on `<= 360px`).
  - Hairline vertical divider (`width: 1px; height: 0.85rem; background: var(--line);`).
  - **`只看 UP 主`** toggle (`type="button"`, `:aria-pressed="upOnly"`): borderless editorial tab button (`min-height: 2.5rem` Pad / `2.75rem` Phone; `font-size: 0.82rem; color: var(--muted);`), active = `color: var(--ink); font-weight: 600;` + `1.5px solid var(--ink)` bottom underline (`::after`).
- **320px Width Proof**: `评论 3.2k` (`62px`) + `按热度` (`38px`) + `按时间` (`38px`) + `1px` divider + `只看 UP 主` (`64px`) + gaps (`34px`) = **`237px <= 293px`** (+56px spare room; strictly 1 single row down to `320px`!).
- **Empty Filter State**: Calm centered copy `已加载评论中暂无 UP 主发言` (`0.84rem var(--muted); padding: 1.75rem 0;`) while preserving `加载更多` underneath so users can scan deeper pages without disabling the filter!

### 4.4 Quiet `-101` Session Expiry Hairline Banner (`AppShell.vue`)

Shown **strictly** when an authenticated session receives `-101` (`authStore.sessionExpired === true`; NEVER shown to anonymous guests!).

```text
Desktop / Pad:
┌──────────────────────────────────────────────────────────────────────────────┐
│  首页   搜索   历史   收藏                                              👤 ⚙ │
├──────────────────────────────────────────────────────────────────────────────┤
│  • B 站登录状态已过期，本地播放与收藏不受影响                重新扫码登录   × │
└──────────────────────────────────────────────────────────────────────────────┘

Phone (<= 600px):
┌────────────────────────────────────┐
│  Miao                         👤 ⚙ │
├────────────────────────────────────┤
│  • 登录已过期        重新登录   × │
└────────────────────────────────────┘
```

- **Styling (ZERO Blocking Modal, ZERO Red Alert Banner Brick!)**:
  - `background: var(--soft); border-bottom: 1px solid var(--line); color: var(--ink);` (100% opaque, zero `backdrop-filter`).
  - Left: tiny `6px` semantic dot (`#b44137` Light / `#e07a70` Dark) + concise copy (`B 站登录状态已过期，本地播放与收藏不受影响` on `>= 640px`; `登录已过期` on `< 640px`).
  - Right: underlined ghost `RouterLink to="/login"` (`重新扫码登录` / `重新登录`, `font-weight: 600; min-height: 2.5rem` Pad / `2.75rem` Phone) + ghost `×` dismiss (`40×40px` / `44×44px`).
- **Dynamic Content Height**: When visible, `.shell` exports `--expiry-banner-offset: 2.75rem` so `.content` height adjusts cleanly (`calc(100% - var(--bar-height) - var(--expiry-banner-offset, 0px))`) with zero page overlap!
- Automatically clears on successful re-login or logout.

---

## 5. Measurable UXO Acceptance Matrix (Sprint 6 Gate)

All assertions verified across **Desktop (`1440×900`, `1280×800`)**, **Pad (`1138×710`, `710×1138`)**, and **Phone (`390×844`, `360×800`, `320×640`)** in **Light (`#ffffff`) & Dark (`#141414`)**:

| Gate | Verifiable Assertion | Threshold |
| :--- | :--- | :--- |
| **Plugin #3 (`org.miaobb.pitch`) Fidelity** | Zero hardcoded pitch/loudness UI in Core; Frame-08 `panel.html` matches `equalizer` rhythm; stepper `- / 0 / +` & sliders `>= 40px/44px`; iframe collapses cleanly to content height | `0` Core DSP leaks, `0` non-`border-box`, `<= 12ms` per 4096-frame block |
| **Charts & Radio Editorial Purity** | `热门` sub-strip single row down to `320px`; stark `01–20` tabular numerals (0 colored medals/badges); quiet `相似电台` status in queue & `MiniPlayerBar` (0 pill soup) | `0px` overflow, `rAF p99 <= 20ms` |
| **Portability UX & Safety** | Flat `Settings` row + `Favorites` `⋯` popover exports `.miaomusic.json` & `.m3u8`; malformed/oversized JSON produces calm inline error with zero data loss | `0` console errors, `0` partial writes |
| **URL Jump / Share / UP Filter / `-101`** | Quick-jump row parses `?p=&t=`; timestamp popover viewport-clamped (`8px`); `只看 UP 主` single row at `320px`; `-101` banner non-blocking with clean dismiss & height offset | `>= 40px` Pad / `>= 44px` Phone, `0px` overflow, `0` `backdrop-filter` scroll blur |
