# MiaoMusic Sprint 3.5 Technical Spec — True Minimalism, Pull-to-Refresh, Infinite Scroll & SQLite Feature Switches

- **Version**: v1.0
- **Author**: Chief Architect (`studio-architect`)
- **Target Git Branch**: `sprint/3.5-true-minimalism` (branched from `main` `3806306`)
- **Mandate**: Eliminate retro `换一换` / manual `加载更多` buttons in favor of native Pull-to-Refresh + Infinite Scroll; ruthlessly strip unrequested chrome/noise; put every optional feature behind clean SQLite-persisted Settings toggles with secondary/noisy features defaulting to **`false`**.

---

## 0. Codebase Invariants (Zero Regressions)
- `native/core`: `#![forbid(unsafe_code)]`; `AppSettings.extra` (`#[serde(default, flatten)]`) preserves 100% backwards compatibility with existing SQLite databases.
- `check:architecture`: zero relative imports (`../`/`./`), zero direct Web I/O outside `hybrid/` & `playback/`, zero Store → Service/Contract imports.
- `check:ui-rules`: zero `box-sizing`/`boxSizing` outside `packages/ui/src/styles.css`, zero `v-html`, zero H5 `requestFullscreen`.
- Zero degradation to `.media-entry` `< 0.1px` stability, persistent Mini-Player (`0ms` audio dropout when `enableMiniPlayer === true`), Vocal Separation 2.2.0, and Equalizer plugin (`org.miaobb.equalizer`).

---

## 1. SQLite Feature Switches (`native/host/src/host.rs`, Contracts & Settings Store)

### 1.1 Exact Feature Switch Table & Minimalist Defaults

| Setting Key | Type | Default | Behavior When `false` |
| :--- | :---: | :---: | :--- |
| `showHomeCategories` | `boolean` | **`false`** | Hides Home category tab strip (`推荐/热门/音乐/...`); renders pure default `rcmd` grid immediately. |
| `showSearchDiscovery` | `boolean` | **`false`** | Hides Search idle `搜索历史` & `大家都在搜` blocks; renders pure centered borderless search bar. |
| `showDanmaku` | `boolean` | **`false`** | Hides `<DanmakuOverlay>`, Danmaku control button, hub row, AND **skips `services.danmaku.list` upstream fetch**. |
| `showSubtitles` | `boolean` | **`false`** | Hides `<SubtitleOverlay>`, CC button, hub row, Watch Page `字幕` tab, AND **skips `services.subtitles.list` upstream fetch**. |
| `autoPlayNext` | `boolean` | **`false`** | Disables auto-advancing to next track/related video on playback end (persisted in SQLite; synced with legacy `autoNext`). |
| `enableMiniPlayer` | `boolean` | **`true`** | Hides `MiniPlayerBar` globally AND leaving `VideoDetailPage` stops/clears `playerStore.replace(null)` cleanly. |
| `showComments` | `boolean` | **`true`** | Hides `<CommentSection>` (and mobile `评论` tab) AND skips `comments.list` fetch. |
| `showRelated` | `boolean` | **`true`** | Hides `<RelatedVideosList>` AND skips `video.related` fetch in `useVideoDetailPage`. |
| `showCommentBadges` | `boolean` | **`false`** | Hides `LV6` level badge and `IP属地` text in `CommentItem.vue` (retains clean author name + `UP`/`置顶` + timestamp). |
| `showResumePrompt` | `boolean` | **`false`** | Hides `上次看到 MM:SS · 跳转` prompt banner on `VideoDetailView`. |

### 1.2 Rust Allowlist (`native/host/src/host.rs`)

Unify the duplicated key lists in `update_settings()` and `settings_dto()` into a single constant:

```rust
const SETTINGS_EXTRA_KEYS: &[&str] = &[
    "themeMode",
    "autoNext",
    "playMode",
    "danmaku",
    "subtitleEnabled",
    "subtitlePreferredLan",
    "showHomeCategories",
    "showSearchDiscovery",
    "showDanmaku",
    "showSubtitles",
    "autoPlayNext",
    "enableMiniPlayer",
    "showComments",
    "showRelated",
    "showCommentBadges",
    "showResumePrompt",
];
```

**Canonical Alias Sync in `update_settings()` (100% Backwards-Compatible)**:
- Validate boolean switches via `Value::as_bool()` (ignore invalid types instead of erroring; `null` removes key to restore default).
- Alias sync:
  - If `autoPlayNext` is set (bool) → mirror to `settings.extra["autoNext"]`; if only `autoNext` is set → mirror to `settings.extra["autoPlayNext"]`.
  - If `showSubtitles` is set (bool) → mirror to `settings.extra["subtitleEnabled"]`; if only `subtitleEnabled` is set → mirror to `settings.extra["showSubtitles"]`.
- Existing SQLite databases lacking the 10 new keys load cleanly via `AppSettings.extra` (`#[serde(default, flatten)]`), and `normalizeSettings()` in TypeScript fills the exact defaults above.

### 1.3 Contracts (`packages/contracts/src/app-methods.ts`), Types & Store
- Add all 10 optional boolean keys to `SettingsDto` (`key?: boolean`) and `SettingsPatchDto` (`key?: boolean | null`).
- Add all 10 required booleans to `AppSettings` in `apps/web/src/types/app.ts`.
- Set `DEFAULT_DANMAKU_SETTINGS.enabled = false` in `apps/web/src/types/danmaku.ts`.
- In `apps/web/src/stores/settings.ts` `normalizeSettings()`:
  - Resolve `autoPlayNext = input.autoPlayNext ?? input.autoNext ?? base.autoPlayNext` (default `false`), keep `autoNext = autoPlayNext`.
  - Resolve `showSubtitles = input.showSubtitles ?? input.subtitleEnabled ?? base.showSubtitles` (default `false`), keep `subtitleEnabled = showSubtitles`.
  - Resolve `showDanmaku = input.showDanmaku ?? base.showDanmaku` (default `false`); whenever `showDanmaku === false`, `danmaku.enabled` is treated as `false` at runtime.
  - Resolve all remaining switches with exact defaults from §1.1.
- In `apps/web/src/app/bootstrap/useAppBootstrap.ts`:
  - Hydrate `queueStore.setAutoNext(snapshot.settings.autoPlayNext)` and `subtitlesStore.setPreference(snapshot.settings.showSubtitles, snapshot.settings.subtitlePreferredLan)`.

### 1.4 Settings Page Layout (`SettingsPageView.vue` + `useSettingsPage.ts`)
Organize cleanly with quiet hairline group dividers (zero card boxes, zero badge soup):
1. **账号与外观**: 账号登录/退出 · 外观（跟随系统 / 浅色 / 深色）
2. **浏览体验**: `首页显示分区标签` (`showHomeCategories`) · `搜索页显示历史与热搜` (`showSearchDiscovery`)
3. **播放与互动**: `启用后台迷你播放器` (`enableMiniPlayer`) · `自动连播下一首` (`autoPlayNext`) · `显示弹幕` (`showDanmaku`) · `显示 CC 字幕与歌词` (`showSubtitles`) · `显示进度续看提示` (`showResumePrompt`) · `断点续播` (`resumePlayback`)
4. **详情与社区**: `显示评论区` (`showComments`) · `显示评论等级与属地` (`showCommentBadges`) · `显示相关推荐` (`showRelated`)
5. **插件与存储**: 插件管理入口 · 播放缓存清理

Every switch uses optimistic update + rollback on error + per-key pending lock (`pendingKeys: Set<string>` so toggling two switches never races or disables unrelated rows!).

---

## 2. Pull-to-Refresh (`usePullToRefresh.ts`) & Infinite Scroll (`useInfiniteScroll.ts`)

### 2.1 Scroller Injection (`PageFrame.vue`)
Because `html, body, #app` use `overflow: hidden`, the true scrolling container on every page is `.page-frame` (`ref="scroller"` in `PageFrame.vue`).
- Export `export const PAGE_SCROLLER_KEY: InjectionKey<Ref<HTMLElement | undefined>> = Symbol('page-scroller')` (from `apps/web/src/components/app-shell/pageScroller.ts` or `PageFrame.vue`) and call `provide(PAGE_SCROLLER_KEY, scroller)` in `PageFrame.vue`!
- Both composables resolve `target = inject(PAGE_SCROLLER_KEY, ref())` with safe fallback `el.closest('.page-frame')`.

### 2.2 `apps/web/src/composables/usePullToRefresh.ts`
- **API**:
  ```ts
  export type PullRefreshState = 'idle' | 'pulling' | 'armed' | 'refreshing'
  export function usePullToRefresh(options: {
    onRefresh: () => Promise<void> | void
    enabled?: () => boolean
    thresholdPx?: number // default 64
    maxPullPx?: number   // default 96
  }): {
    state: Ref<PullRefreshState>
    pullOffset: Ref<number>
    indicatorText: ComputedRef<string> // '' | '下拉刷新' | '松开刷新' | '刷新中…'
    contentStyle: ComputedRef<Record<string, string>> // transform: translate3d(0, Npx, 0)
  }
  ```
- **60fps & Multi-Device Mechanics**:
  - Binds `touchstart` (`passive: true`), `touchmove` (`passive: false` — calls `preventDefault()` **ONLY** while actively pulling downward at `scroller.scrollTop <= 0`, never interfering with normal scrolling!), `touchend` & `touchcancel` (`passive: true`) on the `.page-frame` scroller.
  - Also supports Desktop pull gesture via vertical overscroll mouse-drag when `pointerType === 'touch' | 'pen'` OR optional subtle `R` / wheel-up-at-top trigger (never breaks normal mouse text selection!).
  - Rubber-band damping: `pullOffset = Math.min(maxPullPx, dy * 0.45)`.
  - GPU-only transform: `transform: translate3d(0, ${pullOffset}px, 0)` (zero layout reflows; bypassed under `prefers-reduced-motion: reduce`).
  - Single-flight lock (`state === 'refreshing'` ignores concurrent pulls); holds `36px` indicator height briefly while awaiting `onRefresh()`, then settles smoothly back to `0px`.
  - **Lifecycle cleanup**: detaches all listeners and resets state to `'idle'` on BOTH `onDeactivated` (`KeepAlive`) AND `onBeforeUnmount`; re-attaches on `onActivated`.

### 2.3 `apps/web/src/composables/useInfiniteScroll.ts`
- **API**:
  ```ts
  export function useInfiniteScroll(options: {
    hasMore: () => boolean
    loading: () => boolean
    onLoadMore: () => Promise<void> | void
    rootMargin?: string // default '420px 0px'
  }): {
    setSentinel: (el: Element | ComponentPublicInstance | null) => void
  }
  ```
- **Dedupe, Tall-Viewport Fill & `KeepAlive` Hygiene**:
  - Uses `IntersectionObserver` with `root: scroller.value ?? null`, `rootMargin: '420px 0px'`.
  - Guards every trigger with `active && !inFlight && options.hasMore() && !options.loading()`.
  - After each load finishes, schedules **one** `requestAnimationFrame` visibility check (cancelled on disconnect!) so large `1440×900` screens automatically fill viewport height if page 1 didn't reach the fold.
  - `onDeactivated`: sets `active = false`, disconnects observer, cancels pending rAF.
  - `onActivated`: sets `active = true`, re-observes `sentinelEl`.
  - `onBeforeUnmount`: full cleanup.

### 2.4 HomePage & SearchPage Simplification
- **`HomePageView.vue` + `useHomePage.ts`**:
  - **REMOVE** retro `换一换` button and manual `加载更多` button completely!
  - Render `<EditorialTabs>` ONLY when `settingsStore.settings.showHomeCategories === true` (when `false`, lock active category to `'rcmd'` and render zero toolbar chrome above the grid!).
  - Wire `usePullToRefresh({ onRefresh: actions.refresh })` + `useInfiniteScroll({ hasMore: () => vm.value.hasMore, loading: () => vm.value.loadingMore || vm.value.status === 'loading', onLoadMore: actions.loadMore })`.
  - Bottom footer shows ONLY: silent `ref="setSentinel"`, quiet `加载中…` text while appending, `已加载全部` when `!hasMore`, or inline `重试` ONLY on error.
  - Dedupe guard in `useHomePage.ts`: keep `inFlight` set + `tokens` monotonic version guard so rapid scroll never fires duplicate `feed.home` requests.
- **`SearchPageView.vue` + `useSearchPage.ts`**:
  - **REMOVE** manual `加载更多` button on UP tab (both video & UP tabs use `useInfiniteScroll` cleanly; keep retry button ONLY on error).
  - Wrap idle `搜索历史` + `大家都在搜` section with `v-if="isIdle && settingsStore.settings.showSearchDiscovery"`; when `false`, skip `services.searchMeta.hot()` network call on mount!

---

## 3. Player Subtraction, Upstream Fetch Gating & VideoDetail Minimalism

### 3.1 `PlayerView.vue` Subtraction & Gating
1. **Remove floating video chrome**:
   - Remove floating top-right `?` (`CircleHelp`) button over the video stage — keep `?` keyboard shortcut and move `快捷键说明` as a clean row inside the `[ ··· ]` (`hub`) drawer!
   - Remove floating top-right `纯听` (`Headphones`) pill over the video stage — move `纯听省电模式` as a clean toggle row inside the `[ ··· ]` (`hub`) drawer (and keep `Ctrl+K` Command Palette action)!
   - Remove the forced inline `DanmakuComposer` row above the timeline (`showInlineComposer` removed; danmaku composer lives cleanly inside `DanmakuPanel` only when `showDanmaku === true`).
2. **Feature Switch Gating**:
   - Pass `:show-danmaku="vm.showDanmaku"` and `:show-subtitles="vm.showSubtitles"` from `MediaPlayer.vue` → `PlayerView.vue`.
   - When `showDanmaku === false`: `<DanmakuOverlay>` is unmounted (`v-if="showDanmaku && ..."`), Danmaku toggle button is hidden from control bar, Danmaku row is hidden from `hub`, and `D` shortcut is a no-op.
   - When `showSubtitles === false`: `<SubtitleOverlay>` is unmounted (`v-if="showSubtitles && ..."`), `CC` button is hidden from control bar, Subtitles row is hidden from `hub`, and `C` shortcut is a no-op.

### 3.2 `useWebPlayerPage.ts` Upstream Network Gating
- `loadDanmaku()`: early-return & clear `danmakuItems.value = []` when `!settingsStore.settings.showDanmaku` (ZERO upstream `danmaku.list` fetch!). Add `watch(() => settingsStore.settings.showDanmaku, (enabled) => { if (enabled && mounted && store.session) void loadDanmaku(store.session.partId); else danmakuItems.value = [] })`.
- `loadSubtitles()`: early-return & `subtitlesStore.reset()` when `!settingsStore.settings.showSubtitles` (ZERO upstream `subtitles.list` fetch!). Add `watch(() => settingsStore.settings.showSubtitles, (enabled) => { if (enabled && mounted && store.session) void loadSubtitles(); else subtitlesStore.reset() })`.
- `toggleAutoNext`: syncs both `autoPlayNext` and `autoNext` to `services.settings.update`.

### 3.3 `enableMiniPlayer` Gate (`App.vue` + `VideoDetailPage` `index.vue`)
- In `App.vue`:
  ```ts
  const showMiniPlayer = computed(
    () =>
      settings.settings.enableMiniPlayer &&
      !!player.session &&
      !player.expanded &&
      route.path !== '/login' &&
      !(route.meta.mediaEntry === true && route.params.videoId === player.session.videoId),
  )
  ```
- In `apps/web/src/pages/video-detail/index.vue` `leavePage()`:
  ```ts
  function leavePage() {
    routeActive.value = false
    player.clearDockTarget(props.videoId, stageHost.value)
    actions.deactivate()
    if (!settingsStore.settings.enableMiniPlayer && player.session?.videoId === props.videoId) {
      player.replace(null)
    }
  }
  ```
  *(Unmounts `<MediaPlayer>`, flushing watch history and calling `services.player.stop()` with zero leaked audio!)*

### 3.4 Watch Page & Comment Minimalism
- **`VideoDetailView.vue` + `useVideoDetailPage.ts`**:
  - `showResumePrompt` (default `false`): gate `.resume-banner` with `v-if="settingsStore.settings.showResumePrompt && resumePositionMs !== null && resumeLabel"`.
  - `showComments` (default `true`): hide `<CommentSection>` and mobile `评论` tab when `false`.
  - `showRelated` (default `true`): hide `<RelatedVideosList>` when `false`, and early-return in `useVideoDetailPage.ts` `loadRelated()` when `!settingsStore.settings.showRelated` (zero wasted network call!).
  - `showSubtitles` (default `false`): hide desktop side `字幕` tab and mobile `字幕` tab when `false` (auto-reset active tab to `'browse'` / `'info'` if toggled off!).
- **`CommentItem.vue` + `CommentSection.vue`**:
  - Pass `:show-badges="settingsStore.settings.showCommentBadges"` from `CommentSection.vue` → `CommentItem.vue`.
  - In `CommentItem.vue`: gate `LV{{ comment.memberLevel }}` (`v-if="showBadges && comment.memberLevel > 0"`) AND `locationLabel` (`v-if="showBadges && locationLabel"`). Keep `UP` and `置顶` clean editorial text markers.
- **`VideoInteractBar.vue`**:
  - Keep single clean hairline bar (author link + Follow; 赞 / 收藏 / 加入队列 / 复制 BV; zero badge clutter or redundant secondary pills).

---

## 4. 100% Disjoint 3-Engineer File Ownership (`sprint/3.5-true-minimalism`)

| Engineer | Exclusive File Ownership (ZERO Overlap!) |
| :--- | :--- |
| **Dev 1 — Rust Host & Contracts** *(Commit first, ~3 min)* | `packages/contracts/src/app-methods.ts`, `native/host/src/host.rs`, `native/host/tests/sprint3_rpc.rs`, `native/host/tests/wave1_rpc.rs` |
| **Dev 2 — Settings Store/UI, Pull-to-Refresh, Infinite Scroll, Home, Search & App MiniPlayer Gate** | `apps/web/src/types/app.ts`, `apps/web/src/types/danmaku.ts`, `apps/web/src/stores/settings.ts`, `apps/web/src/stores/__tests__/settings.spec.ts`, `apps/web/src/services/NativeServices.ts`, `apps/web/src/services/__tests__/NativeServices.spec.ts`, `apps/web/test-support/MockNativeTransport.ts`, `apps/web/src/app/bootstrap/useAppBootstrap.ts`, `apps/web/src/components/app-shell/PageFrame.vue`, `apps/web/src/composables/usePullToRefresh.ts` *(new)*, `apps/web/src/composables/useInfiniteScroll.ts` *(new)*, `apps/web/src/composables/__tests__/scrollAndRefresh.spec.ts` *(new)*, `apps/web/src/App.vue`, `apps/web/src/pages/settings/**`, `apps/web/src/pages/home/**`, `apps/web/src/pages/search/**` |
| **Dev 3 — PlayerView Subtraction, Danmaku/Subtitle Fetch Gating, VideoDetail, InteractBar & Comments** | `apps/web/src/pages/player/components/PlayerView.vue`, `apps/web/src/pages/player/hooks/useWebPlayerPage.ts`, `apps/web/src/pages/player/hooks/__tests__/useWebPlayerPage.spec.ts`, `apps/web/src/components/media/MediaPlayer.vue`, `apps/web/src/pages/video-detail/index.vue`, `apps/web/src/pages/video-detail/hooks/useVideoDetailPage.ts`, `apps/web/src/pages/video-detail/components/VideoDetailView.vue`, `apps/web/src/components/video/VideoInteractBar.vue`, `apps/web/src/components/comments/CommentItem.vue`, `apps/web/src/components/comments/CommentSection.vue`, `apps/web/src/pages/__tests__/playerUi.spec.ts`, `apps/web/src/pages/__tests__/videoDetailIntegration.spec.ts`, `apps/web/src/pages/__tests__/commentSection.spec.ts` |

### Merge Gate Verification Checklist
1. `cargo test --workspace` & `cargo test --manifest-path native/host/Cargo.toml --features test-fixtures` (all 10 switches round-trip + legacy SQLite compat PASS).
2. `npm --prefix apps/web run check:architecture && npm --prefix apps/web run check:ui-rules && npm --prefix apps/web run lint && npm --prefix apps/web test && npm --prefix apps/web run build`.
3. Verify zero `换一换` / manual `加载更多` buttons on Home/Search; verify default OFF switches emit zero `danmaku.list` / `subtitles.list` / `search.hot` requests; verify `enableMiniPlayer: false` stops playback cleanly on leaving Watch Page; verify Pull-to-Refresh & Infinite Scroll leak zero listeners/observers across `KeepAlive` deactivate/activate!
