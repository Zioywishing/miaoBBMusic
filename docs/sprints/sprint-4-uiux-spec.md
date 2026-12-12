# MiaoMusic Sprint 4 Editorial UI/UX Specification

- **Document Version**: v1.0 (Editorial Minimalism — Aligned with `A · 纯白` & Permanent Product Charter)
- **Owner**: Lead UI/UX Designer (`studio-uiux-designer`)
- **Review Gate**: Independent UX Officer (`studio-uxo`) + Product Director (`studio-pm`) + Chief Architect (`studio-architect`)
- **Aligned Docs**: [`product-principles.md`](./product-principles.md) · [`uiux-redesign-v2.md`](./uiux-redesign-v2.md) · [`sprint-4-prd.md`](./sprint-4-prd.md) · [`sprint-4-tech-spec.md`](./sprint-4-tech-spec.md) · [`docs/ui-guidelines.md`](../ui-guidelines.md)
- **Target Matrix**: **Desktop (`1440×900`, `1280×800`)** · **Xiaomi Pad 5 Pro (`1138×710` Landscape & `710×1138` Portrait)** · **Phone (`390×844`, `360×800`, `320×640`)** × **Light (`A · 纯白` `#ffffff`)** & **Dark (Deep Charcoal `#141414`)**

---

## 0. Non-Negotiable Charter & 8 UXO Lessons Baked Into Sprint 4

> **Critical Override over Pre-Charter Drafts**: Where earlier drafts of `sprint-4-prd.md` or `sprint-4-tech-spec.md` mention `UiSegmented` for page or panel tab switches (`本地收藏 | B 站收藏夹 | 稍后再看`, `本地记录 | B 站云端历史`, `合集 | 分 P | 播放队列`), Sprint 4 MUST implement **Borderless Editorial Underline Tabs** per [`product-principles.md`](./product-principles.md) §2.1 #4 and [`uiux-redesign-v2.md`](./uiux-redesign-v2.md) §1.3 Rule 2!

Every Sprint 4 screen and component enforces all **8 `studio-uxo` Hard Lessons**:
1. **Zero Boxy Cards (`Zero Box-in-Box`)**: Zero `1px` outer card borders around UP avatar items, video tiles, Watch Later rows, Cloud History sections, Season panels, or Comment controls. Order comes from negative space + `1px solid var(--line)` horizontal hairlines + `var(--soft)` hover/active tint only.
2. **Zero Badge Soup**: Zero boxed `[已看完]`, `[看到 02:22]`, `[2小时前]`, `[合集]`, `[已失效]` pills. Use quiet dot-separated (`·`) `0.75rem var(--muted)` `tabular-nums` inline metadata. Reserve at most one minimal indicator when semantically vital (e.g., `6px` `--ink` unread dot on avatar).
3. **Borderless Editorial Underline Tabs**: All topbar, page-level, and panel-level mode switches share one unified grammar (`border-bottom: 1px solid var(--line)` track + `1.5px solid var(--ink)` centered underline via `::after`).
4. **Explicit `:active` Touch Feedback**: Touch screens (`@media (hover: none)`) cannot rely on `:hover`. Every tappable element (nav link, UP avatar chip, tab, `⋯` trigger, context menu item, season episode row, Watch Later button, comment `删除`) defines crisp `:active:not(:disabled)` tactile response (`background: var(--soft); opacity: 0.72;` or subtle `transform: scale(0.96)` on icon/avatar buttons; `transform: none` in `prefers-reduced-motion`).
5. **Zero `backdrop-filter` Scroll Blur Tax**: **BANNED** on scrolling grids, UP avatar strips, sticky bars over scrolling feeds, and floating context menus (`VideoTileContextMenu`). Use pure opaque `var(--surface)` + crisp `1px solid var(--line)` so continuous scrolling stays locked at **`rAF p99 <= 20ms`** (60fps) on Xiaomi Pad 5 Pro.
6. **Touch Target Geometry Without Visual Weight**: **`>= 40px` (`2.5rem`)** on Desktop/Pad and **`>= 44px` (`2.75rem`)** on Phone/coarse pointer across all tabs, avatar items, `⋯` triggers, menu rows, season rows, remove icons, and comment `删除` controls.
7. **Mathematically Proven `320px–1440px` Zero-Overflow**: Explicit pixel budgets verified down to `320×640` (`document.documentElement.scrollWidth <= window.innerWidth`).
8. **Zero DOM/Listener Bloat & `box-sizing` Purity**: Singleton `VideoTileContextMenu` mounted once in `App.vue` (0 DOM & 0 listeners when closed); **ZERO** `box-sizing` declarations anywhere outside `packages/ui/src/styles.css`; `< 0.1px` `.media-entry` / `MediaCover` continuity; full `prefers-reduced-motion: reduce` support.

---

## 1. Following Feed (`/following` — 关注动态) & 5-Item Top Nav

### 1.1 `AppShell.vue` 5-Item Top Navigation — `320px` Mathematical Proof

Navigation expands cleanly from 4 to **5 two-character links**:
`首页` · `动态` · `搜索` · `历史` · `收藏` + right-aligned `设置` (`<Settings />`)

#### Critical Narrow-Viewport Fix (Freeing `40px` Ghost Space!)
Currently `.unavailable { visibility: hidden; pointer-events: none; }` reserves a `40px` invisible hole for `<Play />` even when `MiniPlayerBar` is active or no session exists. On `<= 520px`, switch `.unavailable { display: none; }` so the 5 navigation links breathe cleanly without wasting `40px`!

#### Responsive Breakpoint & Width Budget Table

| Viewport | `.topbar` Padding (Inner W) | `nav` Gap & Font | Per-Link Hit Box | Total Nav + Utilities Width | Spare Room |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **Desktop (`1440px` / `1280px`)** | `0 2.5rem` (`1248px` max) | `gap: 1.75rem`, `0.85rem` | `min: 40×40px` | `~360px` | `> 880px` |
| **Pad Landscape (`1138×710`)** | `0 2rem` (`1074px`), `--bar-height: 3.5rem` | `gap: 1.5rem`, `0.85rem` | `min: 40×40px` | `~340px` | `> 730px` |
| **Pad Portrait (`710×1138`)** | `0 1.5rem` (`662px`) | `gap: 1.25rem`, `0.84rem` | `min: 42×42px` | `~330px` | `> 330px` |
| **Phone (`390×844`)** | `0 1rem` (`358px`) | `gap: 0.65rem`, `0.8rem` | `min: 40×44px` | `5×40 + 4×10.4 + 12 + 40 = 294px` | **`+64px`** |
| **Compact Phone (`360×800`)** | `0 0.85rem` (`333px`) | `gap: 0.5rem`, `0.78rem` | `min: 40×44px` | `5×40 + 4×8 + 8 + 40 = 280px` | **`+53px`** |
| **Extreme (`320×640`)** | `0 0.75rem` (`296px`) | `gap: 0.35rem`, `0.76rem` | `min: 40×44px` | `5×40 + 4×5.6 + 8 + 40 = 270px` | **`+26px`** |

- All 5 links enforce `white-space: nowrap; flex-shrink: 0;` and `:active { opacity: 0.65; }`.
- Even if `<Play />` were visible alongside `<Settings />` at `320px`, `nav a` relaxes `min-width: 2.25rem` (`36px`) at `<= 350px` (`5×36 + 4×5 + 6 + 80 = 286px <= 296px`) — **0px overflow, 0 wrap, 0 clip in 100% of states**.

---

### 1.2 Followed-UP Horizontal Avatar Filter Strip (`FollowingUpStrip.vue`)

**Visual Philosophy**: Calm gallery strip sitting directly on pure `var(--surface)` (`#ffffff` / `#141414`), separated from the video grid below by a single crisp `1px solid var(--line)` hairline. **ZERO** outer card borders, **ZERO** gray background pills, **ZERO** `backdrop-filter`!

```text
  [ ◎ ]     [ ◉• ]    [ ○ ]     [ ○• ]    [ ○ ]                   [ ↻ 刷新 ]
 全部关注   深夜音乐   白噪音    城市留声   木吉他
 ────────────────────────────────────────────────────────────────────────────
```

#### Exact Geometry & Visual States
- **Header Container (`.following-header`)**:
  - `display: grid; grid-template-columns: minmax(0, 1fr) auto; align-items: center; gap: 0.75rem; padding-bottom: 0.85rem; border-bottom: 1px solid var(--line);`
  - Right action: borderless ghost `刷新` button (`<RefreshCw />` + `刷新` label on `>= 600px`, icon-only `44×44px` on `< 600px`; spins smoothly during `refreshing`, disabled against double-tap).
- **Scroll Track (`.up-strip`)**:
  - `display: flex; align-items: flex-start; gap: 0.75rem; overflow-x: auto; overscroll-behavior-x: contain; scrollbar-width: none; padding: 0.2rem 0.1rem;` (`gap: 0.5rem` on Phone `<= 600px`).
  - **Self-contained scroll**: `min-width: 0; max-width: 100%;` guarantees the horizontal strip NEVER pushes `document.documentElement.scrollWidth` past `window.innerWidth`!
- **Individual UP Chip (`.up-chip`, `role="tab"` / `aria-pressed`)**:
  - **Borderless button**: `display: flex; flex-direction: column; align-items: center; gap: 0.35rem; min-width: 3.75rem; max-width: 4.5rem; min-height: 4.25rem; padding: 0.25rem; border: 0; border-radius: var(--ui-radius, .25rem); background: transparent; cursor: pointer; flex-shrink: 0;`
  - **Avatar Circle**: `width: 2.5rem; height: 2.5rem;` (`40×40px` Desktop/Pad, `44×44px` Phone) circular wrap (`border-radius: 50%; background: var(--soft); border: 1px solid var(--line); position: relative;`).
    - First item (`全部关注`): serene monochrome `<Users />` or 4-dot `<LayoutGrid />` icon (`1.05rem`) inside circular ring.
    - Image failure fallback: centered bold initial (`0.88rem font-weight: 600; color: var(--muted)`).
  - **New-Upload Indicator (`hasUpdate === true`)**:
    - Tiny crisp `6px × 6px` monochrome dot anchored at top-right of avatar (`top: 1px; right: 1px; background: var(--ink); border: 1.5px solid var(--surface); border-radius: 50%;`). Zero pulsing neon, zero red notification badge!
  - **Selected State (`.is-active`)**:
    - Avatar ring upgrades smoothly to `outline: 2px solid var(--ink); outline-offset: 2px; border-color: transparent;` (zero layout jitter!).
    - Label shifts from `color: var(--muted); font-weight: 400;` to `color: var(--ink); font-weight: 600;`.
  - **Hover & `:active` Feedback**:
    - Hover: avatar ring subtly darkens (`border-color: var(--focus)`), label turns `var(--ink)`.
    - `:active`: `.up-avatar { transform: scale(0.94); } opacity: 0.78;` (`transform: none` in `prefers-reduced-motion`).
  - **Label**: `font-size: 0.72rem; line-height: 1.3; max-width: 4.25rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; text-align: center;`.

#### End-to-End UX & Edge States (`/following`)
1. **Switching UP Filter**:
   - Instant optimistic active ring shift (`<= 16ms`) → video grid immediately displays matching 8-item `<UiSkeleton />` placeholders (`aspect-ratio: 16/9` + 2 lines) with request sequence token preventing out-of-order race overwrites.
   - Tapping the already-selected UP chip toggles cleanly back to `全部关注`.
2. **Video Grid**:
   - Exact `VideoTile` gallery rhythm (`grid-template-columns: repeat(auto-fill, minmax(15.25rem, 1fr)); gap: 2rem 1.35rem;` Desktop/Pad; `1fr` horizontal thumb-left row on Phone `<= 600px`; `content-visibility: auto; contain-intrinsic-size: auto 16rem;` for locked 60fps scroll).
   - Metadata line: `{authorName} · {playCountLabel} · {pubTimeLabel}` (e.g., `深夜音乐现场 · 12.4万播放 · 2小时前`) — pure dot-separated `0.75rem var(--muted) tabular-nums` text, **zero boxed `[2小时前]` pill**!
   - When filtering by a single UP (`selectedMid !== null`), omit redundant author name from the card meta line and display `{pubTimeLabel} · {playCountLabel}` cleanly!
3. **Edge States**:
   - **Unauthenticated (Guest)**: Centered calm editorial empty state (`min-height: 50vh`) — quiet `<Users />` icon (`1.5rem var(--muted)`), title `登录后查看关注动态`, subtitle `实时追踪关注的音乐与翻唱 UP 主最新投稿`, single primary button `去登录` (`min-height: 2.5rem`).
   - **Empty Feed**: `关注的 UP 主暂无新视频` (or `{upName} 暂无近期视频投稿` + quiet underlined `查看全部关注` link).
   - **Error**: Inline message `动态加载失败` + `重试` button; if refreshing with existing items, preserve existing items and display a flat hairline error strip (`border-bottom: 1px solid var(--line)`) with `重试` so content is never wiped!

---

## 2. Watch Later (稍后再看 — 3rd Tab in `FavoritesPage`)

### 2.1 Seamless 3-Tab Editorial Strip (`favorites/index.vue`)

Replace the 2-tab strip with **3 Borderless Editorial Underline Tabs** sharing one full-width bottom `1px solid var(--line)` rule:
`本地收藏` · `B 站收藏夹` · `稍后再看`

- **320px Width Proof**: `本地收藏` (`53px`) + `B 站收藏夹` (`68px`) + `稍后再看` (`53px`) + `2 × 18px` gap = **`210px <= 293px`** (83px spare room; strictly single row, `min-height: 2.75rem` = `44px` touch target on Phone!).
- Zero 6th topbar navigation item.

### 2.2 Watch Later Flat Toolbar (`WatchLaterView.vue`)

Pure editorial header row (`padding-bottom: 0.85rem; border-bottom: 1px solid var(--line);`, ZERO background card):

```text
Desktop / Pad (>= 600px):
  共 24 个视频                              [ ▷ 播放全部 ]   + 加入队列   清除已看完   ↻
────────────────────────────────────────────────────────────────────────────────────────

Phone (< 600px, 320px & 390px):
  共 24 个视频                                                                        ↻
  [ ▷ 播放全部 ]   + 加入队列   清除已看完
────────────────────────────────────────────────────────────────────────────────────────
```

- **Button Hierarchy** (strictly ONE `primary` CTA per view per Charter §2.1 #3):
  1. **`播放全部`** (`UiButton primary`, `min-height: 2.35rem` Desktop / `2.75rem` Phone, `font-size: 0.8rem`): filters out `invalid` items, replaces queue & starts track 1 immediately.
  2. **`加入队列`** (borderless ghost button: `border: 0; background: transparent; color: var(--muted);`, hover/active `var(--soft)` + `var(--ink)`).
  3. **`清除已看完`** (borderless ghost button: `color: var(--muted);`, disabled with `opacity: 0.4` when `watchedCount === 0`, shows inline spinner while clearing, hover/active turns `var(--ink)`; on success triggers quiet toast `已清除 N 个已看完视频`).
  4. **`刷新`** (`UiIconButton`, `40×40px` / `44×44px` Phone).

### 2.3 Watch Later Video Grid, Progress & Watched State

- **Grid**: Reuses `VideoTile` (`minmax(15.25rem, 1fr)` Desktop/Pad, `1fr` horizontal row on Phone `<= 600px`).
- **Cover Progress Bar**: High-contrast `3px` flush bar along cover bottom (`background: rgba(0,0,0,.55)`, fill `#ffffff`) when `progressPercent > 0`.
- **Watched State (`watched === true`, i.e., `progress == -1` or `>= 95%`)**:
  - Quiet editorial visual cue without loud badges: subtle `opacity: 0.72` on cover (restores to `1` on hover) + clean inline metadata `{authorName} · 已看完` (`0.75rem var(--muted)`).
  - Unfinished progress (`progressMs > 0 && !watched`): `{authorName} · 看到 02:18` (`tabular-nums`, zero boxed pill!).
  - Unwatched (`progressMs === 0`): `{authorName} · {playCountLabel}`.
- **Invalid Video Tile (`invalid === true`)**:
  - Calm `16:9` `--soft` placeholder with centered `已失效` text (zero inner bordered box), muted title, and working single-item `×` remove button so users can clean dead entries!
- **Single-Item Remove (`×`)**:
  - Mounted in `VideoTile` `#actions` (cover top-right, `40×40px` Pad / `44×44px` Phone, hover-reveal on pointer, calm `0.78` opacity on touch, opaque `color-mix(in srgb, var(--surface) 90%, transparent)` — zero `backdrop-filter`!).
  - Optimistic removal immediately fades out item and decrements count; on API error restores item at original position + inline hairline error banner with `重试`.
- **Guest & Empty States**:
  - Unauthenticated: Calm centered prompt `登录后管理 B 站稍后再看` + `去登录` (`primary`).
  - Authenticated Empty: `稍后再看列表为空` + subtle hint `可在任意视频卡片「⋯」或播放页一键加入`.

### 2.4 `VideoInteractBar.vue` Quick Watch-Later Toggle

- Sits seamlessly in the **borderless ghost action strip** alongside `赞`, `投币`, `三连`, `收藏`, `加入队列`:
  - Idle: `<Clock />` + `稍后再看` (`color: var(--muted)`).
  - Active (`watchLaterStore.hasVideo(videoId)`): `<Check />` (or filled `<Clock />`) + `已加稍后再看` (`color: var(--ink); font-weight: 600; background: var(--soft);`).
  - Optimistic toggle `<= 16ms`, rollback on error; guest tap shows inline feedback `登录后可使用稍后再看` + underlined `去登录`.

---

## 3. Cloud Watch History (`/history` — 本地记录 / 云端历史)

### 3.1 Borderless 2-Tab Header (`HistoryPageView.vue`)

Unified hairline editorial header — zero bulky `UiSegmented` box!

```text
Desktop / Pad (>= 680px):
  本地记录     云端历史                           [ 🔍 搜索历史记录_________ ]   清空历史*
  ────────                                        (*仅「本地记录」显示)
────────────────────────────────────────────────────────────────────────────────────────

Phone (< 680px, 320px & 390px):
  本地记录     云端历史                                                          ↻ / 清空*
  ────────
  🔍 搜索历史记录_________________________________________________________________________
```

- **Tab Labels**: Symmetrical `本地记录` | `云端历史` (`aria-label="B 站云端历史"`), borderless underline tabs (`min-height: 2.75rem` Phone, `2.5rem` Desktop/Pad).
- **Safety Rule**: `清空历史` ghost button is **strictly hidden** on the `云端历史` tab (prevents accidental wipe of cross-device Bilibili account history); replaced cleanly by a `RefreshCw` ghost icon button!
- **Filter Input**: Bottom-hairline borderless input (`border: 0; border-bottom: 1px solid var(--line); border-radius: 0; background: transparent;`, focuses to `var(--ink)`), filtering loaded records instantaneously on both tabs.

### 3.2 Grouped Date Sections & Cross-Device Resume Polish

- **Date Headings** (`今天` / `昨天` / `更早`):
  - Flat editorial typography (`font-size: 0.82rem; font-weight: 550; color: var(--muted); letter-spacing: 0.02em; padding-bottom: 0.45rem; border-bottom: 1px solid var(--line);`) — calm separation between temporal groups with zero boxes.
- **Tight Gallery Grid**: `grid-template-columns: repeat(auto-fill, minmax(13.5rem, 1fr)); gap: 1.75rem 1.2rem;` (Desktop/Pad), `1fr` horizontal rows on Phone `<= 600px`.
- **Metadata & Progress**:
  - High-contrast `3px` flush cover bottom progress bar (`#ffffff` on `rgba(0,0,0,.55)`).
  - Pure inline metadata line below title:
    - `{authorName}` on line 1 (`0.75rem var(--muted)`)
    - `看到 04:12 · 18:41` (or `已看完 · 昨天 21:05`) in `0.72rem var(--muted) tabular-nums` — **zero boxed `[看到 04:12]` badge!**
- **Seamless Cloud Resume Handoff**:
  - Clicking an unfinished cloud item (`positionMs > 5000 && !finished`) stores `cloudResumeHint` and transitions smoothly via `MediaCover` morph into `/video/:videoId`, surfacing the flat hairline resume strip `上次看到 04:12 · 继续播放` immediately.
- **Single-Item Cloud Delete (`×`)**:
  - Same touch-safe `40×40px` / `44×44px` top-right cover trigger; optimistic removal calling `history.cloudRemove`, accurate rollback + inline retry banner on failure.
- **Cursor Infinite Scroll**: `IntersectionObserver` sentinel + quiet ghost `加载更多` fallback button + muted end line `已显示全部云端历史`.
- **Unauthenticated State (Cloud Tab only)**: Centered calm prompt `登录后同步其他设备的 B 站观看历史` + `去登录` (`primary`); `本地记录` remains 100% offline-functional with zero login nag.

---

## 4. Video Seasons (`ugc_season` — 合集与分节剧集)

### 4.1 Zero-Box Editorial Integration in `WatchQueuePanel.vue` & `PlayerQueuePanel.vue`

Both Watch Page right rail (`WatchQueuePanel`, Light/Dark theme) and Player dark-glass sidebar (`PlayerQueuePanel`, dark overlay tokens) share the **exact same borderless hairline visual structure**:

```text
  合集 (18)    分 P (2)    播放队列 (6)        ← Borderless compact underline sub-tabs
  ─────────                                      (Omitted completely if ONLY 合集 exists!)
────────────────────────────────────────
  深夜不插电合集 · 第二季               3 / 18
  第一辑：木吉他篇 ▾                 + 加入队列   ← Borderless <UiSelect> (only if sections > 1)
────────────────────────────────────────
┃ 01  晴天 · 乐队不插电现场版            04:28  ← Active: 2px --ink left edge + --soft tint
  02  夜曲 · 钢琴与大提琴室内乐          03:39
  03  搁浅 · 降半音吉他弹唱              04:03
```

#### Visual & Interaction Specs
1. **Tab Logic (Anti-Nesting Discipline)**:
   - If ONLY `season` exists (single-part video, empty manual queue): **hide sub-tab bar completely** — go straight to the Season header!
   - If 2–3 tabs exist (`合集` / `分 P` / `播放队列`): render a compact **borderless underline tab strip** (`font-size: 0.8rem; gap: 1.1rem; min-height: 2.5rem;` Desktop/Pad, `2.75rem` Phone; `border-bottom: 1px solid var(--line);`). Default to `合集` unless manual queue is actively driving playback.
   - On Phone Watch Page (`< 1000px`), the parent 4-tab bar label `选集` automatically hosts this clean flat panel without double-boxed segmented frames!
2. **Season Header**:
   - Row 1: Season title (`0.88rem font-weight: 550; color: var(--ink);` 1-line ellipsis with `title` attribute tooltip) + right-aligned tabular position `3 / 18` (`0.75rem var(--muted) tabular-nums`).
   - Row 2:
     - Left *(only when `sections.length > 1`)*: borderless `<UiSelect>` section switcher (`min-height: 2.5rem; font-size: 0.8rem; color: var(--muted);`).
     - Right: borderless ghost `加入队列` button (`<ListPlus />` + `加入队列`, `min-height: 2.5rem; font-size: 0.78rem; color: var(--muted);`, hover/active `var(--ink)` + `var(--soft)`). Enqueues all flattened episodes + shows quiet toast `已将合集 18 集加入队列`.
3. **Episode List (`.season-list`)**:
   - Bounded scroller in Watch desktop rail (`max-height: 22rem; overflow-y: auto; overscroll-behavior: contain;`) so `相关推荐` stays reachable below; full-height scroller inside Phone `选集` tab and Player sidebar.
   - **Episode Row (`.season-row`)**:
     - `display: grid; grid-template-columns: 1.65rem minmax(0, 1fr) auto; align-items: center; gap: 0.5rem; width: 100%; min-height: 3rem;` (`3.25rem` on Phone!) `padding: 0.45rem 0.5rem; border: 0; border-bottom: 1px solid var(--line); border-left: 2px solid transparent; background: transparent; text-align: left;`
     - Index (`01`, `02`, `tabular-nums`, `0.74rem var(--muted)`), single-line title (`0.83rem var(--ink)`), duration (`04:28`, `0.74rem var(--muted) tabular-nums`).
     - **Active Episode (`ep.videoId === currentVideoId`)**: `border-left-color: var(--ink); background: var(--soft); font-weight: 600;` and auto-scrolled gently into view (`block: 'nearest'`, instant in `prefers-reduced-motion`).
     - **Hover & `:active`**: `background: var(--soft);` on hover; `:active { opacity: 0.72; }`.
   - Clicking any episode calls `mediaStore.remember(...)` + switches playback cleanly (zero broken cover flash).

---

## 5. Comment Deletion & Singleton `VideoTileContextMenu` (`⋯`)

### 5.1 Own-Comment Deletion (`CommentItem.vue` & `CommentSection.vue`)

- **Visibility Guard**: Rendered **strictly** when `authStore.status === 'authenticated' && String(comment.memberMid) === String(authStore.user?.userId)` (both root comments and nested sub-replies). Zero clutter on other users' comments!
- **Trigger Placement & Craft**:
  - Inline at the right of `.comment-meta` (`赞 42    回复    删除`), matching exact ghost action geometry:
    ```css
    .delete-comment-btn {
      min-height: 2.5rem;        /* 2.75rem (44px) on Phone/coarse pointer */
      padding: 0.2rem 0.45rem;
      border: 0;
      border-radius: var(--ui-radius, 0.25rem);
      background: transparent;
      color: var(--muted);
      font-size: 0.75rem;
      cursor: pointer;
    }
    .delete-comment-btn:hover,
    .delete-comment-btn:active {
      background: var(--soft);
      color: #b44137;            /* #e07a70 in Dark theme */
    }
    ```
- **Confirmation Modal (`ModalDialog`)**:
  - Compact monochrome dialog (`width: min(23rem, calc(100% - 2rem))`):
  - Title: `删除评论`
  - Copy: `确定删除这条评论吗？删除后无法恢复。` (`0.86rem var(--muted)`)
  - Actions: `取消` (secondary) + `确认删除` (`UiButton primary`, loading spinner during request, prevents double submit).
- **Optimistic Update & Rollback**:
  - On confirm: immediately removes target comment from DOM + decrements root `total` (or parent `replyCount`).
  - On API error: reinserts comment at exact original index + restores exact count + shows quiet inline error message (`删除失败，请重试`).

---

### 5.2 Zero-DOM-Bloat Singleton `VideoTileContextMenu` (`⋯`)

#### A. Trigger Placement on `VideoTile.vue` — Zero Collision Guarantee!
To guarantee `⋯` **NEVER** overlaps `.duration-badge` (cover bottom-right) or page-specific `#actions` remove buttons (`×` / `Trash2` at cover top-right), `⋯` lives cleanly in the **caption header row** beside the title:

```text
Desktop / Pad Vertical Tile:               Phone (<= 600px) Horizontal Tile:
┌───────────────────────────┐              ┌───────────┐ 晴天 · 乐队不插电   ⋯
│                       [×]*│              │  16:9     │ 现场完整版
│         16:9 Cover        │              │     04:28 │ 深夜音乐现场 · 185万
│                    [04:28]│              └───────────┘
└───────────────────────────┘
晴天 · 乐队不插电现场完整  ⋯               (*#actions on cover top-right only
版（人声伴奏分离练习）                        on History / Local Favs / Watch Later)
深夜音乐现场 · 185万播放
```

#### Exact CSS & Ergonomics (ZERO `box-sizing` Overrides!)
```css
.caption-head {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: start;
  gap: 0.15rem;
}

.tile-menu-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 2.5rem;                 /* 40×40px Desktop & Pad */
  height: 2.5rem;
  min-width: 2.5rem;
  min-height: 2.5rem;
  margin: -0.35rem -0.5rem 0 0;  /* optical flush-right alignment without stealing title width! */
  padding: 0;
  border: 0;
  border-radius: var(--ui-radius, 0.25rem);
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  transition: opacity var(--motion-duration) var(--motion-easing),
              background var(--motion-duration) var(--motion-easing),
              color var(--motion-duration) var(--motion-easing);
}
.tile-menu-btn:hover { background: var(--soft); color: var(--ink); }
.tile-menu-btn:active { background: var(--soft); color: var(--ink); opacity: 1; transform: scale(0.94); }

/* Desktop pointer: serene invisibility at rest, revealed on tile hover/focus/open */
@media (hover: hover) and (pointer: fine) {
  .tile-menu-btn { opacity: 0; }
  .video-tile:hover .tile-menu-btn,
  .video-tile:focus-within .tile-menu-btn,
  .tile-menu-btn[aria-expanded="true"] { opacity: 0.8; }
  .tile-menu-btn:hover,
  .tile-menu-btn[aria-expanded="true"] { opacity: 1; }
}

/* Pad & Phone touch: calm low-contrast visibility at rest, 44×44px on Phone */
@media (hover: none), (pointer: coarse) {
  .tile-menu-btn { opacity: 0.72; }
}
@media (max-width: 600px) {
  .tile-menu-btn {
    width: 2.75rem;
    height: 2.75rem;
    min-width: 2.75rem;
    min-height: 2.75rem;
    margin: -0.35rem -0.45rem 0 0;
  }
}
@media (prefers-reduced-motion: reduce) {
  .tile-menu-btn:active { transform: none; }
}
```
- **Interaction Safety**: `@click.stop="openMenu"` strictly prevents card click navigation and NEVER interferes with `MediaCover` shared-element morphs (`data-media-key` stays untouched).
- **Zero-Bloat Guarantee**: Each `VideoTile` adds ONLY 1 `<button>` — **0 popover DOM, 0 watchers, 0 global listeners** per card!

#### B. Floating Singleton Menu (`VideoTileContextMenu.vue`, Mounted Once in `App.vue`)
- **Surface Craft (ZERO `backdrop-filter` Scroll Tax!)**:
  ```css
  .tile-context-menu {
    position: fixed;
    z-index: 60;
    min-width: 11rem;
    max-width: min(14.5rem, calc(100vw - 16px));
    padding: 0.3rem;
    border: 1px solid var(--line);
    border-radius: var(--ui-radius, 0.25rem);
    background: var(--surface);
    color: var(--ink);
    box-shadow: 0 4px 16px rgba(0, 0, 0, 0.08);
    display: grid;
    gap: 0.1rem;
  }
  :root[data-appearance="dark"] .tile-context-menu {
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.48);
  }
  ```
- **Menu Items (`role="menuitem"`)**:
  - `display: flex; align-items: center; gap: 0.6rem; width: 100%; min-height: 2.5rem;` (`2.75rem` = `44px` on Phone/coarse pointer!) `padding: 0.4rem 0.65rem; border: 0; border-radius: var(--ui-radius, .25rem); background: transparent; color: var(--ink); font-size: 0.84rem; text-align: left; cursor: pointer;`
  - Hover & `:focus-visible`: `background: var(--soft);`
  - `:active`: `background: var(--soft); opacity: 0.72;`
  - Exact 4 Actions:
    1. `<ListStart />` `下一首播放` → inserts immediately after `queueStore.currentIndex` + toast `已设为下一首播放`
    2. `<ListPlus />` `加入队列` → appends to `queueStore` + toast `已加入播放队列`
    3. `<Clock />` `稍后再看` *(or `<Check />` `移出稍后再看` when `watchLaterStore.hasVideo(videoId)`)* → optimistic add/remove + toast `已加入稍后再看` / `已移出稍后再看` (guest → toast `请先登录 B 站账号` + underlined `去登录` action!)
    4. *(Thin `1px solid var(--line)` separator when `authorId` exists)* `<User />` `查看 UP 主` → navigates to `/space/:mid`
- **Smart Positioning & Auto-Dismiss**:
  - Measured on open via `nextTick` + `getBoundingClientRect()`: prefers opening below-right aligned with `anchorRect.right`; flips above `anchorRect.top - menuH - 6` when bottom clearance `< menuH + 12`; clamps strictly inside `[8px, innerWidth - menuW - 8px]` and `[8px, innerHeight - menuH - 8px]`.
  - Closes instantly (unmounting DOM & removing every listener!) on: outside `pointerdown`, `Escape` (restores focus to `anchorEl`), **any scroll** (`window.addEventListener('scroll', close, { capture: true, passive: true })`), `resize`, route change, or Android back gesture.
- **Singleton Action Toast (`.tile-menu-toast`)**:
  - Fixed centered above `MiniPlayerBar` (`bottom: calc(1rem + var(--mini-player-offset, 0px)); z-index: 65;`), opaque monochrome (`background: var(--ink); color: var(--surface); border-radius: var(--ui-radius, .25rem); padding: 0.45rem 0.9rem; font-size: 0.8rem;`), auto-dismisses after `1.8s` (`3.5s` when containing a `去登录` button), respects `prefers-reduced-motion`.

---

## 6. Measurable UXO Acceptance Matrix (Pre-Dev & Post-Build Gate)

All criteria must pass across **`320×640`**, **`360×800`**, **`390×844`**, **`710×1138`**, **`1138×710`**, **`1280×800`**, **`1440×900`** in **Light (`#ffffff`) & Dark (`#141414`)**:

| Gate | Verifiable Assertion | Threshold |
| :--- | :--- | :--- |
| **5-Item Topbar Overflow** | `首页 / 动态 / 搜索 / 历史 / 收藏` + `⚙` single row across `320px–1440px` | `0px` horizontal overflow, `0` line wraps, `>= 40×44px` hit height |
| **Editorial Aesthetic Purity** | Zero outer card borders on UP strip, video grids, Watch Later, Cloud History, Season panel, Comment controls; zero `UiSegmented` bricks on page/panel tabs; zero badge soup | **0** regressions vs `A · 纯白` (`ui-reference.png`) |
| **Explicit `:active` Touch Ergonomics** | Every new interactive control (`up-chip`, underline tab, `⋯`, menu item, season row, comment `删除`, Watch Later buttons) has `:active` visual feedback & required hit area | `>= 40px` Pad / `>= 44px` Phone |
| **60fps Zero Blur-Tax Scroll** | Continuous scroll on `/following`, `/favorites` (稍后再看), `/history` (云端历史), Watch Page w/ Season + Comments; `0` `backdrop-filter` on scrolling/menu layers | **`rAF p99 <= 20ms`** |
| **Singleton Context Menu Hygiene** | 20× open/close & scroll-dismiss cycles across grid pages | **0** hidden popover DOM at rest, **0** leaked listeners, **0px** viewport clipping, **0** collision w/ duration badge or `#actions` |
| **Resilience & Hygiene** | Guest browsing all 5 features; `check:ui-rules`; `prefers-reduced-motion` | **0** non-`border-box` elements, **0** console/WebView errors, **100%** graceful login CTAs & optimistic rollbacks |
