# MiaoMusic Sprint 3.5 UI/UX Specification — Radical Subtraction, Modern Gestures & User-Choice Minimalism

- **Document Version**: v1.0 (Direct User Feedback Response — True Dieter Rams / Muji Minimalism)
- **Target Git Branch**: `sprint/3.5-true-minimalism` (branched from `main`)
- **Owner**: Lead UI/UX Designer (`studio-uiux-designer`)
- **Review Gate**: Independent UX Officer (`studio-uxo`) + Product Director (`studio-pm`) + Chief Architect (`studio-architect`)
- **Design North Star**: `ui-reference.png` (**A · 纯白** Frames `01–08`) & Deep Charcoal (`#141414`) Mirror
- **Target Matrix**: **Desktop (`1440×900`, `1280×800`)** · **Xiaomi Pad 5 Pro (`1138×710` Landscape & `710×1138` Portrait)** · **Phone (`390×844`, `360×800`, `320×640`)** × **Light (`#ffffff`) & Dark (`#141414`)**

---

## 0. Philosophy: Real Minimalism Is Subtraction + Choice, Not Just White Paint

> **Direct User Mandate**:
> - Unnecessary entry points MUST NOT be shown on screen.
> - Power/optional features MUST default to **OFF** and be controllable via calm switches in Settings.
> - Retro click buttons (`换一换`, `加载更多`) MUST be replaced by standard modern gestures (**Pull-to-Refresh + True Infinite Scroll**).
> - Never leave the user without choice — and never drown the default canvas in elements the user never asked for.

### Default Fresh-Install Visual Budget (Before vs. After Sprint 3.5)

| Screen | Sprint 3 (Still Too Busy) | Sprint 3.5 Default State (True `A · 纯白` Calm) |
| :--- | :--- | :--- |
| **Home (`/home`)** | 6-tab category strip + `换一换` button + grid + `加载更多` button | **Pure cover grid** breathing straight under top nav + **Pull-to-Refresh** + **Infinite Scroll** *(0 buttons!)* |
| **Search (`/search` idle)** | Search line + `视频 \| UP 主` tabs + 4 history items + 6 hot-search rows | **1 centered hairline search input** in pure whitespace *(exact `ui-reference.png` Frame `02`!)* |
| **Player Video Canvas** | Floating `?` + floating `纯听` + inline Danmaku bar + 8 bottom buttons | **0 floating top icons** (embedded) + **5 bottom controls** (`Play`, `Time`, `Volume`, `···`, `Fullscreen`; 4 on Phone — exact Frame `05`!) |
| **Watch Page (`/video/:id`)** | 5 interact buttons + `上次看到` banner + `相关与选集 \| 字幕•` tabs + `LV6` / `IP属地` | **3 primary actions (`赞 / 投币 / 收藏`) + `···`** + clean `相关推荐` (no tab strip) + pure author/copy comments (no `LV6`/`IP属地`) |
| **Settings (`/settings`)** | 6 rows (no visibility switches) | **4 calm hairline groups** giving total user control over every optional surface (most **Default OFF**) |

### Non-Negotiable Technical & UXO Guardrails
- **ZERO `box-sizing` declarations** outside `packages/ui/src/styles.css`.
- **ZERO `backdrop-filter` blur tax** on scrolling views, pull indicators, or popovers (`rAF p99 <= 20ms`, `0` Long Tasks `> 50ms`).
- **ZERO `localStorage`** — all 10 preference toggles persist cleanly via `services.settings.update(...)` → SQLite `AppSettings.extra`.
- **Strict touch geometry**: `>= 40px` (`2.5rem`) on Desktop/Pad, `>= 44px` (`2.75rem`) on Phone (`<= 600px`), explicit `:active` feedback, `0px` horizontal overflow across `320px–1440px`, `< 0.1px` `.media-entry` stability, full `prefers-reduced-motion: reduce` support.

---

## 1. Home Page Radical Subtraction + Pull-to-Refresh + Infinite Scroll

### 1.1 Default Zero-Chrome Canvas (`showHomeCategories: false`)

- **DELETED PERMANENTLY**:
  - Retro **`换一换`** button (`refresh-btn`) — removed completely from template and styles!
  - Retro **`加载更多`** button (`load-more-btn`) — removed completely from normal pagination flow!
- **Conditional Category Strip**:
  - When `settings.showHomeCategories === false` (**DEFAULT**): `<header class="home-toolbar">` is **NOT rendered** (`v-if="showHomeCategories"`). The cover grid begins cleanly right underneath the top navigation bar — zero horizontal divider clutter, matching `ui-reference.png` Frame `03`!
  - When `settings.showHomeCategories === true`: renders the calm borderless `EditorialTabs` (`推荐 / 热门 / 音乐 / 翻唱 / 演奏 / 现场`) **without** any `换一换` button!

### 1.2 Minimalist Pull-to-Refresh (`下拉刷新` — Touch + Desktop)

Designed specifically around `.page-frame` (which owns `overflow: auto; overscroll-behavior: contain;`):

```text
  Idle (scrollTop === 0)          Pulling (0 < pull < 64px)       Armed (>= 64px) / Refreshing
  ──────────────────────          ─────────────────────────       ────────────────────────────
  [ Cover ] [ Cover ]                     ─── (progress)                  ◯ 刷新中
                                         下拉刷新                 [ Cover ] [ Cover ]
                                  [ Cover ] [ Cover ]
```

#### Exact Interaction & Physics
1. **Touch / Pointer Pull (Phone & Xiaomi Pad 5 Pro)**:
   - Activates ONLY when `.page-frame.scrollTop <= 0` on `touchstart` / `pointerdown` (single finger, vertical downward drag `dy > 0 && Math.abs(dy) > Math.abs(dx) * 1.4`).
   - **Damped Resistance**: `pullPx = Math.min(88, Math.round(rawDy * 0.45))` (smooth logarithmic feel, never pulls half the screen away).
   - **Trigger Threshold**: `pullPx >= 64px` (sets `armed = true`, label shifts smoothly from `下拉刷新` → `松开刷新`, progress hairline hits 100%).
   - **Release**:
     - If `armed`: smoothly snaps to resting refresh height (`40px`), triggers `emit('refresh')`, shows crisp `14px` monochrome `.ui-spinner` + `刷新中`, collapses gracefully back to `0px` once fresh data settles (minimum `250ms` display so fast responses don't flash jarringly).
     - If `!armed`: snaps cleanly back to `0px` over `--motion-duration`.
   - **Zero Layout Reflow**: Indicator translates smoothly via `transform: translateY(...)` on the grid wrapper (GPU compositor only — `rAF p99 <= 16.7ms`, zero `height` animation jank!).
   - **`prefers-reduced-motion: reduce`**: Disables elastic downward translation; releasing past threshold displays a static `36px` centered `刷新中` hairline row without sliding.
2. **Desktop Ergonomics (Effortless Refresh Without Any Retro Button!)**:
   - **Keyboard `R`**: Pressing `R` on `/home` (when no input/textarea/dialog is focused) immediately triggers the exact same top whisper refresh indicator (`刷新中`).
   - **Active Nav Re-Click**: Clicking the already-active `首页` top navigation link scrolls smoothly to top when `scrollTop > 0`, OR triggers a clean refresh when already at `scrollTop === 0` (classic Apple zero-chrome idiom!).
   - **Trackpad Overscroll**: Upward `wheel` delta accumulated `>= 140px` within `450ms` while `scrollTop === 0` triggers the same calm refresh!
3. **Visual Restraint**:
   - Indicator surface: transparent (inherits pure `--surface` `#ffffff` / `#141414`), ZERO colored circle pill, ZERO drop shadow, ZERO background banner!
   - Progress hairline: `height: 1.5px; width: 3rem; background: var(--line);` with centered inner fill `background: var(--ink); transform: scaleX(progress);`.
   - Label: `font-size: 0.72rem; color: var(--muted);` (shifts to `var(--ink)` when armed).

### 1.3 True Infinite Scroll (`无限下滑`)

- **Invisible Sentinel**: `<div ref="loadMoreTrigger" class="infinite-sentinel" aria-hidden="true" />` (`height: 1px`) observed by `IntersectionObserver` with `root: pageFrameEl, rootMargin: '400px 0px'` — seamlessly prefetches the next batch *before* the user ever reaches the bottom edge!
- **Loading State (`loadingMore === true`)**:
  - Compact `2rem` (`32px`) centered row holding a single `14px` muted monochrome spinner (`color: var(--muted); opacity: 0.7;`, static subtle `加载中` text in `prefers-reduced-motion`). **ZERO button chrome.**
- **Error State (ONLY if pagination network call fails)**:
  - Quiet single line (`min-height: 2.75rem`): `加载失败 · ` + borderless underlined `点击重试` (`color: var(--ink); font-size: 0.78rem;`).
- **End-of-Feed (`!hasMore`)**:
  - Whisper muted single line: `已浏览全部内容` (`font-size: 0.74rem; color: var(--muted); padding: 1.5rem 0; text-align: center;`).
- Applied identically to **Search video/UP results** and **Cloud Favorites / Space** feeds so retro `加载更多` buttons vanish site-wide!

---

## 2. Search Page Radical Subtraction (`ui-reference.png` Frame `02` Fidelity)

### 2.1 Default Idle State (`showSearchDiscovery: false`)

```text
  首页   搜索   历史   收藏                                                    ⚙
         ────



                         🔍  搜索视频、音乐或 UP 主                         →
                         ──────────────────────────────────────────────────



```

- **When `query.trim() === '' && !hasSubmitted && !showSearchDiscovery`**:
  - Renders **ONLY** the serene centered bottom-hairline search input (`max-width: 34rem; margin: clamp(4.5rem, 22vh, 10rem) auto 0;`).
  - **ZERO** `视频 / UP 主` tabs while idle!
  - **ZERO** search history items!
  - **ZERO** hot-search list!
  - Exact visual match to `ui-reference.png` Frame `02`!
- **Active Search State** (as soon as user types suggestions OR submits a query):
  - Search field transitions cleanly to top (`margin-top: 0`), revealing the left-aligned full-width `视频 / UP 主` borderless underline tabs (`EditorialTabs`) + clean filter bar (only when results exist) + infinite-scroll results grid (`ui-reference.png` Frame `03`).
  - Clearing the input (`×`) returns smoothly to the serene blank Frame-02 state.
- **When User Opts In (`showSearchDiscovery: true`)**:
  - Cleanly reveals the borderless text `搜索历史` and 2-column hairline `热门搜索` directly beneath the centered input (still hiding `视频 / UP 主` until searching!).

---

## 3. Player & Watch Page Radical Subtraction (Pure Cinema Frames `04` & `05`)

### 3.1 Sacred Video Canvas (`PlayerView.vue`)

1. **PERMANENTLY REMOVED from Video Canvas**:
   - **Delete floating `?` (`CircleHelp`) button** from `.overlay-top` across ALL devices (Desktop, Pad, Phone). Keyboard shortcuts move to a calm collapsible `快捷键说明` row inside Settings!
   - **Delete floating top-right `纯听` pill button** (`audio-focus-btn`) from `.overlay-top` across ALL devices! Pure Audio Mode (`纯听省电模式`) stays 1 tap inside `···` drawer (and `Ctrl/Cmd+K`), keeping the video canvas 100% pure! *(When `audioFocusMode === true`, `AudioFocusStage` itself shows a single quiet borderless `返回视频` text button right below the artist line so exiting is effortless in 1 tap!)*
   - **Delete default inline `DanmakuComposer` bar over video**: Video canvas NEVER displays a floating input box over the picture. When `showDanmaku === true`, users send danmaku cleanly inside `···` → `弹幕设置与发送`!
2. **Resulting Top Overlay (`.overlay-top`)**:
   - **Embedded Watch Page**: **100% EMPTY** in normal playback (zero icons on any corner of the video!). Only conditional active-session pills (`A-B` loop or `⏱` sleep timer) appear when explicitly turned on by the user.
   - **Fullscreen**: ONLY `←` + quiet truncated title on top-left (exact `ui-reference.png` Frame `05`!).
3. **Resulting Bottom Control Bar (`.control-row`)**:
   - **Default State (`showDanmaku: false` & `showSubtitles: false`)**:
     - **Desktop & Pad**: **`Play/Pause`** · **`02:18 / 08:17`** · `[spacer]` · **`Volume (+ slider >= 860px)`** · **`···`** · **`Fullscreen`** (**5 serene controls — exact `ui-reference.png` Frame `05`!**)
     - **Phone (`<= 520px`)**: **`Play/Pause`** · **`02:18`** · `[spacer]` · **`···`** · **`Fullscreen`** (**4 serene controls**, every button `44×44px`, `0px` overflow down to `320px`!)
   - **Opt-In Progressive Reveal**:
     - Danmaku toggle (`💬`) renders **ONLY when `settings.showDanmaku === true`**.
     - Subtitle toggle (`CC`) renders **ONLY when `settings.showSubtitles === true`** (and player width `>= 640px`).
     - Inside `···` drawer, `弹幕设置与发送` and `字幕与歌词` rows stay cleanly reachable (or reflect disabled state with 1-tap enable switch) so users never feel locked out!

### 3.2 Watch Page Radical Simplification (`VideoDetailView.vue` & `VideoInteractBar.vue`)

1. **`VideoInteractBar.vue` — Calm Primary Trio + `···` Overflow**:
   ```text
   【4K 60帧】晴天 · 乐队不插电现场完整版
   185万播放 · 2026-12-09
   [深]  深夜音乐现场                                              [ + 关注 ]
   👍 14.3万     🪙 6.8万     ☆ 9.5万                                    ···
   ──────────────────────────────────────────────────────────────────────────
   ```
   - **Meta Line**: Displays `{plays} · {pubDate}` cleanly (`185万播放 · 2026-12-09`) — hides danmaku count when `showDanmaku === false`, moves `BV1...` into `···` popover! Zero dangling middots, zero 2-line wrap even on `320px`!
   - **Primary Action Trio ONLY**:
     1. **`赞`** (`ThumbsUp` + count)
     2. **`投币`** (`Coins` + count)
     3. **`收藏`** (`Star` + count)
     - All 3 are borderless ghost buttons (`min-height: 2.5rem` Pad / `2.75rem` Phone, `:active { background: var(--soft); opacity: 0.72; }`).
   - **Right-Aligned Subtle `···` Overflow (`40×40px` Pad / `44×44px` Phone)**:
     - Opens a crisp opaque monochrome `<UiPopover>` (`background: var(--surface); border: 1px solid var(--line);`, zero `backdrop-filter`):
       - `<Sparkles />` `一键三连`
       - `<ListPlus />` `加入播放队列`
       - `<Copy />` `复制 BV 号（BV1...）`
     - **320px Width Proof**: `👍 14.3万` (`68px`) + `🪙 6.8万` (`62px`) + `☆ 9.5万` (`64px`) + `···` (`44px`) + gaps (`24px`) = **`262px <= 293px`** — guaranteed **1 single serene row** even on `320px`!
2. **Resume Banner (`showResumePrompt: false` by default)**:
   - Completely hidden by default (`v-if="showResumePrompt && resumePositionMs"`). Appears as a flat hairline strip ONLY when user turns ON `观看进度继续提示` in Settings.
3. **Desktop Right Column & Zen Mode Collapse (`>= 1000px`)**:
   - **`showSubtitles: false` (DEFAULT)**: **ZERO tab bar** (`相关与选集 | 字幕•` completely omitted!). Right column shows `分 P` (only when `parts.length > 1`) + `相关推荐` (only when `showRelated === true`).
   - **Full Zen Collapse**: When `showRelated === false && showSubtitles === false && parts.length <= 1 && queueItems.length === 0`: `.watch-side` is unmounted and `.watch-grid.is-desktop` switches to a serene **centered single-column theater layout** (`grid-template-columns: minmax(0, 1fr); max-width: 58rem; margin: 0 auto;`)!
   - When `showComments === false`: `<CommentSection />` is completely unmounted — allowing users to turn Watch Page into a pure distraction-free cinema!
4. **Phone Watch Tab Bar (`< 1000px`) — Dynamic Subtraction**:
   - Dynamically includes ONLY active/applicable tabs:
     - `简介` *(always)*
     - `评论` *(only if `showComments === true`)*
     - `选集` *(only if `parts.length > 1 || queueItems.length > 0`)*
     - `字幕` *(only if `showSubtitles === true`)*
   - **Smart Zero-Tab Collapse**: If only `简介` remains (e.g., `showComments: false`, single-part, `showSubtitles: false`), **hide the tab bar completely** and render description (+ related if enabled) directly!
5. **`CommentItem.vue` (`showCommentBadges: false` by default)**:
   - When `showCommentBadges === false` (**DEFAULT**):
     - **HIDE** `LV6` / `LV5` level tags!
     - **HIDE** `IP属地：上海` metadata!
     - Render pure editorial thread: Avatar + Author (+ quiet `UP` micro-label ONLY if video owner) → Comment text → `3天前   👍 2840   回复`.
   - When `showCommentBadges === true`: restores muted inline `LV6` & `IP属地` seamlessly.

---

## 4. Settings Page (`SettingsPageView.vue`) — Calm, Breathable User-Control Hub

Faithful to `ui-reference.png` Frame `07`: single centered editorial column (`width: min(100%, 34rem); margin: clamp(1.5rem, 6vh, 4rem) auto 0;`), **ZERO card boxes, ZERO nested gray containers**, pure `1px solid var(--line)` hairlines with generous breathing room between groups!

### 4.1 Complete Settings Taxonomy & Exact Defaults

```text
  账号与外观
  ──────────────────────────────────────────────────────────────────────
  账号                                                     未登录   登录
  ──────────────────────────────────────────────────────────────────────
  外观                                             跟随系统   浅色   深色
                                                             ────
  ──────────────────────────────────────────────────────────────────────
  快捷键说明                                                          +
  ──────────────────────────────────────────────────────────────────────

  界面精简
  ──────────────────────────────────────────────────────────────────────
  首页分类栏                                                      [●   ]  默认关
  在首页顶部显示分区切换
  ──────────────────────────────────────────────────────────────────────
  搜索热榜与历史                                                  [●   ]  默认关
  搜索页空白时展示搜索历史与热门词
  ──────────────────────────────────────────────────────────────────────
  显示评论区                                                      [   ●]  默认开
  在播放页下方展示评论与回复
  ──────────────────────────────────────────────────────────────────────
  评论等级与属地                                                  [●   ]  默认关
  在评论中显示用户等级与 IP 属地
  ──────────────────────────────────────────────────────────────────────
  显示相关推荐                                                    [   ●]  默认开
  在播放页展示相关视频推荐
  ──────────────────────────────────────────────────────────────────────
  观看进度继续提示                                                [●   ]  默认关
  打开已看视频时提示从上次位置继续
  ──────────────────────────────────────────────────────────────────────

  播放体验
  ──────────────────────────────────────────────────────────────────────
  弹幕显示                                                        [●   ]  默认关
  在视频画面上显示弹幕及快捷开关
  ──────────────────────────────────────────────────────────────────────
  字幕与互动歌词                                                  [●   ]  默认关
  显示视频字幕浮层与互动歌词面板
  ──────────────────────────────────────────────────────────────────────
  自动连播下一首                                                  [●   ]  默认关
  当前视频结束后自动播放下一首
  ──────────────────────────────────────────────────────────────────────
  后台迷你播放条                                                  [   ●]  默认开
  离开播放页时在底部保持迷你播放条
  ──────────────────────────────────────────────────────────────────────

  插件与存储
  ──────────────────────────────────────────────────────────────────────
  插件管理                                           人声分离、均衡器  >
  ──────────────────────────────────────────────────────────────────────
  本地缓存                                            124 MB   [清理缓存]
  ──────────────────────────────────────────────────────────────────────
```

### 4.2 Settings Contract & Interaction Details

| Group | Setting Key (`AppSettings.extra`) | Plain Chinese Label | Default | Live Effect When Toggled |
| :--- | :--- | :--- | :---: | :--- |
| **账号与外观** | `themeMode` | `外观` (`跟随系统 / 浅色 / 深色`, borderless underline selector!) | `'system'` | Instant theme switch (`#ffffff` / `#141414`) |
| **账号与外观** | *(collapsible `<UiAccordion>`)* | `快捷键说明` | Collapsed | Expands crisp 2-column hairline key table (`Space`, `←/→`, `F`, `R`, `Ctrl/Cmd+K`, `A/B/X`) — replaces deleted `?` button! |
| **界面精简** | `showHomeCategories` | `首页分类栏` | **`false`** | Shows/hides Home category underline tabs |
| **界面精简** | `showSearchDiscovery` | `搜索热榜与历史` | **`false`** | Shows/hides Search idle history & hot-search list |
| **界面精简** | `showComments` | `显示评论区` | **`true`** | Shows/hides Watch Page comments (and Mobile `评论` tab) |
| **界面精简** | `showCommentBadges` | `评论等级与属地` | **`false`** | Shows/hides `LV6` and `IP属地` on comment rows |
| **界面精简** | `showRelated` | `显示相关推荐` | **`true`** | Shows/hides Watch Page related videos (collapses to centered cinema when empty!) |
| **界面精简** | `showResumePrompt` | `观看进度继续提示` | **`false`** | Shows/hides `上次看到` resume strip & auto-resume banner |
| **播放体验** | `showDanmaku` | `弹幕显示` | **`false`** | Controls Danmaku overlay + bottom bar `💬` button |
| **播放体验** | `showSubtitles` | `字幕与互动歌词` | **`false`** | Controls `SubtitleOverlay` + bottom bar `CC` + Watch `字幕` tab |
| **播放体验** | `autoNext` | `自动连播下一首` | **`false`** | Controls automatic track advance at end of playback |
| **播放体验** | `showMiniPlayer` | `后台迷你播放条` | **`true`** | Shows/hides `MiniPlayerBar` when navigating away from Watch Page |
| **插件与存储** | *(route link)* | `插件管理` | — | Navigates to `/plugins` (`org.miaobb.separation`, `org.miaobb.equalizer`, etc.) |

#### Visual & Touch Craft for `SettingsPageView.vue`
- **Group Header (`.settings-group-title`)**: `font-size: 0.74rem; font-weight: 550; color: var(--muted); letter-spacing: 0.04em; margin-top: 2.25rem; padding-bottom: 0.5rem; border-bottom: 1px solid var(--line);` (first group `margin-top: 0;`).
- **Setting Row (`.setting-row`)**: `min-height: 4.25rem; padding: 0.7rem 0; border-bottom: 1px solid var(--line); display: flex; align-items: center; justify-content: space-between; gap: 1rem;` (`min-height: 4.5rem` on Phone; full-row tap label toggles `<UiSwitch>`, `:active { opacity: 0.78; }`).
- **Appearance Selector**: Replace chunky `UiSegmented` box with **3 borderless underline text options** (`跟随系统` / `浅色` / `深色`, `min-height: 2.5rem` / `2.75rem` Phone) — eliminating the very last gray segmented brick on the Settings page!
- **Immediate Persistence**: Every switch updates `settingsStore` optimistically (`<= 16ms`), calls `services.settings.update({ [key]: value })`, and rolls back cleanly with inline error copy if native persistence fails.

---

## 5. Measurable UXO & Design Gate Acceptance Matrix

Verified across **`320×640`**, **`360×800`**, **`390×844`**, **`710×1138`**, **`1138×710`**, **`1280×800`**, **`1440×900`** in **Light (`#ffffff`) & Dark (`#141414`)**:

| Gate | Verifiable Assertion | Pass Threshold |
| :--- | :--- | :--- |
| **Default Canvas Subtraction** | Fresh default install: Home has **0** category bar, **0** `换一换`, **0** `加载更多`; Search idle has **only 1** hairline input; Embedded Player has **0** top-corner icons (`?`, `纯听` gone) and **0** inline Danmaku bar; Watch has **3** primary actions + `···`, **0** `上次看到`, **0** `LV6`/`IP属地`, **0** right-rail tab bar | **100%** faithful to `ui-reference.png` Frames `02–07` |
| **Pull-to-Refresh & Infinite Scroll** | Home touch pull `>= 64px` (0.45x damping) & Desktop `R` / active-tab re-click refresh cleanly; `IntersectionObserver` (`rootMargin: 400px`) loads next page seamlessly with zero manual button | **`rAF p99 <= 20ms`**, `0` layout jump, `prefers-reduced-motion` compliant |
| **Full User Sovereignty (Settings)** | All 10 toggles in 4 clean hairline groups persist via SQLite `AppSettings.extra` (0 `localStorage`), immediately toggle live UI on/off, and Watch collapses cleanly to centered Zen cinema when `showRelated=false & showSubtitles=false` | **100%** optimistic feedback `<= 16ms` + rollback safety |
| **Touch Targets & Overflow** | Every interactive control `>= 40px` Pad / `>= 44px` Phone; Watch `3` actions + `···` single row even at `320px`; Settings zero horizontal scroll | **`0px` overflow** (`320px–1440px`), `0` `backdrop-filter` scroll blur |
| **Code & UI Hygiene** | `npm --prefix apps/web run check:ui-rules` & `check:architecture` | **`0` non-`border-box`**, **`0` `localStorage`**, **`0` console/WebView errors** |
