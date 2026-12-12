# MiaoMusic Total UI/UX Redesign Specification v2 — Return to「A · 纯白」Editorial Minimalism

- **Document Version**: v2.0 (Total Visual & UX Course Correction)
- **Owner**: Lead UI/UX Designer (`studio-uiux-designer`)
- **Review Gate**: Independent UX Officer (`studio-uxo`) + Product Director (`studio-pm`) + Chief Architect (`studio-architect`)
- **Design North Star**: `A · 纯白` (`ui-reference.png` Frames `01–08` — Muji / Dieter Rams / Japanese Editorial Minimalism) + Refined Deep Charcoal Dark Theme
- **Core Architectural Principle**: **Plugin-First Modularity** — Audio DSP effects (Vocal Separation `org.miaobb.separation`, Equalizer `org.miaobb.equalizer`) live strictly as `.mbplugin` modules rendered via `@miaomusic/ui`, restoring `PlayerView` to pure, serene minimalism.
- **Compliance Baseline**: Strictly obeys [`docs/ui-guidelines.md`](../ui-guidelines.md) & [`AGENTS.md`](../../AGENTS.md) — **ZERO** `box-sizing` declarations outside `packages/ui/src/styles.css`, **ZERO** H5 Fullscreen API, **< 0.1px** `.media-entry` stability, `rAF p99 <= 20ms`, full `prefers-reduced-motion` support.

---

## 0. Root-Cause Diagnosis: Why Sprint 1–2 Felt Ugly & How v2 Cures Every Crime

Comparing our Sprint 1–2 implementation (`pad-s2-miniplayer.png`, `pad-s2-cloud-favs.png`, `desktop-watch-danmaku-composer.png`, `phone-watch-controls.png`, `phone-miniplayer-search-up.png`, `search-enhanced.png`, `space-page.png`, `history-page.png`, `pad-real-watch-comments.png`) directly against `ui-reference.png` (**A · 纯白**) exposes **5 structural visual/UX defects**:

| # | Defect in Sprint 1–2 ("Enterprise Admin Dashboard") | Exact Evidence in Real Screenshots | v2 Cure ("A · 纯白" Editorial Minimalism) |
| :-: | :--- | :--- | :--- |
| **1** | **Boxitis (Every Element Wrapped in `1px` Rectangles)** | `search-enhanced.png` (8 bordered hot-search boxes + 4 split-bordered history chips); `space-page.png` (giant boxed profile card + boxed search); `desktop-watch-danmaku-composer.png` (boxed `分P列表` container); `phone-miniplayer-search-up.png` (3 bordered UP cards); `pad-s2-cloud-favs.png` (bordered folder cards). | **Rule of Hairlines, Not Boxes**: Zero outer container borders on lists, cards, headers, and banners. Structure comes from generous negative space + `1px solid var(--line)` horizontal hairlines + whisper `var(--soft)` fill *only* on hover/active. |
| **2** | **Chunky Gray Segmented Bricks Everywhere** | `Home` (`推荐/热门/音乐...` gray box); `Favorites` (`本地收藏 \| B 站收藏夹` giant black/gray brick); `Search` (`视频 \| UP 主`); `Space` (`最新发布 \| 最多播放 \| 最多收藏`); `Watch` mobile (`简介与相关 \| 评论 (3240)` wrapping to 2 rows at `390px`!); `Comments` (`按热度 \| 按时间`). | **Borderless Editorial Underline Tabs**: Unified with `AppShell` `nav a::after` (`1.5px solid var(--ink)` active underline, transparent background, crisp text hierarchy). Guaranteed single row even on `320px`! |
| **3** | **Badge & Pill Soup** | `[1万点赞]` on Home cards; `[BV1kQCMzQEsz]` box + 5 boxed interact buttons on Watch; `[P1] [EQ]` choking Phone MiniPlayer; `[LV6]` + loud black `[直播中]` brick on Search/Space; `[看到 02:22]` box on History; `[🔒 私密]` box on Cloud Favorites; `[置顶] [UP] [LV6]` bricks in Comments. | **Typographic Inline Metadata**: Replace boxed pills with calm dot-separated (`·`) `0.75rem var(--muted)` tabular text. Reserve at most one understated micro-marker where semantically essential (e.g., plain tracked `UP` / `置顶` text, subtle `12px` lock icon). |
| **4** | **VCR-Remote Player Bar & Hardcoded EQ Bloat** | `PlayerView` packed 12–15 buttons (hardcoded EQ, Loop, Queue, Danmaku text, Quality, Audio, Speed, Settings, Plugins, Fullscreen) + floating desktop `?` icon on `390px` touch phones. | **Return to `ui-reference.png` `05` Serenity**: Rip hardcoded EQ out of core into `plugins/equalizer` (`org.miaobb.equalizer`). Bottom bar holds only serene transport + `···` unified drawer. Hide `?` on pure touch phones. |
| **5** | **Floating Box MiniPlayer Colliding with Content** | `pad-s2-miniplayer.png` & `pad-s2-cloud-favs.png`: shadowed floating card overlaps grid tiles awkwardly and feels detached; `phone-miniplayer-search-up.png`: `[P1] [EQ]` crushes title to 6 characters. | **Docked Edge-to-Edge Hairline Bar**: Pure `var(--surface)` anchored cleanly to viewport bottom with `border-top: 1px solid var(--line)`, flush `1.5px` `--ink` progress hairline, zero drop-shadow box, zero pill clutter, generous title width. |

---

## 1. Unified Editorial Design System (`A · 纯白` Light & Deep Charcoal Dark)

### 1.1 Contrast-Safe Color Tokens (`packages/ui/src/tokens.css` & `App.vue`)

Keep our strict 6-token monochrome palette (no neon gradients, no brand color pollution), tightening `--muted` slightly for guaranteed **WCAG AA (`>= 4.5:1`)** legibility on both surfaces:

| Token | Light (`A · 纯白`) | Dark (Deep Charcoal) | Usage Rule |
| :--- | :--- | :--- | :--- |
| `--surface` | `#ffffff` | `#141414` | Primary page canvas, docked bars, modals |
| `--soft` | `#f5f5f5` | `#202020` | Hover feedback, active list row tint, media placeholder |
| `--line` | `#eaeaea` | `#2b2b2b` | `1px` hairlines ONLY (dividers, input underline, rare primary-outline actions) |
| `--ink` | `#171717` | `#eeeeee` | Primary copy, active tab text & underline, solid primary CTA (`>= 13:1` contrast) |
| `--muted` | `#6e6e6e` *(5.1:1 on `#fff`)* | `#9a9a9a` *(6.6:1 on `#141414`)* | Secondary copy, timestamps, inactive tabs, icons at rest |
| `--focus` | `#525252` | `#b8b8b8` | Keyboard `:focus-visible` `2px` outline (`outline-offset: 3px`) |
| Error accent *(semantic only)* | `#b44137` | `#e07a70` | Inline error text & validation border only |

> **Video Overlay Dark Surface (PlayerView / AudioFocusStage / SubtitleOverlay)**:
> Always dark-anchored regardless of app theme: canvas `#0d0d0d`, foreground `#f5f5f5`, muted `rgba(255,255,255,.68)`, hairline `rgba(255,255,255,.14)`, translucent drawer `rgba(14,14,14,.90)`.

### 1.2 Typographic Scale & Tabular Numerals

- **Font Stack**: `"Inter", "Noto Sans SC", "PingFang SC", "Microsoft YaHei", system-ui, sans-serif` (unchanged).
- **Hierarchy** (rely on weight, size, and whitespace — never boxes):
  - Page / Video Title (`h1`): `1.25rem` (`20px`) Desktop/Pad, `1.05rem` (`17px`) Phone; `font-weight: 600`; `line-height: 1.42`; `letter-spacing: -0.01em`.
  - Section Heading (`h2`): `0.95rem` (`15px`); `font-weight: 550`; `color: var(--ink)`.
  - Card / Row Title: `0.875rem` (`14px`); `font-weight: 500`; `line-height: 1.45`; `color: var(--ink)`.
  - Body / Comment Copy: `0.875rem` (`14px`); `font-weight: 400`; `line-height: 1.65`.
  - Editorial Tab / Action Label: `0.84rem` (`13.5px`); `font-weight: 450` (inactive `var(--muted)`), `550` (active `var(--ink)`).
  - Metadata / Timestamp / Count: `0.75rem` (`12px`); `color: var(--muted)`; **ALWAYS** `font-variant-numeric: tabular-nums`.

### 1.3 Three Ironclad Visual Rules

#### Rule 1 — Hairlines, Not Boxes
- **BANNED outer borders (`border: 1px solid var(--line)`)** on:
  - Hot search rows, search history chips, UP search cards (`SearchUserCard`), `Space` profile header, `分P列表` / `WatchQueuePanel`, `上次看到` resume banner, `CloudFavorites` folder cards, `VideoInteractBar` buttons, `LoopPanel` speed buttons, `SleepTimerPanel` presets, `CommentSection` composer idle state.
- **ALLOWED borders (strictly selective)**:
  - Single-axis structural hairlines: `border-bottom: 1px solid var(--line)` (section divider, row separator, bottom-border search input) or `border-top: 1px solid var(--line)` (`MiniPlayerBar`, modal footer).
  - Vertical rail divider on wide viewports: `border-right: 1px solid var(--line)` (`CloudFavorites` folder rail on `>= 900px`).
  - Modal / Popover / Drawer outer boundary (`1px solid var(--line)`) to separate floating layers from canvas.
  - Rare explicit CTA buttons that need physical containment: secondary modal `取消` button, Settings `清理缓存`, Plugin action button (`下载` / `分离当前视频`).

#### Rule 2 — Borderless Editorial Underline Tabs (Replaces Bulky `UiSegmented` Navigation)
Every horizontal navigation / view-switch bar adopts the exact visual grammar of `AppShell` `nav a`:

```css
/* Canonical Editorial Underline Tab Strip — ZERO box-sizing overrides */
.editorial-tabs {
  display: flex;
  align-items: center;
  gap: 1.35rem;
  border-bottom: 1px solid var(--line);
  min-width: 0;
  overflow-x: auto;
  scrollbar-width: none;
}
.editorial-tabs::-webkit-scrollbar { display: none; }

.editorial-tab {
  position: relative;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 0.3rem;
  min-height: 2.5rem;          /* 40px Pad/Desktop; 2.75rem (44px) on Phone */
  padding: 0.5rem 0.1rem;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--muted);
  font-size: 0.85rem;
  font-weight: 450;
  white-space: nowrap;
  flex-shrink: 0;
  cursor: pointer;
  transition: color var(--motion-duration) var(--motion-easing);
}
.editorial-tab:hover { background: transparent; color: var(--ink); }
.editorial-tab[aria-selected="true"],
.editorial-tab.is-active {
  color: var(--ink);
  font-weight: 550;
}
.editorial-tab::after {
  content: '';
  position: absolute;
  left: 0;
  right: 0;
  bottom: -1px;
  height: 1.5px;
  background: var(--ink);
  transform: scaleX(0);
  transform-origin: center;
  transition: transform var(--motion-duration) var(--motion-easing);
}
.editorial-tab[aria-selected="true"]::after,
.editorial-tab.is-active::after {
  transform: scaleX(1);
}
```
- **Where this replaces `UiSegmented`**:
  1. `HomePageView`: `推荐 / 热门 / 音乐 / 翻唱 / 演奏 / 现场`
  2. `Favorites` (`favorites/index.vue`): `本地收藏 / B 站收藏夹`
  3. `SearchPageView`: `视频 / UP 主`
  4. `VideoDetailView` (Phone/Portrait `< 1000px`): `简介 / 评论 / 选集 / 字幕`
  5. `VideoDetailView` (Desktop/Pad Landscape `>= 1000px` right rail): `播放与推荐 / 歌词字幕`
  6. `SpacePageView`: `最新发布 / 最多播放 / 最多收藏`
  7. `CommentSection`: `按热度 / 按时间` (compact inline variant without full-width bottom rule, `gap: 1rem`)
- **Where `UiSegmented` stays**: Only compact setting controls inside Settings (`跟随系统 | 浅色 | 深色`) and Plugin control groups (`人声 | 伴奏 | 混合`) — refined to a lighter `1px` crisp aesthetic without heavy padding.

#### Rule 3 — Kill Badge Soup (Before → After)

| Former Ugly Pill / Brick | v2 Editorial Replacement |
| :--- | :--- |
| Home `VideoTile` `[1万点赞]` bordered box | **Removed** from grid card (thumbnail + 2-line title + `作者 · 58.4万播放` only — matching `ui-reference.png` `03/06`!) |
| Watch `[BV1kQCMzQEsz]` boxed mono badge | Plain muted inline text `· BV1kQCMzQEsz` (clickable ghost button that copies BV号 + shows quiet `已复制` inline feedback, `min-height: 2rem` hit area!) |
| MiniPlayer `[P1]` `[EQ]` `[A-B]` pills | **Removed** completely. Subtitle shows `作者名` (+ `· ⏱ 14:52` plain text ONLY when Sleep Timer is active). |
| Search/Space `[LV6]` gray box | **Removed** (zero user value for music discovery, pure visual noise). |
| Search `[直播中]` black brick | Quiet inline `· 直播中` with `5px` `--ink` circle dot (`margin-left: .4rem`, zero background box). |
| History `[看到 02:22]` bordered pill | Plain muted inline text `看到 02:22 · 18:41` (`tabular-nums`, zero border/fill). |
| Cloud Favorites `[🔒 私密]` box | Quiet `12px` `<Lock />` icon inline beside count: `51 个视频` + `<Lock aria-label="私密" />`. |
| Comments `[UP]` / `[置顶]` black bricks + `[LV6]` | Delete `[LV6]`. Render `UP` as quiet `0.7rem` bold `--ink` text (`letter-spacing: .04em`, subtle `var(--soft)` `2px` padding, no heavy black fill) and `置顶` as muted tracked micro-label `置顶 ·`. |

### 1.4 Touch Ergonomics & Responsive Breakpoints (Zero-Compromise UXO Contract)

| Device Class | Target Viewports | Page Horizontal Padding | Minimum Interactive Hit Target | Hover vs Touch Rules |
| :--- | :--- | :--- | :--- | :--- |
| **Desktop** | `1440×900`, `1280×800` | `2.5rem` (`max-width: 78rem`) | `40px` (`2.5rem`) primary / `36px` compact inline | Ghost hover fills (`var(--soft)`); inline hover-reveal allowed only for non-essential shortcuts (with `:focus-visible` parity) |
| **Pad Landscape** | `1138×710` (Xiaomi Pad 5 Pro) | `2rem` (compact topbar `3.5rem` when `max-height: 760px`) | **`>= 40px` (`2.5rem`)** everywhere | `@media (hover: none), (pointer: coarse)` makes all delete/loop affordances subtly visible at rest (never hidden behind hover!) |
| **Pad Portrait** | `710×1138` (Xiaomi Pad 5 Pro) | `1.5rem` | **`>= 42px` (`2.625rem`)** | Single-column watch layout (`< 1000px`), 4-tab bar single row |
| **Phone** | `390×844`, `360×800`, `320px` | `1rem` (`0.85rem` at `<= 360px`) | **`>= 44px` (`2.75rem`)** on tabs, player buttons, miniplayer buttons, delete/loop targets | Zero horizontal overflow (`scrollWidth <= innerWidth` even at `320px`); hide desktop `?` shortcut icon on `@media (hover: none) and (max-width: 600px)` |

---

## 2. Page-by-Page & Component Redesign Specifications

### 2.1 `PlayerView.vue` — Return to `ui-reference.png` `05` Serenity (Plugin-First!)

#### Architectural & Visual Cleanup
1. **Remove Hardcoded EQ Completely**:
   - Delete `studio-eq-btn` (`<SlidersHorizontal />`) from `PlayerView.vue` bottom `control-row`.
   - Delete `sidebar === 'eq'` and `<EqPanel />` import from `PlayerView.vue` — Equalizer now loads natively as a first-party `.mbplugin` (`org.miaobb.equalizer`) inside the unified **音效与插件** section of the `···` drawer!
   - Remove hardcoded `audioEffects` prop dependency from `PlayerView.vue` & `MiniPlayerBar.vue`.
2. **Hide Desktop `?` Shortcut Icon on Pure Touch Phones**:
   ```css
   @media (hover: none) and (max-width: 600px) {
     .shortcut-help-btn { display: none; }
   }
   ```
   Desktop, MacBook, and Pads with keyboard/pointer retain `?` cleanly.

#### Exact Control Bar Layout (Zero Clutter, Zero Overflow at `320px`)

**Top Overlay (`.overlay-top`)**:
- **Left** (Fullscreen only; hidden in embedded Watch Page to avoid duplicate back/title!): `←` (`40×40px`) + subtle truncated title (`0.8rem`, `opacity: 0.82`).
- **Right** (all modes, `gap: 0.25rem`):
  1. **Conditional A-B Active Capsule** (0px when `loopA === null`): quiet translucent hairline pill `A-B 0:05–0:12` (`font-size: 0.72rem; tabular-nums; background: rgba(255,255,255,.12); border: 1px solid rgba(255,255,255,.18); min-height: 2.25rem; padding: 0 .55rem;`), 1 tap opens `LoopPanel`.
  2. **Conditional Sleep Timer Pill** (0px when sleep timer is off): quiet `⏱ 14:52` or `⏱ 本曲后停` (`min-height: 2.25rem; padding: 0 .55rem; tabular-nums`), 1 tap opens `SleepTimerPanel`.
  3. **Pure Audio (`纯听`) Toggle**: compact icon button (`Headphones`, `40×40px` / `44×44px` touch; `aria-pressed="audioFocusMode"`). When active, renders crisp inverted pill (`background: #f5f5f5; color: #111; border-radius: .25rem;`) with compact label `纯听` on `>= 520px`, icon-only on `< 520px`.
  4. **Shortcut Help (`?`)**: `CircleHelp` (`40×40px`), hidden on `@media (hover: none) and (max-width: 600px)`.

**Bottom Overlay (`.overlay-controls`)**:
- Calm bottom gradient scrim (`linear-gradient(to top, rgba(0,0,0,.78) 0%, rgba(0,0,0,.32) 55%, transparent 100%)`), slim `2px` timeline track (`3px` on hover/drag) with crisp monochrome `#ffffff` played fill (`rgba(255,255,255,.32)` buffered, `rgba(255,255,255,.18)` track) achieving 100% `ui-reference.png` `05` purity!
- **Single Serene Bottom Row (`.control-row`)**:

| Container Width | Left Controls | Right Controls (Total Buttons) |
| :--- | :--- | :--- |
| **Wide (`>= 860px`, Desktop / Fullscreen Pad)** | `[Prev*]` `Play/Pause` `[Next*]` `02:18 / 08:17` | `Volume + slim slider` · `Danmaku toggle` · `CC` *(only when tracks exist or enabled)* · **`···` (Unified Hub & Plugins)** · `Fullscreen` (**6–8 serene controls**, down from 15!) |
| **Medium (`521px – 859px`, Embedded Pad)** | `Play/Pause` `02:18 / 08:17` | `Mute icon` · `Danmaku toggle` · `CC` *(only `>= 640px`)* · **`···`** · `Fullscreen` (**5–6 controls**) |
| **Narrow (`<= 520px`, Phone `390px` & `320px`)** | `Play/Pause` `02:18` | `Danmaku toggle` · **`···`** · `Fullscreen` (**4 controls**, `<= 220px` total width — **0px overflow even at `320px`**, every button `44×44px`!) |

*(Inline `DanmakuComposer.is-inline` appears cleanly above the timeline ONLY when `isWidePlayer` (`>= 780px`) AND `danmakuSettings.enabled`. **Mandatory Light-Theme Fix**: Force dark-anchored translucent overlay styling in BOTH Light & Dark themes — `background: rgba(14,14,14,.68); color: #f5f5f5; border: 0; border-bottom: 1px solid rgba(255,255,255,.22); border-radius: 0;` — eliminating the glaring solid white rectangle floating over video in Light mode!)*

#### Unified `···` Drawer (`sidebar === 'hub'`) — Flat Hairline Studio Menu
Clicking `···` opens a calm `21.5rem` (max `88vw`) translucent charcoal drawer (`background: rgba(16,16,16,.92); backdrop-filter: blur(16px); border-left: 1px solid rgba(255,255,255,.10);`).
Matches `ui-reference.png` `07` / `08` flat hairline rows (`min-height: 3.1rem`, `border-bottom: 1px solid rgba(255,255,255,.10)`):

1. **音量** *(shown only when inline volume slider is hidden, `<= 860px`)* — clean inline `<UiSlider>` + right-aligned tabular `%`.
2. **Section: 音效与插件** *(subtle `0.72rem` muted tracked header)*:
   - Directly exposes installed audio plugins with live status (`人声分离`, `均衡器` — real `.mbplugin` modules loaded via the shared plugin host!) OR single `音效插件` entry when `> 3` plugins are installed. **UX Win**: 2 taps total from video → Equalizer or Vocal Separation!
3. **Section: 唱练与聆听**:
   - `纯听模式` — inline `<UiSwitch>` toggle (instant 1-tap switch without leaving hub!)
   - `字幕与歌词` — meta: `中文` / `AI 中文` / `关闭` / `暂无` `>`
   - `A-B 循环与书签` — meta: `0:05–0:12` / `3 个书签` / `未设置` `>`
   - `定时关闭` — meta: `14:52` / `本曲后停` / `关闭` `>`
4. **Section: 播放与弹幕**:
   - `弹幕设置与发送` — meta: `已开 · 1.4万` / `已关` `>`
   - `播放队列与分 P` — meta: `2P` / `12 首` `>`
   - `画质` — meta: `1080P 高清` `>`
   - `音质` — meta: `Hi-Res` `>`
   - `倍速` — meta: `1.0×` `>`

> **Keyboard Continuity**: `usePlayerShortcuts` keeps `Space`, `←/→`, `A/B/X` active while `loop`, `subtitles`, `sleep`, or `plugins` sidebar is open (pausing only when an `<input>`/`<textarea>` is focused or a `<dialog>` is open).

---

### 2.2 `MiniPlayerBar.vue` — Whisper-Quiet Docked Hairline Bar

Replace the heavy floating shadowed card (`width: min(calc(100% - 5rem), 73rem); bottom: .75rem; box-shadow: 0 6px 24px #00000018; border: 1px solid var(--line)`) with a **calm edge-to-edge docked editorial bar**:

```css
.mini-player-bar {
  position: fixed;
  z-index: 40;
  left: 0;
  right: 0;
  bottom: 0;
  width: 100%;
  background: color-mix(in srgb, var(--surface) 94%, transparent);
  backdrop-filter: blur(14px);
  -webkit-backdrop-filter: blur(14px);
  color: var(--ink);
  border-top: 1px solid var(--line);
  padding-bottom: env(safe-area-inset-bottom, 0px);
}
.mini-progress-track {
  position: absolute;
  top: -1px;
  left: 0;
  right: 0;
  height: 1.5px;
  background: transparent;
}
.mini-progress-fill {
  height: 100%;
  background: var(--ink);
  transition: width 120ms linear;
}
.mini-player-inner {
  max-width: 78rem;
  margin: 0 auto;
  height: 3.75rem;           /* 60px crisp editorial bar */
  padding: 0 2.5rem;         /* aligns flush with AppShell topbar! */
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 1rem;
}
```

- **Content Alignment**: `max-width: 78rem; padding: 0 2.5rem;` aligns the left edge of the mini cover directly with `AppShell` `首页` and the right edge of `×` directly with the Settings gear!
- **Cover**: `3.5rem × 2rem` (`56×32px`, `16:9`, `.2rem` radius, zero border).
- **Typography (ZERO Boxed Pills!)**:
  - Line 1 (`.mini-title`): `0.84rem`, `font-weight: 500`, `color: var(--ink)`, single-line ellipsis.
  - Line 2 (`.mini-sub`): `0.73rem`, `color: var(--muted)`, `tabular-nums`: `{authorName}` + optional subtle inline ` · ⏱ 14:52` (ONLY when Sleep Timer is active) + optional `4px` `#b44137` dot on playback error. **Delete `[P1]`, `[EQ]`, `[A-B]`, and `[2/12]` pills completely.**
- **Controls (Ghost Borderless Icons, `40×40px` Desktop/Pad, `44×44px` Phone)**:
  - **Desktop & Pad (`>= 520px`)**: `Play/Pause` · `Next` · `SleepTimer (Clock)` *(shows subtle dot when active)* · `Queue (ListMusic)` · `Close (X)` — 5 whisper-quiet ghost icons (`border: 0; background: transparent;`, `var(--soft)` hover).
  - **Phone (`< 520px`, `390px` & `320px`)**: `padding: 0 0.75rem`, `height: 3.5rem`, keep `Play/Pause`, `Next`, `Queue`, `Close` (4 icons; on `<= 360px` collapse `Next` into Queue drawer so title ALWAYS retains `>= 140px` readable space!). Opening the `Queue` drawer on Phone shows two clean underline tabs inside the drawer: `播放队列` | `定时关闭` — 100% feature parity with zero bar crowding!
- **Enter/Leave Motion**: Pure vertical slide `translateY(100%) → translateY(0)` over `--motion-duration` (no horizontal `translateX(-50%)` jitter!), instant fade in `prefers-reduced-motion`.
- **AppShell Offset**: `--mini-player-offset: calc(4rem + env(safe-area-inset-bottom, 0px))` across all viewports so scrolled content clears the docked bar cleanly.

---

### 2.3 `VideoDetailView.vue` + `VideoInteractBar.vue` + `WatchQueuePanel.vue` + `RelatedVideosList.vue` + `CommentSection.vue`

#### A. `VideoInteractBar.vue` — Serene Borderless Action Strip (Goodbye 5 Clunky Boxes!)
Look at `ui-reference.png` `04` vs `pad-real-watch-comments.png`:
- **Title**: `1.22rem` (`1.05rem` Phone), `font-weight: 600`, `margin: 1.1rem 0 0.45rem`.
- **Inline Meta Line** (`.meta-strip`): `0.76rem var(--muted)`, `tabular-nums`, separated by quiet `·`:
  `6.1万播放  ·  26弹幕  ·  2026-12-06  ·  BV1kQCMzQEsz`
  - Clicking `BV1kQCMzQEsz` copies the BV号 and swaps the text for `1.5s` to `已复制 BV 号` (no boxed tag, no dedicated `复制 BV 号` chunky button cluttering the action row!).
- **UP Row** (`.up-card`):
  - Left: `2.25rem` circular avatar + UP name (`0.88rem`, `font-weight: 550`), `min-height: 2.5rem`.
  - Right: Single clean `关注` button (solid `primary` when not following; quiet hairline ghost `已关注` when following, `min-height: 2.25rem; padding: 0 .85rem; font-size: .8rem`).
- **Borderless Action Strip** (`.interact-actions`):
  - Single row (`flex-wrap: wrap; gap: 0.25rem 0.5rem; padding: 0.35rem 0 0.85rem; border-bottom: 1px solid var(--line);`).
  - Every action (`赞 1388`, `投币 32`, `三连`, `收藏 410`, `加入队列`) is a **borderless ghost button**:
    ```css
    .interact-btn {
      display: inline-flex;
      align-items: center;
      gap: 0.38rem;
      min-height: 2.5rem;          /* 44px on Phone via media query */
      padding: 0.35rem 0.65rem;
      margin-left: -0.25rem;       /* optical left alignment on first item */
      border: 0;
      border-radius: var(--ui-radius, 0.25rem);
      background: transparent;
      color: var(--muted);
      font-size: 0.82rem;
      font-variant-numeric: tabular-nums;
      transition: background var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing);
    }
    .interact-btn:hover { background: var(--soft); color: var(--ink); }
    .interact-btn.is-active {
      color: var(--ink);
      font-weight: 600;
      background: var(--soft);
    }
    ```
  - **Active Visual Clarity**: Liked / Coined / Favorited switches icon to filled state + bold `--ink` label + whisper `--soft` tint — unmistakable at a glance without screaming solid black bricks across the page!
  - **Added High-Value UX Action**: `+ 队列` (`ListPlus`) sits cleanly right in the strip (addressing `ux-audit-baseline.md` P1-4), replacing the redundant boxed `复制 BV 号` button!

#### B. Resume Banner (`.resume-banner`) — Flat Hairline Strip
- Remove bordered gray box (`border: 1px solid var(--line); background: var(--soft)`).
- Replace with quiet inline row (`padding: 0.5rem 0; border-bottom: 1px solid var(--line); background: transparent;`):
  `上次看到 02:22` (`0.8rem var(--muted) tabular-nums`) + right-aligned underlined ghost button `继续播放` (`color: var(--ink); font-weight: 550; min-height: 2.5rem;`) + ghost `×` (`40×40px`).

#### C. Phone `390px` & `320px` Watch Page 4-Tab Bar — Guaranteed Single Row!
In `phone-watch-controls.png`, the old 3-item `UiSegmented` wrapped onto 2 ugly chunky rows!
In v2, replace with **Borderless Editorial Underline Tabs** (`flex-wrap: nowrap; gap: 0; justify-content: space-between;` on `< 600px`):
- Exact 4 concise labels:
  1. `简介`
  2. `评论` + compact muted count (`评论 3.2k` or `评论 181` via compact formatter `>= 10000 ? 1.2万 : >= 1000 ? 3.2k : n`)
  3. `选集` *(or `队列` if single-part with active queue)*
  4. `字幕` *(with subtle `4px` solid `--ink` dot beside text when CC tracks are available!)*
- **Width Math Proof at `320px`** (`320px - 28px padding = 292px` inner width):
  - `简介` (~36px) + `评论 3.2k` (~72px) + `选集` (~36px) + `字幕•` (~44px) = `~188px` total text width!
  - Remaining `104px` distributes evenly as breathing gaps (`flex: 1` per tab, `min-height: 2.75rem` = `44px` touch target!).
  - **Result**: 100% single-row perfection on `390×844`, `360×800`, AND `320px`, with zero wrap and zero horizontal scroll!

#### D. Watch Desktop Right Column (`.watch-side`) — Borderless Editorial Stack
- **Top Mode Switch** (shown when subtitles are available OR user opens lyrics): Clean borderless underline tabs `播放与推荐` | `歌词字幕` (`margin-bottom: 1rem`).
- **`WatchQueuePanel.vue`** (matching `ui-reference.png` `04`!):
  - **DELETE** the outer `1px` box & gray background wrapper (`border: 0; background: transparent; padding: 0;`)!
  - Header: quiet `分 P 列表` (`0.88rem font-weight: 550`) + muted `共 2 P` on right (or underline tabs `分 P (2)` | `播放队列 (8)` when both exist).
  - Rows: Pure flat hairline rows (`border-bottom: 1px solid var(--line); min-height: 2.75rem; padding: 0.45rem 0.4rem;`), tabular index (`1`, `2` in `var(--muted)`), title (`0.83rem`), right-aligned tabular duration (`08:17`). Active row uses `var(--soft)` fill + `2px solid var(--ink)` left edge + `font-weight: 600`.
- **`RelatedVideosList.vue`**:
  - Clean section header `相关推荐` + quiet `自动连播` `<UiSwitch>` separated by bottom hairline.
  - Compact horizontal rows (`7.75rem` 16:9 thumb + 2-line title + single muted `作者 · 167.7万播放` line), subtle `var(--soft)` hover fill with `.25rem` radius, generous `0.65rem` row spacing.

#### E. `CommentSection.vue` & `CommentItem.vue` — Editorial Thread Polish
- **Header**: `评论` (`0.95rem font-weight: 600`) + muted `181` (`tabular-nums`) on left; **borderless underline toggle** `按热度` / `按时间` (`gap: 1rem`, no gray segmented brick!) on right.
- **Composer**: Replace heavy bordered box textarea with **clean bottom-hairline composer**:
  - At rest: `border: 0; border-bottom: 1px solid var(--line); border-radius: 0; background: transparent; padding: 0.65rem 0;` placeholder `发一条友善的评论...`.
  - On focus: `border-bottom-color: var(--ink);` smooth hairline emphasis + reveals quiet right-aligned toolbar (`Smile` ghost icon + solid `发送` button). Zero outer box clutter!
- **Comment Rows**: Separated by crisp `1px solid var(--line)` hairlines (`padding: 1rem 0`).
  - Header: Author name (`0.84rem font-weight: 550`) + optional quiet `UP` micro-label (`font-size: 0.68rem; font-weight: 600; color: var(--ink); background: var(--soft); padding: 0.05rem 0.3rem; border-radius: 0.2rem;`) + optional muted `置顶` text. **Delete `[LV6]` boxes.**
  - Timestamp jump chips (`01:24`): quiet underlined tabular link (`color: var(--ink); text-decoration: underline; text-decoration-color: var(--line);`) instead of boxed gray pills — hover darkens underline to `var(--ink)`.
  - Action row (`赞 42  ·  回复`): `min-height: 2.25rem` (`2.5rem` on touch), quiet muted ghost controls (`40px` touch target!).
  - Sub-replies container: Instead of a bordered gray box, use an **editorial left hairline indent** (`margin-left: 0.25rem; padding-left: 0.85rem; border-left: 1px solid var(--line); background: transparent;`). Clean, airy, unmistakable threading!

---

### 2.4 `HomePageView.vue` & `VideoTile.vue` — Pure Gallery Breathing Room

Look at `ui-reference.png` `03` / `06` vs `pad-real-device-home.png`:
- **Toolbar (`.home-toolbar`)**:
  - Replace chunky `UiSegmented` box with **Borderless Editorial Underline Tabs** (`推荐`, `热门`, `音乐`, `翻唱`, `演奏`, `现场`) sharing a single crisp bottom `1px solid var(--line)` hairline across the full toolbar width!
  - Right side: quiet **borderless ghost button** `换一换` (`border: 0; background: transparent; color: var(--muted); min-height: 2.5rem; padding: 0.4rem 0.5rem;`), hover turns `var(--ink)` + `var(--soft)` fill. Spinning icon during refresh.
  - Persist last selected category in local state/settings so music lovers reopen directly on `音乐` or `现场`.
- **`VideoTile.vue` (Gallery Craft)**:
  - Cover: Pure `16:9` borderless `.25rem` rounded image, subtle duration stamp (`rgba(0,0,0,.68)`, `0.68rem tabular-nums`) in bottom-right corner. Zero border around image.
  - Caption (`padding-top: 0.6rem; display: grid; gap: 0.25rem;`):
    - **Title**: 2-line clamp, `0.875rem`, `font-weight: 500`, `line-height: 1.45`, `color: var(--ink)`.
    - **Single Quiet Meta Line**: `{authorName} · {playCountLabel}` (`0.75rem`, `color: var(--muted)`, `tabular-nums`, single-line ellipsis).
      - **Removed**: redundant danmaku count clutter & boxed `[1万点赞]` `.rcmd-pill` brick!
      - Author button keeps accessible `min-height: 2rem` (`2.5rem` tap padding with negative vertical margin on touch) without shifting visual alignment.
  - **Grid Rhythm**: `grid-template-columns: repeat(auto-fill, minmax(15.25rem, 1fr)); gap: 2rem 1.35rem;` Desktop/Pad; `1fr` horizontal thumb-left list (`7.75rem` thumb, matching `ui-reference.png` `03` narrow view!) on Phone `<= 600px`!

---

### 2.5 `FavoritesPageView.vue` + `CloudFavoritesView.vue` + `FavoritePickerDialog.vue`

- **Top Mode Switch (`favorites/index.vue`)**:
  - Replace giant black/gray `UiSegmented` brick with **Borderless Editorial Underline Tabs**: `本地收藏` | `B 站收藏夹` (`margin-bottom: 1.5rem`).
- **Local Favorites (`FavoritesPageView.vue`, faithful to `ui-reference.png` `06`)**:
  - Toolbar: Clean borderless `<UiSelect>` folder breadcrumb (`我的收藏 v`) on left; right side: quiet `播放全部` (subtle solid `primary` `min-height: 2.25rem; font-size: .8rem;`), borderless ghost `加入队列`, `···` folder menu, and `+` icon button.
  - Child folder navigation: Clean horizontal borderless text links with folder icon + `1px` hairline below (instead of chunky bordered buttons).
- **Cloud Favorites (`CloudFavoritesView.vue`)**:
  - **Two-Pane Desktop/Pad (`>= 900px`)**: `16.5rem` left rail separated by a single `1px solid var(--line)` right hairline (`padding-right: 1.25rem`).
  - **Folder Rail Items (ZERO Boxed Cards!)**:
    - Remove `border: 1px solid var(--line);` from `.folder-item`!
    - Flat borderless rows (`min-height: 3.5rem; padding: 0.5rem 0.65rem; border-radius: .25rem; background: transparent;`), hover uses `var(--soft)`.
    - Active folder uses `background: var(--soft)` + `2px solid var(--ink)` left editorial edge + `font-weight: 600` title.
    - Meta line: `51 个视频` + subtle `12px` `<Lock />` icon inline (delete `[🔒 私密]` bordered box!).
  - **Detail Header**: Folder title (`1.05rem font-weight: 600`) + `共 509 个视频` on left; right actions: quiet `播放全部` (`primary`), borderless ghost `加入队列`, borderless ghost `导入到本地`, ghost `RefreshCw` icon — zero 3-box heavy toolbar!
  - **Invalid Video Tile**: Calm `16:9` `--soft` placeholder with centered muted text `已失效` (no nested inner box!) + muted title below.
- **`FavoritePickerDialog.vue`**:
  - Clean modal (`ModalDialog`), section headings (`本地收藏夹` / `B 站云端收藏夹`) separated by `1px solid var(--line)`, flat `44px` rows with `--soft` hover, right-aligned muted count + `12px` lock icon, hairline footer with `取消` + `完成`.

---

### 2.6 `SearchPageView.vue` + `SearchUserCard.vue` + `HistoryPageView.vue` + `SpacePageView.vue`

#### A. `SearchPageView.vue` (Restoring Iconic `ui-reference.png` `02 / 03`)
- **Search Input**: Pure bottom-hairline field (`border: 0; border-bottom: 1px solid var(--line); border-radius: 0; background: transparent; padding: 0.65rem 0;`), focuses to `border-bottom-color: var(--ink)`. Generous centered vertical poise in idle state (`clamp(2.5rem, 12vh, 6rem)`).
- **Search History (ZERO Split-Bordered Chip Bricks!)**:
  - Quiet horizontal wrap (`gap: 0.35rem 1rem`): each history item is a **borderless inline text button** (`color: var(--ink); font-size: 0.84rem; min-height: 2.5rem; padding: 0.25rem 0;`) with a subtle `×` icon (`opacity: 0` on desktop until item hover/focus, `opacity: 0.55` on touch devices, `min-width: 2.25rem; min-height: 2.5rem;`).
- **Hot Search (ZERO 8-Box Grid!)**:
  - Clean 2-column editorial list (`grid-template-columns: repeat(2, minmax(0, 1fr)); column-gap: 2.5rem;`, `1fr` on `< 600px`):
  - Each item is a **borderless hairline row** (`border-bottom: 1px solid var(--line); min-height: 2.75rem; padding: 0.45rem 0.25rem; background: transparent;`), hover uses `var(--soft)`.
  - Rank `1–3` in `font-weight: 600; color: var(--ink); tabular-nums;`; rank `4–10` in `var(--muted)`.
- **Search Results Toolbar**:
  - **Borderless Editorial Underline Tabs**: `视频` | `UP 主` (replaces gray segmented brick!).
  - **Filter Bar** (Video tab): Quiet single-line horizontal links (`排序` / `时长` / `分区`), inactive `var(--muted)`, active `color: var(--ink); font-weight: 600; text-decoration: underline; text-underline-offset: 0.35em;` — ZERO heavy solid black filter bricks!

#### B. `SearchUserCard.vue` — Borderless Editorial Directory Rows
- **Remove card border & box** (`border: 0; border-bottom: 1px solid var(--line); border-radius: 0; padding: 1rem 0.25rem; background: transparent;`).
- Desktop/Pad: 2-column grid with `column-gap: 2.5rem`; Phone: single column.
- Content:
  - Avatar (`2.75rem`, `border: 1px solid var(--line)`).
  - Row 1: Name (`0.9rem font-weight: 600`) + optional quiet `· 直播中` with `5px` `--ink` circle dot (**delete `[LV6]` box and black `[直播中]` brick!**).
  - Row 2: Bio / official desc (1-line ellipsis, `0.78rem var(--muted)`).
  - Row 3: `257.1万粉丝 · 459 视频` (`0.74rem var(--muted) tabular-nums`).
- **Phone `390px` Layout Fix**: Keep 3-column grid `2.75rem minmax(0, 1fr) auto` even on `390px`! Compact `关注` / `已关注` button (`min-width: 4.5rem; padding: 0.3rem 0.65rem; min-height: 2.5rem;`) stays cleanly right-aligned with the avatar & name — eliminating the huge awkward whitespace gap visible in `phone-miniplayer-search-up.png`!

#### C. `HistoryPageView.vue` — Crisp Density & High-Contrast Progress
- **Header**: Title `观看历史` + muted count `4 条` on left; right side: **bottom-hairline filter input** (`border: 0; border-bottom: 1px solid var(--line);`) + **borderless ghost `清空历史`** button (`color: var(--muted);`, hover turns `#b44137`!).
- **Card Grid**: Tighten minimum card width to `minmax(13.5rem, 1fr)` (Desktop/Pad shows crisp 4–5 columns, reducing right-side dead void when `今天` has only 2 videos while still showing `昨天` above the fold!).
- **High-Contrast Cover Progress**: `height: 3px; background: rgba(0,0,0,.55);` with fill `background: #ffffff;` (clear legibility over both bright and dark covers!).
- **Metadata**: Replace boxed `[看到 02:22]` pill with quiet inline `看到 02:22 · 18:41` (`0.72rem var(--muted) tabular-nums`).
- **Delete Affordance**: Touch-visible `40×40px` (`44×44px` Phone) ghost overlay icon (`opacity: 0.82` on touch, hover-reveal on pointer) using `background: color-mix(in srgb, var(--surface) 90%, transparent)`.

#### D. `SpacePageView.vue` — Pure Borderless Profile Header
- **Remove giant outer bordered `.profile-card` rectangle!**
- Header sits directly on pure `var(--surface)` with optional whisper-subtle top banner (`max-height: 5.5rem; opacity: 0.35; grayscale(1);` faded smoothly into `var(--surface)`), followed by a single `1px solid var(--line)` bottom hairline.
- Delete `[LV6]` boxed pill.
- Stats row (`粉丝 257.1万  ·  关注 86  ·  投稿 459  ·  获赞 1842.0万`) rendered as quiet tabular typographic pairs.
- Video controls bar: **Borderless Editorial Underline Tabs** (`最新发布 / 最多播放 / 最多收藏`) + **bottom-hairline** `搜索 TA 的投稿` input (matching SearchPage!).
- **De-duplicate Card Author**: Inside `SpacePageView`, pass a `hideAuthor` prop (or replace author slot) on `VideoTile` so cards show `{publishDate} · {playCountLabel}` instead of repeating the same UP主 own name 20 times!

---

## 3. Sprint 3 New Features — Editorial & Plugin-First UX/UI Specs

### 3.1 `AudioFocusStage.vue` — Calm Editorial Pure-Audio Stage (Zero Visualizer Bloat!)

**Philosophy**: No gimmicky neon equalizers, no flashy disco bars, no 60fps canvas CPU/GPU churn in core! When a user taps **纯听**, video decoding pauses via Sprint 2 `player.visibility(false)` (0 video frames decoded, 0ms audio dropout, Vocal Separation & Equalizer plugins stay 100% live!) and the stage settles into a **museum-grade monochrome listening cover + centered active lyric sheet**.

#### Layout & Visual Specification
- **Container**: `position: absolute; inset: 0; z-index: 1; background: #0e0e0e; color: #f5f5f5; overflow: hidden;` (exact `.media-entry` dimensions — **0.0px layout shift** on toggle!).
- **Static Dimmed Backdrop Aura** *(zero per-frame JS animation!)*:
  ```css
  .focus-backdrop {
    position: absolute;
    inset: -12%;
    background-size: cover;
    background-position: center;
    filter: blur(44px) saturate(0.12) brightness(0.24);
    opacity: 0.85;
    transform: scale(1.08);
    pointer-events: none;
  }
  ```
  - In `prefers-reduced-motion: reduce` or when no poster exists: falls back cleanly to solid `#101010` matte charcoal.
- **Foreground Focal Composition** (`display: grid; justify-items: center; align-content: center; gap: 1rem; padding: 3.5rem 1.5rem 5rem;`):
  1. **Album Cover Card**:
     - Fullscreen Desktop/Pad: `width: min(18rem, 46vw); aspect-ratio: 16/9; border-radius: .25rem; border: 1px solid rgba(255,255,255,.14);` (preserves Bilibili 16:9 artwork with zero cropping!).
     - Embedded Watch Page (`@container player (max-height: 460px)`): `width: min(11.5rem, 36vw);` so cover + title + lyric never crowd controls.
     - Phone Embedded (`@container player (max-width: 520px)`): compact horizontal lockup (`5.5rem` cover left + title/author right) + centered active lyric below so everything fits effortlessly inside `390×219px`!
  2. **Track Typography**:
     - Title: `0.95rem` (`1.1rem` Fullscreen), `font-weight: 550`, `#f5f5f5`, 1–2 line clamp, `max-width: 34rem`.
     - Sub-line (`.focus-sub`): `0.76rem`, `rgba(255,255,255,.62)`, dot-separated:
       `{authorName}` + *(when playing)* ` · 纯听模式` + *(when active)* ` · 定时 14:52` + *(when active)* ` · A-B 循环` — **zero boxed badges!**
  3. **Centered Active CC Lyric Line** (shown when CC subtitles are loaded & enabled):
     - Positioned below the meta (`max-width: min(36rem, 88%); text-align: center; min-height: 2.6rem;`).
     - Active cue: `1.05rem` (`1.2rem` Fullscreen, `0.86rem` Phone embedded), `font-weight: 500`, `color: #ffffff`, `line-height: 1.5`, smooth `opacity` fade over `var(--motion-duration)` (instant swap in `prefers-reduced-motion`).
     - When `audioFocusMode === true`, `<SubtitleOverlay />` is hidden so lyrics never render twice!
  4. **Zero-Idle Performance**: **0 `requestAnimationFrame` loops**, **0 Canvas allocations**, **0 video frames decoded** (`player.visibility(false)`). Pure CSS static composition — guaranteed `rAF p99 <= 16.7ms` even on low-end Android tablets!

#### End-to-End UX Journey
1. User taps `纯听` icon in `PlayerView` top bar (or switches `纯听模式` in `···` drawer, or triggers `切换纯听模式` in `Ctrl/Cmd+K`).
2. `player.visibility(false)` pauses video decode immediately (**0ms audio gap**); `AudioFocusStage` crossfades in (`150ms`).
3. User leaves Watch Page → `MiniPlayerBar` continues playing audio cleanly; returning restores `AudioFocusStage`.
4. User taps `纯听` again → `player.visibility(true)` resumes video frames seamlessly at current playback clock (**0ms audio gap**).

---

### 3.2 `SubtitleOverlay.vue` & `SubtitleLyricsPanel.vue` — Precision Sing-Along Practice

#### A. `SubtitleOverlay.vue` (Video Caption Layer)
- **Visual Craft**:
  - `background: rgba(12, 12, 12, 0.74); color: #ffffff; border: 1px solid rgba(255, 255, 255, 0.14); border-radius: 0.25rem; padding: 0.35rem 0.75rem;`
  - Contrast ratio `> 12:1` (exceeds `7:1` gate).
  - Font: `clamp(0.82rem, 1.8cqi, 1.05rem); line-height: 1.45; text-align: center; max-width: min(86%, 40rem);` 2-line clamp (`-webkit-line-clamp: 2`).
  - `pointer-events: none;` (never blocks stage tap-to-pause or double-tap fullscreen!).
- **Exact Control-Bar & Danmaku Composer Avoidance (`>= 12px` Hard Gate)**:
  - Anchored at `bottom: 1.1rem; left: 50%; transform: translate(-50%, var(--sub-lift, 0px)); transition: transform var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);`
  - Three explicit `--sub-lift` states driven by `PlayerView` layout state:
    1. Controls hidden (`!showControls`): `--sub-lift: 0px` (`bottom: 1.1rem`).
    2. Controls visible, compact (`showControls && !composerInlineVisible`): `--sub-lift: calc(-1 * var(--controls-safe-height, 5.5rem))` → guarantees `>= 14px` clear gap above `.timeline` top edge!
    3. Controls visible + Wide inline `DanmakuComposer` (`showControls && composerInlineVisible`): `--sub-lift: calc(-1 * var(--controls-composer-safe-height, 8.25rem))` → guarantees `>= 14px` clear gap above `DanmakuComposer.is-inline`!
  - In `prefers-reduced-motion: reduce`: `transition: none;` (snaps cleanly without vertical glide).
  - Automatically unmounted/hidden (`v-if="!audioFocusMode && activeCueText"`) when Pure Audio stage is active.

#### B. `SubtitleLyricsPanel.vue` (Shared Watch Page & Player Sidebar Component)
- **Header (Flat Hairline Bar)**:
  - Left: Compact borderless `<UiSelect>` track picker (`中文`, `AI 中文`, `English`, `关闭`) — AI tracks append a subtle muted text tag `AI` (no loud colored badge).
  - Right: Subtle cue progress indicator (e.g. `12 / 64` in `0.72rem var(--muted) tabular-nums`) when cues are loaded.
- **Scrollable Cue List (`.lyrics-list`)**:
  - Clean vertical flow (`overflow-y: auto; overscroll-behavior: contain; position: relative;`).
  - **Each Cue Row (`.lyric-row`)**:
    - 2-column grid: `grid-template-columns: minmax(0, 1fr) auto; align-items: center; gap: 0.5rem;`
    - Borderless bottom rhythm (`padding: 0.55rem 0.5rem 0.55rem 0.75rem; border-left: 2px solid transparent; border-radius: 0 .25rem .25rem 0;`).
    - **Active Cue (`.is-active`)**: `border-left-color: var(--ink); background: var(--soft); color: var(--ink); font-weight: 600;` (in Player dark sidebar, inherits `--ink: #f5f5f5; --soft: rgba(255,255,255,.09);` automatically!).
    - **Looping Cue (`.is-looping`)**: Crisp `border-left-color: var(--ink)` + inline subtle `循环中` micro-label (`0.7rem`, `font-weight: 550`) + filled/active `Repeat` icon (`opacity: 1`).
    - **Left Main Click Target**: Clicking anywhere on the lyric text (`min-height: 2.5rem`) immediately seeks to `cue.fromMs` (`<= 50ms` visual highlight feedback).
    - **Right `循环此句` Button (`@click.stop`)**:
      - `min-width: 2.5rem; min-height: 2.5rem;` (`2.75rem × 2.75rem` on Phone/coarse pointer!), borderless ghost button (`border: 0; background: transparent;`).
      - **Anti-Clutter Progressive Disclosure (Crucial for `390px`!)**:
        - Desktop hover pointer (`@media (hover: hover)`): rests at `opacity: 0` on inactive lines; fades to `opacity: 0.75` on row `:hover`, `:focus-visible`, or `.is-active` line; `opacity: 1` when `.is-looping`.
        - Touch devices (`@media (hover: none), (pointer: coarse)`): rests whisper-quiet at `opacity: 0.35` on inactive lines, `0.85` on `.is-active`, `1.0` on `.is-looping` — always 1-tap discoverable without turning every row into visual noise!
      - **Toggle Semantics**: 1st tap sets `[max(0, fromMs - 200), min(durationMs, max(toMs + 200, startMs + 600))]`, seeks & plays, shows HUD `已循环此句（01:12 – 01:16）`. 2nd tap on the same cue clears loop immediately. Tapping a different cue switches seamlessly!
- **Manual-Scroll Respect (`4s` Pause + `回到当前句`)**:
  - User wheel/touch scroll sets `manualScrollUntil = Date.now() + 4000`, immediately stopping auto-centering.
  - Floating bottom-right hairline pill `回到当前句` (`background: var(--surface); color: var(--ink); border: 1px solid var(--line); min-height: 2.25rem; padding: 0 .75rem; font-size: .76rem;`) fades in; tapping smoothly centers active cue and resumes auto-follow.
- **Crystal-Clear Edge States**:
  1. **Loading**: 6 editorial skeleton lines matching exact row heights (`<UiSkeleton />`, zero jump).
  2. **`needLogin === true && tracks.length === 0`** (Guest viewing Bilibili video with login-gated CC/AI subtitles):
     - Calm centered block (`padding: 2.5rem 1rem; text-align: center;`):
     - Copy: `该视频的官方或 AI 字幕需登录 B 站账号后获取` (`0.84rem var(--muted)`).
     - CTA: crisp `去登录` (`UiButton primary`, `min-height: 2.5rem`).
  3. **`needLogin === false && tracks.length === 0`** (No subtitles):
     - Calm single line: `当前视频暂无字幕` (`0.84rem var(--muted)`).
  4. **Fetch Error**:
     - Error copy (`字幕加载失败，请稍后重试`) + `重试` button (`min-height: 2.5rem`), never interrupts video playback.

---

### 3.3 `SleepTimerPanel.vue` & Countdown UX — Effortless 2-Tap Bedtime Flow

- **Panel Layout (Matches `ui-reference.png` `07/08` Flat Hairline Options!)**:
  - Instead of a boxed 3×2 button grid, render a **clean flat hairline option list** (`min-height: 3.1rem; border-bottom: 1px solid var(--line);`):
    1. `关闭`
    2. `15 分钟`
    3. `30 分钟`
    4. `45 分钟`
    5. `60 分钟`
    6. `播完当前视频停止`
  - Selected row displays `font-weight: 600; color: var(--ink);` + crisp right-aligned `<Check />` icon (`1rem`).
  - **Active Countdown Header** (shown above list ONLY when active):
    - Clean hairline status row (`padding: 0.5rem 0 0.85rem; border-bottom: 1px solid var(--line);`):
      - Normal countdown: `将在 14:52 后渐弱暂停` (`0.84rem var(--ink) tabular-nums`) + right-aligned ghost `取消` button (`min-height: 2.5rem`).
      - End-of-track mode: `当前视频播完后自动停止` + ghost `取消`.
      - **Final 5-Second Fade Window (`fading === true`)**: `音量渐弱中，即将暂停…` (`0.84rem var(--ink)`) + crisp `取消定时` button (1 tap aborts fade & restores `savedVolume` immediately!).
- **Dual Entry Continuity**:
  - `PlayerView`: `···` drawer → `定时关闭` (2 taps); when active, `⏱ 14:52` capsule in top bar → 1 tap straight to `SleepTimerPanel`.
  - `MiniPlayerBar`: Desktop/Pad `Clock` ghost icon → 1 tap opens `SleepTimerPanel` popover/drawer; Phone → `Queue` drawer → `定时关闭` tab; active countdown shows inline `· ⏱ 14:52` in subtitle across all routes!

---

### 3.4 `LoopPanel.vue` + Saved Practice Bookmarks UX — Editorial Hairline Refactor

Upgrade `LoopPanel.vue` from boxed buttons to serene hairline precision:
1. **A / B Point Rows** (flat hairline rows, `border-bottom: 1px solid var(--line)`):
   - `A 点` (`0.76rem var(--muted)`) + `01:12.0` (`0.95rem var(--ink) tabular-nums`) on left; right side: ghost borderless `-0.5s`, `+0.5s`, and `设当前` (`min-height: 2.5rem`, `var(--soft)` hover).
   - `B 点` + `01:48.5` + ghost `-0.5s`, `+0.5s`, `设当前`.
   - When active: single quiet inline action `清除循环 (X)` (`text-button`, `min-height: 2.5rem`) + `已循环 4 次` tabular meta.
2. **练唱倍速** (borderless inline editorial selector):
   - Single row `0.5×  0.75×  0.85×  1.0×  1.25×  1.5×` — borderless buttons (`min-height: 2.5rem; flex: 1;`), active speed has `color: var(--ink); font-weight: 600;` + `1.5px` bottom underline (zero 6-box grid!).
3. **练唱书签 (SQLite Persisted per `videoId + partId`)**:
   - Separated by `1px solid var(--line)` top hairline + section header `练唱书签` (`0.78rem var(--muted)`) + count (`3/50`).
   - **Fast 1-Tap Save Row** (shown when valid `loopA < loopB`):
     - Clean bottom-hairline input (`placeholder="片段名，如 副歌（留空自动命名）"`, `maxlength="40"`, Enter submits) + compact solid `保存` button (`min-height: 2.5rem`, loading spinner while saving).
     - Leaving input blank auto-names `片段 MM:SS–MM:SS` — 1 tap from A-B loop to saved bookmark!
   - When A-B is not yet set: single calm muted hint line `设定 A-B 区间后可保存常用练唱片段`.
   - **Saved Bookmarks List** (sorted ascending by `startMs`):
     - Flat hairline rows (`min-height: 3rem; border-bottom: 1px solid var(--line); border-left: 2px solid transparent;`).
     - Active bookmark (matching current `[loopA, loopB]` within `<= 100ms`): `border-left-color: var(--ink); background: var(--soft);`.
     - Content: Left button activates + clamps + seeks + plays (`label` in `0.84rem font-weight: 500` + `01:12.0 – 01:48.5` in `0.72rem var(--muted) tabular-nums`); right ghost delete button (`Trash2`, `40×40px`, `@click.stop`, optimistic delete with error rollback).
   - Empty list state: omit redundant empty box — the save row or hint above is already calm and self-explanatory.

---

### 3.5 `CommandPalette.vue` (`Ctrl/Cmd + K`) — Keyboard-First Editorial Spotlight

- **Container**: Built on existing `<ModalDialog>` (native `<dialog>` top layer for automatic `Esc`, backdrop dismiss, and exact focus restoration via `MutationObserver`).
  - Custom class `.command-dialog`: `width: min(34rem, calc(100% - 2rem)); max-height: min(32rem, 78dvh); padding: 0; overflow: hidden;` (hides redundant `<h2>` header bar so the search field IS the top bar!).
- **Top Search Bar**:
  - `display: flex; align-items: center; gap: 0.65rem; padding: 0.85rem 1.15rem; border-bottom: 1px solid var(--line);`
  - Left `<Search />` (`1rem var(--muted)`), borderless autofocus `<input>` (`font-size: 0.92rem; placeholder="跳转页面、搜索视频或控制播放…"`), right subtle `Esc` text hint (`0.72rem var(--muted)`).
- **Command List (`max-height: 24rem; overflow-y: auto; padding: 0.4rem 0;`)**:
  - Subtle group labels (`页面` / `搜索` / `外观` / `播放与唱练` — `0.72rem var(--muted); padding: 0.55rem 1.15rem 0.25rem;`).
  - Flat command rows (`min-height: 2.75rem; padding: 0.45rem 1.15rem; border-left: 2px solid transparent;`):
    - Left icon (`1rem var(--muted)`) + command title (`0.86rem var(--ink)`) + right-aligned current status or hint (`当前` / `Ctrl+K` / `Space` in `0.74rem var(--muted)`).
    - Keyboard-highlighted item (`.is-selected`): `background: var(--soft); border-left-color: var(--ink);`.
  - **Live Query Dispatch**: When query is non-empty, top group dynamically shows:
    - `搜索视频：「{query}」` → `/search?q={query}&tab=video`
    - `搜索 UP 主：「{query}」` → `/search?q={query}&tab=user`
  - **Dynamic Playback Group** (shown only when `player.session` exists):
    - `播放 / 暂停`, `下一首`, `切换纯听模式`, `开关弹幕`, `开关 CC 字幕`, `定时关闭（15分 / 30分 / 60分 / 播完当前 / 关闭）`, `打开音效插件` *(delegates cleanly to plugins — no hardcoded EQ presets in core command palette!)*.
  - **Keyboard Isolation**: Sets `playerStore.commandPaletteOpen = true` while open; `usePlayerShortcuts` stays 100% paused; `↑`/`↓` wraps smoothly with `scrollIntoView({ block: 'nearest' })`; `Enter` executes & closes; `Esc` closes & restores focus to exact triggering element.
  - **Mobile Zero Clutter**: Keyboard-only trigger; **ZERO** added button in `AppShell` topbar.

---

### 3.6 `plugins/equalizer/panel.html` (`org.miaobb.equalizer` — `均衡器与声场`) — First-Party Plugin UI

Aligned 1:1 with `docs/sprints/plugin-equalizer-spec.md`, `plugins/separation/panel.html`, and `ui-reference.png` `08`, built 100% with `@miaomusic/ui` shared elements (`<m-switch>`, `<m-select>`, `<m-slider>`, `<m-accordion>`) and ZERO `box-sizing` overrides:

```html
<!-- Canonical Editorial Plugin Panel Structure (plugins/equalizer/panel.html) -->
<section id="playback" hidden>
  <p class="intro">调整当前播放的频段、低音与立体声声场。</p>

  <!-- Primary Power Toggle (flat .ui-setting-row hairline) -->
  <label class="ui-setting-row">
    <span>启用均衡器</span>
    <m-switch id="enabled" aria-label="启用均衡器"></m-switch>
  </label>

  <!-- Preset Picker (clean flat .ui-setting-row + borderless <m-select>, matching separation model picker!) -->
  <label class="ui-setting-row">
    <span>音效预设</span>
    <m-select id="preset" aria-label="音效预设"></m-select>
  </label>
  <!-- 8 Presets (1:1 with dsp.js): 原声 (flat) / 人声 (vocal) / 现场 (live) / 流行 (pop) / 摇滚 (rock) / 重低音 (bass) / 电音 (edm) / 自定义 (custom) -->

  <!-- 2 Macro Tone Sliders (exact .slider grid from plugins/separation/panel.html; maps to slots 10 & 11) -->
  <label class="slider" for="bass">
    <span>低音增强</span><output id="bass-value">0%</output>
    <m-slider id="bass" min="0" max="100" step="1" value="0" aria-label="低音增强"></m-slider>
  </label>
  <label class="slider" for="stereo">
    <span>立体声场</span><output id="stereo-value">100%</output>
    <m-slider id="stereo" min="0" max="200" step="5" value="100" aria-label="立体声场"></m-slider>
  </label>

  <!-- Progressive Disclosure: 10-Band EQ collapsed by default! (slots 0..9) -->
  <m-accordion label="十段均衡器">
    <div class="band-list">
      <!-- 10 crisp hairline rows: 31 Hz, 62 Hz, 125 Hz, 250 Hz, 500 Hz, 1 kHz, 2 kHz, 4 kHz, 8 kHz, 16 kHz -->
      <!-- Each row: label (3.5rem tabular) + <m-slider min="-12" max="12" step="0.5"> + output (3.8rem tabular e.g. +2.0 dB) -->
    </div>
  </m-accordion>

  <!-- Quiet bottom reset row -->
  <div class="panel-footer">
    <button class="ui-button text-button" id="reset" type="button">恢复默认</button>
  </div>
</section>
```

- **Why this feels 10× cleaner than the old `EqPanel.vue`**:
  - Opens to just **4 serene primary controls** (power switch, preset dropdown, `低音增强` + `立体声场` sliders, collapsed `十段均衡器` accordion) — zero 7-box preset grid, zero wall of 13 sliders on first glance!
  - Uses the **exact** same visual tokens and `.ui-setting-row` / `.slider` rhythm as `plugins/separation/panel.html` (`ui-reference.png` `08`), automatically adapting to dark translucent Player Sidebar AND Light/Dark Plugin Settings page!

---

## 4. Implementation Blueprint & File-Level Action Checklist

| Component / File | Key v2 Changes |
| :--- | :--- |
| `packages/ui/src/tokens.css` & `App.vue` | Tighten `--muted` (`#6e6e6e` Light / `#9a9a9a` Dark) for WCAG AA `>= 4.5:1`; adjust `--mini-player-offset` to docked bar height; remove hardcoded `audioEffects` prop from `MiniPlayerBar`. |
| `apps/web/src/pages/player/components/PlayerView.vue` | Delete `studio-eq-btn` & `EqPanel`; adopt monochrome timeline fill; prune bottom bar to 4–8 serene controls (`ui-reference.png` `05`); hide `?` on touch phones; add top `纯听` + conditional `⏱` & `A-B` pills; reorganize `···` hub into 3 hairline groups (`音效与插件`, `唱练与聆听`, `播放与弹幕`). |
| `apps/web/src/components/media/MiniPlayerBar.vue` | Edge-to-edge docked hairline bar (`border-top: 1px solid var(--line)`, flush `1.5px` progress hairline, zero drop-shadow box); delete `[P1] [EQ] [A-B]` pills; add `SleepTimer` entry (`Clock` icon on `>= 520px`, drawer tab on Phone). |
| `apps/web/src/pages/home/components/HomePageView.vue` & `VideoTile.vue` | Borderless editorial underline category tabs + ghost `换一换`; remove `[1万点赞]` box and danmaku clutter from `VideoTile`; crisp 2-line title + `作者 · 播放量`. |
| `apps/web/src/pages/video-detail/components/VideoDetailView.vue`, `VideoInteractBar.vue`, `WatchQueuePanel.vue`, `RelatedVideosList.vue` | Borderless `VideoInteractBar` ghost strip + `+ 队列` + click-to-copy inline BV; flat hairline resume strip; guaranteed single-row 4-tab Phone bar (`简介 / 评论 / 选集 / 字幕`); borderless right-column `分P/队列/相关/歌词`. |
| `apps/web/src/components/comments/CommentSection.vue` & `CommentItem.vue` | Borderless `按热度 / 按时间` underline tabs; bottom-hairline composer; flat hairline comment rows; remove `[LV6]` boxes; subtle `UP`/`置顶` micro-text; left-hairline sub-reply thread. |
| `apps/web/src/pages/favorites/index.vue`, `FavoritesPageView.vue`, `CloudFavoritesView.vue`, `FavoritePickerDialog.vue` | Borderless `本地收藏 / B 站收藏夹` underline tabs; borderless folder rail with `2px` active indicator; inline `12px` lock icon (no `[🔒 私密]` box); ghost secondary header actions. |
| `apps/web/src/pages/search/components/SearchPageView.vue` & `SearchUserCard.vue` | Bottom-hairline search input (`ui-reference.png` `02/03`); borderless history keywords; 2-column hairline hot-search list (no boxes); borderless `视频 / UP 主` tabs & underline filters; hairline UP rows with aligned right `关注` on `390px` (no `[LV6]` or black `[直播中]` brick). |
| `apps/web/src/pages/history/components/HistoryPageView.vue` | Bottom-hairline filter + ghost `清空历史`; tighter `13.5rem` grid; high-contrast `3px` cover progress; inline `看到 02:22 · 18:41` text (no pill). |
| `apps/web/src/pages/space/components/SpacePageView.vue` | Borderless profile header + bottom hairline (no outer card box); remove `[LV6]`; underline sort tabs + bottom-hairline search; hide duplicate card author name. |
| `AudioFocusStage.vue`, `SubtitleOverlay.vue`, `SubtitleLyricsPanel.vue`, `SleepTimerPanel.vue`, `LoopPanel.vue`, `CommandPalette.vue` | Build Sprint 3 features natively in v2 editorial hairline language: zero-rAF calm `AudioFocusStage`, `>= 12px` avoiding `SubtitleOverlay`, hover/touch-balanced `SubtitleLyricsPanel`, flat hairline `SleepTimerPanel` & `LoopPanel` bookmarks, chromeless `CommandPalette`. |
| `plugins/equalizer/panel.html` *(new `.mbplugin`)* | Pure `@miaomusic/ui` editorial Equalizer panel matching `plugins/separation/panel.html` & `ui-reference.png` `08` (collapsed 10-band accordion by default). |

---

## 5. Measurable UXO Acceptance Criteria (Pre-Dev Gate & Post-Build Verification)

Every item below is directly verifiable by `studio-uxo` and QA across **Desktop (`1440×900`, `1280×800`)**, **Xiaomi Pad 5 Pro (`1138×710`, `710×1138`)**, and **Phone (`390×844`, `360×800`, `320px`)** in **BOTH Light (`A · 纯白`) and Dark themes**:

1. **Zero Boxitis Audit**: Zero outer `1px` card borders on `Search` hot list, `Search` history items, `SearchUserCard`, `Space` profile header, `WatchQueuePanel`, `ResumeBanner`, `CloudFavorites` folder rail items, `VideoInteractBar` buttons, and `MiniPlayerBar`.
2. **Zero Segmented Brick Navigation**: All 7 page-level tab bars use borderless editorial underline tabs; Phone Watch Page 4-tab bar (`简介 / 评论 / 选集 / 字幕`) renders on **strictly 1 single row** (`height <= 48px`) down to `320px` width.
3. **Plugin-First Player Serenity**: `PlayerView` bottom bar contains **0** hardcoded EQ buttons; `<= 8` controls on Desktop, `<= 6` on Pad inline, `<= 4` on Phone; `?` shortcut button is hidden on pure touch phones (`hover: none` & `<= 600px`); `org.miaobb.equalizer` runs cleanly via the plugin drawer matching `ui-reference.png` `08`.
4. **Touch Target Compliance**: 100% of interactive controls meet `>= 40px` (`2.5rem`) on Pad and `>= 44px` (`2.75rem`) on Phone despite borderless visual styling; delete and `循环此句` affordances are discoverable without hover on coarse pointers.
5. **Subtitle & Pure-Audio Invariants**: `SubtitleOverlay` maintains `>= 12px` vertical clearance above `.overlay-controls` & inline `DanmakuComposer` in all states; `AudioFocusStage` toggles with **0.0px** `.media-entry` shift, **0ms** audio dropout, **0** video frames decoded, and **0** idle `rAF` loops (`rAF p99 <= 20ms`).
6. **Technical Hygiene**: `npm --prefix apps/web run check:ui-rules` passes with **0** `box-sizing` violations; `document.documentElement.scrollWidth <= window.innerWidth` (**0px** overflow) across all target viewports; WCAG AA `>= 4.5:1` text contrast in both Light & Dark themes; full `prefers-reduced-motion: reduce` fidelity.
