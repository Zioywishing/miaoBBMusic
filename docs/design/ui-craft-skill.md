# MiaoBili Studio UI/UX Craft Skill

> **Status**: Permanent Studio Standard (Mandatory Pre-Design & Pre-Merge Gate)  
> **Applies To**: MiaoBili Desktop (Electron), Android Pad (Landscape/Portrait), Android Phone (320px–430px), Player Chrome, and Audio DSP Plugins  
> **Companion Blueprint**: [MiaoBili Design System v3.0 & Full-App Redesign Blueprint](./design-system-v3.md)  
> **Technical Gate Companion**: [UI Box-Model & Platform Rules](../ui-guidelines.md)

---

## 0. Why This Craft Skill Exists

MiaoBili's v1/v2 interface failed real-user inspection because it was styled like a **2010 developer HTML wireframe**, not a crafted modern media product. It collapsed the entire application onto a single flat `#141414` or `#FFFFFF` plane, carved pages with harsh opaque `1px #2b2b2b` divider cages, slapped blinding `#FFFFFF` 4px-corner brick buttons onto dark backgrounds, duplicated page and comment headers, used bare underline `<input>` fields, and praised its own wireframe screenshots without critical visual review.

**Never ship developer wireframes again.** Every screen in MiaoBili must read with the quiet precision of **Linear**, the spatial clarity and grouped discipline of **Apple HIG**, the tonal depth of **Material Design 3**, the typographic crispness of **Vercel**, the restraint of **Refactoring UI**, and the CJK scannability of a flagship pure Bilibili media client.

---

## 1. The Six Craft Pillars (Synthesized Studio Curriculum)

### Pillar 1 — Tonal Surface Elevation (Linear + Material Design 3)
Flat single-color UIs look cheap because the eye cannot separate navigation, containers, interactive controls, and overlays. Heavy drop shadows look muddy on dark screens. Instead, build depth through a **disciplined 4-step tonal surface ladder**:

| Layer | Role | Dark Obsidian | Light Porcelain | Border / Shadow Treatment |
|---|---|---|---|---|
| **Canvas** (`--bg-canvas`) | App viewport, page gutter, scroll backdrop | `#0E0F12` | `#F6F7F9` | None — calm foundation |
| **Surface-1** (`--surface-1`) | Primary panels, grouped Settings cards, Watch right rail, Live chat panel, Description card, Dynamic cards, Bottom nav | `#16171C` | `#FFFFFF` | Dark: `1px solid rgba(255,255,255,0.07)`<br>Light: `1px solid rgba(15,23,42,0.07)` + whisper `--shadow-sm` |
| **Surface-2** (`--surface-2`) | Interactive controls, action pills (`赞/币/藏`), rounded inputs/composers, segmented tracks, active nav pills, tag chips | `#1F2128` | `#ECEEF2` | Subtle `1px solid var(--border-subtle)` when sitting on Surface-1; hover steps to `--surface-hover` |
| **Surface-3** (`--surface-3`) | Floating overlays: popovers, context menus, select dropdowns, modals, command palette | `#272932` | `#FFFFFF` | `1px solid var(--border-strong)` + `--shadow-md` / `--shadow-lg` |

**Craft Rules:**
- **Dark mode uses lightness + specular hairlines** (`rgba(255,255,255,0.06–0.08)`) for depth — never thick opaque `#2b2b2b` / `#333` outlines.
- **Light mode uses cool porcelain canvas (`#F6F7F9`) + crisp pure white Surface-1 (`#FFFFFF`) cards** — never raw `#FFFFFF` text floating in an infinite `#FFFFFF` void.
- **Never skip two steps arbitrarily** (e.g. placing a pure `#FFFFFF` brick directly onto `#0E0F12`), and never flatten two adjacent structural regions onto the same tone without whitespace or elevation contrast.

---

### Pillar 2 — Restrained Modern Minimalism (Refactoring UI + Linear)
MiaoBili is a **video & audio sanctuary**. Bilibili thumbnails, MV frames, and live streams are already kaleidoscopic. The UI chrome must stay **95% calm obsidian/porcelain monochrome** so the media is the star — while feeling **tactile, intentional, and unmistakably modern** (never skeletal).

- **Zero Blinding Dark-Mode Bricks**: A primary CTA on `#0E0F12` must NEVER be `#FFFFFF` with `4px` corners. Use a **soft off-white capsule pill (`#EDEEF0`, ink `#0E0F12`, `border-radius: 999px`)** in dark mode and **deep charcoal capsule pill (`#181A1F`, ink `#FFFFFF`, `border-radius: 999px`)** in light mode.
- **Whisper Semantic Accents (<= 5% surface area)**:
  - **Active Feedback (`--accent`)**: Bilibili rose-coral (`#FB7299` in Dark; `#E04E78` icon / `#BD335D` text in Light) is permitted **exclusively** for active Like / Coin / Favorite feedback icons & subtle `--accent-soft` active pill tints. Never color page headers, generic buttons, or nav bars pink.
  - **Live Indicator (`--live`)**: Pulsing live coral-crimson (`#FB5A7A` Dark / `#DC3545` Light) is permitted **exclusively** for live-status dots and compact `LIVE` badges.
  - **Destructive Actions (`--danger`)**: Muted crimson (`#F07A74` Dark / `#C53932` Light) only for delete/clear/block/error states.
- **Separate With Space & Containers, Not Repetitive Borders (Refactoring UI)**:
  - Do NOT wrap every row, sidebar, and header in `1px solid` full-bleed borders.
  - Group related rows inside one `Surface-1` rounded card (`16px` radius) and separate internal rows with **inset `1px` hairlines** (`margin-left: 16px`, `var(--border-subtle)`).
  - Separate distinct sections with **20px–28px whitespace**, never horizontal `<hr>` bars slicing across empty canvas.

---

### Pillar 3 — Concentric Geometry & Spatial Rhythm (Apple HIG)
Sharp `4px` corners (`0.25rem`) signal unfinished prototypes. Unmatched nested corners look broken.

- **Strict 4px / 8px Spacing Grid**: Every padding, gap, margin, and icon inset must fall on `4, 8, 12, 16, 20, 24, 32px` (or `0.25rem` increments). Avoid arbitrary values like `0.42rem`, `0.63rem`, `1.15rem`.
- **Concentric Corner Formula**: `R_outer = R_inner + padding`.
  - Panel/Card shell: `16px` (`--radius-lg`) with `12px`–`16px` inner padding -> nested pill or `8px`/`10px` inner control.
  - Popover / Context Menu: `12px` (`--radius-md`) with `4px` padding -> `8px` (`--radius-xs`/`8px`) menu rows.
  - Media Thumbnail & Player Stage: `12px` (`--radius-md`) on desktop/pad (`0` only when full-bleed edge-to-edge on phone watch stage, or `12px` inset when framed) with a `1px` inner hairline ring (`inset 0 0 0 1px var(--border-inner)`) so dark thumbnails never bleed invisibly into `#0E0F12` and bright white thumbnails never vanish into `#FFFFFF`.
  - Capsule Controls / Action Chips / Pill Composers / Tag Chips / Primary CTAs: `999px` (`--radius-pill`).
- **Touch Target Discipline (Apple HIG)**:
  - Fine pointer (Desktop): minimum interactive height `36px–40px` (`2.25rem–2.5rem`) for toolbar/pill controls; `40px` for icon targets.
  - Coarse pointer / Mobile (`<= 600px` or `pointer: coarse`): minimum hit area `44px × 44px` (`2.75rem`) — use transparent hit padding or centered inner pill visuals so visual sleekness never sacrifices tap reliability.

---

### Pillar 4 — CJK Video-Client Typography & Hierarchy (Vercel + CJK Craft)
Chinese glyphs are square, dense, and optically heavier than Latin characters at the same pixel size. Applying tight Latin line-heights or overusing `font-weight: 700` causes dark-mode halation and reading fatigue.

| Tier | Token | Size | Weight | Line Height | Tracking | Use Case |
|---|---|---|---|---|---|---|
| **T1 Page / Video Title** | `--text-title` | `1.25rem` (`20px`)<br>Mobile: `1.0625rem` (`17px`) | `600` | `1.38` | `-0.015em` | Watch video title, Page `<h1>` (desktop/settings) |
| **T2 Section / Card Title** | `--text-section` | `0.9375rem` (`15px`) | `600` | `1.45` | `-0.005em` | Card titles, Dynamic headings, Drawer/Modal titles, Group headers |
| **T3 Body / Tile Title / Control** | `--text-body` | `0.875rem` (`14px`) | `450` / `500` | `1.55` | `0` | VideoTile 2-line titles (`500`, `lh: 1.45`), Comment body (`400`, `lh: 1.6`), Settings row labels, Buttons |
| **T4 Meta / Caption / Section Label** | `--text-meta` | `0.8125rem` (`13px`) | `400` / `500` | `1.45` | `0` | Author names, play counts, dates, grouped settings section headings above cards |
| **T5 Micro / Badge / Timestamp** | `--text-micro` | `0.75rem` (`12px`) | `500` | `1.35` | `0.01em` | Duration badges, rank indices, tags, IP/time stamps, kbd chips |

**Typography Non-Negotiables:**
- **Never render readable UI copy smaller than `12px` (`0.75rem`)** except ultra-compact `11px` thumbnail duration pills (`0.6875rem`).
- **`font-variant-numeric: tabular-nums`** is mandatory on ALL counters, timestamps, playback clocks, rank numerals (`01`–`20`), storage quotas, and comment counts so live updates never jitter horizontally.
- **Hierarchy via Color + Weight, Not Giant Size Jumps**: Primary copy uses `--ink` (`16:1+`), body/secondary uses `--ink-secondary` (`8:1`), metadata uses `--muted` (`5.4:1–6.6:1`). Every readable text token must pass **WCAG AA >= 4.5:1** on its assigned surface.
- **Zero Orphan Wraps**: Metadata rows (`2022-09-03 · 广东 · 赞 4280 · 回复`) must stay visually coherent on a single row with compact middle dots (`·`) and zero stray actions spilling onto a broken second line.

---

### Pillar 5 — Zero Redundancy & Honest Affordances (Apple HIG + Vercel)
Every pixel of chrome must justify its existence. Duplicate headings and broken half-features destroy perceived quality immediately.

- **Single Source of Truth for Page Titles**:
  - When `AppShell` displays a mobile topbar title (e.g. `离线缓存`, `历史`, `设置`, `消息`, `排行榜`), the page body MUST NOT render a second identical `<h1>` right below it on mobile (`<= 600px` / bottom-nav mode).
  - On Desktop/Pad (where topbar shows nav tabs, not a mobile page title), a page may show a clean compact header ONLY when it adds real controls or context — never redundant labels.
- **Single Header Per Panel**:
  - On the Watch right rail, NEVER render `评论 1.2k` in the tab bar AND `评论 1200` directly beneath it. Merge the tabs (`评论 1.2k | 相关与选集`) on the left and the sort toggle (`按热度 / 按时间`) on the right inside ONE 44px–48px panel header.
- **Delete Honest-Failure Anti-Features**:
  - Never expose fake client-side filters over paginated server feeds (`筛选已加载评论`, `只看 UP 主` over partial pages, `CloudHistoryView` client-side search over only fetched pages). If Bilibili API does not support true server-side filtering, remove the deceptive UI rather than confusing users.
  - Never duplicate menu headings (`PlayerView` Settings Hub having two `扩展与工具` sections).
- **Honest Tactile Affordances**:
  - Clickable actions on Watch (`点赞 / 投币 / 收藏 / 更多`) belong in consistent `Surface-2` capsule pills so users immediately recognize tap boundaries — never floating raw icons on empty canvas.
  - Text inputs belong inside **rounded tonal fields (`Surface-2`, `10px` or `999px` pill radius)** with clear focus rings — never 2012 bare bottom-border lines.

---

### Pillar 6 — Performance, Motion & Native Platform Integrity (MiaoBili Hard Rules)
Beautiful CSS that drops frames on Android WebView or breaks shared-element transitions is an automatic rejection.

1. **Canonical Box-Model Rule (`check:ui-rules`)**: `box-sizing: border-box !important` MUST exist **ONLY** in `packages/ui/src/styles.css`. NEVER write `box-sizing` in any `.vue`, component CSS, or plugin file — even `box-sizing: border-box` fails the CI gate.
2. **ZERO `backdrop-filter` on Scrolling Surfaces**: Android WebView suffers severe frame drops when `backdrop-filter: blur()` composites over scrolling grids or lists. Rely on crisp opaque tonal elevation (`--surface-1`/`--surface-2`/`--surface-3`) and subtle specular hairlines.
3. **Preserve `mediaTransition.ts` Fly-Back & Pinned Watch Geometry**:
   - `MediaCover` must preserve exact `data-media-key` / `data-media-kind` bindings and `border-radius` inheritance without adding wrapper transforms that break `getBoundingClientRect()` snapshots.
   - Desktop/Pad Watch Page keeps the left player + info pinned/independent from the scrollable right-rail panel; Phone Watch Page keeps the sticky top video stage.
4. **Zero Blue WebView Tap Highlight**: Keep `-webkit-tap-highlight-color: transparent` globally in `packages/ui/src/styles.css` and provide crisp custom `:active` opacity/surface transitions on every interactive element.
5. **Native Window Color Sync**: `--surface` MUST remain a valid 6-digit hex color (`#0E0F12` Dark / `#F6F7F9` Light) matching `--bg-canvas` so `useMobileAppearance.ts` paints Android/Electron window chrome with zero color seam.
6. **Reduced Motion**: Respect `@media (prefers-reduced-motion: reduce)` via `--motion-duration: 0s` and disable hover transforms/pulse animations.

---

## 2. Do / Don't Craft Cheat Sheet

| Area | DON'T (Fired Wireframe Pattern) | DO (MiaoBili v3 Studio Standard) |
|---|---|---|
| **Dark Canvas & Panels** | Put everything on flat `#141414` with `1px solid #2b2b2b` grid lines | Canvas `#0E0F12` -> Panel/Card `#16171C` (`16px` radius, `1px solid rgba(255,255,255,0.07)`) -> Controls `#1F2128` |
| **Light Canvas & Panels** | Put bare text on `#FFFFFF` separated by `#eaeaea` hairlines | Canvas `#F6F7F9` -> Elevated `#FFFFFF` cards (`16px` radius, `1px solid rgba(15,23,42,0.07)` + `--shadow-sm`) -> Controls `#ECEEF2` |
| **Primary CTA** | `.ui-button.primary` using `background: #eeeeee; border-radius: 4px;` (blinding white brick) | Capsule `border-radius: 999px`, Dark bg `#EDEEF0` / ink `#0E0F12`; Light bg `#181A1F` / ink `#FFFFFF`; compact `34px–38px` height |
| **Text Inputs & Composers** | `border: 0; border-bottom: 1px solid var(--line); border-radius: 0; background: transparent;` | Rounded tonal pill (`999px` single-line, `12px–14px` expanded multiline), `background: var(--surface-2)`, `1px solid var(--border-subtle)`, focus border `var(--border-strong)` |
| **Settings Rows** | Full-bleed flat list sliced by `1px solid var(--line)` from edge to edge | Muted section label (`12px–13px`) ABOVE a `Surface-1` `16px` rounded card; internal rows separated by inset `16px`-left hairlines |
| **Topbar Navigation** | Plain muted text links with zero active pill or background anchor | Active route wrapped in `Surface-2` pill (`999px`) on Dark, or `#FFFFFF` pill with `--shadow-sm` inside `#ECEEF2` track on Light |
| **Video Covers** | `border-radius: 4px` with no edge separation | `border-radius: 12px` with subtle `inset 0 0 0 1px var(--border-inner)` hairline and crisp `6px` pill duration badge |
| **Watch Action Buttons** | Bare floating icons `👍 2.7万   🪙 2万   ★ 9884` with no container | Unified creator + `Surface-2` capsule chips (`34px` height, `999px` radius), restrained `--accent` icon + `--accent-soft` tint ONLY when active |
| **Video Tags & Blocklist Rules** | Bare text `# 华语MV  # 吴青峰` or raw HTML rows with `移除` link | `Surface-2` rounded pill chips (`999px` radius, `28px` visual height, subtle border, compact inline `×` on removable tags) |
| **Panel Headers** | Tab `评论 3.2k` stacked above `<h2>评论 3200</h2>` | Single 46px header row: left pill/tab switcher (`评论 1.2k` / `相关与选集`), right compact `按热度 / 按时间` |

---

## 3. Forensic Visual Tear-Down: The 10 Ugly Wireframe Anti-Patterns Caught on MiaoBili

Every anti-pattern below was directly captured in MiaoBili's Sprint 11–13 live device screenshots and verified in source code. Engineers must verify every single one is **eliminated** in v3.0.

### Anti-Pattern #1: Flat Single-Plane Black/White Void
- **Evidence**: `pad-s11-pinned-video-comments-live.png`, `desktop-s11-miaobili-icon-settings.png`, `pad-s12-following-rich-dynamics-live.png`.
- **Root Cause**: `packages/ui/src/tokens.css` defined only `--surface` (`#141414` / `#ffffff`) and `--soft` (`#202020` / `#f5f5f5`), with zero intermediate panel/card surface tier. Watch right rail, Settings sections, and Dynamic feed posts sat on the exact same color as the page background.
- **v3 Fix**: Introduce `--bg-canvas` -> `--surface-1` -> `--surface-2` -> `--surface-3`. Wrap Watch right rail, Description block, Live chat panel, Settings groups, Dynamic cards, Downloads quota header, and Messages inbox inside `Surface-1` (`16px` / `12px`) elevated containers.

### Anti-Pattern #2: Harsh Opaque 1px HTML `<frameset>` / `<hr>` Divider Cages
- **Evidence**: `pad-s13-live-room-live.png` (vertical & horizontal `#2b2b2b` borders slicing the chat panel into rigid boxes), `phone-s12-blocklist-settings-320.png` (repetitive full-width grey lines between every keyword/UP row), `pad-s12-messages-inbox-live.png`.
- **Root Cause**: `--line: #2b2b2b` used everywhere as default structural separator (`border-bottom: 1px solid var(--line)`, `border-left: 1px solid var(--line)`).
- **v3 Fix**: Replace opaque `#2b2b2b` with whisper specular `--border-subtle: rgba(255,255,255,0.07)` (Dark) / `rgba(15,23,42,0.07)` (Light), eliminate full-bleed inter-section cages in favor of grouped `Surface-1` cards + 20px–24px whitespace, and use inset row hairlines inside cards.

### Anti-Pattern #3: Blinding `#FFFFFF` 4px-Corner Brick Primary Buttons on Dark
- **Evidence**: `pad-s13-ranking-precious-live.png` (`▷ 播放榜单`), `phone-s13-ranking-320.png` (`▷ 播放榜单`), `pad-s13-live-room-live.png` (`关注`), `desktop-s11-videoshot-boost-light.png` (sharp 4px black `关注` brick).
- **Root Cause**: `packages/ui/src/styles.css` set `.ui-button.primary { background: var(--ink); color: var(--surface); border-radius: var(--ui-radius, .25rem); }`.
- **v3 Fix**: Primary CTAs use `--cta-bg: #EDEEF0` / `--cta-ink: #0E0F12` (Dark) and `--cta-bg: #181A1F` / `--cta-ink: #FFFFFF` (Light), with `border-radius: var(--radius-pill)` (`999px`) and refined compact padding (`0 16px`, `36px` height).

### Anti-Pattern #4: Duplicate Mobile & Panel Headers
- **Evidence**:
  - `phone-s13-downloads-320.png`: Mobile topbar says `离线缓存`, then `<h1>离线缓存</h1>` repeats immediately underneath (`DownloadsPageView.vue:63`).
  - `desktop-s11-videoshot-boost-light.png` & `phone-s11-sticky-video-comments-320.png`: Tab says `评论 3.2k`, then `CommentSection.vue:666` repeats `<h2>评论 3200</h2>` directly below.
  - `HistoryPageView.vue:23`: `<h1>观看历史</h1>` repeats mobile topbar `历史`.
  - `PlayerView.vue:1945–1971`: Settings Hub renders two separate `扩展与工具` labels back-to-back.
- **v3 Fix**: Enforce single-source titles on mobile (hide redundant page `<h1>` below `600px` / bottom-nav mode), merge Watch right-rail tabs + comment sort into ONE header row (removing `CommentSection` duplicate `<h2>`), and deduplicate `PlayerView`'s Hub labels.

### Anti-Pattern #5: 2012 Bare Bottom-Border Underline Inputs
- **Evidence**: `pad-s13-live-room-live.png` (`发一条弹幕...`), `phone-s12-blocklist-settings-320.png` (`输入关键词或正则表达式…`), `desktop-s11-videoshot-boost-light.png` (`发一条友善的评论...`), `CloudHistoryView.vue`, `HistoryPageView.vue`, `SpacePageView.vue`.
- **Root Cause**: Components overrode `.ui-field` with `border: 0; border-bottom: 1px solid var(--line); border-radius: 0; background: transparent;` thinking "minimalism = removing boxes".
- **v3 Fix**: Every text input and composer becomes a tactile **rounded tonal surface (`Surface-2`)** — `999px` pill for single-line search/comment/chat bars, `12px–14px` rounded box for expanded multiline composers, with subtle `--border-subtle` and crisp `--border-strong` focus state.

### Anti-Pattern #6: Unframed Floating Watch Controls & Unanchored Topbar Navigation
- **Evidence**: `pad-s11-pinned-video-comments-live.png` (`👍 2.7万`, `🪙 2万`, `★ 9884`, `已关注` floating bare on `#141414`; `← 返回` floating in a 56px dead zone; topbar `首页 搜索 历史 收藏` having zero visual active pill).
- **v3 Fix**: Anchor topbar navigation with a `Surface-2` active capsule pill (and subtle MiaoBili mark on desktop), tighten the back bar (`32px–36px`), and unify Watch creator info + `Surface-2` capsule interaction chips (`👍`, `🪙`, `★`, `⋯`) on one clean row with restrained `--accent` feedback when active.

### Anti-Pattern #7: Boxy 4px Video Covers & Optically Misaligned Card `⋯` Menus
- **Evidence**: `pad-s13-ranking-precious-live.png`, `pad-s12-space-collections-live.png` — sharp 4px covers vanish into dark backgrounds on dark frames (`05 火柴人 VS 数学`), and the `⋯` menu icon sits optically offset from the title baseline.
- **v3 Fix**: Upgrade covers to `border-radius: 12px` (`--radius-md`) with `inset 0 0 0 1px var(--border-inner)` inner hairline, `6px` rounded translucent duration badge, subtle `scale(1.02)` cover hover motion (desktop fine pointer only), and optically aligned `⋯` trigger centered to the first line of the title.

### Anti-Pattern #8: Broken Wrapping Comment/Inbox Rows & Fake Paginated Client Filters
- **Evidence**:
  - `pad-s11-pinned-video-comments-live.png`: Comment actions split across two rows (`2022-09-03 IP属地: 广东 👍 78` then `💬 回复  复制` below).
  - `phone-s11-sticky-video-comments-320.png`: `复制` wraps onto a lonely orphan line; `只看 UP 主` crowds the 320px header.
  - `phone-s12-messages-320.png`: `· 40分钟前` wraps onto its own line with a leading bullet.
  - `CommentSection.vue` (`筛选已加载评论`, `只看 UP 主`) & `CloudHistoryView.vue` (`.cloud-filter-bar`): Fake local filters over server-paginated data.
- **v3 Fix**: Collapse comment footer to one clean scannable row (`2022-09-03 · 广东 · 赞 4280 · 回复`), remove `筛选已加载评论` / `只看 UP 主` / Cloud History client filter, and keep message author + timestamp aligned cleanly without orphan bullet wraps on 320px.

### Anti-Pattern #9: Unstyled Description Accordion & Bare `#Tag` Text Links
- **Evidence**: `pad-s11-videoshot-tags-live.png` — `简介   -` floats over empty dark canvas with a giant dead gap before the text and bare `# 华语MV  # 吴青峰` text links at the bottom.
- **v3 Fix**: Wrap video description in an elevated `Surface-1` (`12px` radius) preview card showing a compact 1–2 line summary + right-aligned `展开` / `收起` toggle; render `#tag` items as tactile `Surface-2` pill chips (`999px` radius).

### Anti-Pattern #10: Cluttered / Permanently Overlapping Live & Player Overlays
- **Evidence**: `pad-s13-live-room-live.png` (control bar permanently stuck over the CCTV broadcast ticker, oversized white volume slider thumb, dull grey bullet `•` next to `直播中`), `pad-s13-live-plaza-live.png` (grey bullet instead of live dot/badge), `desktop-s11-videoshot-boost-light.png` (awkward rectangular grey corner gradient behind PiP icon).
- **v3 Fix**: Auto-hide Live room controls on idle (fade smoothly on pointer move/tap), use clean bottom scrim + sleek pill controls + refined compact range slider thumb (`12px`), add crisp `--live` dot & subtle `LIVE` corner badge in Live Plaza/Room, and replace the ugly PiP corner box with a clean floating circular icon button (`rgba(14,15,18,0.58)`).

---

## 4. Hard Visual Acceptance Rubric (Pre-Merge Ship Gate)

Every redesigned page MUST be inspected across **Desktop (1440px)**, **Android Pad Landscape (1280×800)**, and **Phone (320px–390px)** in **BOTH Dark Obsidian and Light Porcelain** modes.

### Part A — P0 Automatic Rejection Gates (ANY failure = Instant Reject)
1. **Zero Box-Model Violations**: `npm --prefix apps/web run check:ui-rules` passes 100%.
2. **Zero Scrolling `backdrop-filter`**: No `backdrop-filter` on any scrollable list, grid, panel, or page frame.
3. **Zero Duplicate Headers**: Never show the same title twice on screen (mobile topbar + `<h1>`, or `评论 1.2k` tab + `评论 1200` h2, or duplicate Hub group headings).
4. **Zero Blinding `#FFFFFF` 4px Bricks on Dark**: Zero primary CTAs with sharp `4px` corners or `#FFFFFF` glare on dark backgrounds.
5. **Zero Bare Underline Inputs**: Zero `border-bottom: 1px solid; background: transparent; border-radius: 0` inputs anywhere in the app.
6. **Zero Fake Paginated Filters**: `筛选已加载评论`, `只看 UP 主`, and `CloudHistoryView` client-side filter are completely gone.
7. **WCAG AA Contrast**: All readable text passes `>= 4.5:1` and all UI icons/indicators pass `>= 3.0:1` in both Dark & Light.
8. **Zero Horizontal Overflow & Preserved Core Flows**: Zero horizontal scrollbars at `320px` phone width; `mediaTransition.ts` fly-back animation and pinned Watch Page layout remain intact.

### Part B — 100-Point Craft Scorecard (Minimum Passing Score: `90 / 100`)

| Dimension | Weight | What `100%` Looks Like | Common Deductions |
|---|---|---|---|
| **1. Tonal Depth & Surface Separation** | **25 pts** | Distinct Canvas -> Surface-1 -> Surface-2 -> Surface-3 ladder clearly readable in both Dark Obsidian and Light Porcelain; crisp inner thumbnail hairlines; zero harsh `#2b2b2b` cages. | `-10` flat single-plane regions; `-8` repetitive 1px borders; `-6` dark covers bleeding into canvas. |
| **2. Controls, Pills & Tactile Polish** | **20 pts** | Concentric modern radii (`6/10/12/16/999px`), soft capsule CTAs, rounded tonal inputs/composers, refined switches/sliders, tactile hover/active states, restrained `--accent`/`--live` usage. | `-10` sharp 4px buttons or bare icons; `-6` inconsistent button weights side-by-side; `-5` over-saturated neon/pink sprawl. |
| **3. CJK Typography & Visual Hierarchy** | **20 pts** | Clear 4–5 tier hierarchy, comfortable CJK `1.45–1.6` line-height, `tabular-nums` on every counter/rank/clock, zero text `< 12px` (except `11px` duration pill), clean 1-row metadata without orphan wraps. | `-8` cramped CJK line-height; `-6` orphan wrapped action/time lines; `-5` missing `tabular-nums`. |
| **4. Layout Density, Alignment & Whitespace** | **15 pts** | Strict 4px/8px grid, generous breathing room, zero dead vertical chasms (compact back bar), optically aligned card `⋯` menus, balanced multi-column grids. | `-6` misaligned icons/triggers; `-5` huge dead gaps above/inside accordions; `-5` cramped 320px mobile rows. |
| **5. Cross-Theme & Cross-Viewport Parity** | **10 pts** | Light Porcelain looks as intentionally crafted as Dark Obsidian (never an afterthought); 320px phone, Pad landscape, and 1440px desktop each feel native to their viewport. | `-5` flat white light-mode void; `-5` unadapted mobile toolbar wrapping or clipped chips. |
| **6. Restraint & Visual Calm** | **10 pts** | Thumbnails & video frames remain the undisputed hero; zero redundant text, zero noisy badges, zero developer-implementation phrasing. | `-5` duplicate counts/titles; `-5` visual clutter competing with media. |

> **Director's Rule**: Self-critique every screenshot as if an unforgiving user is comparing it side-by-side against Linear, Apple Music, and the approved v3 North-Star mockups. If any component still smells like a developer wireframe, **fix it before reporting done**.
