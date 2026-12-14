# MiaoBili Sprint 20 产品需求文档（PRD）

- **分支**：`sprint/20-bili-polish-playback`（基于 `main` `d1ffec8`）
- **版本定位**：直播 `hls-fmp4` 全端通播与自动容错 + 全站错误语义人性化治理 + 云端收藏夹整理与稍后再看清空闭环
- **遵循宪章**：《MiaoBili 产品宪法 v2.1（Law 1–6）》《四问产品准入铁律》（`docs/product/feature-rigor-audit.md` 第 4 章）《Design System v3.0 视觉工艺规范》（`docs/design/ui-craft-skill.md`）
- **覆盖平台**：Desktop（`1440×900` AppImage / Electron）· Tablet（小米平板 5 Pro `1138×710` / `710×1138` ARM64 APK）· Phone（`390×844` / `360×800` / `320×640`）× 浅色 / 深色双主题

---

## 0. 最新 `main`（`d1ffec8`）实地源码盘点与候选淘汰记录

立项前已对 `kubuntu` 最新 `main`（`d1ffec8`）全仓源码做实地只读核验，严格剔除已建成能力与未通过四问闸门的候选需求：

| 候选方向 | 实地核验事实（`d1ffec8` 精确源码定位） | 结论 |
| :--- | :--- | :--- |
| **VOD CDN 备用源切换 / `403` 刷新 / FLAC & HEVC 降级** | `native/core/src/infrastructure/media_gateway.rs` 已建成 `register_remote_with_fallbacks` 粘性故障转移；`apps/web/src/playback/WebPipeline.ts`（`L370-421, L618-681`）已建成 `403/410` 刷新、在线重连、FLAC→AAC 与 HEVC→AVC 降级 | **淘汰（已建成，严禁重复）** |
| **搜索空态热搜榜 & 搜索「直播」Tab** | `native/core/src/infrastructure/bilibili.rs` 已建成 `/x/web-interface/wbi/search/square`（`L3198-3214`）与 `search_live_rooms`（`L831-928`），`useSearchPage.ts`（`L500`）已接通 | **淘汰（已建成，严禁重复）** |
| **跨视频保持点播播放倍速** | `apps/web/src/playback/WebPipeline.ts`（`L708-760`）`player.open` 切视频时不会重置 `this.value.rate`，连续剧/教程连播已保持当前倍速 | **淘汰（已满足，不造伪需求）** |
| **长按点赞按钮触发一键三连** | `VideoInteractBar.vue`（`L665-676, L849-860`）已在 `···` 菜单内提供真实 `action: triple`；相比真机直播无法播放与全站裸英文报错，属次优交互锦上添花 | **延后（不占 Sprint 20 核心席位）** |
| **高能进度条 (`pbp`) / 任何音乐练唱扩展** | 进度条额外曲线增加视频画布视觉噪音（Q4 扣分），音频/练唱扩展违背 Law 6 | **淘汰（违背 Q4 / Law 6）** |
| **直播间 `hls-fmp4` Android WebView 播放失败 + 零自动换线/降档容错** | **Sprint 19 小米平板 5 Pro 真机实测痛点（赛事房 `7734200` `qn=10000`）**，源码精确定位 4 处根因：`LiveStreamPlayer.ts:282-290` 在 Android WebView 因 `canPlayType(application/vnd.apple.mpegurl) === maybe` 强走原生 `<video>` 导致无法解 `#EXT-X-VERSION:7` / `#EXT-X-MAP` fMP4；`bilibili.rs:5726` `candidates.into_iter().next()` 丢弃了同房可用 `hls-ts` 备选；`media_gateway.rs:798-853` 未对嵌套 Master 子 `.m3u8` 递归重写；`useLiveRoomPage.ts:277-279` 失败后无自动换线/降档且无直播清晰度记忆 | **✅ 立项 Pillar 1（P0）** |
| **全站 28+ 处用户可见错误直接透出裸 `error.message` / 内部码** | 实地扫描 `apps/web/src/` 发现 `useCloudHistoryPage.ts`（7 处）、`useWatchLaterPage.ts`（3 处）、`useCloudFavoritesPage.ts`（2 处）、`usePgcFollowPage.ts`（2 处）、`useFavoritesPage.ts`、`useHomePage.ts`、`useLiveRoomPage.ts`、`LiveStreamPlayer.ts`（`L426, L532` 裸露 `HLS_PLAYLIST_HTTP_*`）、`VideoInteractBar.vue`（`L343`）、`PlayerPluginList.vue`、`useAppBootstrap.ts`（`BOOTSTRAP_FAILED`）仍绕过 `humanizeAppError` | **✅ 立项 Pillar 2（P0）** |
| **B 站云端收藏夹一键清理失效 + 跨夹移动/复制 + 稍后再看清空全部** | 实地核验 `bilibili.rs` 与 `NativeServices.ts` 均**未实现** `/x/v3/fav/resource/clean`、`/x/v3/fav/resource/move`、`/x/v3/fav/resource/copy`、`/x/v2/history/toview/clear`；真实长龄账号（如 `今春杪` 509 条默认收藏）目前清理失效视频只能逐条点 `×`，也无法把视频从默认夹整理到主题夹 | **✅ 立项 Pillar 3（P0）** |

---

## 一、Pillar 1：直播间 `hls-fmp4` / `hls-ts` 全端高可用播放引擎 + 自动换线/降档容错与画质记忆（P0）

### 1.1 四问产品准入论证（Mandatory 4-Question Gate）

| 准入维度 | 严格论证 |
| :--- | :--- |
| **Q1. 真实用户高频场景与痛点** | **直接源自 Sprint 19 小米平板 5 Pro 真机实测阻断级缺陷**：B 站大型赛事/热门蓝光直播间（如用户真实关注的 `7734200` 英雄联盟赛事 `qn=10000`）默认下发 `hls-fmp4`（`#EXT-X-VERSION:7` / `#EXT-X-MAP` + `.m4s`）。当前 Android WebView 误将其交给系统原生 `<video>` 解码，直接黑屏报错「直播流播放失败」；同时主线偶发波动时不会自动切备用线，且每次换房又强制打回原画 `10000`。解决此问题是直播模块从“能打开”迈向“日常稳定可用”的关键一跳。 |
| **Q2. 100% 真实服务端数据与零欺骗** | 100% 基于 B 站真实 `/xlive/web-room/v2/index/getRoomPlayInfo` 返回的多协议/多格式候选流（`http_hls/fmp4`、`http_hls/ts`、多 CDN Host 与 `accept_qn` 档位）；Rust 代理递归重写嵌套 Master `.m3u8` 并维持严格域名白名单（SSRF 安全）；画质偏好写入本地 SQLite `AppSettings`，若目标房间无该档位由 B 站服务端真实匹配最接近可用 `qn`。 |
| **Q3. 纯 B 站核心边界（Law 1 / Law 6）** | 直播播放高可用引擎、代理兼容与画质记忆属于 B 站直播最基础的核心播放基础设施，零 K 歌/音频 DSP/音乐 App 膨胀，严格遵守 Law 1 与 Law 6。 |
| **Q4. 三端像素成本（`320px–1440px`）** | **0 新增顶栏入口、0 新增画布常驻按钮、0 设置页新增控件**。自动切换与降档仅复用现有克制的 3 秒轻提示浮层；画质记忆直接附着在直播间现有画质选择菜单上，三端 `320px–1440px` 零布局负担。 |

### 1.2 功能与接口规格

#### 1.2.1 Rust 后端：多协议候选保留 + 嵌套 Master Playlist 安全递归重写
1. **`native/core/src/infrastructure/bilibili.rs`（`live_play_info`）与 `native/host/src/host.rs`（`live_play_info`）**：
   - 保留 `("http_hls", "fmp4", "avc")` 为首选格式，**但不再通过 `candidates.into_iter().next()` 丢弃同房其他兼容格式**。
   - 在单次 `live_play_info` 返回的 `lines[]` 中：
     - 先收集最高优先级格式（如 `hls-fmp4` + `avc`）的去重 CDN 线路（最多 4 条）；
     - 若同房 B 站响应还包含次优兼容格式（如 `hls-ts` + `avc`，或 `hls-fmp4` + `hevc`），追加最多 2 条不同协议/编码的兜底线路（总计上限 `MAX_LIVE_PLAY_LINES = 6`），全部注册到 `NativeMediaGateway` 并在切房/切画质/退出时按 `sourceIds` 全量释放，杜绝内存/句柄泄漏。
   - 每条 `LivePlayLine` 显式携带字段：
     - `index: number`
     - `label: string`（例如：`主线`、`线路 2`、`兼容线路 3` —— 用户可读、不露英文协议术语）
     - `sourceId: string`
     - `streamUrl: string`
     - `streamKind: hls-fmp4 | hls-ts | flv`
     - `codec?: avc | hevc | string`
   - 保持顶层 `sourceId`、`streamUrl`、`streamKind` 向后兼容，不破坏既有单测与协议。
2. **`native/core/src/infrastructure/media_gateway.rs`（`serve_live_hls_segment` & `rewrite_hls_attr_uri`）**：
   - 修复嵌套 Master Playlist 漏洞：当 `serve_live_hls_segment` 代理的上游内容为 HLS 播放列表（URL 路径含 `.m3u8` 或上游 `Content-Type` 含 `mpegurl` 或响应体以 `#EXTM3U` 开头）时，**必须同样经 `rewrite_live_hls_playlist` 重写子清单中的 `#EXT-X-MAP`、`#EXT-X-KEY` 与相对分片路径**，再返回 `application/vnd.apple.mpegurl` 且设 `Cache-Control: no-store`。
   - 兼容 `#EXT-X-MAP` 中的无引号或单引号 URI 属性解析边界，同时维持 100% 既有 SSRF 白名单校验（`permits_secure_media_url`）与 `LiveSegmentAllowlist` 上界约束。

#### 1.2.2 前端 `LiveStreamPlayer.ts`：协议感知引擎路由 + 同线双引擎兜底
1. `LiveStreamPlayer.load(playlistUrl, options?: { streamKind?: LiveStreamKind; codec?: string })` 新增协议与编码感知：
   - **当 `streamKind === hls-fmp4`**：
     - 只要当前运行环境支持 `MediaSource` 且匹配可用 fMP4 MIME（支持 `avc` 与可选 `hevc` MIME 候选探测），**强制优先走 MSE fMP4 引擎**（即使 Android WebView `canPlayType(application/vnd.apple.mpegurl)` 返回 `maybe`，也绝不交给会崩溃的 Android 原生 `<video>` HLS 解码器！）。
     - 仅当浏览器不支持 `MediaSource`（如旧版 iOS WebKit）时才走原生 `<video>`。
     - 若 MSE 初始化或首片解码遭遇致命 `SOURCE_BUFFER_ERROR` / 编码不支持，且当前环境宣称支持原生 HLS，可原位降级尝试原生一次；否则向调用方发射结构化错误对象（含 `code`，例如 `LIVE_FORMAT_UNSUPPORTED`、`LIVE_STREAM_HTTP_ERROR`、`LIVE_BUFFER_ERROR`），**绝不向 UI 透传裸英文字符串**。
   - **当 `streamKind === hls-ts`**：
     - 若运行环境原生支持 HLS（Android WebView / Safari），优先走原生 `<video>`（低内存、低功耗、原生 `.ts` 稳定度极高）。
     - 若运行环境不支持原生 HLS（Desktop Chromium / Electron），**禁止把 `.ts` 分片硬塞进 `video/mp4` SourceBuffer**，立即以结构化错误码 `LIVE_FORMAT_UNSUPPORTED` 回调上层触发无缝跳过该线路并切向兼容 `hls-fmp4` 线路或降档。
   - **原生 `<video>` 播放超时保护**：若原生 `<video>` 启动后 `10s` 内既无 `playing` 也无 `error`（部分 Android WebView 遇到不支持的 fMP4/死链会静默卡死不发 `error`），触发结构化超时错误 `LIVE_PLAYBACK_TIMEOUT`，交由上层自动故障切换。

#### 1.2.3 `useLiveRoomPage.ts`：自动静默容错切换状态机 + 直播清晰度偏好记忆
1. **自动静默容错切换（不断开实时弹幕 WebSocket）**：
   - 当 `LiveStreamPlayer` 触发致命错误（且非用户手动暂停、非离开页面、令牌 `token === loadToken`）：
     1. **Tier 1（同画质自动换线）**：从 `lines[]` 中挑选下一条尚未在 `triedLineIndices` 中尝试、且当前平台支持其 `streamKind` 的线路静默切换（切线期间保持 `buffering` 状态，不闪出红色报错遮罩，不断开 `LiveDanmakuClient`）。
     2. **Tier 2（画质自动降档 1 次）**：若当前 `qn` 下所有兼容线路均已尝试失败，且尚未在本轮播放触发过自动降档（`!autoDowngraded`），检查 `acceptQn` 中是否存在严格低于当前 `currentQn` 的次高档位（例如 `10000 -> 400 -> 250 -> 150`）：
        - 若存在：标记 `autoDowngraded = true`，自动以该次高 `qn` 重新请求 `live.playInfo` 并起播；起播成功后显示克制的 3 秒轻提示（`已自动切换至{label}画质`）；
        - 若仍失败或无更低档位：停止自动重试，展示干净的人性化错误浮层（提供「刷新重试」「切换画质」入口）。
   - **防死循环与状态重置**：切换房间、用户手动点选线路、用户手动点选画质、点击「刷新流」时，清空 `triedLineIndices` 并重置 `autoDowngraded = false`。
2. **直播清晰度偏好记忆 (`preferredLiveQuality`)**：
   - 在 `AppSettings`（TypeScript 类型 + Pinia `settingsStore` + SQLite `extra` 持久化）新增字段 `preferredLiveQuality: number | auto`，默认 `auto`（保持当前进入自动最高画质行为，0 破坏性变更）。
   - 用户在直播间画质菜单手动选择某一清晰度（如 `400` 蓝光、`250` 超清、`10000` 原画）时，静默写入 `preferredLiveQuality`；下次进入任意直播间请求 `live.playInfo` 时优先携带该 `qn`（`auto` 时不传 `qn` 由默认 `10000` 协商）。
   - 自动容错降档（Tier 2）属于临时兜底，**绝不覆写**用户持久化保存的 `preferredLiveQuality`！

### 1.3 验收标准
- [ ] **小米平板 5 Pro 真机实测（核心验收）**：打开真实 `hls-fmp4` 高码率直播间（如 `7734200` 英雄联盟赛事 `qn=10000` 或同类 `hls-fmp4` 房间），自动经 MSE fMP4 顺利出画且音画同步，不再出现「直播流播放失败」；全屏/竖屏/横屏切换流畅，弹幕正常流动。
- [ ] **Desktop + Pad 双端协议兼容**：`hls-fmp4` 房间在 Desktop 与 Android WebView 均优先走 MSE fMP4；纯 `hls-ts` 线路在 Android 走原生、在 Desktop 自动跳过不兼容格式而切到可用线，零 `SOURCE_BUFFER_ERROR` 崩溃。
- [ ] **嵌套 Master m3u8 代理单测**：Rust 单测验证 Master m3u8 指向的子 `.m3u8` 经 `/live-hls/{token}/seg/{seg_id}` 返回时，其内部 `#EXT-X-MAP` 与相对分片 URI 全部被安全重写并通过 SSRF 校验。
- [ ] **自动容错状态机单测**：Mock 主线 502 / 超时 → 自动静默切至线路 2（弹幕不断连）→ 全线失败 → 自动降档 1 次至次高画质并成功出画 + 展示降档轻提示 → 全部失败时停止重试且无死循环。
- [ ] **画质偏好记忆单测**：直播间手动选 `250` 后重启/换房自动以 `qn=250` 请求；自动容错降档不会污染用户保存的偏好。

---

## 二、Pillar 2：全站错误文案人性化统一治理 & 零原始异常泄漏架构护栏（P0）

### 2.1 四问产品准入论证（Mandatory 4-Question Gate）

| 准入维度 | 严格论证 |
| :--- | :--- |
| **Q1. 真实用户高频场景与痛点** | B 站日常使用中，断网、登录过期（`-101`）、触发风控（`-352/-412/-799`）、视频/评论已删（`-404`）、直播源 403/502、收藏夹限额极其常见。当前全仓经代码扫描仍有 **28+ 处**直接向页面渲染 `Bilibili returned API code -404: ...`、`HLS_PLAYLIST_HTTP_403`、`BOOTSTRAP_FAILED`、`Failed to fetch` 等裸英文/内部技术错误，严重割裂极简阅读体验。 |
| **Q2. 100% 真实服务端状态映射** | 所有错误码映射严格忠实于 B 站真实错误语义与本地传输/媒体真实故障类型，不掩盖真实失败状态，且保留可重试按钮与开发/诊断日志中的完整原始错误（仅在面向用户的展示层做人性化转译）。 |
| **Q3. 纯 B 站核心边界（Law 1 / Law 6）** | 纯底层基础体验质量治理，无功能膨胀、无插件越界、无业务偏移。 |
| **Q4. 三端像素成本（`320px–1440px`）** | **0 新增控件、0 新增视觉元素、0 布局变化**；简短克制的中文提示在 `320px` 窄屏比长串英文 stack/API code 更不易折行爆宽。 |

### 2.2 功能与接口规格

1. **全面增强 `apps/web/src/utils/errorMessage.ts`（唯一用户文案出口）**：
   - 保持 `humanizeAppError(caught: unknown, fallback: string): string` 为全仓统一入口，补齐以下完整映射矩阵（优先级：精确 `AppError.code` → B 站数字错误码 → 媒体/直播内部码 → 网络/HTTP 传输异常 → 兜底 `fallback`）：
     - **鉴权与风控**：`AUTH_REQUIRED` / `UNAUTHENTICATED` / `-101` → `请先登录 B 站账号`；`RATE_LIMITED` / `-352` / `-412` / `-799` / `HTTP 412` / `HTTP 429` → `请求过于频繁或触发安全校验，请稍后再试`。
     - **内容与评论**：`-404` / `啥都木有` → `内容已不存在或已被删除`；`12002 / 12051 / 12052` → `该内容已关闭评论区`；`12006 / 12022` → `原评论可能已被删除或折叠`；`12015 / 12016 / 12025` → `评论发送失败，请检查内容后重试`。
     - **收藏夹与稍后再看**：`11000 / 11010` → `收藏夹内容操作失败，请刷新后重试`；`11201` → `该视频已在目标收藏夹中`；`11202` → `目标收藏夹数量已达上限`；`90001 / 90003` → `稍后再看列表已达上限，请先清理部分视频`。
     - **直播与媒体引擎**：`LIVE_FORMAT_UNSUPPORTED` → `当前线路格式暂不兼容，正在切换其他线路`；`LIVE_PLAYBACK_TIMEOUT` → `直播流连接超时，请刷新或切换线路`；`HLS_PLAYLIST_HTTP_*` / `HLS_INIT_HTTP_*` / `HLS_SEG_HTTP_*` / `SOURCE_BUFFER_ERROR` / `LIVE_STREAM_HTTP_ERROR` / `LIVE_BUFFER_ERROR` → `直播流暂时中断，请尝试切换线路或刷新`；`MEDIA_WORKER_FAILED` / `MEDIA_SOURCE_EMPTY` / `PLAYER_NOT_OPEN` → `播放引擎初始化失败，请重试`；`BOOTSTRAP_FAILED` → `应用初始化失败，请重启后重试`。
     - **网络与原始英文拦截**：扩展 `RAW_INTERNAL_PREFIX_RE` 与正则兜底，拦截一切 `Bilibili returned API code`、`source error:`、`http error:`、`network error`、`bilibili transport failed`、`Failed to fetch`、`Load failed`、`ECONNREFUSED`、`ETIMEDOUT`、`AbortError`、`TypeError:`、`Error:`、`HLS_*`、`MEDIA_*`、`UNEXPECTED_ERROR`、`BOOTSTRAP_FAILED`，统一收敛至调用方提供的精准中文 `fallback`（不再把任何英文技术报文泄露给用户）。
     - **纯中文业务文案直通**：若后端/插件返回的是已经友好的中文业务提示（不含上述内部码/英文异常前缀），允许安全透传。
2. **全仓 28+ 处泄漏点彻底清理迁移**（逐文件核验清单）：
   - `apps/web/src/pages/history/hooks/useCloudHistoryPage.ts`（7 处：`L259, L262, L311, L314, L549, L576, L607`）
   - `apps/web/src/pages/favorites/hooks/useWatchLaterPage.ts`（3 处：`L93, L180, L201`）
   - `apps/web/src/pages/favorites/hooks/useCloudFavoritesPage.ts`（`L127-134` 收口走 `humanizeAppError`）
   - `apps/web/src/pages/favorites/hooks/usePgcFollowPage.ts`（2 处：`L100, L140`）
   - `apps/web/src/pages/favorites/hooks/useFavoritesPage.ts`（`L183-184`）
   - `apps/web/src/pages/home/hooks/useHomePage.ts`（`L190-191`）
   - `apps/web/src/pages/live/hooks/useLiveRoomPage.ts`（`L376`）& `apps/web/src/playback/LiveStreamPlayer.ts`（`L426, L532`）
   - `apps/web/src/components/video/VideoInteractBar.vue`（`L342-345`）
   - `apps/web/src/components/PlayerPluginList.vue`（`L138`）
   - `apps/web/src/app/bootstrap/useAppBootstrap.ts`（`L82`）
   - `apps/web/src/pages/player/hooks/useWebPlayerPage.ts`（`L1779` 本地字幕解析错误等用户提示处）
   - 以及盘点检查 `apps/web/src/pages/downloads/**`、`apps/web/src/pages/settings/**`、`apps/web/src/pages/space/**`、`apps/web/src/pages/messages/**` 中所有用户可见报错赋值，确保无一遗漏。
3. **防回退自动化架构闸门**：
   - 在 `apps/web/scripts/check-architecture.mjs` 新增静态扫描规则：禁止在 `apps/web/src/pages/**`、`apps/web/src/components/**`、`apps/web/src/app/**` 中将 `error instanceof Error ? error.message`（或 `caught.message`）直接赋值给用户态展示字段（如 `errorMessage` / `actionError` / `streamError` / `clearError` / `feedback` / `notice`），强制走 `humanizeAppError(...)`；CI / `npm run build` 自动拦截违规回退。

### 2.3 验收标准
- [ ] `apps/web/src/utils/__tests__/errorMessage.spec.ts` 覆盖全量 B 站错误码、媒体/直播内部码、英文网络错误、友好中文直通、空异常兜底，100% 通过。
- [ ] 全仓排查确认 0 处面向用户 UI 直接赋值裸 `error.message`；`npm run check:architecture` 纳入零原始异常泄漏检查且绿灯通过。
- [ ] 在断网、未登录、无效房间、已删视频/收藏夹等负向场景下，Desktop / Pad / Phone 均仅呈现简洁自然的中文提示，零 `Bilibili returned API code` / `HLS_*` / `BOOTSTRAP_FAILED` / `Failed to fetch` 字符串出现。

---

## 三、Pillar 3：B 站云端收藏夹进阶整理（一键清理失效 + 跨夹移动/复制）与稍后再看清空闭环（P0）

### 3.1 四问产品准入论证（Mandatory 4-Question Gate）

| 准入维度 | 严格论证 |
| :--- | :--- |
| **Q1. 真实用户高频场景与痛点** | ① 稍有年头的 B 站账号默认收藏夹动辄数百条视频（如真机实测账号 `今春杪` 默认收藏夹即有 509 条），其中常夹杂大量「已失效视频」——当前用户只能滚动翻找逐条点击 `×`，极其痛苦；② B 站最标准的收藏整理工作流是“平时随手丢默认收藏夹，空时归类移至/复制到主题收藏夹”——当前云端收藏夹仅支持单条移出，无法跨夹移动或复制；③ 「稍后再看」囤积过多时，官方支持一键「清空全部」，当前仅支持「清除已看完」。三项共同彻底闭环收藏与稍后再看管理体验。 |
| **Q2. 100% 真实服务端数据完整度** | 100% 调用 B 站真实官方写入接口：`POST /x/v3/fav/resource/clean`、`POST /x/v3/fav/resource/move`、`POST /x/v3/fav/resource/copy`、`POST /x/v2/history/toview/clear`（全部带真实登录 Cookie 与 `bili_jct` CSRF 令牌），执行结果与 B 站全平台实时双向同步，零前端伪操作、零本地假过滤。 |
| **Q3. 纯 B 站核心边界（Law 1 / Law 6）** | 100% 原生 B 站核心收藏夹与稍后再看能力，与 B 站官方 Web / App 客户端功能完全对齐，严守 Law 6 纯 B 站边界。 |
| **Q4. 三端像素成本（`320px–1440px`）** | **0 新增顶栏入口、0 卡片新增常驻按钮、0 摄影封面遮挡**。「清理失效视频」收进云端收藏夹现有 `···` 标题操作浮层；「移至其他收藏夹 / 复制到收藏夹」收进 `VideoTile` 现有单例 `···` 快捷菜单（仅自建夹有效视频且用户有 `>= 2` 个自建夹时才出现）；稍后再看「清空全部」与「清除已看完」收纳克制、在 `320px` 零挤压断行，所有破坏性操作强制走 `ModalDialog` 二次确认。 |

### 3.2 功能与接口规格

#### 3.2.1 Rust 后端 + Host RPC（4 个真实 B 站官方接口）
1. **`POST /x/v3/fav/resource/clean` — 一键清理收藏夹失效视频**：
   - 参数：`media_id`（目标自建收藏夹 ID）、`platform=web`、`csrf`（`bili_jct`）。
   - Host 方法：`fav.cloud.cleanInvalid`（入参 `{ folderId: number }`，返回 `{ cleaned: true }`）。
   - 鉴权：未登录返回 `AUTH_REQUIRED`；非自建夹（订阅他人收藏夹）前端隐藏入口、服务端若拒收则经 `humanizeAppError` 友好提示。
2. **`POST /x/v3/fav/resource/move` — 移动视频到其他收藏夹**：
   - 参数：`src_media_id`、`tar_media_id`、`resources={aid}:2`（仅接受有效正整数 `aid`，若前端仅持 `bvid` 或缺 `aid` 须传真实 `aid`）、`platform=web`、`csrf`。
   - Host 方法：`fav.cloud.moveResources`（入参 `{ srcFolderId: number; targetFolderId: number; aids: number[] }`，校验 `srcFolderId !== targetFolderId` 且 `aids` 非空）。
3. **`POST /x/v3/fav/resource/copy` — 复制视频到其他收藏夹**：
   - 参数：`src_media_id`、`tar_media_id`、`resources={aid}:2`、`mid`（当前登录用户 UID，B 站 copy 接口必填）、`platform=web`、`csrf`。
   - Host 方法：`fav.cloud.copyResources`（入参 `{ srcFolderId: number; targetFolderId: number; aids: number[] }`，自动注入当前会话 `mid` 与 `csrf`）。
4. **`POST /x/v2/history/toview/clear` — 清空全部稍后再看**：
   - 参数：`csrf`。
   - Host 方法：`watchLater.clearAll`（入参 `{}`，返回 `{ cleared: true }`）。

#### 3.2.2 前端交互与极简布局规范（Design System v3.0 严守）
1. **云端收藏夹「清理失效视频」（`CloudFavoritesView.vue` / `useCloudFavoritesPage.ts`）**：
   - **入口**：放入 `CloudFavoritesView.vue`（`L312-333`）现有的自建收藏夹 `···` `UiPopover` 菜单中，位于「编辑收藏夹」之后、「删除收藏夹」之前，标签为 `清理失效视频`（所有自建夹含「默认收藏夹」均可清理失效，且当前夹 `mediaCount === 0` 时禁用）。
   - **确认弹窗**：复用 `ModalDialog`，标题「清理失效视频」，正文「将从「{夹名}」中永久移除全部已失效视频，此操作不可撤销。」；确认按钮走 `danger` 语义与加载态，防双击重入。
   - **状态闭环**：成功后立刻重新拉取当前夹列表并刷新收藏夹侧栏计数，展示轻提示「已清理当前收藏夹内的失效视频」。
2. **云端收藏夹卡片「移至其他收藏夹 / 复制到收藏夹」（`VideoTile.vue` / `VideoTileContextMenu.vue` / `CloudFavoritesView.vue`）**：
   - **入口条件**：仅当同时满足 ① 当前在云端**自建收藏夹**内、② 卡片非失效视频、③ 用户拥有 **`>= 2` 个自建收藏夹** 时，在 `VideoTile` 单例 `···` 快捷菜单（紧邻「移出此收藏夹」上方）展示 `移至其他收藏夹` 与 `复制到收藏夹`。其他页面（首页、搜索、历史、订阅他人夹）**0 新增菜单项**！
   - **目标夹选择弹窗**：复用 `ModalDialog` 渲染克制的无边框分隔行列表（只列出**非当前夹的自建收藏夹**，每行显示收藏夹名称 + 右侧等宽数字视频数，点击整行即选中提交，支持键盘上下/Enter/Esc，触控行高 `>= 44px`）。
   - **状态闭环**：
     - **移动成功**：立即从当前夹列表中移除该视频并同步当前夹 `mediaCount - 1` 与目标夹 `mediaCount + 1`（同时标记目标夹缓存失效，切入目标夹时拉取最新列表），轻提示「已移至「{目标夹名}」」。
     - **复制成功**：当前夹保留该视频，目标夹 `mediaCount + 1` 并标记目标夹缓存失效，轻提示「已复制到「{目标夹名}」」。
     - 若目标夹已包含该视频（B 站返回 `11201`），经 Pillar 2 `humanizeAppError` 提示「该视频已在目标收藏夹中」。
3. **稍后再看「清空全部」（`WatchLaterView.vue` / `useWatchLaterPage.ts`）**：
   - **入口与 `320px` 布局克制**：在 `WatchLaterView.vue`（`L72-101`）现有工具栏中，保持主动作 `播放全部` 与 `加入队列` 清晰直观，将破坏性操作 `清除已看完` 与 `清空全部` 保持视觉克制（桌面/平板并排展示或将 `清空全部` 收纳至工具栏末尾轻菜单 `···` `UiPopover`，`<= 480px` 手机端不挤出横向溢出、每按钮触控高度 `>= 44px`）。推荐方案：工具栏保留 `播放全部`、`加入队列`、`清除已看完`，另加一个极简 `···` 图标按钮（`aria-label="更多操作"`，仅当 `total > 0` 可用），展开含危险色 `清空全部` —— 兼顾 `320px` 零拥挤与高危防误触！
   - **确认弹窗**：复用 `ModalDialog`，标题「清空稍后再看」，正文「确认清空全部 {total} 个稍后再看视频？此操作将同步清空 B 站云端列表，不可撤销。」。
   - **状态闭环**：确认后调用 `watchLater.clearAll()`，清空 `watchLaterStore` 内存状态并切至干净空态，轻提示「已清空稍后再看」。

### 3.3 验收标准
- [ ] **Rust 单元测试**：覆盖 `clean_invalid_resources`、`move_favorite_resources`、`copy_favorite_resources`（校验 `mid` & `resources={aid}:2` & `csrf`）、`clear_watch_later` 表单构造、未登录拦截与错误码处理。
- [ ] **Web 单元测试**：覆盖自建夹/默认夹/订阅他人夹入口显隐规则（订阅夹与单自建夹用户不显示移动/复制）、移动后两端计数同步与目标夹缓存失效、复制成功与 `11201` 重复提示、清理失效与清空稍后再看二次确认及并发锁。
- [ ] **三端视觉检查**：`1440×900`、`1138×710`、`390×844`、`320×640` 浅色/深色模式下，卡片封面 100% 纯摄影无遮挡，选择夹弹窗与稍后再看工具栏零裁切、零横向滚动条（`scrollWidth <= clientWidth`）。

---

## 四、明确不做的事（Non-Goals / 纪律防线）

1. **不做任何 K 歌 / 练唱 / 音频 DSP 插件或音乐化改造**（严格遵守 Law 6）。
2. **不新增任何顶栏导航 Tab、不新增首页任何常驻控件或筛选条**（严格遵守 Law 4 & Q4）。
3. **不在设置页堆砌低频技术开关**（例如直播协议强制开关、MSE/原生手动切换按钮 —— 协议路由与容错切换必须自动透明完成，让用户零心智负担）。
4. **不做批量多选勾选模式（收藏夹批量勾选移动）**：单视频 `···` 移动/复制 + 一键清理失效已覆盖 95% 高频场景，避免在收藏页引入沉重的多选状态栏与复选框遮挡纯摄影封面。
5. **不引入重型第三方 HLS 巨包（如 `hls.js` ~180KB+）除非架构评审确证零依赖 MSE 无法覆盖**：优先修通现有轻量 `LiveStreamPlayer.ts` 的协议感知路由 + 多格式/多线路容错闭环，保持 Web 首包轻量与冷启速度。

---

## 五、质量、设计工艺与性能硬门槛（Release Ship Gate）

1. **全量自动化测试绿灯**：
   - `apps/web`: `npm run check:architecture`（含新增零原始异常泄漏检查）+ `npm run check:ui-rules` + `vue-tsc --noEmit` + 全量 `vitest run` + `vite build` 100% PASS。
   - `native/`: `cargo test` 全量 PASS（含嵌套 Master m3u8 重写、多格式 `live_play_info`、收藏夹清理/移动/复制、稍后再看全清）。
   - Desktop Electron / Flutter / 插件测试全绿，构建并校验最新 AppImage 与 ARM64 APK（含 provenance 校验）。
2. **Design System v3.0 视觉终审**：全端（`1440×900` / `1138×710` / `320×640` 浅+深）评分 **`>= 90/100`**，零 P0/P1 视觉与对比度缺陷。
3. **性能与流畅度硬红线 (`tool/perf-audit.mjs`)**：`EXIT_CODE: 0`，三端 12/12 组合稳定 60fps（`rAF p99 <= 20ms`），`0` LongTasks，50 路由导航堆增长 `<= 15%`。
4. **小米平板 5 Pro 真机硬件实测必检矩阵**：
   - **必测 #1（Pillar 1 决胜项）**：打开真实 `hls-fmp4` 直播间（优先 `7734200` 英雄联盟赛事 `qn=10000` 或同类原画 `hls-fmp4` 房间），实证直接正常出画、音画同步、弹幕正常，不再报「直播流播放失败」；切换清晰度退出再进验证画质记忆生效。
   - **必测 #2（Pillar 2）**：触发真实负向场景（如访问无效房间/断网/已删动态），验证 UI 零裸英文/API code 泄漏。
   - **必测 #3（Pillar 3）**：在真实登录账号（`今春杪`）云端收藏夹打开自建夹 `···` 菜单可见「清理失效视频」、打开有效视频卡片 `···` 菜单可见「移至其他收藏夹 / 复制到收藏夹」并能呼出干净的目标夹选择弹窗；进入「稍后再看」验证工具栏极简排布与「清空全部」确认弹窗（测试时点击取消，严禁破坏用户真实数据！）。
   - **必测 #4（回归守卫）**：冷启 `<= 1000ms`，`0` 崩溃/ANR，保留真实登录态与本地数据，点播 6/6 真机播放回归全绿。
