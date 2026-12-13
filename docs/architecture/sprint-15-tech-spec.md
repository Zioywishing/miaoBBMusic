# MiaoBili Sprint 15 Technical Architecture Specification

- **分支**：`sprint/15-pgc-gestures-cloudfav`（基于 `main` `743985f`）
- **作者**：Chief Architect (`studio-architect`)
- **上游依据**：`docs/product/sprint-15-prd.md`、`docs/sprints/product-principles.md` (v2.1 Laws 1–6)、`docs/design/ui-craft-skill.md` (Design System v3.0)
- **约束红线**：
  - `native/core` 严格 `#![forbid(unsafe_code)]`，所有新增/扩展结构体保持 `#[serde(default)]` 向后兼容，`test-fixtures` 100% 同步实现；
  - `check:architecture`（零相对路径导入、零 `hybrid/` & `playback/` 以外直接 Web I/O、零 Store → Service/Contract 导入）；
  - `check:ui-rules`（`packages/ui/src/styles.css` 以外零 `box-sizing`、零 `v-html`、零 H5 Fullscreen API、零滚动 `backdrop-filter`）；
  - **严格保留用户手调的共享元素封面飞回动画（`mediaTransition.ts`）与 320×640 播放器控制栏高度红线**。

---

## 0. 实时 B 站接口实测结论（消除全部开发盲区）

本规格已于 `kubuntu` 针对真实 `api.bilibili.com` 公开接口完成只读实测验证：

| 接口 | 实测结果 | 必须遵守的架构防坑点 |
| :--- | :--- | :--- |
| `GET /pgc/view/web/season?season_id=24439` / `?ep_id=216794` | `code: 0`，**顶层字段是 `result` 而非 `data`** | 1. 必须定义独立 `PgcApiResponse<T> { code, message, result: Option<T> }`。<br>2. **`episodes[].duration` 单位已经是毫秒**（如 `1869000` = 31m09s），**切勿乘以 1000**！<br>3. `type` (`season_type`)：`1` 番剧、`2` 电影、`3` 纪录片、`4` 国创、`5` 电视剧、`7` 综艺。<br>4. `user_status.follow` (`0\|1`)、`user_status.progress.last_ep_id`（`ss<id>` 入口续播定位）、`section[]`（预告/花絮/PV）。 |
| `GET /pgc/player/web/playurl?ep_id=...&cid=...&qn=...&fnval=4048&fnver=0&fourk=1&try_look=1` | `code: 0`，**顶层字段是 `result` 而非 `data`** | 1. 免费集（如 `ep216794`）返回完整 `result.dash` (`is_preview: 0`)。<br>2. 非大会员看大会员剧集（如 `ep199612`）返回 `result.durl` 试看流且 **`result.is_preview: 1`**（走现有 `ResolvedPlayUrl::Progressive` 播放并显示试看提示）。<br>3. 必须传 `Referer: https://www.bilibili.com/bangumi/play/ep<epId>`。<br>4. 地区/版权受限返回 `-10403` → `PLAYBACK_REGION_RESTRICTED`。 |
| `POST /pgc/web/follow/add` & `/pgc/web/follow/del` | 未登录返回 **`code: -401`**（非 `-101`！） | 必须将 `code == -101 \|\| code == -401` 统一映射为 `BilibiliError::NotAuthenticated`（前端 `AUTH_REQUIRED`）。 |
| `GET /x/web-interface/wbi/view?bvid=BV16s411j727` | 返回 `redirect_url: "https://www.bilibili.com/bangumi/play/ep216794"` | 精确区分 `/bangumi/play/(ep\|ss)(\d+)`（无缝转 PGC）与 `/cheese/play/`（返回独立 `PLAYBACK_CHEESE_UNSUPPORTED`）。 |
| `GET /x/v3/fav/folder/collected/list?pn=1&ps=50&up_mid=...&platform=web` | 实测返回混合项：`type == 11`（他人收藏夹）与 **`type == 21`（订阅的 UGC 合集）** | **重大防坑**：实测对 `type == 21` 项调用 `/x/v3/fav/resource/list?media_id={id}` 返回空 `medias: []`！Rust 解析层**必须严格仅保留 `type == 11`** 且有效（非失效空壳）的订阅收藏夹，过滤掉 `type == 21` 合集，杜绝点开空白/报错！ |
| `POST /x/v3/fav/folder/{add,edit,del}` | 实测均返回 `-101`（接口路径有效，非 404） | 表单提交 + `csrf={bili_jct}`；`privacy`: `"1"` 私密 / `"0"` 公开；`del` 参数为 `media_ids={id}`。 |

---

## 一、Pillar 1：PGC 番剧 / 纪录片 / 电影无缝播放架构

### 1.1 Rust 领域模型（`native/core/src/domain/catalog.rs`）

1. **`VideoSeasonEpisode` 扩展（向后兼容）**：
   - 已有字段：`ep_id: u64`, `aid: u64`, `bvid: String`, `cid: u64`, `title: String`, `duration_ms: u64`, `cover_url: String`。
   - 新增字段：
     ```rust
     #[serde(default)]
     pub badge: Option<String>,     // 如 "会员" / "限免" / "预告"（无则 None）
     #[serde(default)]
     pub is_pgc: bool,              // true 表示 PGC 分集（导航使用 ep<ep_id>）
     ```
2. **新增 `PgcMeta` 结构体并挂载到 `VideoDetail`**：
   ```rust
   #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct PgcMeta {
       pub season_id: u64,
       pub ep_id: u64,
       #[serde(default)]
       pub media_id: u64,
       /// 1=番剧, 2=电影, 3=纪录片, 4=国创, 5=电视剧, 7=综艺
       #[serde(default)]
       pub season_type: u32,
       #[serde(default)]
       pub season_title: String,
       #[serde(default)]
       pub ep_title: String,
       #[serde(default)]
       pub badge: Option<String>,
       #[serde(default)]
       pub publish_status: String,     // new_ep.desc，如 "已完结, 全6集"
       #[serde(default)]
       pub rating_score: Option<String>, // 如 "9.8"（避免 Eq 浮点问题）
       #[serde(default)]
       pub following: bool,            // user_status.follow == 1
       #[serde(default)]
       pub is_preview: bool,           // playurl 后可叠加或默认 false
       #[serde(default)]
       pub can_interact: bool,         // aid.is_some_and(|v| v > 0)
   }
   ```
   - `VideoDetail` 新增：
     ```rust
     pub pgc: Option<PgcMeta>,
     ```
   - `VideoSeason` / `VideoSeasonSection` 保持现有结构，PGC 时：
     - `sections[0]` 固定为正片（`section_id: 0`, `title: "正片"`, `episodes: result.episodes`）；
     - `sections[1..]` 依次映射 `result.section[]`（`title: section.title`, `episodes: section.episodes`）。

### 1.2 Rust 详情、重定向与播放链路（`native/core/src/infrastructure/bilibili.rs`）

1. **ID 解析与重定向分流**：
   - 新增辅助函数：
     - `parse_pgc_ep_id(raw: &str) -> Option<u64>`：匹配 `(?i)^ep([1-9]\d*)$`；
     - `parse_pgc_season_id(raw: &str) -> Option<u64>`：匹配 `(?i)^ss([1-9]\d*)$`；
     - `parse_redirect_pgc_target(redirect_url: &str) -> Option<(Option<u64>, Option<u64>)>`：提取 `/bangumi/play/ep(\d+)` 或 `/bangumi/play/ss(\d+)`。
   - **修正 `detect_view_playback_hint`**：
     - `/bangumi/play/` **不再**返回 `PLAYBACK_PGC_UNSUPPORTED`（转由 PGC 链路处理）；
     - `/cheese/play/` 返回独立提示码 **`PLAYBACK_CHEESE_UNSUPPORTED`**（文案：`B 站课堂内容暂不支持站内播放`）；
     - `is_upower_exclusive` 保持 `PLAYBACK_VIP_OR_CHARGING_REQUIRED`。
   - **`BilibiliClient::get_video_detail(video_id, signer)` 统一入口**：
     - **Case A**：`video_id` 为 `ep<id>` → 直接调用 `self.get_pgc_detail(Some(ep_id), None, None)`；
     - **Case B**：`video_id` 为 `ss<id>` → 直接调用 `self.get_pgc_detail(None, Some(season_id), None)`；
     - **Case C**：`video_id` 为 `BV...` / `av...` → 请求 `/x/web-interface/wbi/view`：
       - 若 `data.redirect_url` 命中 `/cheese/play/` → 记录 `PLAYBACK_CHEESE_UNSUPPORTED` 并返回原 `VideoDetail`（播放时清晰报课堂不支持，不死循环）；
       - 若 `data.redirect_url` 命中 `/bangumi/play/(ep|ss)(\d+)` → 透明调用 `self.get_pgc_detail(ep_id, season_id, Some(&data.bvid))`，并保留：
         - **`summary.bvid = original_bvid`**（关键！确保从首页/搜索/排行点入的 BV 卡片退出时，`.media-entry` 的 `data-media-key` 与原卡片 100% 一致，**共享元素封面飞回动画 `mediaTransition.ts` 零破损**！）；
         - 合并 `view.stat` / `view.owner` 作为兜底统计与出品方信息。
2. **`get_pgc_detail(ep_id, season_id, preserve_bvid)` 细节**：
   - 请求 `GET /pgc/view/web/season`（传 `ep_id` 或 `season_id`），反序列化 `PgcApiResponse<RawPgcSeason>`（读取 `result`）。
   - **目标集选择优先级**：
     1. 显式传入 `ep_id` → 在 `episodes` 及 `section[].episodes` 中精确匹配；
     2. 传入 `season_id` → 优先匹配 `user_status.progress.last_ep_id`（若 `> 0` 且存在于列表），否则取 `episodes[0]`，再否则取首个非空 `section.episodes[0]`。
   - **标题拼接规则（防重复标题）**：
     - 若总正片集数 `<= 1` 且 `season_type == 2`（单集电影），或 `ep.title == season_title` → 仅展示 `season_title`；
     - 否则：`title = format!("《{}》{} {}", season_title, format_ep_num(ep.title), ep.long_title).trim()`（纯数字 `ep.title` 格式化为 `第{n}话`（番剧/国创）或 `第{n}集`（纪录片/电视剧/综艺）；非数字如 `"SP1"`/`"普通话"` 直接保留）。
   - **老番 `aid == 0` 保护**：`aid = (ep.aid > 0).then_some(ep.aid)`，`can_interact = aid.is_some()`。
   - **缓存 `pgc_ep_map`（有界 64 条 FIFO）**：记录 `(bvid -> ep_id)` 与 `(cid -> ep_id)`，以便后续 `get_play_url` / `prepare_source` 即使只拿到 `bvid + cid` 也能零歧义走 PGC 播放链路！
3. **`get_pgc_play_url(ep_id, cid, quality)`**：
   - 请求 `GET /pgc/player/web/playurl`：
     - Query：`ep_id`, `cid`, `qn`, `fnval=4048`, `fnver=0`, `fourk=1`, `try_look=1`；
     - Header：`Referer: https://www.bilibili.com/bangumi/play/ep{ep_id}`；
   - 解析 `PgcApiResponse<PgcPlayUrlResult>`：
     - 错误码映射：`-10403` → `PLAYBACK_REGION_RESTRICTED`；`-101` → `NotAuthenticated`；`-404` / `62002` / `is_drm == true` → 对应清晰中文错误；
     - 提取 `is_preview = result.is_preview == 1`；
     - 优先解析 `result.dash`（含 `dash.flac` 30251，**严禁拉入 `dash.dolby`**），否则降级解析 `result.durl` 渐进流（VIP 6 分钟试看实测走此分支！）；
     - 返回 `PgcResolvedPlayUrl { resolved: ResolvedPlayUrl, is_preview: bool }`。
4. **`pgc_follow(season_id, follow)`**：
   - 需要登录态与 `csrf_token()`；
   - `POST /pgc/web/follow/add`（`follow == true`）或 `/pgc/web/follow/del`（`follow == false`），表单 `season_id={season_id}&csrf={csrf}`；
   - 将 `code == -101 || code == -401` 统一转为 `BilibiliError::NotAuthenticated`。

### 1.3 本地媒体代理 Custom Referer（`native/core/src/infrastructure/media_gateway.rs` & `native/host/src/source.rs`）

- `MediaSource::Remote` 新增 `referer: Option<HeaderValue>`（默认 `None` 时仍发 `"https://www.bilibili.com/"`）。
- 新增 `NativeMediaGateway::register_remote_with_options(urls, content_type, cookie_header, referer)`（现有 `register_remote_with_fallbacks` 委托给它并传 `None`，零破坏性）；`RemoteKey` 纳入 `referer` 避免混用缓存 token。
- `PlayableStream` 新增 `pub referer: Option<String>`，`PlaybackSources` 新增 `pub is_preview: bool`。
- `BilibiliSource::playback_sources_with_codecs` 检测 PGC（`video_id` 为 `ep<id>` / `ss<id>`，或入参 `ep_id: Option<u64>`，或 `client.lookup_pgc_ep_id(video_id, cid)`）：
  - 命中 PGC → 调用 `get_pgc_play_url`，所有返回流自动注入 `referer: Some(format!("https://www.bilibili.com/bangumi/play/ep{ep_id}"))` 与 `is_preview`；
  - 其余 DASH 轨道选择、FLAC/HEVC 降级、多镜像 `prioritize_cdn_urls` 100% 复用现有实现！
- `host.rs` `prepare_source`：
  - 读取可选 `epId`（`payload["epId"]`）透传给 `playback_sources_with_codecs`；
  - 返回 JSON 增加 `"isPreview": streams.is_preview`；
  - `error_dto` 新增 `"PLAYBACK_CHEESE_UNSUPPORTED"` → `("PLAYBACK_CHEESE_UNSUPPORTED", "playback", false, None)`；
  - 新增 RPC 路由 `"pgc.follow"` → `self.pgc_follow(&payload).await`（返回 `{ seasonId, following }`）。

### 1.4 前端 PGC 全链路与封面飞回保护

- **`apps/web/src/utils/bilibiliUrl.ts`**：
  - `ParsedBilibiliVideoInput.idKind` 扩展为 `'bvid' | 'aid' | 'ep' | 'ss'`；
  - 新增正则：
    - `BARE_EP_RE = /^ep([1-9]\d*)$/i` → 规范化为 `ep<digits>`；
    - `BARE_SS_RE = /^ss([1-9]\d*)$/i` → 规范化为 `ss<digits>`；
    - `BANGUMI_URL_IN_TEXT_RE` / `BANGUMI_SCHEMELESS_URL_RE`：匹配 `(?:https?:\/\/)?(?:(?:www|m)\.)?bilibili\.com\/bangumi\/play\/(ep[1-9]\d*|ss[1-9]\d*)(?:\/)?(?:\?[^\s#]*)?(?:#[^\s]*)?`（支持 `?t=83` 空降时间）；
  - `buildVideoJumpRoute` 仍指向 `/video/${parsed.videoId}`（携带 `?t=`），SearchPage 与 `Ctrl+K` 自动兼容！
  - `buildBilibiliShareUrl(videoId, partNumber, startSeconds, pgcEpId?)`：若 `pgcEpId > 0` 或 `videoId` 匹配 `/^ep\d+$/i`，输出 `https://www.bilibili.com/bangumi/play/ep${epId}`（仅在 `t > 0` 时追加 `?t=<sec>`，不附加 `?p=`）。
- **`apps/web/src/components/comments/richText.ts`**：
  - `matchUrl` 在 `BILI_HOST_RE` 下新增 `BILI_BANGUMI_PATH_RE = /^\/bangumi\/play\/(ep[1-9]\d*|ss[1-9]\d*)(?:\/|$)/i` → 生成 `{ type: 'videoRef', text: normalizedId, videoId: normalizedId }`，评论/简介/动态中的番剧链接一键站内打开！
- **Watch 页 & 选集 & `mediaTransition.ts` 保护**：
  - `VideoDetailView.vue`：`.media-entry` 的 `:data-media-key="props.videoId"`（而非可能被替换的别名），确保从首页/搜索/排行 BV 卡片进入 PGC 后返回时，与原卡片 `data-media-key` 100% 字节一致，**共享元素飞回零破损**！
  - `video-detail/index.vue` `openSeasonEpisode(episode)`：若 `episode.isPgc && episode.epId > 0`，使用 **`router.replace({ path: `/video/ep${episode.epId}` })`**（不堆积 20 层历史栈、返回直接回到来源列表），并清空旧分集状态同步刷新评论（`aid`）、弹幕（`cid`）、字幕（`cid`）与迷你条标题！
  - `WatchQueuePanel.vue` & `PlayerQueuePanel.vue`：
    - 选集行尾展示低饱和 `muted` 文字 `episode.badge`（如 `会员` / `预告`，零花哨彩色角标）；
    - 当前集高亮同时匹配 `episode.epId === activePgcEpId` 或 `episode.videoId === props.videoId`；
  - `useWebPlayerPage.ts` `findAdjacentSeasonEpisode`：当当前集位于 `season.sections[sectionIdx]` 时，自动连播**严格限定在同一 section 内递增**（正片播完停止，绝不误跳进 `section[1]` 预告/花絮！），并在 `isPreview === true` 时展示克制 HUD/行内轻提示 `大会员专享，当前试看前段`。
  - `VideoInteractBar.vue` & `CommentSection.vue`：
    - 当 `props.pgc` 存在时：UP 主栏位复用为剧集出品/番剧信息，原 `关注` 胶囊位置复用为 `追番 / 已追番`（`seasonType === 1 || seasonType === 4`）或 `追剧 / 已追剧`（其余类型），调用 `services.pgc.follow({ seasonId, follow })`（乐观切换 + 失败回滚 + `-101` 引导登录）；
    - 若老番 `aid == null`（`canInteract === false`）：`VideoInteractBar` 隐藏/禁用点赞/投币/三连/收藏，保留 `追番/追剧` 与 `分享`；`CommentSection` 显示安静空态 `该剧集暂未开放评论`（不发无效请求）。

---

## 二、Pillar 2：影院级触控手势 + `enablePlayerGestures` + `S3-07` 去重

### 2.1 单一互斥触控状态机（`apps/web/src/pages/player/components/PlayerView.vue`）

```ts
type StageGestureMode = 'idle' | 'pending' | 'seek' | 'volume' | 'brightness' | 'boost'
```

1. **严格输入边界与防冲突规则**：
   - **仅 `touch | pen`**：`event.pointerType === 'mouse'` **永不进入** `seek / volume / brightness`（桌面鼠标单击暂停、双击全屏、长按 `2.0×` 行为 100% 不变）；
   - **开关门控**：当 `props.enablePlayerGestures === false` 时，不启动 `pending → seek | volume | brightness`，原有单击显隐、双击 `±10s`、长按 `2.0×` 正常保留；
   - **28px 四边系统手势护城河**：在 `onStagePointerDown` 中检查 `clientX <= 28 || clientX >= innerWidth - 28 || clientY <= 28 || clientY >= innerHeight - 28`（及距 `.stage-surface` 四边 `< 28px`），命中边缘直接 `return`，100% 放行 Android 侧滑返回与通知栏下拉；
   - **排除交互子元素与弹窗态**：`target.closest('.overlay-controls, .overlay-top, button, input, a, [role="dialog"], .plugin-panel')` 或 `sidebar.value || props.desktopMini || props.covered || props.audioFocusMode` 直接跳过；
   - **双指立刻取消**：`activePointers.size > 1` 立刻取消进行中手势（不提交 seek）并重置为 `idle`。
2. **`touch-action` 分级隔离**：
   - 非全屏 `.stage-surface { touch-action: pan-y; }`：浏览器原生流畅滚页；仅水平滑（`|dx| >= |dy| * 1.25`）锁定 `seek`，垂直滑立刻退回 `idle` 并在 `pointercancel` 安全取消；
   - 全屏 `.player-page.is-fullscreen .stage-surface { touch-action: none; }`：开放横滑 `seek` + 左半屏（`relX < 0.5`）上下滑 `brightness` + 右半屏（`relX >= 0.5`）上下滑 `volume`。
3. **12px 轴向锁定 & 长按互斥**：
   - 在 `pending` 态下，若 `Math.hypot(dx, dy) > 12`：
     - 立即 `clearTimeout(longPressTimer)` 与 `clearTimeout(tapTimer)`（彻底与 `2.0×` 长按和单击/双击互斥！）；
     - 满足 `|dx| >= |dy| * 1.25 && durationMs > 0` → 锁定 `seek`，懒调用 `ensureVideoshotRequested()`，对 `stageSurface` 执行 `try { setPointerCapture(pointerId) } catch {}`；
     - 否则满足 `props.fullscreen && |dy| >= |dx| * 1.25` → 按 `relX < 0.5` 锁定 `brightness` 或 `volume`，执行 `setPointerCapture`；
     - 否则（非全屏垂直移动）→ 退回 `idle`，放行原生滚动。
   - 若 `350ms` 定时器先触发并进入 `boost` → 后续 `pointermove` 不再切换为其他手势。
4. **数值曲线、合成层渲染与安全收尾**：
   - **`seek`**：`spanMs = Math.min(180_000, Math.max(45_000, Math.round(durationMs * 0.25)))`；`targetMs = clamp(startPosMs + (dx / stageWidth) * spanMs, 0, durationMs)`。**仅在 `pointerup` 提交 `emit('seek', targetMs)`**；拖动期间零 seek 解码器、仅更新响应态渲染中上方胶囊（有 `videoshot` 显示 `160×90` 裁剪帧 + `MM:SS / MM:SS` + 有符号 `±MM:SS`）。
   - **`volume`**：`nextVol = clamp(startVol - dy / (stageHeight * 0.6), 0, 1)`，实时 `emit('volume', nextVol)`（`useWebPlayerPage.ts` 直接调用 `setVolume(nextVol)`）。
   - **`brightness`**：`nextBrightness = clamp(startBrightness - dy / (stageHeight * 0.6), 0.15, 1.0)`；通过组件外层/会话级 `ref(1)` 保持单次应用会话内切集/进出全屏一致，重启自动复位 `1.0`。渲染纯静态遮罩：
     ```html
     <div
       v-if="stageBrightness < 0.999"
       class="stage-brightness-dimmer"
       :style="{ opacity: ((1 - stageBrightness) * 0.78).toFixed(3) }"
       aria-hidden="true"
     />
     ```
     层级严格位于 `<WebVideoSurface>` 之上、`.overlay-top` / `.overlay-controls` / `.danmaku-layer` / `.subtitle-layer` / `.gesture-hud` 之下（`z-index: 1; pointer-events: none`），确保 `15%` 最低亮度下所有控件仍清晰可读！
   - **防误触与零泄漏**：
     - 任意手势结束设置 `suppressClickUntil = Date.now() + 450`，阻止松手后合成 `click` 误触暂停；
     - 胶囊在 `pointerup` 后 `400ms` 淡出（`gestureHudTimer` 在 `onBeforeUnmount` 清理）；
     - `pointercancel` / `lostpointercapture` / `window blur` / `visibilitychange` / `onBeforeUnmount` 均清理全部 timer、释放 capture、重置状态，且**不增加 `.overlay-controls` 高度**（守住 `320×640` 控制栏高度红线）。

### 2.2 `enablePlayerGestures` 全栈持久化

- `native/host/src/host.rs`：`SETTINGS_FEATURE_DEFAULTS` 新增 `("enablePlayerGestures", true)`，`SETTINGS_EXTRA_KEYS` 新增 `"enablePlayerGestures"`。
- `packages/contracts/src/app-methods.ts`：`SettingsDto` & `SettingsUpdatePayload` 新增 `enablePlayerGestures?: boolean`。
- `apps/web/src/stores/settings.ts`：`DEFAULT_FEATURE_SWITCHES` 新增 `enablePlayerGestures: true`，`SettingsPageView.vue`「播放体验」区块新增 `播放器触控手势` `UiSwitch` 行，通过 `MediaPlayer.vue` → `PlayerView.vue` 透传。

### 2.3 P2 顺手优化 `S3-07`：`plugins.list` 短窗口去重与防并发风暴

- **根因**：打开 `/video/:id` 时，`useWebPlayerPage.ts`（`L2030`）、`WebPipeline.ts`（`L775` 在 `open`/`buffering`/`playing` 多次触发 `activate('player.changed')`）、`App.vue`（`L372`）在 `800ms` 内重复触发 5 次 `plugins.list` IPC。
- **方案（零行为变化，纯减负）**：
  - 在 `apps/web/src/services/NativeServices.ts` 内为 `plugins.list` 增加 **in-flight Promise 合并 + `2_000ms` 短时结果缓存**：
    - 并发调用复用同一个 `inFlightPluginsList` Promise；
    - 2 秒内命中缓存直接返回浅拷贝 `{ items: [...cached.items] }`；
    - 任何插件变更方法（`importLocal`, `setEnabled`, `activatePending`, `uninstall`, `addRepository`, `pinVersion`, `downloadUpdate`）以及 `events.wait` 收到 `'plugins'` topic 时**立即 `invalidatePluginsListCache()`**；
  - 将 `WebPipeline` 构造注入的 `host` 回调中对 `'plugins.list'` 的调用也路由至该去重缓存（或在 `WebPipeline.ts` 自身 `activate()` 中共享同一 `2_000ms` 缓存并由 `mutatePlugin()` 失效）。
  - 预期效果：打开视频 800ms 内 `plugins.list` IPC 次数由 `5` 次降至 **`1` 次**，且插件启停/安装/卸载即时生效零陈旧。

---

## 三、Pillar 3：B 站云端收藏夹完整 CRUD 架构（100% 真实服务端）

### 3.1 Rust 数据模型与接口（`native/core`, `native/host`）

1. **`CloudFavoriteFolder` 扩展（`native/core/src/domain/catalog.rs`）**：
   ```rust
   fn default_cloud_folder_ownership() -> String {
       "created".into()
   }

   #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
   pub struct CloudFavoriteFolder {
       pub id: u64,
       pub fid: u64,
       pub mid: String,
       pub title: String,
       pub intro: Option<String>,
       pub cover_url: Option<String>,
       pub media_count: u64,
       pub attr: u32,
       pub is_private: bool,
       pub is_default: bool,
       pub fav_state: bool,
       #[serde(default = "default_cloud_folder_ownership")]
       pub ownership: String,        // "created" | "collected"
       #[serde(default)]
       pub owner_name: Option<String>, // 订阅他人收藏夹时的创建者昵称 (upper.name)
   }
   ```
2. **订阅列表拉取与 `type == 11` 严格过滤（`bilibili.rs`）**：
   - `cloud_favorite_folders(up_mid, rid)`：
     - **`rid.is_some()`（观看页「收藏到」弹窗）**：仅请求 `/x/v3/fav/folder/created/list-all?up_mid={mid}&type=2&rid={aid}`，严格只返回 `ownership: "created"`；
     - **`rid.is_none()`（`FavoritesPage → B 站收藏夹`）**：
       1. 请求 `/x/v3/fav/folder/created/list?pn=1&ps=50&up_mid={mid}` → 全部标记 `ownership: "created"`；
       2. 追加请求 `/x/v3/fav/folder/collected/list?pn=1&ps=50&up_mid={mid}&platform=web`（非 `-101` 网络失败降级忽略，不阻断自建列表展示）；
       3. **严格过滤**：仅保留 **`raw.folder_type == 11`**（实测 `type == 21` 为订阅 UGC 合集，无法被 `/x/v3/fav/resource/list` 读取），并过滤 `id == 0` 或已与自建夹 ID 重复的条目；标记 `ownership: "collected"`, `is_default: false`, `fav_state: false`, `owner_name: raw.upper.map(|u| u.name)`。
3. **新增真实写接口（`bilibili.rs`）**：
   - `cloud_favorite_create(title, intro, is_private) -> Result<CloudFavoriteFolder, BilibiliError>`：
     - 校验：`title.trim().chars().count()` ∈ `1..=20`，`intro.trim().chars().count()` ∈ `0..=200`；
     - `POST /x/v3/fav/folder/add`（form：`title`, `intro`, `privacy: if is_private { "1" } else { "0" }`, `csrf`）；
     - 返回新创建 `CloudFavoriteFolder`（`ownership: "created"`, `is_default: false`）。
   - `cloud_favorite_edit(folder_id, title, intro, is_private) -> Result<CloudFavoriteFolder, BilibiliError>`：
     - 校验同上；
     - `POST /x/v3/fav/folder/edit`（form：`media_id`, `title`, `intro`, `privacy`, `csrf`）；
     - 返回更新后的 `CloudFavoriteFolder`（`ownership: "created"`）。
   - `cloud_favorite_delete(folder_id) -> Result<(), BilibiliError>`：
     - `POST /x/v3/fav/folder/del`（form：`media_ids={folder_id}`, `csrf`）。
4. **Host 双端防御与 RPC 注册（`native/host/src/host.rs`）**：
   - 新增 RPC 路由：
     - `"cloudFavorites.create" | "fav.cloud.create"` → `{ title, intro?, isPrivate? }` → `{ folder: CloudFavoriteFolderDto }`
     - `"cloudFavorites.edit" | "fav.cloud.edit"` → `{ folderId, title, intro?, isPrivate?, ownership?, isDefault? }` → `{ folder: CloudFavoriteFolderDto }`
     - `"cloudFavorites.delete" | "fav.cloud.delete"` → `{ folderId, ownership?, isDefault? }` → `{ deleted: true, folderId }`
   - **后端防御铁律**：
     - 缓存最近拉取的 `cloud_folder_meta: HashMap<u64, (String, bool)>`（`(ownership, is_default)`）；
     - `edit` / `delete` 若检测到 `ownership == "collected"`（来自入参或缓存）→ 直接返回 `INVALID_REQUEST`（`订阅的他人收藏夹仅支持只读浏览`），绝不发无效写请求；
     - `delete` 若检测到 `is_default == true`（来自入参或缓存）→ 直接返回 `INVALID_REQUEST`（`默认收藏夹不可删除`）；
     - `title` 长度超出 `1..=20` 或 `intro` 超出 `0..=200` → 返回 `INVALID_REQUEST`；
     - 清理缓存中对应的 `folderId` 并广播 `"favorites"` 变更。
   - **单视频移出（含已失效视频）**：
     - 复用现有 `cloudFavorites.deal({ aid, addFolderIds: [], delFolderIds: [folderId] })`（已支持 `aid` 直传，无需 `bvid`！）。

### 3.2 契约与前端 CRUD 设计

- **`packages/contracts/src/app-methods.ts`**：
  - `CloudFavoriteFolderDto` 新增 `ownership?: 'created' | 'collected'`、`ownerName?: string | null`（已有 `intro?: string | null`）；
  - 新增 `'cloudFavorites.create'`, `'cloudFavorites.edit'`, `'cloudFavorites.delete'` 方法签名。
- **`apps/web/src/stores/cloudFavorites.ts`（纯 Pinia Store，零 Service 导入）**：
  - 新增纯 mutation actions：`upsertFolder(folder)`、`removeFolder(folderId)`、`removeResourceOptimistic(folderId, match: { aid?: number | null; videoId: string }) -> { removedItem, index, prevMediaCount } | null`、`restoreResource(folderId, snapshot)`（完整原子回滚！）。
- **`apps/web/src/pages/favorites/hooks/useCloudFavoritesPage.ts`**：
  - `CloudFolderView` 暴露 `intro: string`, `ownership: 'created' | 'collected'`, `ownerName: string | null`；
  - `CloudVideoView` 暴露 **`aid: number | null`**（确保已失效视频也能用真实 `aid` 移出！）；
  - 提供 `openCreateDialog()`, `openEditDialog(folder)`, `submitFolderDialog()`, `openDeleteDialog(folder)`, `confirmDeleteFolder()`, `removeVideoFromFolder(video)`（乐观移除 → 调真实 `services.cloudFavorites.deal` → 失败完整调用 `restoreResource` 回滚并展示错误提示）。
- **`apps/web/src/pages/favorites/components/CloudFavoritesView.vue` & `CloudFolderDialog.vue`**：
  - 左侧栏分为「我创建的」与「我订阅的」（仅当存在订阅夹时展示安静分段小标题），「我创建的」顶部提供 `+ 新建` 按钮；
  - 选中夹头部仅在 `selectedFolder.ownership === 'created'` 时展示 `编辑` 按钮及（`!selectedFolder.isDefault` 时）`删除` 按钮；
  - `VideoTile` 仅在 `selectedFolder.ownership === 'created'` 时传入 `menu-remove-label="移出此收藏夹"`；`.invalid-tile` 仅在 `created` 时右侧展示 `移出` 按钮；`collected` 文件夹严格只读；
  - 新建/编辑弹窗复用 `UiDialog`（`Surface-3`），输入框遵循 Design System v3.0 `Surface-2` 圆角 `10px`（禁止裸下划线），`isDefault` 编辑时名称只读并轻提示「默认收藏夹名称不可修改」。
- **`apps/web/src/components/video/FavoritePickerDialog.vue`**：
  - 防御性过滤 `folders.filter((f) => f.ownership !== 'collected')`，确保「收藏到」弹窗永远只显示自建收藏夹。

---

## 四、并行施工文件所有权切分表（ZERO File Overlap！）

施工严格分为 **Wave 1 → Wave 2** 两波。Wave 1 完成并编译通过后，Wave 2 三名 Web 工程师**完全并行、文件交集严格为空集 (`∅`)**！

### Wave 1：Rust 全栈 + 契约 + 共享 Transport / Service 基础层（1 名 `kubuntu-rust-engineer`）

| 独占文件范围 | 核心交付物 |
| :--- | :--- |
| `native/core/src/domain/catalog.rs` | `PgcMeta`, `VideoDetail.pgc`, `VideoSeasonEpisode.{badge,is_pgc}`, `CloudFavoriteFolder.{ownership,owner_name}` |
| `native/core/src/infrastructure/bilibili.rs` | `PgcApiResponse`, `get_pgc_detail`, `get_pgc_play_url`, `pgc_follow`, `PLAYBACK_CHEESE_UNSUPPORTED`, `cloud_favorite_folders`（含 `collected/list` 严格 `type == 11` 过滤）, `cloud_favorite_{create,edit,delete}` |
| `native/core/src/infrastructure/media_gateway.rs` | `register_remote_with_options` 支持自定义 PGC `Referer` |
| `native/core/tests/bilibili_adapter.rs` | PGC 详情/播放/追番/课堂隔离、`collected/list` `type == 11` vs `21` 过滤、云端夹 CRUD 单元测试 |
| `native/host/src/source.rs` | `PlayableStream.referer`, `PlaybackSources.is_preview`, `SourceAdapter` 新增 `pgc_follow` & `cloud_favorite_{create,edit,delete}` |
| `native/host/src/fixture.rs` | 完整 `test-fixtures` 桩（PGC 免费/试看/课堂、`created` + `collected` 收藏夹及 CRUD） |
| `native/host/src/host.rs` | `prepare_source` PGC `epId`/`isPreview`/custom `Referer`、`pgc.follow`、`cloudFavorites.{create,edit,delete}` 双端防御、`enablePlayerGestures: true` 持久化 |
| `native/host/tests/sprint15_rpc.rs`（新建） | 全套 RPC 集成测试（含 `isDefault` 禁删、`collected` 禁写、PGC 详情/播放/追番、`enablePlayerGestures` 持久化） |
| `packages/contracts/src/app-methods.ts` | 新增 `PgcMetaDto`, `pgc.follow`, `cloudFavorites.{create,edit,delete}`, `enablePlayerGestures`, `VideoSeasonEpisodeDto.{badge,isPgc}`, `CloudFavoriteFolderDto.{ownership,ownerName}` |
| `packages/contracts/src/player.ts` | `WebPlayerOpen.epId?`, `WebPlayerSnapshot.isPreview?` |
| `apps/web/src/types/app.ts` | `PgcMeta`, `VideoDetailModel.pgc`, `VideoSeasonEpisodeModel.{badge,isPgc}`, `FeatureSwitchKey` 增加 `enablePlayerGestures` |
| `apps/web/src/types/cloudFavorites.ts` | `CloudFavoriteOwnership`, `CloudFavoriteFolder.{intro,ownership,ownerName}`, `CloudFavoriteCreateInput`, `CloudFavoriteEditInput` |
| `apps/web/test-support/MockNativeTransport.ts` | 新增 `pgc.follow`、PGC `ep/ss` detail/resolve、`cloudFavorites.{create,edit,delete}`、`created` + `collected` mock 数据 |

> **Wave 1 严禁触碰**：`apps/web/src/pages/**`、`apps/web/src/components/**`、`apps/web/src/playback/**`、`apps/web/src/stores/**`、`apps/web/src/utils/**`、`apps/web/src/services/NativeServices.ts`（除最小编译适配外——等等：为确保 Wave 2 零冲突，`NativeServices.ts` 的全部新增接口映射 **AND** `S3-07` 2s 去重缓存统一放到下面哪一位？见下表精确归属！）。

> **修正零冲突归属（关键！）**：
> - `apps/web/src/services/NativeServices.ts` 由 **Wave 1** 一次性完成全部 DTO 映射与方法暴露（`pgc.follow`, `cloudFavorites.{create,edit,delete}`, `pgc`/`ownership`/`enablePlayerGestures` 映射），**不**让 Web-1/Web-3 触碰；
> - Wave 2 开始后，**只有 Web-2** 可编辑 `NativeServices.ts` 中 `plugins.list` 的 `S3-07` 去重缓存（以及 `WebPipeline.ts`）。Web-1 与 Web-3 **严禁编辑 `NativeServices.ts`**！

---

### Wave 2：3 名 `kubuntu-web-engineer` 完全并行（文件交集 = `∅`）

#### Web-1（PGC 番剧 / 纪录片 / 电影全链路）
- **独占文件**：
  - `apps/web/src/utils/bilibiliUrl.ts`
  - `apps/web/src/utils/__tests__/bilibiliUrl.spec.ts`
  - `apps/web/src/components/comments/richText.ts`
  - `apps/web/src/components/comments/CommentSection.vue`（老番 `aid == null` 空态保护）
  - `apps/web/src/components/video/VideoInteractBar.vue`（PGC 追番/追剧、`aid == null` 保护、PGC 分享链接）
  - `apps/web/src/components/video/WatchQueuePanel.vue`（PGC badge 柔和展示、`epId` 当前集匹配）
  - `apps/web/src/components/player/PlayerQueuePanel.vue`（PGC badge 柔和展示、`epId` 当前集匹配）
  - `apps/web/src/pages/video-detail/index.vue`（PGC 分集 `router.replace('/video/ep...')`）
  - `apps/web/src/pages/video-detail/hooks/useVideoDetailPage.ts`（传递 `epId`、PGC 详情与追番同步）
  - `apps/web/src/pages/video-detail/components/VideoDetailView.vue`（保活 `:data-media-key="props.videoId"` 守护 `mediaTransition.ts` 飞回、透传 `pgc` 与 `isPreview` 试看提示）
  - `apps/web/src/pages/__tests__/pgcPlayback.spec.ts`（新建：覆盖 BV 重定向、ep/ss 直达、切集、老番 `aid==0`、追番/追剧、分享 URL、`mediaTransition` key 一致性）
- **严禁触碰**：`PlayerView.vue`、`useWebPlayerPage.ts`、`MediaPlayer.vue`、`WebPipeline.ts`、`NativeServices.ts`、`stores/settings.ts`、`pages/settings/**`、`pages/favorites/**`、`stores/cloudFavorites.ts`、`FavoritePickerDialog.vue`。

#### Web-2（影院触控手势 + `enablePlayerGestures` + `S3-07` 去重 + Player 侧 PGC 同分节连播/试看透传）
- **独占文件**：
  - `apps/web/src/services/NativeServices.ts`（仅 `S3-07` `plugins.list` in-flight 合并 + 2s 短缓存及 mutation/`plugins` 事件失效）
  - `apps/web/src/playback/WebPipeline.ts`（透传 `epId` / `isPreview` + `S3-07` `plugins.list` 复用短缓存）
  - `apps/web/src/pages/player/hooks/useWebPlayerPage.ts`（`setVolume`、`isPreview` 轻提示、`findAdjacentSeasonEpisode` PGC 同 section 连播保护、`enablePlayerGestures` 读取）
  - `apps/web/src/components/media/MediaPlayer.vue`（透传 `enablePlayerGestures`, `isPreview`, `@volume`）
  - `apps/web/src/pages/player/components/PlayerView.vue`（单一互斥触控状态机 `idle→pending→seek|volume|brightness|boost`、28px 护城河、`touch-action` 分级、`.stage-brightness-dimmer`、胶囊浮层、不增厚 `.overlay-controls`）
  - `apps/web/src/stores/settings.ts`（`enablePlayerGestures: true` 默认值与归一化）
  - `apps/web/src/pages/settings/components/SettingsPageView.vue`（播放体验增加 `播放器触控手势` 开关）
  - `apps/web/src/pages/settings/hooks/useSettingsPage.ts` & `apps/web/src/pages/settings/index.vue`（绑定 `enablePlayerGestures`）
  - `apps/web/src/pages/__tests__/playerTouchGestures.spec.ts`（新建：覆盖 28px 死区、鼠标隔离、非全屏纵滑让位、全屏亮度/音量/横滑 `videoshot`、长按互斥、`enablePlayerGestures: false`、`S3-07` 5→1 次去重、PGC 同分节自动连播）
- **严禁触碰**：`pages/video-detail/**`、`components/video/**`、`components/comments/**`、`utils/bilibiliUrl.ts`、`PlayerQueuePanel.vue`、`pages/favorites/**`、`stores/cloudFavorites.ts`。

#### Web-3（B 站云端收藏夹完整 CRUD UI & Store & 弹窗）
- **独占文件**：
  - `apps/web/src/stores/cloudFavorites.ts`（`upsertFolder`, `removeFolder`, `removeResourceOptimistic`, `restoreResource`）
  - `apps/web/src/pages/favorites/index.vue`（转发新建/编辑/删除/移出视频事件）
  - `apps/web/src/pages/favorites/hooks/useCloudFavoritesPage.ts`（CRUD 状态机、校验、`aid` 透传、移出视频乐观更新与完整回滚）
  - `apps/web/src/pages/favorites/components/CloudFolderDialog.vue`（新建：Design System v3.0 `UiDialog` 新建/编辑与删除确认弹窗）
  - `apps/web/src/pages/favorites/components/CloudFavoritesView.vue`（「我创建的 / 我订阅的」分区、只读门控、移出视频 & 已失效视频移出）
  - `apps/web/src/components/video/FavoritePickerDialog.vue`（严格过滤 `ownership !== 'collected'`）
  - `apps/web/src/pages/favorites/__tests__/cloudFavoritesPage.spec.ts`
  - `apps/web/src/pages/favorites/__tests__/favoritePicker.spec.ts`
- **严禁触碰**：`pages/video-detail/**`、`pages/player/**`、`pages/settings/**`、`components/media/**`、`components/comments/**`、`playback/**`、`NativeServices.ts`、`stores/settings.ts`。

---

## 五、验证与合并门禁清单

1. **Rust**：
   - `cargo test --workspace` & `cargo test --workspace --features test-fixtures`（0 warnings，`#![forbid(unsafe_code)]`）；
   - 真实在线只读烟雾测试（`#[ignore]` 或显式跑）：`ss24439` (`人生一串`) 详情 + `ep216794` 播放流 + `ep199612` VIP 试看 `is_preview == true` + `/cheese/play/` 拒绝。
2. **Web 静态与单测**：
   - `npm --prefix apps/web run check:architecture`
   - `npm --prefix apps/web run check:ui-rules`
   - `npm --prefix apps/web run lint`（`vue-tsc --noEmit` 0 errors）
   - `npm --prefix apps/web run test`（覆盖新建 `pgcPlayback.spec.ts`、`playerTouchGestures.spec.ts` 及更新后的 `bilibiliUrl.spec.ts`、`cloudFavoritesPage.spec.ts`、`favoritePicker.spec.ts`）
   - `npm --prefix apps/web run build`
3. **性能与真机门禁**：
   - `node tool/perf-audit.mjs` → `EXIT_CODE: 0`（12/12 组合 `rAF p99 <= 20ms`，`0` LongTasks `> 50ms`，50 次跳转堆增 `<= 15%`）；
   - 确认打开 `/video/:id` 800ms 内 `plugins.list` 调用 `<= 1` 次（`S3-07` 修复生效）；
   - 确认从首页 BV 卡片打开 PGC 视频再返回，共享元素封面飞回动画 `mediaTransition.ts` 完整生效且 `320×640` 播放器控制栏零增厚。
