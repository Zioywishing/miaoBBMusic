# Sprint 20 技术架构规格书 — 直播 `hls-fmp4` 全端高可用播放与容错、全站错误人性化治理、云端收藏夹进阶整理与稍后再看清空

- **文档版本**：v1.0
- **对应 PRD**：`docs/product/sprint-20-prd.md`
- **工作分支**：`sprint/20-bili-polish-playback`（基于 `main` `d1ffec8`）
- **适用纪律**：`docs/sprints/product-principles.md`（Laws 1–6）、`docs/design/ui-craft-skill.md`（Design System v3.0）、`#![forbid(unsafe_code)]`、`check:architecture`、`check:ui-rules`
- **防御反序列化铁律**：所有新增与扩展的外部 B 站 Raw Struct 全量使用既有宽松反序列化器（`deserialize_string_or_u64` / `deserialize_u64_lenient` / `deserialize_i32_lenient` / `deserialize_opt_bool_lenient` / `deserialize_null_default`），禁止脆性裸字段。

---

## 0. 真实 B 站线上只读探针与第一方源码核验矩阵（Live Probe & First-Party Verification）

设计前已在 `kubuntu` 完成全部关键接口实测、直播真实 `.m3u8` 链路抓包与 B 站官方前端生产包核验，100% 锁定所有真机根因与精确参数：

| # | 实测 / 核验目标 | 实测端点或来源 | 线上真实实测结果与根因锁定 | 强制工程对策 |
| :-: | :--- | :--- | :--- | :--- |
| **1** | 赛事直播间 `7734200` 实测（`web` vs `h5` × `qn=10000/400/250/150`） | `GET /xlive/web-room/v2/index/getRoomPlayInfo?room_id=7734200&protocol=0,1&format=0,1,2&codec=0,1&qn=...` | 实测 `7734200` 同时返回 **6 组候选流**：`http_stream/flv/{avc,hevc}`、`http_hls/ts/{avc,hevc}`、`http_hls/fmp4/{avc,hevc}`（每组 `url_info` 含 2 条独立 CDN）。<br>**重大真机双根因实锤**：<br>① **`gotcha204-4` 节点返回两级嵌套 Master Playlist**：`#EXT-X-VERSION:7` + `#EXT-X-STREAM-INF` → 子清单位于 `https://*.v.smtcdns.net/.../index.m3u8`，而现行 `media_gateway.rs:798-853` (`serve_live_hls_segment`) 直接透传子清单原文**未重写其中的 `#EXT-X-MAP:URI="h...m4s"` 与相对 `.m4s` 分片**，导致浏览器向 `127.0.0.1` 请求相对分片全部 404！<br>② **`gotcha209` 节点返回直接 Media Playlist**（`#EXT-X-VERSION:7`、`#EXT-X-MAP:URI="h1794810433.m4s"`、`529980219.m4s`），而 `LiveStreamPlayer.ts:231-240` 在 Android WebView 因 `canPlayType('application/vnd.apple.mpegurl') === 'maybe'` 强走原生 `<video>`，Android 原生 HLS 解码器对 fMP4 (`EXT-X-MAP`) 崩溃/静默卡死！<br>③ `bilibili.rs:5726` `candidates.into_iter().next()` 丢弃了同房可用的 `hls-ts/avc` 与 `hevc` 兜底候选！ | ① **`media_gateway.rs`**：`serve_live_hls_segment` 识别嵌套子 `.m3u8`（URL 含 `.m3u8` / `Content-Type` 含 `mpegurl` / 受限 512 KiB 前缀 `#EXTM3U`）并递归调用 `rewrite_live_hls_playlist`（保持二进制 `.m4s`/`.ts` 零拷贝流式转发！）；`rewrite_hls_attr_uri` 扩展支持 `#EXT-X-MAP` 与 `#EXT-X-KEY` 及双引号/单引号/无引号 `URI`；`LiveSegmentAllowlist` 上限扩至 `128` 防止嵌套清单+init+分片过早驱逐；<br>② **`bilibili.rs` + `host.rs`**：`live_play_info` 保留主格式最多 4 条 + 追加最多 2 条不同协议/编码兼容兜底线路（上限 `MAX_LIVE_PLAY_LINES = 6`），每条显式携带 `streamKind` + `codec`，切房/切画质全量释放；<br>③ **`LiveStreamPlayer.ts`**（零新重依赖，不引 `hls.js`）：`hls-fmp4` 只要支持 `MediaSource` **强制走 MSE fMP4**（无视 Android WebView `canPlayType` 误导），`hls-ts` 仅在原生支持 HLS 时走原生 `<video>`（附 `10s` 首帧超时 `LIVE_PLAYBACK_TIMEOUT`），桌面无原生 HLS 时立即上报 `LIVE_FORMAT_UNSUPPORTED` 触发自动换线。 |
| **2** | 云端收藏夹 `clean` / `move` / `copy` 第一方前端实锤 | 直查 B 站线上生产包 `space.bilibili.com` `index-1a3d92b0.js` + 游客 POST 探测 | **第一方 JS 源码 100% 实锤参数名**：<br>• `POST /x/v3/fav/resource/clean`：`media_id`, `platform="web"`, `csrf`；<br>• `POST /x/v3/fav/resource/move`：**`resources` (`"{aid}:2"` 逗号分隔), `src_media_id`, `tar_media_id`, `mid`（用户 UID！）, `platform="web"`, `csrf`**；<br>• `POST /x/v3/fav/resource/copy`：**`resources` (`"{aid}:2"` 逗号分隔), `src_media_id`, `tar_media_id`, `mid`（用户 UID！）, `platform="web"`, `csrf`**；<br>• 全部 3 个接口 + `POST /x/v2/history/toview/clear` 游客 POST 均返回 HTTP 200 `{"code":-101,"message":"账号未登录"}`（100% 线上存活！）。 | Rust 层对 **`move` 与 `copy` 均自动注入 `mid`**（优先从登录 Cookie 提取 `DedeUserID`，缺失时静默降级 `fetch_self_mid()`），严格校验 `src_media_id != tar_media_id`、`aids` 非空且 `<= 50`、`aid > 0`；对 `code == 11201` 映射 `FAV_ALREADY_EXISTS`（`该视频已在目标收藏夹中`），`code == 11202` 映射 `FAV_LIMIT_EXCEEDED`（`目标收藏夹数量已达上限`）。 |
| **3** | 全站 28+ 处裸异常泄漏与静态架构护栏 | 扫描 `apps/web/src/` 与 `apps/web/scripts/check-architecture.mjs` | 现行 `check-architecture.mjs` 仅检查相对导入、直接 I/O 与分层依赖，未防回退裸 `error.message` / 内部码渲染；若在 Wave 1 提前启用新护栏会阻断 Wave 1 自身构建（因 28+ 处旧页面在 Wave 2 清理）。 | **波次解耦策略**：Wave 1 完整升级 `apps/web/src/utils/errorMessage.ts` 供全员调用；Wave 2 三路并行清理各自管辖文件（Web-1 清理直播 2 文件，Web-3 清理云端收藏与稍后再看 2 文件，Web-2 清理其余全部泄漏点并落地 `check-architecture.mjs` 精准防回退规则），Wave 2 合流门禁全量运行 `check:architecture` 0 违例通过！ |
| **4** | `preferredLiveQuality` 持久化与自动降档隔离 | `native/host/src/host.rs:4659` (`SETTINGS_EXTRA_KEYS`) & `apps/web/src/stores/settings.ts` | `useAppBootstrap.ts` 全量透传 `SettingsModel` 到 `settingsStore.replace`，只需在 Rust `SETTINGS_EXTRA_KEYS` + Contracts + `settings.ts` 接入即可零侵入完成持久化，无需在设置页增加任何冗余开关。 | 新增 `"preferredLiveQuality"`（整数允许集合 `0 \| 80 \| 150 \| 250 \| 400 \| 10000 \| 20000 \| 25000 \| 30000`，默认 `0` 表示自动/最高）；**自动降档 Tier 2 严禁覆写 `preferredLiveQuality`**，仅用户手动切换清晰度时持久化。 |

---

## 1. Pillar 1：直播间 `hls-fmp4` / `hls-ts` 全端高可用播放与自动容错

### 1.1 Rust 代理与多格式候选线（`media_gateway.rs`, `catalog.rs`, `bilibili.rs`, `host.rs`）

1. **`native/core/src/infrastructure/media_gateway.rs`（嵌套 Master Playlist 重写与 SSRF 护栏）**：
   - 将 `MAX_LIVE_SEGMENT_ENTRIES` 从 `64` 提升至 `128`（容纳 Master 清单 + 子清单 + `#EXT-X-MAP` init + 滚动分片窗口，防止长时直播窗口抖动误驱逐 init 段）。
   - **升级 `rewrite_hls_attr_uri`**：
     - 同时匹配 `#EXT-X-MAP:` 与 `#EXT-X-KEY:` 行（在 `rewrite_live_hls_playlist` 中对 `starts_with("#EXT-X-MAP:") || starts_with("#EXT-X-KEY:")` 调用）；
     - 兼容 `URI="..."`（双引号）、`URI='...'`（单引号）与 `URI=...`（无引号，至逗号或行尾）；
     - 每次解析后仍 100% 经 `permits_secure_media_url(&resolved)` 校验（仅放行 `https://` 且保留测试专用 `allow_insecure` 开关），通过后注册入 `allowlist` 并重写为 `/live-hls/{token}/seg/{seg_id}`。
   - **修复 `serve_live_hls_segment` 嵌套子 `.m3u8`**：
     - 判定是否为嵌套清单（零额外开销放行二进制媒体分片）：
       - `let path_is_m3u8 = reqwest::Url::parse(&upstream_url).ok().is_some_and(|u| u.path().to_ascii_lowercase().ends_with(".m3u8"));`
       - `let ct_is_m3u8 = content_type_str.contains("mpegurl") || content_type_str.contains("m3u");`
       - 仅当 `status.is_success() && (path_is_m3u8 || ct_is_m3u8)` 时：安全读取受限体（`<= 512 KiB` 防内存 DoS），若去 BOM/空白后以 `#EXTM3U` 开头，则使用 `upstream.url().clone()` 作为 `base_url` 调用 `rewrite_live_hls_playlist(...)`，以 `Content-Type: application/vnd.apple.mpegurl` + `Cache-Control: no-store` 返回重写后的子清单！
       - 其他所有 `.m4s` / `.ts` 二进制分片**维持原 `Body::from_stream(upstream.bytes_stream())` 零拷贝流式转发**。

2. **`native/core/src/domain/catalog.rs` & `bilibili.rs`（多格式候选线保留）**：
   - 新增结构体：
     ```rust
     #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
     #[serde(rename_all = "camelCase")]
     pub struct LivePlayCandidate {
         pub stream_kind: String, // "hls-fmp4" | "hls-ts" | "flv"
         pub codec: String,       // "avc" | "hevc" | ...
         pub urls: Vec<String>,
     }
     ```
   - `LivePlayInfo` 保留 `stream_kind` 与 `urls`（对应主选候选，100% 兼容旧单测），新增 `#[serde(default)] pub candidates: Vec<LivePlayCandidate>`；
   - `BilibiliClient::live_play_info` 不再 `candidates.into_iter().next()` 丢弃其余格式：按优先级排序后保留所有非空有效 `(stream_kind, codec)` 候选组供 Host 层组装线路！

3. **`native/host/src/host.rs`（最多 6 线路注册与原子释放 + `preferredLiveQuality`）**：
   - `MAX_LIVE_PLAY_LINES = 6`：
     - 从主选候选组取前 `<= 4` 条去重 URL，标签依次为 `主线`、`线路 2`、`线路 3`、`线路 4`；
     - 遍历其余不同 `(stream_kind, codec)` 候选组（优先 `hls-ts` + `avc`，其次 `hls-fmp4` + `hevc`），最多追加 `2` 条不重复兜底线路（总条数 `<= 6`），标签克制统一为 `兼容线路 {N}`（零英文协议术语）；
     - 每条 `LivePlayLineDto` 显式包含 `{ index, label, sourceId, streamUrl, streamKind, codec }`；
     - `self.live_sources` 将顶层 `sourceId` 与每条 `line.sourceId` 的代理句柄全部关联，`live.releasePlay({ sourceId?, sourceIds? })` 100% 原子释放全部 `<= 6` 条句柄。
   - `SETTINGS_EXTRA_KEYS` 新增 `"preferredLiveQuality"`：
     - `is_valid_live_quality_pref(v: u64) -> bool`: 接受 `0 | 80 | 150 | 250 | 400 | 10000 | 20000 | 25000 | 30000`；
     - 读写走 `settings.extra["preferredLiveQuality"]`，默认缺省/0。

### 1.2 前端播放引擎与容错状态机（Wave 2 — Web-1：`LiveStreamPlayer.ts`, `pages/live/**`）

1. **`apps/web/src/playback/LiveStreamPlayer.ts`（零新依赖，协议感知路由）**：
   - 导出类型：
     ```ts
     export type LiveStreamErrorCode =
       | 'LIVE_FORMAT_UNSUPPORTED'
       | 'LIVE_STREAM_HTTP_ERROR'
       | 'LIVE_BUFFER_ERROR'
       | 'LIVE_PLAYBACK_TIMEOUT'
       | 'LIVE_STREAM_INVALID'

     export interface LiveStreamLoadOptions {
       streamKind?: LiveStreamKind
       codec?: string
     }
     ```
   - 新增静态能力探测工具 `canPlayNativeHls(video?)` 与 `isMseFmp4Supported(codec?)`（`codec === 'hevc'` 时优先探测 `video/mp4; codecs="hvc1.1.6.L120.90, mp4a.40.2"` / `hev1...`，否则使用 `FMP4_MIME_CANDIDATES`）。
   - **`load(playlistUrl, options)` 精准路由矩阵**：
     - **`streamKind === 'hls-fmp4'`（默认）**：
       1. 若 `isMseFmp4Supported(codec)` 为真 → **强制走 `#startMse(url, gen, mime)`**（即使 Android WebView `canPlayType('application/vnd.apple.mpegurl') === 'maybe'` 也绝不交原生 `<video>`！）；
       2. 若 MSE 启动或首帧前遭遇致命错误（`!hasPlayedFirstFrame`）且 `canPlayNativeHls` 为真 → 仅做 1 次同线原位降级 `#startNativeHls(url, gen)`；
       3. 若 MSE 不可用但原生 HLS 可用（旧 iOS WebKit）→ 走 `#startNativeHls(url, gen)`；
       4. 均不可用 → 发射结构化错误 `('LIVE_FORMAT_UNSUPPORTED')`。
     - **`streamKind === 'hls-ts'`**：
       1. 若 `canPlayNativeHls` 为真（Android WebView / Safari）→ 走 `#startNativeHls(url, gen)`；
       2. 若不支持原生 HLS（Desktop Chromium / Electron）→ **严禁喂入 `video/mp4` SourceBuffer**，直接发射 `LIVE_FORMAT_UNSUPPORTED` 让上层无缝跳过此线路！
     - **`streamKind === 'flv'`**：浏览器 `<video>` 与 MSE MP4 无法直接解 FLV，发射 `LIVE_FORMAT_UNSUPPORTED` 触发上层切向兼容 HLS 线路。
   - **原生 `<video>` 10 秒首帧超时保护**：
     - `#startNativeHls` 启动 `10_000ms` 定时器；收到 `playing` / `canplay` / `loadeddata` 时立刻清除；超时仍未起播则终止当前源并发射 `LIVE_PLAYBACK_TIMEOUT`；`#resetStream()` / `destroy()` 100% `clearTimeout` 防泄漏！
   - **零裸英文错误回调**：
     - 彻底删除 `L426`/`L532` 中 `直播流中断：${error.message}` 与 `HLS_PLAYLIST_HTTP_*` 裸串拼接；
     - `onError` 回调签名向后兼容：`(message: string, code?: LiveStreamErrorCode) => void`，其中 `message` 始终是干净中文文案（内部 `code` 传给上层状态机决策）。

2. **`useLiveRoomPage.ts`（静默容错状态机 + 清晰度偏好记忆）**：
   - **初始化偏好**：`loadRoom` 拉取 `live.playInfo` 时读取 `settingsStore.settings.preferredLiveQuality`（`> 0` 传给 `qn`，`0` 传 `undefined` 即默认最高）。
   - **手动选清晰度（`selectQuality(qn)`）**：
     - 重置 `triedLineIndices.clear()`、`autoDowngraded = false`；
     - 持久化 `settingsStore.patch({ preferredLiveQuality: qn })` + `services.settings.update({ preferredLiveQuality: qn }).catch(() => {})`。
   - **手动切线路（`selectLine(index)`）**：重置 `triedLineIndices`（仅记录目标索引）、保持弹幕 WS 不断连。
   - **自动容错切换（`handleStreamError(message, code)`）**：
     - 若 `!disposed && token === loadToken && !userPaused`：
       - **Tier 1（同画质自动换线）**：将 `currentLineIndex` 加入 `triedLineIndices`，在 `lines[]` 中查找下一条未尝试且当前平台支持其 `streamKind`/`codec` 的线路；找到则保持 `buffering`（**不闪红错误浮层**）静默切换，弹幕 WS 不断连！
       - **Tier 2（自动降档 1 次）**：若同画质全部兼容线路耗尽且 `!autoDowngraded`，在 `acceptQn` 中按 `qn` 降序查找严格小于 `currentQn` 的次高档位：
         - 存在 → 设 `autoDowngraded = true`，清空 `triedLineIndices`，重新请求 `live.playInfo(roomId, nextLowerQn)`（先释放旧句柄！），成功出画后展示 3 秒轻提示 `已自动切换至${label}画质`；**严禁写入 `preferredLiveQuality`！**
         - 不存在或降档后仍失败 → 停止自动重试，展示干净人性化中文错误层（附「刷新重试」「切换画质」按钮）。
   - **`LiveRoomView.vue`**：控制栏线路列表与错误浮层均保持中文标签（`主线` / `线路 2` / `兼容线路 3`），零协议术语暴露。

---

## 2. Pillar 2：全站错误文案统一治理与零原始异常泄漏架构护栏

### 2.1 `apps/web/src/utils/errorMessage.ts` 全面升级（Wave 1）

扩展现有 `humanizeAppError(caught: unknown, fallback: string): string`（唯一用户文案出口），新增精确映射矩阵：
1. **鉴权与风控**：`AUTH_REQUIRED` / `UNAUTHENTICATED` / `-101` → `请先登录 B 站账号`；`RATE_LIMITED` / `-352` / `-412` / `-799` / `HTTP 412` / `HTTP 429` → `请求过于频繁或触发安全校验，请稍后再试`。
2. **内容与评论**：`COMMENT_AREA_NOT_FOUND` / `-404` / `啥都木有` → `原动态或评论区已不存在`（非评论上下文用 `内容已不存在或已被删除`）；`COMMENT_NOT_FOUND` / `12006` / `12022` → `原评论可能已被删除或折叠`；`COMMENTS_DISABLED` / `12002` / `12051` / `12052` → `该内容已关闭评论区`；`12015` / `12016` / `12025` → `评论发送失败，请检查内容后重试`。
3. **收藏夹与稍后再看**：`FAV_ALREADY_EXISTS` / `11201` → `该视频已在目标收藏夹中`；`FAV_LIMIT_EXCEEDED` / `11202` → `目标收藏夹数量已达上限`；`11000` / `11010` → `收藏夹内容操作失败，请刷新后重试`；`WATCH_LATER_FULL` / `90001` / `90003` → `稍后再看列表已达上限，请先清理部分视频`。
4. **直播与媒体**：`LIVE_FORMAT_UNSUPPORTED` → `当前线路格式暂不兼容，正在切换其他线路`；`LIVE_PLAYBACK_TIMEOUT` → `直播流连接超时，请刷新或切换线路`；`LIVE_STREAM_HTTP_ERROR` / `LIVE_BUFFER_ERROR` / `HLS_PLAYLIST_HTTP_*` / `HLS_INIT_HTTP_*` / `HLS_SEG_HTTP_*` / `SOURCE_BUFFER_ERROR` → `直播流暂时中断，请尝试切换线路或刷新`；`MEDIA_WORKER_FAILED` / `MEDIA_SOURCE_EMPTY` / `PLAYER_NOT_OPEN` → `播放引擎初始化失败，请重试`；`BOOTSTRAP_FAILED` → `应用初始化失败，请重启后重试`。
5. **原始英文 / 内部异常强拦截正则**：
   拦截 `Bilibili returned API code`、`source error:`、`http error:`、`network error`、`bilibili transport failed`、`Failed to fetch`、`Load failed`、`ECONNREFUSED`、`ETIMEDOUT`、`AbortError`、`TypeError:`、`Error:`、`HLS_*`、`MEDIA_*`、`UNEXPECTED_ERROR`、`BOOTSTRAP_FAILED`；对未匹配到上述内部特征且含中文字符的合法业务提示允许透传，其余一律回落调用方 `fallback`。

### 2.2 `apps/web/scripts/check-architecture.mjs` 防回退静态护栏（Wave 2 — Web-2）

在 `check-architecture.mjs` 中新增零误报静态检查，仅作用于面向用户的 UI/页面/引导层（`src/pages/**`, `src/components/**`, `src/app/bootstrap/**`, `src/playback/LiveStreamPlayer.ts`），**自动排除** `__tests__/`、`*.spec.ts`、`src/utils/errorMessage.ts`、`src/services/`、`src/hybrid/` 以及显式注释 `// arch-allow-raw-error`：
1. **禁止裸 `instanceof Error/AppError` 直接透出 `.message`**：检测 `/(?:error|err|caught|reason)\s+instanceof\s+(?:Error|AppError)\s*(?:\?\s*(?:error|err|caught|reason)\.message|&&\s*(?:error|err|caught|reason)\.message)/`；
2. **禁止在模板字符串中直接拼接未知异常 `.message` 给用户**：检测 `` /`[^`]*\$\{[^}]*(?:error|err|caught|reason)\s+instanceof\s+Error\s*\?\s*(?:error|err|caught|reason)\.message[^}]*\}[^`]*`/ ``；
3. **禁止在 UI 源码中直接硬编码裸内部错误前缀**：检测 `/['"`](?:Bilibili returned API code|HLS_PLAYLIST_HTTP_|HLS_INIT_HTTP_|HLS_SEG_HTTP_|BOOTSTRAP_FAILED)['"`]/`（仅作用于 UI 面向用户的消息赋值与渲染层）。

> **协作约定**：Wave 1 不改动 `check-architecture.mjs`；Wave 2 的 Web-1（`LiveStreamPlayer.ts`, `useLiveRoomPage.ts`）、Web-3（`useCloudFavoritesPage.ts`, `useWatchLaterPage.ts`）、Web-2（其余全部页面/组件/引导层）各自清理所辖文件并统一收口至 `humanizeAppError`，Web-2 同步落地 `check-architecture.mjs` 规则。三路完成后执行 `npm --prefix apps/web run check:architecture` 全仓 0 违例！

---

## 3. Pillar 3：B 站云端收藏夹进阶整理与稍后再看清空闭环

### 3.1 Rust 后端与 Host RPC（`bilibili.rs`, `source.rs`, `fixture.rs`, `host.rs`）

1. **`BilibiliClient` 新增 4 个写入方法**（均要求已登录 + `bili_jct` CSRF；游客直接返 `NotAuthenticated`）：
   - **`cloud_favorite_clean_invalid(&self, folder_id: u64) -> Result<(), BilibiliError>`**：
     - 校验 `folder_id > 0`；
     - `POST /x/v3/fav/resource/clean` Form：`media_id={folder_id}&platform=web&csrf={csrf}`（`Referer: https://space.bilibili.com/`）。
   - **`cloud_favorite_move_resources(&self, src_folder_id: u64, target_folder_id: u64, aids: &[u64]) -> Result<(), BilibiliError>`**：
     - 校验 `src_folder_id > 0 && target_folder_id > 0 && src_folder_id != target_folder_id`，`aids` 去重过滤 `> 0` 后 `1..=50` 条；
     - 获取当前账号 `mid`（先从 session Cookie 提取 `DedeUserID`，缺失则调 `fetch_self_mid()`）；
     - 构造 `resources = aids.iter().map(|a| format!("{a}:2")).collect::<Vec<_>>().join(",")`；
     - `POST /x/v3/fav/resource/move` Form：`src_media_id={src}&tar_media_id={tar}&resources={resources}&mid={mid}&platform=web&csrf={csrf}`。
   - **`cloud_favorite_copy_resources(&self, src_folder_id: u64, target_folder_id: u64, aids: &[u64]) -> Result<(), BilibiliError>`**：
     - 同 `move` 校验与 `mid` / `resources` 构造；
     - `POST /x/v3/fav/resource/copy` Form：`src_media_id={src}&tar_media_id={tar}&resources={resources}&mid={mid}&platform=web&csrf={csrf}`。
   - **`watch_later_clear_all(&self) -> Result<(), BilibiliError>`**：
     - `POST /x/v2/history/toview/clear` Form：`csrf={csrf}`（`Referer: https://www.bilibili.com/list/watchlater`）。
2. **`host.rs` 错误映射扩展**：
   - `BilibiliError::Api { code: 11201, .. }` → `("FAV_ALREADY_EXISTS", "conflict", false, None)`
   - `BilibiliError::Api { code: 11202, .. }` → `("FAV_LIMIT_EXCEEDED", "validation", false, None)`
   - `BilibiliError::Api { code: 90001 | 90003, .. }` → `("WATCH_LATER_FULL", "validation", false, None)`
3. **`SourceAdapter` trait（`native/host/src/source.rs`）**：
   - 4 个新方法均提供默认 `Err(SourceError::NotAuthenticated)` 实现，零波及历史 15 个 `sprint*_rpc.rs` 测试！
4. **Host RPC 与 Contracts 契约**：

| RPC 方法 | 请求 Payload | 响应 DTO |
| :--- | :--- | :--- |
| `fav.cloud.cleanInvalid` | `{ folderId: number }` | `{ cleaned: true }` |
| `fav.cloud.moveResources` | `{ srcFolderId: number; targetFolderId: number; aids: number[] }` | `{ moved: true }` |
| `fav.cloud.copyResources` | `{ srcFolderId: number; targetFolderId: number; aids: number[] }` | `{ copied: true }` |
| `watchLater.clearAll` | `{}` | `{ cleared: true }` |

### 3.2 前端交互与状态闭环（Wave 2 — Web-3）

1. **单例卡片快捷菜单扩展（`stores/tileMenu.ts`, `VideoTile.vue`, `VideoTileContextMenu.vue`）**：
   - 在 `VideoTileMenuTarget` 增补轻量可选动作回调：`moveLabel?: string | null`、`onMove?: (() => void) | null`、`copyLabel?: string | null`、`onCopy?: (() => void) | null`（遵循既有 `removeLabel` / `onRemove` 模式，零卡片封面元素增加、零其他页面开销）；
   - `VideoTileContextMenu.vue` 在「移出此收藏夹」上方条件渲染 `移至其他收藏夹` 与 `复制到收藏夹`（点击即关闭菜单并触发回调）。
2. **云端收藏夹进阶整理（`stores/cloudFavorites.ts`, `useCloudFavoritesPage.ts`, `CloudFavoritesView.vue`, `CloudFolderMoveDialog.vue` NEW）**：
   - **一键清理失效视频**：仅在自建夹（`isSelectedCreated`，含默认收藏夹）的现有 `···` `UiPopover` 内位于「编辑收藏夹」之后、「删除收藏夹」之前渲染「清理失效视频」（`mediaCount === 0` 时禁用）；点击弹出 `ModalDialog` 危险二次确认，成功后立即重新拉取当前夹列表并刷新侧栏夹计数，Toast 提示「已清理当前收藏夹内的失效视频」。
   - **移动 / 复制到其他收藏夹**：
     - 仅当 `isSelectedCreated && !item.invalid && item.aid > 0 && model.createdFolders.length >= 2` 时向 `<VideoTile>` 透传 `menuMoveLabel="移至其他收藏夹"` / `menuCopyLabel="复制到收藏夹"`；
     - 点击打开新建组件 `CloudFolderMoveDialog.vue`（复用 `ModalDialog`，排除 `srcFolderId` 列出其余自建夹，展示标题 + 视频数 + 私密锁图标，确认中禁用防重入）；
     - **移动成功**：从当前夹乐观/立即移除视频、源夹 `mediaCount - 1`、目标夹 `mediaCount + 1` 并标记目标夹列表缓存失效，Toast「已移至「{targetTitle}」」；
     - **复制成功**：保持源夹不动、目标夹 `mediaCount + 1` 并标记目标夹缓存失效，Toast「已复制到「{targetTitle}」」；遇 `FAV_ALREADY_EXISTS`（`11201`）温和提示「该视频已在目标收藏夹中」。
3. **稍后再看清空全部（`stores/watchLater.ts`, `useWatchLaterPage.ts`, `WatchLaterView.vue`）**：
   - `WatchLaterView.vue` 工具栏保持 `播放全部`、`加入队列`、`清除已看完`，末尾新增 1 枚轻质 `···` 图标按钮（`UiPopover`，`total > 0` 可用，`320px` 零拥挤、触控热区 `>= 44px`），展开含危险色「清空全部」；
   - 点击弹出 `ModalDialog` 二次确认（「确认清空全部 {total} 个稍后再看视频？此操作将同步清空 B 站云端列表，不可撤销。」），并发锁防双击，成功后清空 `watchLaterStore` 进入干净空态并 Toast「已清空稍后再看」。

---

## 4. 100% 互斥并行文件所有权矩阵（Zero-Collision Ownership Plan）

### Wave 1：Rust Core + MediaGateway + Host + Settings + Contracts + `errorMessage.ts` + Mock（串行前置，1 名 `kubuntu-rust-engineer`）

| 所有权文件 | 变更摘要 |
| :--- | :--- |
| `native/core/src/domain/catalog.rs` | 新增 `LivePlayCandidate`，扩展 `LivePlayInfo`（`candidates`） |
| `native/core/src/infrastructure/media_gateway.rs` | `serve_live_hls_segment` 递归重写嵌套子 `.m3u8`（受限 512 KiB，二进制分片保持零拷贝流式）；`rewrite_hls_attr_uri` 兼容 `#EXT-X-MAP`/`#EXT-X-KEY` 及单/双/无引号 `URI`；`MAX_LIVE_SEGMENT_ENTRIES = 128` + 单元测试 |
| `native/core/src/infrastructure/bilibili.rs` | `live_play_info` 保留全格式候选组；新增 `cloud_favorite_clean_invalid`, `cloud_favorite_move_resources`, `cloud_favorite_copy_resources`（含 `mid` 提取）, `watch_later_clear_all` |
| `native/core/tests/bilibili_adapter.rs` | 单测覆盖多格式 `live_play_info`、`clean/move/copy` 表单参数（校验 `mid`、`resources={aid}:2`、`platform=web`、`csrf`）与 `toview/clear` |
| `native/host/src/source.rs` | `SourceAdapter` 默认方法新增 4 个写入方法并在 `BilibiliSource` 覆写（零改动 15 个历史测试） |
| `native/host/src/fixture.rs` | `test-fixtures` 补齐多格式直播线路、`clean/move/copy`、稍后再看清空夹具 |
| `native/host/src/host.rs` | `live_play_info` 最多 6 线路注册（含 `streamKind`/`codec`）与原子全量释放；`SETTINGS_EXTRA_KEYS` 新增 `preferredLiveQuality`；注册 `fav.cloud.{cleanInvalid,moveResources,copyResources}` & `watchLater.clearAll`；`error_dto` 新增 `11201/11202/90001/90003` 映射 |
| `native/host/tests/sprint20_rpc.rs` *(NEW)* | 端到端 Host RPC 测试覆盖多格式 6 线路注册与释放、`preferredLiveQuality` 持久化、收藏夹清理/移动/复制与稍后再看清空 |
| `packages/contracts/src/app-methods.ts` | 冻结全部 Sprint 20 DTO、`SettingsDto.preferredLiveQuality` 与 4 个新 RPC 签名 |
| `apps/web/src/types/{app,live,cloudFavorites}.ts` | `AppSettings.preferredLiveQuality`、`LivePlayLine.{streamKind,codec}`、`CloudFavoriteMoveCopyInput` |
| `apps/web/src/stores/settings.ts` | `preferredLiveQuality` 默认 `0`、校验归一化与 getter |
| `apps/web/src/utils/errorMessage.ts` & `__tests__/errorMessage.spec.ts` | 完整 Sprint 20 错误文案矩阵、强拦截英文/内部码正则与全量单测 |
| `apps/web/src/services/NativeServices.ts` | 封装 `cloudFavorites.{cleanInvalid,moveResources,copyResources}`、`watchLater.clearAll`、`preferredLiveQuality` 映射与 `LivePlayLine` 映射 |
| `apps/web/test-support/MockNativeTransport.ts` | 全部 Sprint 20 RPC 前端可交互 Mock |

> **Wave 1 退出门禁**：`cargo test --workspace` + `cargo test -p miao-native-host --features test-fixtures` + `npm --prefix apps/web run typecheck` + `npm --prefix apps/web run test` 全部 **100% PASS** 后再解锁 Wave 2。

---

### Wave 2：3 名并行 `kubuntu-web-engineer`（严格满足 `Web-1 ∩ Web-2 ∩ Web-3 = ∅`）

| 工程师 | 负责 Pillar | 独占文件列表（禁止越界修改任何其他文件） |
| :--- | :--- | :--- |
| **Web-1** | **Pillar 1**：直播 `hls-fmp4`/`hls-ts` 协议路由引擎 + 自动换线/降档容错 + 清晰度记忆（含直播错误人性化） | `apps/web/src/playback/LiveStreamPlayer.ts`<br>`apps/web/src/playback/__tests__/liveStreamPlayer.spec.ts` *(NEW/更新)*<br>`apps/web/src/pages/live/hooks/useLiveRoomPage.ts`<br>`apps/web/src/pages/live/components/LiveRoomView.vue`<br>`apps/web/src/pages/live/room.vue`<br>`apps/web/src/pages/live/__tests__/**` |
| **Web-2** | **Pillar 2**：全站其余裸异常清理（24+ 处）+ `check-architecture.mjs` 防回退护栏 | `apps/web/scripts/check-architecture.mjs`<br>`apps/web/src/app/bootstrap/useAppBootstrap.ts`<br>`apps/web/src/components/PlayerPluginList.vue`<br>`apps/web/src/components/video/VideoInteractBar.vue`<br>`apps/web/src/pages/history/hooks/useCloudHistoryPage.ts`<br>`apps/web/src/pages/favorites/hooks/usePgcFollowPage.ts`<br>`apps/web/src/pages/favorites/hooks/useFavoritesPage.ts`<br>`apps/web/src/pages/home/hooks/useHomePage.ts`<br>`apps/web/src/pages/player/hooks/useWebPlayerPage.ts`<br>`apps/web/src/pages/{space,search,ranking,downloads,following,messages}/**` *(仅限清理裸异常命中点)*<br>`apps/web/src/utils/__tests__/errorLeakGuard.spec.ts` *(NEW)* |
| **Web-3** | **Pillar 3**：云端收藏夹清理失效 / 跨夹移动 / 复制 + 稍后再看清空全部（含两页错误人性化） | `apps/web/src/stores/tileMenu.ts`<br>`apps/web/src/stores/cloudFavorites.ts`<br>`apps/web/src/stores/watchLater.ts`<br>`apps/web/src/components/media/VideoTile.vue`<br>`apps/web/src/components/media/VideoTileContextMenu.vue`<br>`apps/web/src/pages/favorites/hooks/useCloudFavoritesPage.ts`<br>`apps/web/src/pages/favorites/components/CloudFavoritesView.vue`<br>`apps/web/src/pages/favorites/components/CloudFolderMoveDialog.vue` *(NEW)*<br>`apps/web/src/pages/favorites/hooks/useWatchLaterPage.ts`<br>`apps/web/src/pages/favorites/components/WatchLaterView.vue`<br>`apps/web/src/pages/favorites/index.vue`<br>`apps/web/src/pages/favorites/__tests__/**` |

**互斥性数学校验**：
- `Web-1 ∩ Web-2 = ∅`
- `Web-1 ∩ Web-3 = ∅`
- `Web-2 ∩ Web-3 = ∅`（`pages/favorites/` 严格二分：Web-2 仅触碰 `usePgcFollowPage.ts` 与 `useFavoritesPage.ts`，Web-3 负责 `useCloudFavoritesPage.ts`、`useWatchLaterPage.ts` 及所有收藏视图与测试）
- Wave 1 冻结全部共享契约、类型、`settingsStore` 与 `errorMessage.ts`，Wave 2 三路开发零合并冲突。

---

## 5. 架构合规与合入检查清单（Merge Gate）

1. **Rust 安全、代理零泄漏与测试**：
   - `native/core` 严格保持 `#![forbid(unsafe_code)]`，嵌套子 `.m3u8` 缓冲上限 `<= 512 KiB` 且维持 100% `permits_secure_media_url` 校验，二进制分片维持零拷贝流式转发；
   - `live.playInfo` 最多 6 线路代理句柄在切画质、自动降档与离开房间时 **100% 释放**；
   - `cargo test --workspace` 与 `cargo test -p miao-native-host --features test-fixtures` 全绿、0 警告。
2. **静态架构、错误护栏与 UI 规则门禁**：
   - `npm --prefix apps/web run check:architecture`（含新增零裸异常泄漏防回退规则）全仓 0 违例；
   - `npm --prefix apps/web run check:ui-rules`（0 `box-sizing`、0 `v-html`、0 滚动 `backdrop-filter`）；
   - `npm --prefix apps/web run typecheck`、`npm --prefix apps/web run test`、`npm --prefix apps/web run build` 全绿（不引入 `hls.js` 等重包）。
3. **资源生命周期与性能零退化**：
   - `LiveStreamPlayer` 原生 HLS `10s` 超时定时器与 MSE `AbortController`/轮询定时器在切线、降档、`destroy()` 时 100% 清理；
   - 自动换线与降档不断开 `LiveDanmakuClient` WebSocket，且自动降档绝不覆写 `preferredLiveQuality`；
   - `tool/perf-audit.mjs` 全 12 组合 `EXIT_CODE: 0`（`rAF p99 <= 20ms`，`0` LongTasks `> 50ms`，50 次路由切换堆增长 `<= 15%`）。
4. **真机与三端实测必检**：
   - 小米平板 5 Pro 真机打开 `7734200`（`hls-fmp4`）正常出画、音画同步、弹幕正常，退出再进验证 `preferredLiveQuality` 记忆；
   - 真机负向场景 0 英文/API code 裸露；云端收藏夹自建夹验证清理失效 + 移动/复制弹窗与稍后再看清空确认弹窗（测试时点取消保护用户真实数据）。
