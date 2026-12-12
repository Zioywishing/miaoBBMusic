# MiaoMusic Sprint 5 Technical Blueprint (`sprint-5-tech-spec.md`)

- **Version**: v1.0
- **Author**: Chief Architect (`studio-architect`)
- **Target Git Branch**: `sprint/5-multidevice-perf` (branched from merged Sprint 4 `main`)
- **PRD Reference**: [`docs/sprints/sprint-5-prd.md`](./sprint-5-prd.md)
- **Prerequisite Baselines**: Sprint 2 Persistent Mini-Player (`player.visibility`), Sprint 3 Practice Studio (`SubtitleLyricsPanel`, SQLite `loop_bookmarks`, `AudioFocusStage`), Sprint 4 Social/WatchLater (`FollowingPage`, singleton `VideoTileContextMenu`).

---

## 0. Codebase Invariants & Non-Negotiable Guardrails

Every engineer on Sprint 5 **MUST** preserve all repository invariants:
1. **`check:architecture` (`apps/web/scripts/check-architecture.mjs`)**:
   - **Zero relative imports** (`../` or `./`) in `apps/web/src` — always use `@/` or `@contracts/`.
   - **Zero direct Web I/O** (`fetch`, `localStorage`, `sessionStorage`, `indexedDB`, `caches`, `WebSocket`) outside `apps/web/src/hybrid/` and `apps/web/src/playback/`.
     - **CRITICAL**: Home last-category memory (`lastFeedCategory`) and mobile nav preference (`mobileNavPosition`) **MUST** persist via `services.settings.update(...)` → SQLite `AppSettings.extra` (NEVER `localStorage`!).
   - **Zero Store → Service/Hybrid/Contract imports**: Pinia stores remain 100% pure state containers.
   - **Zero `playback/` → `pages|plugins|stores|services|hybrid` imports**.
2. **`check:ui-rules` (`apps/web/scripts/check-ui-rules.mjs`) & `AGENTS.md`**:
   - **ZERO `box-sizing` / `boxSizing` declarations** anywhere outside `packages/ui/src/styles.css`.
   - **ZERO `v-html`**, **ZERO H5 `requestFullscreen()`**, **ZERO implementation jargon** in UI templates.
   - **Monochrome aesthetic**: strictly `--ink`, `--muted`, `--line`, `--surface`, `--soft`, `--focus` across Light & Dark themes.
3. **Rust & Electron Packaging Safety**:
   - `#![forbid(unsafe_code)]` intact in `native/core`; all settings extensions use existing `AppSettings.extra` (`#[serde(default, flatten)]`).
   - **Electron ASAR completeness**: Every new `.mjs` module added under `apps/desktop/src/` **MUST** be added to `apps/desktop/package.json` → `build.files` so packaged Linux AppImages never crash with `ERR_MODULE_NOT_FOUND`.
4. **Core Media Stability**:
   - `.media-entry` `< 0.1px` layout stability & `MediaCover` morphs preserved (NEVER apply `content-visibility: auto` to `.media-entry` or `<MediaCover>` inside `VideoDetailPage`!).
   - Zero degradation to Vocal Separation 2.2.0 WebGPU/cache pipeline & 60fps A/V sync.

---

## 1. Shared Contracts, Settings & Store Extensions (Stage 0 Prerequisite)

### 1.1 TypeScript RPC Contracts (`packages/contracts/src/app-methods.ts`)

Extend `SettingsDto`, `SettingsPatchDto`, and `NativeMethodMap` (100% backwards-compatible):

```ts
export type FeedCategoryDto = 'rcmd' | 'popular' | 'music' | 'cover' | 'performance' | 'live'
export type MobileNavPositionDto = 'auto' | 'bottom' | 'top'

export interface SettingsDto {
  // ...existing fields...
  lastFeedCategory?: FeedCategoryDto
  mobileNavPosition?: MobileNavPositionDto
}

export interface SettingsPatchDto {
  // ...existing fields...
  lastFeedCategory?: FeedCategoryDto | null
  mobileNavPosition?: MobileNavPositionDto | null
}

// Add to NativeMethodMap:
export interface NativeMethodMap /* ... */ {
  // Desktop-only compact always-on-top mini-window (no-op on web/mobile)
  'window.miniMode': {
    request: { enabled: boolean }
    response: { enabled: boolean; supported?: boolean }
  }
  // Desktop-only global media-key registration gate (avoids hijacking other apps when idle)
  'window.mediaKeysActive': {
    request: { active: boolean }
    response: { active: boolean; registered?: string[] }
  }
}
```

### 1.2 Rust Host Settings Allowlist (`native/host/src/host.rs`)

Because `AppSettings` in `native/core/src/infrastructure/storage/sqlite.rs` already defines `#[serde(default, flatten)] pub extra: BTreeMap<String, Value>`, **zero `native/core` changes** are required. In `native/host/src/host.rs`:
- Extend the allowlist in both `update_settings()` and `settings_dto()` to include `"lastFeedCategory"` and `"mobileNavPosition"`:
  ```rust
  const SETTINGS_EXTRA_KEYS: [&str; 7] = [
      "themeMode",
      "autoNext",
      "playMode",
      "danmaku",
      "audioEffects",
      "lastFeedCategory",
      "mobileNavPosition",
  ];
  ```
- Validate enum values defensively in `update_settings()`: ignore unrecognized strings rather than failing the patch so forward/backward schema evolution never breaks persistence.

### 1.3 Service & Store Contracts

- **`apps/web/src/services/NativeServices.ts`**:
  Add `readonly window` namespace (delegating to `#transport.request` and gracefully degrading when unsupported):
  ```ts
  readonly window = {
    setMiniMode: (enabled: boolean): Promise<{ enabled: boolean; supported?: boolean }> =>
      call(() => this.#transport.request('window.miniMode', { enabled }))
        .catch(() => ({ enabled: false, supported: false })),
    setMediaKeysActive: (active: boolean): Promise<{ active: boolean }> =>
      call(() => this.#transport.request('window.mediaKeysActive', { active }))
        .catch(() => ({ active: false })),
  }
  ```
- **`apps/web/test-support/MockNativeTransport.ts`**:
  Handle `'window.miniMode'` (tracks `#miniMode` boolean, returns `{ enabled, supported: true }`) and `'window.mediaKeysActive'` (tracks `#mediaKeysActive`, returns `{ active }`), plus persist `lastFeedCategory` & `mobileNavPosition` in `#updateSettings`.
- **`apps/web/src/stores/settings.ts` & `apps/web/src/types/app.ts`**:
  Add `lastFeedCategory: FeedCategory` (default `'rcmd'`) and `mobileNavPosition: 'auto' | 'bottom' | 'top'` (default `'auto'`) with enum normalization in `normalizeSettings`.
- **`apps/web/src/stores/player.ts`**:
  Add two pure reactive fields & actions:
  ```ts
  export type PracticeStudioTab = 'stems' | 'eq' | 'loop' | 'lyrics'
  // state:
  desktopMiniMode: boolean // default false
  lastStudioTab: PracticeStudioTab // default 'stems'
  // actions:
  setDesktopMiniMode(enabled: boolean) { this.desktopMiniMode = enabled }
  setLastStudioTab(tab: PracticeStudioTab) { this.lastStudioTab = tab }
  ```
  Reset `this.desktopMiniMode = false` inside `replace(null)` so closing playback exits mini-window state cleanly.

---

## 2. Pillar 1 — Phone-First Thumb Ergonomics (`<= 600px`) & Touch Gestures

### 2.1 Responsive Shell & Bottom Navigation (`AppShell.vue` + `PageFrame.vue`)

**Props on `AppShell.vue`**:
```ts
defineProps<{
  hasPlayer?: boolean
  miniPlayerVisible?: boolean
  immersive?: boolean
  authenticated?: boolean
  userName?: string
  userAvatarUrl?: string
  mobileNavPosition?: 'auto' | 'bottom' | 'top' // default 'auto'
}>()
```

**Navigation Mode Resolution**:
- CSS class on `.shell`:
  - `nav-mode-auto` (default): `<= 600px` renders slim topbar + fixed bottom 5-tab bar; `> 600px` renders classic top nav bar.
  - `nav-mode-bottom`: forces bottom tab bar on `<= 750px` (phones & narrow portrait tablets).
  - `nav-mode-top`: keeps classic top nav even on `<= 600px` (P1 user preference escape hatch).
- **Phone Slim Topbar (`<= 600px`, bottom mode, non-immersive)**:
  - `--bar-height: 3.25rem`, horizontal padding `0 1rem`.
  - Left: crisp page title / `MiaoMusic` monochrome wordmark (`font-size: 0.95rem; font-weight: 600; color: var(--ink)`), resolved from `route.meta.title` or route name (`首页 / 动态 / 搜索 / 历史 / 收藏 / 视频 / UP 主空间 / 设置`).
  - Right (`.utilities`):
    1. **Lightweight Auth Indicator**: `RouterLink` (`width: 2.75rem; height: 2.75rem`, `>= 44×44px`) → `/settings` when `authenticated` (`22px` circular monochrome-bordered avatar `<img>` or `8px` solid `--ink` dot + `aria-label="账号设置：${userName}"`), or `/login` when guest (outline `User` icon + `aria-label="登录 B 站账号"`).
    2. **Settings Icon**: `RouterLink to="/settings"` (`2.75rem × 2.75rem`).
- **Phone Bottom Thumb Nav (`.bottom-nav`)**:
  - Fixed at bottom (`position: fixed; inset: auto 0 0 0; z-index: 25`), hidden when `immersive === true` (`:inert="immersive" :aria-hidden="immersive"`).
  - Height: `calc(3.5rem + env(safe-area-inset-bottom, 0px))`, `padding-bottom: env(safe-area-inset-bottom, 0px)`, `background: var(--surface)`, `border-top: 1px solid var(--line)`.
  - 5 equal columns (`grid-template-columns: repeat(5, minmax(0, 1fr))`):
    1. `首页` (`/home`, `Home`)
    2. `动态` (`/following`, `Radio`)
    3. `搜索` (`/search`, `Search`)
    4. `历史` (`/history`, `Clock`)
    5. `收藏` (`/favorites`, `Bookmark`)
  - Each tab (`a.bottom-tab`): `min-height: 3.5rem` (`56px`; at `320px` width = `64px × 56px`, well above `44px`), column flex (`gap: 0.15rem`), icon `1.15rem`, label `0.68rem`, inactive `color: var(--muted)`, active `color: var(--ink)` + `::before` top `2px` bar (`background: var(--ink)`).
- **Unified Bottom Chrome Stacking Variables on `.shell`**:
  | Viewport / Mode | `--bottom-nav-offset` | `--mini-player-height` | `--bottom-chrome-offset` |
  | :--- | :--- | :--- | :--- |
  | Desktop / Pad (`> 600px`), no MiniPlayer | `0px` | `0px` | `0px` |
  | Desktop / Pad (`> 600px`), MiniPlayer visible | `0px` | `5rem` | `5rem` |
  | Phone (`<= 600px`, bottom nav), no MiniPlayer | `calc(3.5rem + env(safe-area-inset-bottom, 0px))` | `0px` | `var(--bottom-nav-offset)` |
  | Phone (`<= 600px`, bottom nav), MiniPlayer visible | `calc(3.5rem + env(safe-area-inset-bottom, 0px))` | `4rem` | `calc(3.5rem + 4rem + env(safe-area-inset-bottom, 0px))` |
  | Phone (`<= 600px`, top nav), MiniPlayer visible | `0px` | `calc(4rem + env(safe-area-inset-bottom, 0px))` | `var(--mini-player-height)` |
- **`PageFrame.vue`**:
  - Desktop/Pad (`> 750px`): `padding: 1.75rem 2.5rem calc(3rem + var(--bottom-chrome-offset, 0px))`
  - Narrow / Phone (`<= 750px`): `padding: 1.25rem 1rem calc(1.25rem + var(--bottom-chrome-offset, 0px))`
  - Guarantees **`>= 20px` (`>= 12px` AC)** bottom clearance below the last item on every page!

### 2.2 `MiniPlayerBar.vue` Flush Stacking & Horizontal Swipe Next/Prev

- On `<= 600px`:
  - `position: fixed; left: 0; right: 0; bottom: var(--bottom-nav-offset, 0px); z-index: 26;`
  - Full-width (`width: 100%; border-radius: 0; border-left: 0; border-right: 0; border-bottom: 0; border-top: 1px solid var(--line); height: 4rem;`) — shares a crisp `1px` border with `.bottom-nav` directly underneath (ZERO gap, ZERO overlap).
  - When `mobileNavPosition === 'top'`, `--bottom-nav-offset` is `0px` and `padding-bottom: env(safe-area-inset-bottom, 0px)` applies.
- **Horizontal Swipe-to-Skip Gesture on `.mini-main`**:
  - Emits new event `prev: []` alongside `next: []` (wired in `App.vue` to `mediaPlayerRef?.playPrev()`).
  - Pointer state machine (`pointerdown`, `pointermove`, `pointerup`, `pointercancel`):
    - Records `(startX, startY, pointerId)` on `pointerdown`.
    - Axis lock once `Math.hypot(dx, dy) >= 10`: if `Math.abs(dx) > Math.abs(dy) * 1.3`, locks `axis = 'x'` (and sets `suppressNextClick = true`); otherwise `axis = 'y'` and aborts tracking so vertical scrolling is untouched.
    - While locked on `'x'`: updates reactive `swipeOffsetX` clamped to `[-36, 36]` (`dx * 0.4`, forced `0` when `prefers-reduced-motion: reduce`), applying `transform: translateX(${swipeOffsetX}px)` on `.mini-meta`.
    - On `pointerup`: if `dx <= -50` → `emit('next')`; if `dx >= 50` → `emit('prev')`. Resets `swipeOffsetX = 0`.
    - On `click`: if `suppressNextClick`, prevents navigating to `/video/:id` and resets the flag.

### 2.3 Swipe-Down Drawer Dismiss (`UiDrawer.vue` + `ModalDialog.vue`)

- Add optional `swipeDismiss?: boolean` prop on `ModalDialog.vue` (default `false`; `UiDrawer.vue` passes `swipe-dismiss`).
- On `<= 600px`, `dialog.ui-drawer[open]` renders as a **bottom sheet**:
  - `inset: auto 0 0 0; width: 100%; max-height: 82dvh; border-radius: .75rem .75rem 0 0; border-width: 1px 0 0 0;`
  - Displays a centered monochrome grabber pill (`.drawer-handle`, `2rem × 0.25rem`, `border-radius: 999px`, `background: var(--line)`) above the header on `<= 600px`.
- **Swipe-Down Gesture** (active only when `swipeDismiss` && `window.innerWidth <= 600`):
  - Starts on `pointerdown` inside `dialog` ONLY when `dialog.scrollTop <= 0`.
  - Locks vertically when `dy >= 10 && dy > Math.abs(dx) * 1.25`.
  - Moves sheet down via `transform: translateY(${Math.min(dy, 240)}px)` (bypassed when `prefers-reduced-motion: reduce`).
  - On `pointerup`: if `dy >= 60` → resets transform and calls `emit('close')`; otherwise clears transform smoothly.
  - Cleans up listeners and `MutationObserver` on `onBeforeUnmount`.

### 2.4 Phone `>= 44px` (`2.75rem`) Touch Target Standard

Under `@media (max-width: 600px)` (or globally where harmonious), enforce `min-width: 2.75rem; min-height: 2.75rem` on all primary controls:
- `AppShell.vue`: `.bottom-tab`, `.icon-link`, auth button
- `MiniPlayerBar.vue`: `.mini-btn` (`Play/Pause`, `Next`, `Queue`, `Close`)
- `VideoInteractBar.vue`: Like / Coin / Favorite / Enqueue / Follow / Copy BV buttons
- `SearchPageView.vue`: filter pills, clear button, history remove chip, reset button
- `VideoTile.vue`: `⋯` overflow menu trigger
- `HistoryPageView.vue` / `FavoritesPageView.vue`: remove buttons & action toolbar buttons
- `CommentItem.vue`: like / reply / delete action triggers
- `PlayerView.vue`: bottom control buttons, studio button, progress scrubber touch hit-band (`height: 2.75rem` centered over the thin visual track!).

---

## 3. Pillar 2 — Desktop Electron Power Ergonomics

### 3.1 Window State Persistence & Dark Cold-Start (`apps/desktop/src/window-state.mjs`)

Create standalone ES module `apps/desktop/src/window-state.mjs`:
- **Storage path**: `join(app.getPath('userData'), 'window-state.json')`.
- **Schema**:
  ```json
  {
    "version": 1,
    "x": 120,
    "y": 80,
    "width": 1440,
    "height": 900,
    "isMaximized": false,
    "themeMode": "dark"
  }
  ```
- **Multi-display off-screen clamping (`resolveInitialBounds(saved, screen)`)**:
  - Defaults: `{ width: 1440, height: 940, isMaximized: false, themeMode: 'light' }`.
  - Minimum clamped size: `width >= 960`, `height >= 680`.
  - Checks every display from `screen.getAllDisplays()`: valid iff an intersection of `>= 120px` width and `>= 80px` height exists between the saved rect and some display's `workArea`.
  - If off-screen (e.g., external monitor unplugged): clamps `width`/`height` to `primaryDisplay.workArea` and omits `x`/`y` (so Electron centers cleanly on the primary display!).
- **Dark Cold-Start Anti-Flash (`resolveBackgroundColor(themeMode, nativeTheme)`)**:
  - `themeMode === 'dark'` OR (`themeMode === 'system' && nativeTheme.shouldUseDarkColors`) → `'#161616'`
  - Otherwise → `'#ffffff'`
  - Passed directly to `new BrowserWindow({ backgroundColor, ... })`.
  - Whenever `ipcMain` handles `'settings.update'` with `payload.themeMode`, `main.mjs` updates cached `themeMode` in `windowState` and schedules debounced persist — **zero SQLite coupling in Electron main process!**
- **Save guards**:
  - Debounced `300ms` on `resize`, `move`, `maximize`, `unmaximize`; immediate final write on `close`.
  - **Guard**: If `win.isFullScreen()` OR `isMiniMode(win)` is true, NEVER overwrite normal `{ x, y, width, height, isMaximized }`!

### 3.2 System Media Keys Bridge & 250ms Dedup (`apps/desktop/src/media-keys.mjs` + `useWebPlayerPage.ts`)

Create standalone ES module `apps/desktop/src/media-keys.mjs`:
- Shortcuts map:
  ```js
  const SHORTCUT_MAP = [
    ['MediaPlayPause', 'toggle'],
    ['MediaNextTrack', 'next'],
    ['MediaPreviousTrack', 'prev'],
    ['MediaStop', 'stop'],
  ]
  ```
- **Session-gated lifecycle**:
  - `setActive(active: boolean, getWindow: () => BrowserWindow | undefined)`:
    - When `active === true`: registers each accelerator via `globalShortcut.register(key, () => dispatch(command))` wrapped in `try/catch` (logs zero noise if OS rejects a key).
    - `dispatch(command)` sends via existing `preload.cjs` event channel:
      ```js
      win.webContents.send('miao-native-event', {
        topic: 'desktop.mediaKey',
        payload: { command },
        revision: 0,
      })
      ```
    - When `active === false`: unregisters ONLY keys registered by this module.
  - `dispose()`: bound to `app.on('will-quit', () => mediaKeys.dispose())` — guarantees 100% release on exit!
- **Frontend Unified Media Command & 250ms Dedup (`apps/web/src/pages/player/hooks/useWebPlayerPage.ts`)**:
  - Complete `navigator.mediaSession` integration:
    - Syncs `MediaMetadata({ title, artist: authorName, album: 'MiaoMusic', artwork: posterUrl ? [{ src: posterUrl }] : [] })` whenever session or `posterUrl` changes.
    - Handlers for `play`, `pause`, `previoustrack`, `nexttrack`, `seekbackward` (`-10_000ms`), `seekforward` (`+10_000ms`), `seekto`, `stop`.
  - Subscribes to `services.events.subscribe(event => ...)` for `event.topic === 'desktop.mediaKey'` (zero direct `window.miaoNative` usage — 100% `check:architecture` compliant!).
  - Single deduplicator:
    ```ts
    let lastMediaKeyAt = 0
    let lastMediaKeyGroup = ''
    function dispatchMediaCommand(command: 'play' | 'pause' | 'toggle' | 'next' | 'prev' | 'stop', source: 'session' | 'desktop') {
      const group = command === 'play' || command === 'pause' || command === 'toggle' ? 'playback' : command
      const now = performance.now()
      if (group === lastMediaKeyGroup && now - lastMediaKeyAt < 250) return
      lastMediaKeyAt = now
      lastMediaKeyGroup = group
      // execute action...
    }
    ```
  - Calls `void services.window.setMediaKeysActive(true)` on mount (when `appStore.platform === 'desktop'`) and `void services.window.setMediaKeysActive(false)` in `onUnmounted`.

### 3.3 Always-on-Top Compact Mini-Window / PiP (`window.miniMode`)

- **Electron Main Process (`apps/desktop/src/main.mjs`)**:
  - Tracks per-window restore snapshot in `miniModeSnapshots = new WeakMap()` (`{ bounds, wasMaximized }`).
  - On `window.miniMode({ enabled: true })`:
    1. If `win.isFullScreen()`, call `win.setFullScreen(false)`.
    2. If not already in mini-mode, save `{ bounds: win.getNormalBounds(), wasMaximized: win.isMaximized() }`.
    3. If `win.isMaximized()`, call `win.unmaximize()`.
    4. Compute target rect anchored bottom-right of current display's `workArea`: `width = 420`, `height = 276`, `x = workArea.x + workArea.width - 420 - 24`, `y = workArea.y + workArea.height - 276 - 24`.
    5. `win.setMinimumSize(360, 240)`; `win.setBounds(targetRect)`; `win.setAlwaysOnTop(true, 'floating')`.
    6. Return `{ enabled: true, supported: true }`.
  - On `window.miniMode({ enabled: false })`:
    1. `win.setAlwaysOnTop(false)`.
    2. `win.setMinimumSize(960, 680)`.
    3. Restore `snapshot.bounds` (clamped on-screen via `window-state.mjs`), and call `win.maximize()` if `snapshot.wasMaximized`.
    4. Delete snapshot; return `{ enabled: false, supported: true }`.
- **Frontend Zero-Dropout Stage Handoff (`App.vue` + `MediaPlayer.vue` + `PlayerView.vue`)**:
  - `App.vue`:
    - `immersive = computed(() => player.expanded || player.desktopMiniMode)`.
    - Global shortcut `Ctrl/Cmd + Shift + M` toggles `mediaPlayerRef?.toggleMiniMode()` when `app.platform === 'desktop' && player.session`.
    - When `player.session` clears (`closeMiniPlayer()`), automatically calls `services.window.setMiniMode(false)` if `player.desktopMiniMode` was active.
  - `MediaPlayer.vue`:
    - `teleportTarget`: `'body'` when `player.expanded || player.desktopMiniMode`, else `player.dockHost`.
    - `isBackground`: `false` when `player.desktopMiniMode` (so `WebPipeline` keeps video frames painting live!).
    - Because it is the exact same persistent `<MediaPlayer>` instance, entering/exiting PiP causes **ZERO remount & 0ms audio/video dropout**!
  - `PlayerView.vue`:
    - Shows monochrome `PictureInPicture2` icon button in top controls **only when `desktopMiniSupported`** (`app.platform === 'desktop'`).
    - When `:desktop-mini="player.desktopMiniMode"`, renders compact edge-to-edge 16:9 stage + hover-reveal minimal transport bar (`Play/Pause`, `Next`, thin scrubber) + top-right `还原窗口` (`Maximize2`) button.
- **Packaging (`apps/desktop/package.json`)**:
  Update `build.files` to:
  ```json
  "files": [
    "src/main.mjs",
    "src/preload.cjs",
    "src/native-sidecar.mjs",
    "src/window-state.mjs",
    "src/media-keys.mjs"
  ]
  ```

### 3.4 Desktop Keyboard Navigation & Focus-Visible Standard

- Audit and unify `:focus-visible { outline: 2px solid var(--focus); outline-offset: 2px; }` + crisp `var(--soft)` hover across `VideoTile`, `CommentItem`, `PlayerQueuePanel`, `FavoritesPageView`, `CloudFavoritesView`, `SearchUserCard`, and `FollowingPageView`.
- Add `ArrowUp` / `ArrowDown` / `Enter` keyboard navigation to `PlayerQueuePanel` and `SubtitleLyricsPanel` (in addition to `SearchPageView` suggestions & Sprint 3 `CommandPalette`), ensuring zero focus traps (`Esc` always closes active panel and restores focus cleanly).

---

## 4. Pillar 3 — Pad Practice Studio 4-Tab Panel & UXO Polish

### 4.1 Unified `PracticeStudioPanel.vue` (`分轨 | EQ | 循环 | 歌词`)

Create `apps/web/src/components/player/PracticeStudioPanel.vue`:
- **Tabs** (rendered via monochrome `UiSegmented` at top of panel):
  ```ts
  export type PracticeStudioTab = 'stems' | 'eq' | 'loop' | 'lyrics'
  const STUDIO_TABS = [
    { value: 'stems', label: '分轨' },
    { value: 'eq', label: 'EQ' },
    { value: 'loop', label: '循环' },
    { value: 'lyrics', label: '歌词' },
  ] as const
  ```
- **Slots & Child Composition**:
  - `activeTab === 'stems'`: renders `<slot name="stems" />` (hosts existing `<slot name="plugins">` + `<slot name="plugin-detail">` from `PlayerView.vue` — zero changes to Vocal Separation 2.2.0 GPU/cache or plugin routing!).
  - `activeTab === 'eq'`: renders `<EqPanel>` directly.
  - `activeTab === 'loop'`: renders `<LoopPanel>` (with Sprint 3 SQLite `loop_bookmarks` + rate selector).
  - `activeTab === 'lyrics'`: renders `<SubtitleLyricsPanel>` (from Sprint 3, with click-to-seek & "循环此句").
- **Session Tab Memory**:
  - Reads/writes `playerStore.lastStudioTab` (persists across open/close within session).
  - Opening the Studio button on `PlayerView`'s bottom bar opens `sidebar = 'studio'` directly to `lastStudioTab` (1 tap!).
  - Bottom bar Studio button displays a subtle `5px` solid dot indicator (`--ink` / `#fff` on stage) whenever ANY practice tool is active (`hasActiveAudioPlugin || eqEnabled || loopActive || subtitlesActive`).
- **Non-Blocking Shortcuts**:
  - In `PlayerView.vue` `usePlayerShortcuts`: keep `Space`, `A`, `B`, `X`, `ArrowLeft`, `ArrowRight` active while `sidebar === 'studio'` (except when typing inside an `<input>`/`<textarea>` such as a bookmark label field!).
- **Pad Landscape & Desktop Fullscreen Split-View (`>= 960px`)**:
  - When `fullscreen === true && sidebar === 'studio'`, `.player-page.studio-split` uses CSS grid:
    ```css
    @media (min-width: 960px) {
      .player-page.is-fullscreen.studio-split {
        display: grid;
        grid-template-columns: minmax(0, 1fr) 22rem;
      }
      .player-page.is-fullscreen.studio-split .player-sidebar {
        position: relative;
        inset: auto;
        width: 22rem;
        border-left: 1px solid var(--line);
      }
    }
    ```
  - Video canvas / `AudioFocusStage` automatically fits cleanly in the left `1fr` column (`object-fit: contain`), never obscured by the `22rem` studio dock! On `< 960px` or non-fullscreen embedded mode, `.player-sidebar` overlays cleanly as before.

### 4.2 Stage Floating Compact `A-B` Loop Pill (`PlayerView.vue`)

- Rendered in top-left of `.player-stage` whenever `loopA !== null && !desktopMini`:
  - A set only: `A 01:12 – …`
  - A-B active: `A-B 01:12–01:48 · ×3` (`font-variant-numeric: tabular-nums`)
- Monochrome high-contrast pill (`background: color-mix(in srgb, var(--surface) 88%, transparent)`, `color: var(--ink)`, `border: 1px solid var(--line)`, `border-radius: 999px`).
- Two interactive regions:
  - Main button (`@click="openStudio('loop')"`): opens Practice Studio directly on the `循环` tab.
  - Clear button (`@click.stop="emit('clearLoop')"`, `aria-label="清除 A-B 循环"`): immediately clears loop (`>= 44px` hit target on phone via padding/min-size).

### 4.3 Site-Wide UXO P1/P2 Polish

1. **`VideoInteractBar.vue` + `VideoDetailView.vue` / `useVideoDetailPage.ts`**:
   - Add `enqueue: []` emit on `VideoInteractBar.vue` and a primary-row button `<ListPlus /> <span>加入队列</span>` (sets inline `feedback = '已加入播放队列'`, auto-clears after `2000ms` with timer cleanup in `onBeforeUnmount`).
   - Wire `@enqueue="actions.enqueueCurrentVideo"` in `VideoDetailView.vue` → appends current video (all parts or active part) to `useQueueStore().enqueue(...)`.
   - Convert `复制 BV 号` into a compact monochrome icon-only `UiIconButton` (`<Copy />` / `<Check />`, `title="复制 BV 号"`, `aria-label="复制 BV 号"`) so Pad landscape (`1138px`) stays on one crisp row without wrapping.
2. **Home Last-Category Memory (`useHomePage.ts` + `useAppBootstrap.ts`)**:
   - In `useAppBootstrap.ts`: on initial `!hydrated` hydration, if `snapshot.settings.lastFeedCategory` is a valid `FeedCategory`, call `feedStore.setCategory(snapshot.settings.lastFeedCategory)`.
   - In `useHomePage.ts`: when user clicks a category tab (`selectCategory(category)`), update `store.setCategory(category)`, fetch feed, and fire-and-forget `void services.settings.update({ lastFeedCategory: category }).catch(() => undefined)` (also optimistically updating `settingsStore`).
3. **UP Space Page Date Instead of Repeated Author (`VideoTile.vue` + `SpacePageView.vue` + `useSpacePage.ts`)**:
   - Extend `VideoTile.vue` props (100% backwards-compatible):
     ```ts
     subtitle?: string       // overrides authorName display text when provided
     hideAuthor?: boolean    // hides author link & renders subtitle (if non-empty)
     ```
   - In `useSpacePage.ts`: format `video.pubdate` (Unix seconds → `YYYY-MM-DD`, e.g. `2026-12-06`; omit if missing/0) into `pubdateLabel` on `SpaceVideoView`.
   - In `SpacePageView.vue`: pass `:subtitle="video.pubdateLabel" hide-author` to `<VideoTile>`.

---

## 5. Pillar 4 — Deep Performance Hardening & `tool/perf-audit.mjs`

### 5.1 `commentsStore.byVideo` 20-Video LRU Eviction (`apps/web/src/stores/comments.ts`)

```ts
export const MAX_CACHED_COMMENT_VIDEOS = 20
```
- Extend state:
  ```ts
  state: (): {
    byVideo: Record<string, VideoCommentsState>
    lruKeys: string[]
    activeVideoId: string | null
  } => ({ byVideo: {}, lruKeys: [], activeVideoId: null })
  ```
- Add helper actions:
  ```ts
  setActiveVideo(videoId: string | null) {
    this.activeVideoId = videoId
    if (videoId && this.byVideo[videoId]) this.touch(videoId)
  },
  touch(videoId: string) {
    const idx = this.lruKeys.indexOf(videoId)
    if (idx !== -1) this.lruKeys.splice(idx, 1)
    this.lruKeys.push(videoId)
    this.evictIfNeeded()
  },
  evictIfNeeded() {
    while (this.lruKeys.length > MAX_CACHED_COMMENT_VIDEOS) {
      const victimIdx = this.lruKeys.findIndex((id) => id !== this.activeVideoId)
      if (victimIdx === -1) break
      const [victim] = this.lruKeys.splice(victimIdx, 1)
      if (victim) delete this.byVideo[victim]
    }
  },
  ```
- Call `this.touch(videoId)` inside `ensure(videoId)`, `begin(...)`, `complete(...)`, `fail(...)`, `prependPosted(...)`.
- In `clear(videoId?)`: remove `videoId` from `lruKeys` (or reset `lruKeys = []` when clearing all).

### 5.2 `CommentSection.vue` `KeepAlive` Sleep Hygiene

- Import `onActivated`, `onDeactivated` from `'vue'` in `apps/web/src/components/comments/CommentSection.vue`.
- Maintain `let active = true` and `let loadMoreEl: Element | null = null`.
- `onDeactivated()`:
  - `active = false`
  - `observer?.disconnect(); observer = null`
  - Cancel any pending feedback/debounce timers.
- `onActivated()`:
  - `active = true`
  - `commentsStore.setActiveVideo(props.videoId)`
  - Re-attach `IntersectionObserver` to `loadMoreEl` if present and `!state.isEnd`.
- Guard `IntersectionObserver` callback with `if (!active) return`.

### 5.3 `WebPipeline.ts` & `pipeline.worker.ts` Paused Visibility Resume Without `restart()`

**Problem solved**: When `applyVisibility(true)` runs while `this.value.desired === 'paused'`, starting a continuous worker decode loop is wasted CPU/GPU when the canvas already shows the paused frame, and must never trigger `restart()` or flash `'buffering'`.

- **In `apps/web/src/playback/WebPipeline.ts`**:
  - Add `private videoPendingResume = false`.
  - In `applyVisibility(false)`: set `this.videoPendingResume = false` (alongside existing `videoCatchingUp = false`, `clearVideo()`, `video-pause`).
  - In `applyVisibility(true)`:
    ```ts
    const position = this.position()
    this.visible = true
    this.videoGeneration++
    this.clearVideo()
    this.videoEnded = false
    if (this.source && this.value.state !== 'idle') {
      if (this.value.desired === 'paused') {
        this.videoCatchingUp = false
        this.videoPendingResume = true
        const frameFresh = this.lastDrawn >= 0 && Math.abs(this.lastDrawn - position) <= 0.15
        if (!frameFresh) {
          // Decode only the single frame at `position` so canvas is never blank
          this.worker?.postMessage({
            type: 'video-resume',
            position,
            epoch: this.value.epoch,
            videoGeneration: this.videoGeneration,
            singleFrame: true,
          })
        }
        return
      }
      this.videoPendingResume = false
      this.videoCatchingUp = true
      this.sendControl()
      this.worker?.postMessage({ type: 'video-resume', position, epoch: this.value.epoch, videoGeneration: this.videoGeneration })
    } else {
      this.videoCatchingUp = false
      this.videoPendingResume = false
      this.worker?.postMessage({ type: 'video-resume', position, epoch: this.value.epoch, videoGeneration: this.videoGeneration })
    }
    ```
  - In `mutate('player.play')`:
    If `!ended && this.videoPendingResume && this.visible`:
    ```ts
    this.videoPendingResume = false
    this.videoCatchingUp = true
    this.videoGeneration++
    this.worker?.postMessage({
      type: 'video-resume',
      position: this.position(),
      epoch: this.value.epoch,
      videoGeneration: this.videoGeneration,
    })
    ```
  - In `restart()` and `player.stop`: reset `this.videoPendingResume = false`.
- **In `apps/web/src/playback/pipeline.worker.ts`**:
  - Extend `video-resume` handler with optional `singleFrame?: boolean` flag:
    When `singleFrame === true`, `startVideoLoop` exits cleanly right after emitting the first frame with `frameEnd >= resumePos - 0.05` (and does NOT post `video-end`), closing its iterator and releasing all intermediate `VideoFrame`s in `finally`!

### 5.4 Site-Wide `content-visibility: auto` & Long-List Windowing

Apply `contain: layout style` on list grids and `content-visibility: auto` + calibrated `contain-intrinsic-size` on list items (NEVER on `VideoDetailPage` `.media-entry`!):

| View | Selector | Desktop `contain-intrinsic-size` | Phone (`<= 600px`) `contain-intrinsic-size` |
| :--- | :--- | :--- | :--- |
| `HomePageView.vue` | `.feed-grid > :deep(.video-tile)` | `auto 16rem` *(already done in S2)* | `auto 5.5rem` |
| `FollowingPageView.vue` | `.following-grid > :deep(.video-tile)` | `auto 16rem` | `auto 5.5rem` |
| `SearchPageView.vue` | `.results > :deep(.video-tile)` / `.users-grid > :deep(.user-card)` | `auto 16rem` / `auto 6.25rem` | `auto 5.5rem` / `auto 6.25rem` |
| `HistoryPageView.vue` | `.history-grid > :deep(.video-tile)` | `auto 16rem` | `auto 5.5rem` |
| `FavoritesPageView.vue` / `CloudFavoritesView.vue` / `WatchLaterView.vue` | video grid tiles | `auto 16rem` | `auto 5.5rem` |
| `CommentSection.vue` | `.comment-list > :deep(.comment-item)` | `auto 6.5rem` | `auto 7.5rem` |
| `SubtitleLyricsPanel.vue` | `.cue-row` + virtual window (`±60` cues when `cues.length > 200`) | `auto 2.75rem` | `auto 3rem` |

### 5.5 Automated Multi-Device Performance Gate (`tool/perf-audit.mjs`)

Create standalone Node ESM CLI script `/home/miaospring/Documents/code/javascript/miaoBBMusic/tool/perf-audit.mjs`:
- **Runtime**: Uses `playwright` resolved from `apps/desktop/node_modules/playwright` (already installed at `1.62.1` — zero extra installs!). Supports `--mode=web` (default: serves `apps/web/dist` over local HTTP + deterministic fixture `window.miaoNative` shim for fast 6-viewport matrix) and `--mode=electron` (launches real Electron binary + `miaobb-native-host` fixture sidecar to also validate window-state persistence & `window.miniMode`).
- **Viewport × Theme Matrix (12 full passes + MiniPlayer active check)**:
  - Viewports: `320×640`, `360×800`, `390×844` (Phone), `710×1138`, `1138×710` (Pad), `1440×900` (Desktop)
  - Themes: `light`, `dark`
- **Hard-Gate Assertions (exit code `1` on ANY failure)**:
  1. **Cold Start**: navigation start → `[data-testid="app-ready"]` visible `<= 1500ms`.
  2. **Scroll Smoothness (`rAF p99 <= 20ms`)**: programmatic smooth scroll sweeps across Home, Following, Search, History, Favorites, and VideoDetail Comments collecting `rAF` frame deltas via `performance.now()`.
  3. **Long Tasks (`0` tasks `> 50ms`)**: `PerformanceObserver({ type: 'longtask', buffered: true })` active during all scroll & route transitions (excluding initial boot script parse).
  4. **50-Navigation Memory & Leak Stress Test**:
     - Cycles through 50 route navigations including 30 distinct `/video/video-N` detail pages (loading comments on each).
     - Verifies `commentsStore.byVideo` key count `<= 20`.
     - Calls CDP `HeapProfiler.collectGarbage` + `Runtime.getHeapUsage` at hop 10 and hop 50; asserts `(heap50 - heap10) / heap10 <= 0.15`.
     - Verifies `0` stuck `.page-transition-veil` nodes and `0` leaked context menu DOM nodes.
  5. **Zero Horizontal Overflow & Bottom Clearance**:
     - Every viewport × theme × (MiniPlayer off / on): `document.documentElement.scrollWidth <= window.innerWidth` (`0px` overflow).
     - Scroll to bottom on Home/Favorites: bottom-most item `rect.bottom <= min(miniPlayerRect.top, bottomNavRect.top) - 12` (`>= 12px` clearance).
  6. **Phone Touch Targets & Runtime Box-Model Audit**:
     - At `320/360/390`: all visible primary nav/control buttons `rect.width >= 44 && rect.height >= 44` (`0` violations).
     - Walks every element in `document` + open `shadowRoot` + `::before`/`::after`: asserts `getComputedStyle(el).boxSizing === 'border-box'` (`0` violations).
  7. **Runtime Purity**: `0` `console.error`, `0` `pageerror`, `0` `unhandledrejection`.
- **Outputs**: Prints concise table to stdout and writes `artifacts/perf-audit/latest.json` + `artifacts/perf-audit/latest.md`.

---

## 6. 100% Disjoint File Ownership & Parallel Execution Plan (`sprint/5-multidevice-perf`)

### Stage 0 — Sequential Foundation (Owned by Dev 1, ~10 min, Commit First)
| File | Responsibility |
| :--- | :--- |
| `packages/contracts/src/app-methods.ts` | Add `window.miniMode`, `window.mediaKeysActive`, `SettingsDto.lastFeedCategory`, `SettingsDto.mobileNavPosition` |
| `native/host/src/host.rs` | Add `"lastFeedCategory"`, `"mobileNavPosition"` to `SETTINGS_EXTRA_KEYS` + Rust unit test |
| `apps/web/src/types/app.ts` | Add `lastFeedCategory`, `mobileNavPosition` types |
| `apps/web/src/stores/settings.ts` | Normalize `lastFeedCategory` & `mobileNavPosition` defaults |
| `apps/web/src/stores/player.ts` | Add `desktopMiniMode`, `lastStudioTab` state/actions |
| `apps/web/src/services/NativeServices.ts` | Add `services.window.setMiniMode` & `services.window.setMediaKeysActive` |
| `apps/web/test-support/MockNativeTransport.ts` | Mock `window.miniMode`, `window.mediaKeysActive`, and new settings keys |

### Stage 1 — 100% Disjoint Parallel Fan-Out (ZERO File Overlap!)

| Engineer | Exclusive File Ownership |
| :--- | :--- |
| **Dev 1 — Electron Desktop Power Ergonomics** | `apps/desktop/src/main.mjs`, `apps/desktop/src/window-state.mjs` *(new)*, `apps/desktop/src/media-keys.mjs` *(new)*, `apps/desktop/package.json`, `apps/desktop/test/window-state.test.mjs` *(new)*, `apps/desktop/test/media-keys.test.mjs` *(new)* |
| **Dev 2 — Phone Thumb Nav, Stacking, Gestures & Settings P1** | `apps/web/src/App.vue`, `apps/web/src/components/app-shell/AppShell.vue`, `apps/web/src/components/app-shell/PageFrame.vue`, `apps/web/src/components/media/MiniPlayerBar.vue`, `apps/web/src/components/ui/UiDrawer.vue`, `apps/web/src/components/ModalDialog.vue`, `apps/web/src/app/bootstrap/useAppBootstrap.ts`, `apps/web/src/pages/settings/components/SettingsPageView.vue`, `apps/web/src/pages/settings/hooks/useSettingsPage.ts`, `apps/web/src/pages/settings/index.vue`, `apps/web/src/components/app-shell/__tests__/phoneShell.spec.ts` *(new)* |
| **Dev 3 — Pad Practice Studio, A-B Pill, MediaSession & Page Polish** | `apps/web/src/components/player/PracticeStudioPanel.vue` *(new)*, `apps/web/src/pages/player/components/PlayerView.vue`, `apps/web/src/components/media/MediaPlayer.vue`, `apps/web/src/pages/player/hooks/useWebPlayerPage.ts`, `apps/web/src/components/video/VideoInteractBar.vue`, `apps/web/src/pages/video-detail/components/VideoDetailView.vue`, `apps/web/src/pages/video-detail/hooks/useVideoDetailPage.ts`, `apps/web/src/components/media/VideoTile.vue`, `apps/web/src/pages/home/hooks/useHomePage.ts`, `apps/web/src/pages/space/hooks/useSpacePage.ts`, `apps/web/src/pages/space/components/SpacePageView.vue`, `apps/web/src/pages/player/hooks/__tests__/practiceStudioAndMediaKeys.spec.ts` *(new)* |
| **Dev 4 — Deep Performance Hardening & `tool/perf-audit.mjs`** | `apps/web/src/stores/comments.ts`, `apps/web/src/components/comments/CommentSection.vue`, `apps/web/src/components/comments/CommentItem.vue`, `apps/web/src/playback/WebPipeline.ts`, `apps/web/src/playback/pipeline.worker.ts`, `apps/web/src/playback/__tests__/webPipeline.spec.ts`, `apps/web/src/pages/search/components/SearchPageView.vue`, `apps/web/src/pages/history/components/HistoryPageView.vue`, `apps/web/src/pages/favorites/components/FavoritesPageView.vue`, `apps/web/src/pages/favorites/components/CloudFavoritesView.vue`, `apps/web/src/pages/favorites/components/WatchLaterView.vue`, `apps/web/src/pages/following/components/FollowingPageView.vue`, `apps/web/src/components/player/SubtitleLyricsPanel.vue`, `tool/perf-audit.mjs` *(new)*, `apps/web/src/stores/__tests__/commentsLru.spec.ts` *(new)* |

### Frozen Cross-Engineer Interfaces (Zero Coordination Conflicts)
- **`MediaPlayer.vue` (`defineExpose`)** consumed by `App.vue` (Dev 2):
  - Existing: `togglePlayback`, `playNext`, `playPrev`, `selectPart`, `selectQueueItem`, `removeQueueItem`, `cyclePlayMode`, `toggleAutoNext`, `clearQueue`, `fullscreen`, `exitFullscreen`.
  - Added by Dev 3: `toggleMiniMode(): Promise<void>`.
- **`AppShell.vue` props** passed by `App.vue` (both owned by Dev 2):
  - `hasPlayer`, `miniPlayerVisible`, `immersive`, `authenticated`, `userName`, `userAvatarUrl`, `mobileNavPosition`.
- **`desktop.mediaKey` IPC event shape** produced by Dev 1 (`media-keys.mjs`) & consumed by Dev 3 (`useWebPlayerPage.ts`):
  - `{ topic: 'desktop.mediaKey', payload: { command: 'toggle' | 'next' | 'prev' | 'stop' }, revision: 0 }`.
- **Verification Gate**:
  1. `cargo test --workspace` (all Rust tests green)
  2. `npm --prefix apps/web run check:architecture && npm --prefix apps/web run check:ui-rules && npm --prefix apps/web run lint && npm --prefix apps/web test && npm --prefix apps/web run build`
  3. `node --test apps/desktop/test/*.test.mjs`
  4. `node tool/perf-audit.mjs` (all 6 viewports × 2 themes PASS, exit code `0`)
  5. Chief Architect Merge Gate review + UXO + QA sign-off (Desktop AppImage + Xiaomi Pad 5 Pro + Phone viewports).
