# MiaoMusic Sprint 5 Multi-Device UI/UX Design Specification

- **Document Version**: v1.0 (Phone + Desktop Electron + Pad Editorial Flagship Polish)
- **Owner**: Lead UI/UX Designer (`studio-uiux-designer`)
- **Review Gate**: Independent UX Officer (`studio-uxo`) + Product Director (`studio-pm`) + Chief Architect (`studio-architect`)
- **Aligned Docs**: [`product-principles.md`](./product-principles.md) · [`uiux-redesign-v2.md`](./uiux-redesign-v2.md) · [`sprint-4-uiux-spec.md`](./sprint-4-uiux-spec.md) · [`sprint-5-prd.md`](./sprint-5-prd.md) · [`sprint-5-tech-spec.md`](./sprint-5-tech-spec.md) · [`docs/ui-guidelines.md`](../ui-guidelines.md)
- **Design North Star**: `A · 纯白` (`#ffffff` Light) & Deep Charcoal (`#141414` Dark) Editorial Minimalism
- **Form-Factor Matrix**: **Phone (`320×640`, `360×800`, `390×844`)** · **Xiaomi Pad 5 Pro (`710×1138` Portrait & `1138×710` Landscape)** · **Desktop Electron (`1280×800`, `1440×900`, Compact PiP `420×276` / min `360×240`)**

---

## 0. Permanent Charter Overrides & Non-Negotiable UXO Invariants

> **Critical Charter Overrides over Pre-Charter Drafts in `sprint-5-tech-spec.md`**:
> 1. **100% Plugin-Agnostic Practice Drawer (Charter Law 1)**: `PracticeStudioPanel.vue` MUST NOT contain a hardcoded `'eq'` tab or `EqPanel` import! Its tabs are **`插件` | `循环` | `歌词` | `定时`** rendered as **borderless editorial underline tabs** (NO `UiSegmented` gray brick!). The `插件` tab dynamically lists every installed `.mbplugin` (`org.miaobb.separation`, `org.miaobb.equalizer`, future `org.miaobb.visualizer`, etc.) via the universal plugin host.
> 2. **Dark-Anchored Video Overlays (Charter §2.1 #5)**: The stage floating `A-B` loop capsule and PiP hover controls MUST stay dark-anchored (`rgba(14,14,14,.74)`, `#f5f5f5`, `rgba(255,255,255,.16)`) in **BOTH** Light and Dark app themes — NEVER painting a glaring white pill over video!
> 3. **Exact Dark Surface Parity**: Electron `BrowserWindow.backgroundColor` in Dark Mode uses **`#141414`** (matching `--surface` in `tokens.css` / `product-principles.md` to the exact byte for zero cold-start luminance jump).

**8 Hard UXO Guardrails Enforced Throughout Sprint 5**:
- **Zero `box-sizing` overrides** outside `packages/ui/src/styles.css`.
- **Zero `backdrop-filter` blur tax** on Phone Bottom Nav, docked `MiniPlayerBar`, scrolling grids, or Pad fullscreen Split-View drawer (guaranteed **`rAF p99 <= 20ms`** and **`0` Long Tasks `> 50ms`**!).
- **Strict touch geometry**: `>= 44px` (`2.75rem`) on Phone (`<= 600px`), `>= 40px` (`2.5rem`) on Pad (`601px–1180px`), `>= 36px` on compact Electron PiP (`420×276`).
- **Explicit `:active` tactile feedback** on every tappable control (never relying solely on `:hover`).
- **0px horizontal overflow** mathematically verified across `320px`, `360px`, `390px`, `420px` (PiP), `710px`, `1138px`, `1280px`, `1440px`.
- **`< 0.1px` `.media-entry` stability** & unbroken `MediaCover` morphs (NEVER place `content-visibility: auto` on `.media-entry` or active hero covers).
- **Full `prefers-reduced-motion: reduce` parity** (disables swipe translation lag, slide transitions, and scale micro-animations cleanly).
- **Zero `localStorage` usage** in Web views (`lastFeedCategory` & `mobileNavPosition` persist via `services.settings.update` → SQLite `AppSettings.extra`).

---

## 1. Phone Thumb Bottom Navigation (`<= 600px`) & Touch Gestures

Seamless ergonomic evolution of Sprint 4's 5-item navigation (`首页 / 动态 / 搜索 / 历史 / 收藏`): on `> 600px` (Pad & Desktop) the 5 links remain in the serene topbar; on `<= 600px` (Phone, when `mobileNavPosition !== 'top'`), they drop gracefully into the thumb zone!

### 1.1 Slim Minimalist Phone Topbar (`<= 600px`, Bottom-Nav Mode)

```text
┌────────────────────────────────────────────────────────┐  48px (3rem)
│  MiaoMusic  (or Page Title: 动态 / 搜索 / 历史 / 收藏)    👤   ⚙  │
└────────────────────────────────────────────────────────┘  1px --line (hidden on /home & /search idle)
```

- **Height & Padding**: `--bar-height: 3rem` (`48px`), `padding: 0 1rem` (`0 0.85rem` on `<= 360px`), opaque `background: var(--surface)`.
- **Left Identity**:
  - On `/home`: crisp monochrome wordmark `Miao` (`0.98rem`, `font-weight: 600`, `letter-spacing: -0.02em`, `color: var(--ink)`).
  - On secondary root tabs (`/following`, `/search`, `/history`, `/favorites`, `/settings`): clean current page title (`动态`, `搜索`, `历史`, `收藏`, `设置` — `0.95rem font-weight: 600; color: var(--ink)`).
- **Right Utilities (`.utilities`, `gap: 0.15rem`)**:
  1. **Lightweight Auth Indicator (`44×44px` hit target)**:
     - Authenticated: `22px × 22px` circular avatar (`border: 1px solid var(--line)`, broken-image fallback to `22px` `--soft` circle with bold initial + subtle `5px` `--ink` indicator dot) → `RouterLink to="/settings"` (`aria-label="账号设置：{userName}"`).
     - Guest: quiet outline `<User />` icon (`1.1rem`, `color: var(--muted)`) → `RouterLink to="/login"` (`aria-label="登录 B 站账号"`).
  2. **Settings Gear (`44×44px` hit target)**: `<Settings />` → `RouterLink to="/settings"`.
  - **Touch feedback**: `:active { background: var(--soft); opacity: 0.72; }`.
  - **Width Math at `320px`**: `296px` inner width − `88px` utilities (`2×44px`) − `12px` gap = `196px` left title space (0 clip, 0 overflow).

### 1.2 Phone Bottom Thumb Tab Bar (`.bottom-nav`)

```text
┌────────────────────────────────────────────────────────┐  1px solid var(--line)
│   ──                                                   │  1.5px --ink active top hairline
│   ⌂         ◎         ⌕         ◷         ☆            │  1.15rem Lucide icon
│  首页      动态      搜索      历史      收藏           │  0.66rem label
└────────────────────────────────────────────────────────┘  52px + env(safe-area-inset-bottom)
```

- **Exact CSS Specification (ZERO `backdrop-filter`, ZERO `box-sizing`)**:
  ```css
  .bottom-nav {
    position: fixed;
    left: 0;
    right: 0;
    bottom: 0;
    z-index: 35;
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    height: calc(3.25rem + env(safe-area-inset-bottom, 0px)); /* 52px + safe area */
    padding-bottom: env(safe-area-inset-bottom, 0px);
    background: var(--surface);                               /* 100% opaque — zero blur tax! */
    border-top: 1px solid var(--line);
    transition: transform var(--motion-duration) var(--motion-easing),
                opacity var(--motion-duration) var(--motion-easing);
  }
  .bottom-tab {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.18rem;
    min-height: 3.25rem;                                      /* 52px >= 44px */
    padding: 0.25rem 0;
    color: var(--muted);
    text-decoration: none;
    transition: color var(--motion-duration) var(--motion-easing);
  }
  .bottom-tab svg { width: 1.15rem; height: 1.15rem; stroke-width: 1.6; }
  .bottom-tab span { font-size: 0.66rem; line-height: 1.1; font-weight: 450; white-space: nowrap; }
  .bottom-tab.router-link-active { color: var(--ink); }
  .bottom-tab.router-link-active span { font-weight: 600; }
  .bottom-tab.router-link-active svg { stroke-width: 1.9; }
  .bottom-tab::before {
    content: '';
    position: absolute;
    top: -1px;
    left: 50%;
    width: 1.5rem;
    height: 1.5px;
    background: var(--ink);
    transform: translateX(-50%) scaleX(0);
    transition: transform var(--motion-duration) var(--motion-easing);
  }
  .bottom-tab.router-link-active::before { transform: translateX(-50%) scaleX(1); }
  .bottom-tab:active { opacity: 0.65; }
  .bottom-tab:active svg { transform: scale(0.92); }
  @media (prefers-reduced-motion: reduce) {
    .bottom-nav, .bottom-tab::before { transition: none; }
    .bottom-tab:active svg { transform: none; }
  }
  ```
- **5-Item Thumb Hit-Target Proof**:
  - `320px` width: `64px × 52px` per tab (145% of `44px` minimum!)
  - `360px` width: `72px × 52px` per tab
  - `390px` width: `78px × 52px` per tab
- **Smooth Collapse / Hide Rules**:
  - Hidden (`transform: translateY(100%); opacity: 0; pointer-events: none;` + `inert` + `aria-hidden="true"`) when:
    1. `immersive === true` (Fullscreen player or Desktop PiP), **OR**
    2. Current route is the Watch Stage (`/video/:id`) — Watch Page already has `← 返回` and needs every vertical pixel for player + interact strip + 4-tab comments/lyrics!
  - Always visible on the 5 primary routes (`/home`, `/following`, `/search`, `/history`, `/favorites`) as well as `/space/:mid` and `/settings` (unless `mobileNavPosition === 'top'`).

### 1.3 Exact Stacking Math: `MiniPlayerBar` Docked Flush Above Bottom Nav

When a playback session is active off the Watch Page on Phone (`<= 600px`), `MiniPlayerBar` docks **directly onto the top `1px` hairline of `.bottom-nav`** — zero floating shadow gap, zero double safe-area padding, zero overlap!

```text
┌────────────────────────────────────────────────────────┐  scroll content clears >= 20px above!
│  [ Last Video Tile / List Row ]                        │
├────────────────────────────────────────────────────────┤  1.5px --ink progress hairline flush on 1px --line
│  [16:9]  晴天 · 乐队不插电现场版        ⏸   ⏭   ≡   × │  MiniPlayerBar: 56px (3.5rem), opaque --surface
├────────────────────────────────────────────────────────┤  1px --line shared divider
│   ⌂         ◎         ⌕         ◷         ☆            │  Bottom Nav: 52px + safe-area, opaque --surface
│  首页      动态      搜索      历史      收藏           │
└────────────────────────────────────────────────────────┘
```

#### Unified `.shell` CSS Stacking Variables (Single Source of Truth)

| Mode / Viewport | `--bottom-nav-offset` | `--mini-player-offset` | `--bottom-chrome-offset` (`PageFrame` bottom pad = `+ 1.25rem`) |
| :--- | :--- | :--- | :--- |
| **Desktop / Pad (`> 600px`)**, no MiniPlayer | `0px` | `0px` | `0px` |
| **Desktop / Pad (`> 600px`)**, MiniPlayer active | `0px` | `3.75rem` (`60px`) | `3.75rem` (`60px`) |
| **Phone (`<= 600px`, Bottom Nav)**, Watch / Immersive | `0px` | `0px` | `0px` |
| **Phone (`<= 600px`, Bottom Nav)**, no MiniPlayer | `calc(3.25rem + env(safe-area-inset-bottom, 0px))` | `0px` | `calc(52px + safe-area)` |
| **Phone (`<= 600px`, Bottom Nav)**, MiniPlayer active | `calc(3.25rem + env(safe-area-inset-bottom, 0px))` | `3.5rem` (`56px`) | `calc(108px + safe-area)` |
| **Phone (`<= 600px`, Top Nav opt-out)**, MiniPlayer active | `0px` | `calc(3.5rem + env(safe-area-inset-bottom, 0px))` | `calc(56px + safe-area)` |

- **`MiniPlayerBar` on `<= 600px`**:
  - `position: fixed; left: 0; right: 0; bottom: var(--bottom-nav-offset, 0px); z-index: 36;`
  - `background: var(--surface);` (**100% opaque** — removes `backdrop-filter: blur(14px)` scroll blur tax!).
  - When `--bottom-nav-offset` is active (bottom nav visible): `padding-bottom: 0;` (bottom nav owns safe-area). When `mobileNavPosition === 'top'`: `padding-bottom: env(safe-area-inset-bottom, 0px);`.
  - **Phone Controls Width Proof (`320px` & `390px`)**:
    - `390px`: padding `0 0.5rem` (`374px` inner), cover `48×27px` (`3rem`), 4 buttons (`⏸ ⏭ ≡ ×` at `44×44px` = `176px`) → **`134px` crisp title space**.
    - `320px`: hide `Next` icon button at `<= 360px` (user still has **swipe left/right** on `.mini-main` + Queue drawer!) → 3 buttons (`⏸ ≡ ×` = `132px`) → **`116px` crisp title space**, **0px overflow**, every tap target `44×44px`!
- **Phone Touch Gestures**:
  - **MiniPlayer Horizontal Swipe (`prev` / `next`)**: Lock horizontal axis when `|dx| > 10 && |dx| > |dy| * 1.3`; subtle visual displacement `translateX(clamp(-32px, dx * 0.4, 32px))` on `.mini-meta` (`0px` under `prefers-reduced-motion`); release at `|dx| >= 50px` triggers `next`/`prev` + cancels click navigation.
  - **Bottom Sheet Swipe-Down (`UiDrawer` / `ModalDialog[swipe-dismiss]`)**: Centered `2rem × 0.25rem` monochrome handle (`background: var(--line)`); when `dialog.scrollTop <= 0` and vertical drag `dy >= 60px`, dismisses cleanly (`translateY(min(dy, 220px))` live follow, instant in reduced-motion).
- **P1 Escape Hatch (`SettingsPageView.vue`)**:
  - Flat `.setting-row` visible on touch/narrow viewports (or globally): `移动端导航栏` → clean `<UiSelect>` (`自动（窄屏底部）` / `底部导航` / `顶部导航`), persisted via `services.settings.update({ mobileNavPosition })`.

---

## 2. Desktop Electron Native Ergonomics (`1280×800` / `1440×900` / PiP `420×276`)

### 2.1 Subtle Desktop-Only PiP Toggle in `PlayerView.vue`

- **Visibility Guard**: Rendered **strictly** when `desktopMiniSupported === true` (`app.platform === 'desktop'`). Zero DOM elements and zero clutter on Web, Xiaomi Pad 5 Pro, or Phone!
- **Placement**: `.overlay-top` right cluster, quietly placed between `纯听` and `?`:
  - `40×40px` borderless monochrome ghost button (`<PictureInPicture2 />`, `color: rgba(255,255,255,.86)`, hover `rgba(255,255,255,.14)`, `:active { transform: scale(0.94); }`, `aria-label="小窗置顶"`, `title="小窗置顶 (Ctrl+Shift+M)"`).
- **Keyboard Shortcut**: `Ctrl+Shift+M` (`Cmd+Shift+M` on macOS) toggles PiP from any route when `player.session` exists.

### 2.2 Compact Always-on-Top PiP Window Mode (`420×276`, Min `360×240`)

When `player.desktopMiniMode === true`, Electron resizes the window to `420×276` anchored bottom-right (`24px` screen margin, `alwaysOnTop(true, 'floating')`), while `<MediaPlayer>` teleports cleanly to `body` with **0ms audio/video dropout**.

```text
  At Rest (cursor outside / idle 2s)           On Hover / Focus (420×276 or 360×240)
┌────────────────────────────────────┐     ┌────────────────────────────────────┐
│                                    │     │ 晴天 · 乐队不插电现场版…        ⤢ │ Top: 36px
│                                    │     │                                    │
│        Pure 16:9 Stage or          │     │          Pure 16:9 Stage           │
│     Compact AudioFocus Cover       │     │                                    │
│     (1-line active lyric only)     │     │      童年的荡秋千 随记忆一直晃     │ ≥10px clear
│                                    │     │ ━━━━━━━━━━━○────────────────────── │ 2px track
│                                    │     │  ⏸   ⏭   02:18 / 04:28         🔊 │ Bottom: 36px
└────────────────────────────────────┘     └────────────────────────────────────┘
```

#### Exact PiP Stage Styling & Zero-Overflow Math (`360×240` Minimum!)
- **Pure Rest State**: After `1.8s` without pointer movement (while playing), both top & bottom hover overlays fade to `opacity: 0; pointer-events: none;`, leaving 100% pure unobstructed video (or compact `AudioFocusStage` with `4.5rem` cover + 1-line title + 1-line active lyric).
- **Hover Top Bar (`.pip-top`)**:
  - `padding: 0.4rem 0.5rem 1.25rem; background: linear-gradient(to bottom, rgba(0,0,0,.72), transparent);`
  - Left: truncated title (`0.74rem`, `rgba(255,255,255,.84)`, `flex: 1; min-width: 0;`).
  - Right: **1 single button** — `还原主窗口` (`<Maximize2 />`, `36×36px`, `aria-label="还原主窗口"`).
  - *Hidden in PiP*: Back arrow, `纯听`, `?`, `A-B` pill, Sleep Timer pill, `···` drawer trigger, `DanmakuComposer`, `CC` button — **ZERO clutter!**
- **Hover Bottom Bar (`.pip-controls`)**:
  - `padding: 1.4rem 0.5rem 0.4rem; background: linear-gradient(to top, rgba(0,0,0,.78), transparent);`
  - **Scrubber**: `2px` crisp monochrome `#ffffff` track centered inside a `1.75rem` (`28px`) pointer hit-band (zero thumb jumpy clutter, hover reveals `10px` white dot).
  - **Control Row (`.pip-row`)**:
    - Left: `Play/Pause` (`36×36px`) + `Next` (`36×36px`, only if `canNext`) + `02:18 / 04:28` (`0.7rem tabular-nums`, `color: rgba(255,255,255,.88)`).
    - Right: `Mute/Unmute` (`36×36px`).
  - **Width Proof at `360×240` minimum**: `16px (padding) + 36 (play) + 36 (next) + 74 (time) + 36 (mute) + 12 (gaps) = 210px <= 360px` (**+150px spare room, 0px overflow!**).
- **PiP `SubtitleOverlay`**:
  - Strictly clamped to **1 line** (`-webkit-line-clamp: 1`, `font-size: 0.76rem`, `padding: 0.2rem 0.55rem`), lifts smoothly `>= 10px` above `.pip-controls` when hovered.
- **Dark Cold-Start & Keyboard Polish (`1280×800` / `1440×900`)**:
  - `apps/desktop/src/window-state.mjs` `resolveBackgroundColor`: `#141414` (Dark) / `#ffffff` (Light) — exact match to CSS `--surface` (zero startup flash).
  - Global `:focus-visible { outline: 2px solid var(--focus); outline-offset: 2px; }` + `ArrowUp`/`ArrowDown`/`Enter`/`Esc` keyboard navigation across queues, lyrics, search suggestions, and `CommandPalette`.

---

## 3. Pad Unified Practice Drawer (`710×1138` Portrait & `1138×710` Landscape)

### 3.1 Strictly Plugin-Agnostic `PracticeStudioPanel.vue` (Charter Law 1!)

Instead of splitting practice tools across multiple bottom-bar buttons or hardcoding DSP panels into Core, `PracticeStudioPanel.vue` provides **one calm monochrome workspace** with **4 symmetrical 2-character borderless underline tabs**:

```text
┌─────────────────────────────────────┐  width: 22rem (352px) on Pad/Desktop
│ 唱练与工具                        × │  header: 3.25rem, borderless
│ 插件     循环     歌词     定时       │  4× 2-char borderless underline tabs
│ ────                                │  1.5px #ffffff active underline
├─────────────────────────────────────┤  1px rgba(255,255,255,.12) hairline
│                                     │
│ [Tab: 插件]                         │  Dynamically lists ALL installed .mbplugin!
│   人声分离               未开启  >   │  (org.miaobb.separation)
│   ─────────────────────────────     │
│   均衡器与声场           已开启  >   │  (org.miaobb.equalizer)
│   ─────────────────────────────     │
│   (未来第三方插件自动呈现于此)        │  1 tap -> loads plugin panel.html w/ ← 返回
│                                     │
│ [Tab: 循环] -> LoopPanel (A/B + 书签)│
│ [Tab: 歌词] -> SubtitleLyricsPanel  │
│ [Tab: 定时] -> SleepTimerPanel      │
└─────────────────────────────────────┘
```

#### Visual & UX Craft
- **4-Tab Strip Width Proof (Inside `22rem` = `352px` Drawer & `320px` Phone Sheet)**:
  - Inner width at `320px`: `288px`.
  - 4 tabs (`插件`, `循环`, `歌词`, `定时`) × `flex: 1`: `72px` per tab (`min-height: 2.75rem` = `44px` on Phone, `2.5rem` = `40px` on Pad/Desktop) — **0 wrap, 0 scroll, symmetrical Swiss grid!**
  - Active indicator dot (`4px` `#ffffff` dot beside tab label) when a tool in that tab is active (e.g., an audio plugin is active on `插件`, A-B loop is active on `循环`, CC active on `歌词`, countdown active on `定时`).
- **1–2 Tap Reach & Session Memory**:
  - `PlayerView` bottom bar keeps its serene `ui-reference.png` `05` calm: tapping `···` (or the dedicated compact Practice icon when wide, with tiny `4px` active dot if any tool is running) opens directly to `playerStore.lastStudioTab`!
  - Full `···` Hub remains reachable for playback settings (`弹幕设置`, `播放队列/合集`, `画质`, `音质`, `倍速`) — or cleanly offers `唱练与工具` right at the top so every tool is 1–2 taps away!
- **Non-Blocking Shortcuts**: `Space`, `←/→`, `A`, `B`, `X` remain 100% live while `PracticeStudioPanel` is open (automatically yielding when typing inside a bookmark input).

### 3.2 Pad Landscape Fullscreen Split-View (`1138×710`) vs Portrait (`710×1138`) & Phone (`<= 600px`)

| Viewport & Mode | Drawer Geometry | Backdrop & Surface | Stage Behavior |
| :--- | :--- | :--- | :--- |
| **Pad Landscape (`1138×710`) & Desktop Fullscreen (`>= 960px`)** | Docked right column `width: 22rem` (`352px`), `position: relative` inside CSS Grid `minmax(0, 1fr) 22rem` | Pure matte `#141414` + `border-left: 1px solid rgba(255,255,255,.12)` (**ZERO `backdrop-filter`!**) | Left `786px` (`1fr`) resizes cleanly — video & `AudioFocusStage` stay 100% centered and unobstructed! |
| **Pad Portrait (`710×1138`) & Embedded Watch (`> 600px`)** | Right overlay drawer `width: min(22rem, 86vw)` | Opaque `rgba(18,18,18,.96)` + `border-left: 1px solid rgba(255,255,255,.12)` | Dismissible via backdrop tap, `Esc`, or `×`; stage untouched underneath |
| **Phone (`<= 600px`)** | Bottom sheet (`max-height: 78dvh`, `border-radius: .75rem .75rem 0 0`) w/ centered grabber pill + swipe-down (`>= 60px`) | Opaque `#161616` + `border-top: 1px solid rgba(255,255,255,.14)` | Smooth slide-up (`0s` in reduced-motion); all controls `>= 44px` |

### 3.3 Stage Persistent Compact `A-B` Loop Capsule (Dark-Anchored!)

Whenever `loopA !== null && !desktopMini`, display a restrained dark-anchored monochrome capsule in `.overlay-top` (left side in embedded mode, right of `←` in fullscreen — never colliding with `.hud-toast` at top-center or `纯听` at top-right!):

```css
.ab-stage-pill {
  display: inline-flex;
  align-items: center;
  border: 1px solid rgba(255, 255, 255, 0.18);
  border-radius: var(--ui-radius, 0.25rem);
  background: rgba(14, 14, 14, 0.74);         /* ALWAYS dark over video — even in Light Mode! */
  color: #f5f5f5;
  overflow: hidden;
  font-size: 0.74rem;
  font-variant-numeric: tabular-nums;
}
.ab-pill-main {
  min-height: 2.5rem;                         /* 44px on <= 600px */
  padding: 0 0.55rem;
  border: 0;
  background: transparent;
  color: inherit;
  cursor: pointer;
}
.ab-pill-clear {
  min-width: 2.5rem;                          /* 44px on <= 600px */
  min-height: 2.5rem;
  padding: 0;
  border: 0;
  border-left: 1px solid rgba(255, 255, 255, 0.14);
  background: transparent;
  color: rgba(255, 255, 255, 0.72);
  cursor: pointer;
}
.ab-pill-main:hover, .ab-pill-clear:hover { background: rgba(255, 255, 255, 0.12); color: #ffffff; }
.ab-pill-main:active, .ab-pill-clear:active { opacity: 0.7; }
```
- **Copy**:
  - A set only: `A 01:12 – …`
  - Active A-B (`> 480px`): `A-B 01:12–01:48 · ×3`
  - Compact (`<= 480px`): `A-B · ×3` (0 collision with top-right `纯听`!).
- **Interaction**: Tapping `.ab-pill-main` opens `PracticeStudioPanel` directly on `循环`; tapping `.ab-pill-clear` clears loop immediately with subtle toast `已清除 A-B 循环`.

---

## 4. Space & Interact Polish + Complete Dark Mode Mirror Check

### 4.1 Cross-Page Editorial Refinements (Closing UXO Baseline P1-4 / P2-4)

1. **Topbar Auth Status Indicator (`AppShell.vue` — Desktop, Pad & Phone)**:
   - Quietly positioned left of `<Settings />` (`40×40px` Desktop/Pad, `44×44px` Phone).
   - Logged in: `22px` circular avatar (`border: 1px solid var(--line)`) or initial circle with subtle `5px` `--ink` status dot → `/settings`.
   - Guest: outline `<User />` (`var(--muted)`, hover `var(--ink)`) → `/login`. Zero heavy boxed "登录" button!
2. **`VideoInteractBar.vue` (Pad Landscape Single-Row & Phone Crisp Rhythm)**:
   - Borderless ghost strip: `👍 14.3万` · `🪙 6.8万` · `✨ 三连` · `☆ 9.5万` · `≡+ 队列` · `🕒 稍后再看` (from Sprint 4).
   - `BV1...` stays as subtle clickable inline text inside `.meta-strip` (zero boxed copy button, zero dangling trailing `·` on line wrap!).
   - Pad Landscape (`1138×710`) & Desktop (`>= 1000px`): fits cleanly on **1 single serene row** with zero wrap.
   - Phone (`390px` & `320px`): every button retains `min-height: 2.75rem` (`44px`) and crisp `:active` fill (`background: var(--soft); opacity: 0.72;`).
3. **`SpacePageView.vue` + `VideoTile.vue` Author De-duplication**:
   - Pass `:subtitle="video.pubdateLabel" hide-author` on every tile inside `SpacePageView`, rendering `2026-12-06 · 185万播放` instead of repeating the page owner's nickname on every single card.
4. **Home Last-Category Memory**:
   - Persists `lastFeedCategory` via `services.settings.update({ lastFeedCategory })` so opening the app lands directly on the user's preferred music/live tab with zero flash.

### 4.2 Complete Dark Mode Mirror Audit Checklist (`#141414` Surface)

Every surface MUST achieve exact editorial symmetry between **`A · 纯白` (`#ffffff`)** and **Deep Charcoal (`#141414`)** across Desktop, Pad, and Phone:

| Surface / Element | Light (`A · 纯白`) | Dark (Deep Charcoal) | Contrast / Parity Gate |
| :--- | :--- | :--- | :--- |
| **App Canvas & Electron Cold-Start** | `#ffffff` | `#141414` | **0ms** white flash on Dark cold-start |
| **Primary Ink (`--ink`)** | `#171717` (`17.9:1`) | `#eeeeee` (`15.8:1`) | WCAG AAA legibility |
| **Secondary Muted (`--muted`)** | `#6e6e6e` (`5.1:1`) | `#9a9a9a` (`6.6:1`) | WCAG AA `>= 4.5:1` across all metadata & inactive tabs |
| **Hairlines (`--line`)** | `#eaeaea` | `#2b2b2b` | Subtle, visible structural rhythm without harsh bright white lines |
| **Hover / Active Surface (`--soft`)** | `#f5f5f5` | `#202020` | Clear tactile lift in both themes |
| **Phone Bottom Nav + Docked MiniPlayer** | `#ffffff` opaque + `#eaeaea` top hairline + `#171717` progress | `#141414` opaque + `#2b2b2b` top hairline + `#eeeeee` progress | Zero `backdrop-filter`, zero floating gap, `>= 10:1` icon contrast |
| **Player Stage / A-B Capsule / PiP Controls** | Dark-anchored `rgba(14,14,14,.74)` + `#f5f5f5` | Dark-anchored `rgba(14,14,14,.74)` + `#f5f5f5` | **Zero bright-white capsules over video in Light Mode!** |
| **Pad Fullscreen Split Practice Drawer** | Matte `#141414` + `rgba(255,255,255,.12)` border | Matte `#141414` + `rgba(255,255,255,.12)` border | Seamless frame continuity beside video stage |
| **Modals / Bottom Sheets / Context Menus** | `#ffffff` + `#eaeaea` border + `0 12px 36px rgba(0,0,0,.14)` | `#181818` + `#2b2b2b` border + `0 16px 48px rgba(0,0,0,.55)` | Crisp separation without glowing light borders |
| **Error Accent** | `#b44137` (`5.5:1` on `#fff`) | `#e07a70` (`6.2:1` on `#141414`) | Accessible semantic contrast in both themes |

---

## 5. Measurable UXO Design Gate & `tool/perf-audit.mjs` Acceptance Matrix

| Gate | Verifiable Assertion | Threshold |
| :--- | :--- | :--- |
| **Phone Bottom Nav & Stacking** | `320×640`, `360×800`, `390×844` (Light & Dark, MiniPlayer ON/OFF): 5 bottom tabs `>= 64×52px`, flush `MiniPlayerBar` stacking, `PageFrame` bottom clearance `>= 12px` | `0px` overflow, `0` obscured items, `0` controls `< 44px` |
| **Desktop PiP (`420×276` & `360×240`)** | Hover controls fit cleanly (`210px <= 360px`), PiP button hidden on non-Desktop, 0ms audio dropout on toggle, Dark cold-start `#141414` | `0px` overflow, `0ms` dropout, `0` white flash |
| **Pad Plugin-Agnostic Practice Drawer** | `710×1138` & `1138×710`: 4 borderless underline tabs (`插件 / 循环 / 歌词 / 定时`), `0` hardcoded EQ/DSP in Core, `1138×710` fullscreen split unobstructed, dark-anchored `A-B` capsule | `>= 40px` touch targets, `0` blocked shortcuts (`Space/A/B/X`) |
| **Zero-Jank Performance (`perf-audit.mjs`)** | 6 viewports × 2 themes scrolling + 50-hop navigation + `0` `backdrop-filter` on scrolling/bar chrome | **`rAF p99 <= 20ms`**, **`0` Long Tasks `> 50ms`**, heap delta `<= 15%`, `commentsStore <= 20` |
| **Hygiene & Accessibility** | `npm --prefix apps/web run check:ui-rules` + `check:architecture` + `prefers-reduced-motion` | **`0` non-`border-box`**, **`0` `localStorage`**, **`0` console/WebView errors** |
