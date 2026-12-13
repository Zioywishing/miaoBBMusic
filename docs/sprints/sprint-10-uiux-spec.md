# MiaoMusic Sprint 10（Milestone v1.0 旗舰收官）全端 UI/UX 设计规格书（Draft）

- **文档状态**：Pre-Planning Draft · **Milestone v1.0 收官设计基准**（待 `sprint/10-...` 切出后归档至 `docs/sprints/sprint-10-uiux-spec.md`）
- **负责角色**：Lead UI/UX Designer (`studio-uiux-designer`)
- **上游依据**：
  - `scratch/sprint-10-prd-draft.md`（Sprint 10 Milestone v1.0 PRD）
  - `docs/sprints/product-principles.md`（v2.0 永久产品设计宪章 · 五大铁律）
  - `docs/v2/ui-reference.png`（「A · 纯白」Frame `01–08` + `#141414` Dark Mirror）
  - `docs/ui-guidelines.md` & `packages/ui/src/tokens.css`
- **覆盖矩阵**：Desktop（`1440×900` / `1280×800`）· Xiaomi Pad 5 Pro（`1138×710` 横屏 / `710×1138` 竖屏）· Phone（`390×844` / `360×800` / `320×640`）× Light（`#ffffff`）& Dark（`#141414`）

---

## 0. v1.0 收官美学宣言与五大铁律硬门禁

Sprint 10 是 MiaoMusic **Milestone v1.0** 的最后一公里打磨。我们在全站视觉上不再做任何加法，而是完成「**零摩擦日常主力体验**」与「**9 大视频网格 100% 纯净摄影收口**」：

| 宪章铁律 | Sprint 10 UI/UX 硬性落实 |
| :--- | :--- |
| **铁律 1 · 插件优先** | Core 保持 `0` DSP 控件；`单曲练唱记忆` 仅引用插件无关的通用 `audioSceneId`；`关于与诊断` 动态读取已装插件清单，零硬编码插件名。 |
| **铁律 2 · A · 纯白 & Dark Mirror** | 简介富文本链接严格单色极简下划线（禁止亮蓝色、禁止胶囊芯片）；`关于与诊断` 严格遵循 Frame-07 细线折叠行（`1px solid var(--line)`，零框套框、零徽章汤、零彩色状态灯）；清扫全站最后 3 处残留封面删除浮标。 |
| **铁律 3 · 三端一等公民** | Android 锁屏/通知栏/蓝牙耳机原生媒体卡片精雕（`1:1` 居中裁切封面、真实 UP 主名、动态上下曲显隐、真实倍速进度条）并与 Desktop Electron `MediaSession` 行为对齐；触控热区 Pad `>= 40px`（`2.5rem`）、Phone `>= 44px`（`2.75rem`）；全 7 视口双主题 `0px` 横向溢出。 |
| **铁律 4 · 激进做减法** | 视频画布、首页、搜索、顶栏、主互动栏 **`0` 新增可见按钮**；评论 `复制` 为无图标低存在感纯文字动作；`关于与诊断` 默认折叠于设置页最末行；单曲记忆恢复复用既有 `.hud-toast`，零新弹窗。 |
| **铁律 5 · 选择权与默认关闭** | `rememberPerVideoPractice`（单曲练唱记忆）严格 **默认 `false`**，关闭态 `0` 读写、`0` 提示、`0` 状态覆写。 |
| **工程红线** | **0** 非 `packages/ui/src/styles.css` 的 `box-sizing` 声明；**0** `v-html`；**0** 滚动/弹窗 `backdrop-filter`；显式 `:active` 按压反馈；完整 `prefers-reduced-motion: reduce` 降级；`.media-entry` `< 0.1px` 几何稳定；`rAF p99 <= 20ms`。 |

---

## 1. 模块一：Android 原生锁屏 / 通知栏媒体卡片 & 拔耳机防外放（含 Desktop `MediaSession` 对齐）

### 1.1 问题诊断（基于当前 `WebPlaybackService.kt` 实查）
当前 `WebPlaybackService.kt` 存在 4 处破坏原生旗舰体验的视觉与交互断层：
1. `setContentText` 写死 `"缓冲中" / "正在播放" / "已暂停"`，导致系统通知栏不显示真实 **UP 主名**（Android `MediaStyle` 本身已通过播放/暂停图标与进度条表达状态，副标题位应留给创作者名）。
2. 未设置 `METADATA_KEY_ALBUM_ART` 与 `setLargeIcon`，锁屏卡片退化为单调灰底占位块。
3. 未注册 `ACTION_SKIP_TO_PREVIOUS` / `ACTION_SKIP_TO_NEXT` 与对应 `Notification.Action`，蓝牙耳机双击切歌与锁屏切歌失效。
4. 进度倍速硬编码 `1f`，`0.75×` 慢速练唱时锁屏进度条持续超前漂移；且缺少 `ACTION_AUDIO_BECOMING_NOISY` 拔耳机自动暂停。

### 1.2 视觉与信息层级规范（Android 11–15 / MIUI / HyperOS / 小米 Pad 5 Pro）

```text
┌────────────────────────────────────────────────────────────────────┐
│  [1:1 居中裁切封面]   【4K 60帧】晴天 · 乐队不插电现场完整版          │
│     256×256px        深夜音乐现场                                   │
│                                                                    │
│     01:42 ────────●───────────────── 04:35       (0.75× 真实速率)   │
│                                                                    │
│             |<          ||          >|                             │
│         (仅 canPrev)  (Play/Pause)  (仅 canNext)                    │
└────────────────────────────────────────────────────────────────────┘
```

| 视觉/交互要素 | 规格定义 | 设计理由与边界处理 |
| :--- | :--- | :--- |
| **封面裁切 (`ALBUM_ART` & `setLargeIcon`)** | 后台 IO 线程下载 `coverUrl` → **先按 `min(w, h)` 居中裁切为严格 `1:1` 正方形** → 再等比缩放至 `256×256`（`ARGB_8888`）。 | B 站封面为 `16:9`，直接缩放至 `256×256` 会将歌手脸部纵向压扁！居中裁切 `1:1` 既保留构图主体，又避免 Android SystemUI 二次裁切失真。 |
| **封面缓存与弱网降级** | 仅内存缓存当前 1 张（按 `coverUrl` 键控，切歌时立即替换，不囤积 Bitmap 防 OOM）。网络失败或无封面时安全传 `null`，不阻塞元数据与控制按钮刷新。 | 极简零闪烁：切换同一首视频的分 P（封面 URL 不变）时不重复下载也不闪黑。 |
| **主标题 (`METADATA_KEY_TITLE` / `setContentTitle`)** | 当前视频标题（空值兜底 `"MiaoMusic"`）；系统原生单行截断 `marquee / ellipsis`。 | 保持清晰可读，不拼接 `[P1]`、`[4K]` 等冗余前缀。 |
| **副标题 (`METADATA_KEY_ARTIST` / `setContentText`)** | 真实 UP 主名 `artist`（例如 `"深夜音乐现场"`）；仅当 `artist` 为空时兜底 `"缓冲中"`（缓冲态）或 `"MiaoMusic"`。 | 彻底告别无意义的 `"正在播放"` 文字重复。 |
| **动态上下曲显隐 (`canPrev` / `canNext`)** | `PlaybackState.Builder.setActions(...)` 仅在 `canPrev === true` 时包含 `ACTION_SKIP_TO_PREVIOUS`，仅在 `canNext === true` 时包含 `ACTION_SKIP_TO_NEXT`。通知栏 `Notification.Action` 与 `setShowActionsInCompactView(...)` 按实际生效按钮动态绑定索引。 | 播放单曲（无队列/合集/分 P）时仅呈现干净的播放/暂停按钮，绝不渲染点不动的灰死箭头！ |
| **真实倍速进度 (`playbackRate`)** | 播放且非缓冲态传真实 `playbackRate`（范围 `0.25f..3.0f`，如 `0.75f`、`1.25f`）；暂停或缓冲态传 `0f`。每次调速、拖动、缓冲恢复时立即同步一次 `positionMs` + `rate`。 | 练唱慢放时锁屏与手表进度条与声音严丝合缝，零漂移。 |
| **小图标 (`setSmallIcon`) & 常驻态 (`setOngoing`)** | 使用项目单色透明通道状态栏小图标（暂停态 `setOngoing(false)` 允许用户左滑清除通知，播放态 `setOngoing(true)` 防误杀保活）。 | 符合 Android 原生媒体交互心智。 |
| **点击卡片行为** | `PendingIntent` 复用 `FLAG_ACTIVITY_SINGLE_TOP` 唤起已有 `MainActivity` 并直达当前播放页，绝不重建 WebView 或中断音频。 | 零闪屏回前台。 |

### 1.3 拔耳机 / 断蓝牙自动暂停（`ACTION_AUDIO_BECOMING_NOISY`）体验流
1. **静默可靠优先**：收到系统 `ACTION_AUDIO_BECOMING_NOISY` 广播 → 立即下发 `NativeTools.command("pause")`（进入 250ms 防抖去重管道），确保 **0 毫秒级防外放**。
2. **后台 / 熄屏态**：静默暂停，锁屏卡片图标由 `||` 切换为 `▷`、`setOngoing(false)`，**绝不弹出任何吵闹的通知弹窗或震动**。
3. **前台停留在播放页时**：复用 `PlayerView.vue` 既有 `.hud-toast`（`role="status"`, `aria-live="polite"`）轻声提示一次：
   - 文案：`音频设备已断开，已暂停`（11 字，`320px` 单行零换行，2.2s 后淡出）。
4. **生命周期卫生**：`BroadcastReceiver` 仅在播放态/服务存活期注册，`onDestroy()` 100% `unregisterReceiver`（带 `try/catch` 防重入异常）且释放 `WakeLock`。

### 1.4 Desktop Electron & Web `MediaSession` 行为对齐（P1）
- 在 `useWebPlayerPage.ts` 的 `navigator.mediaSession` 同步中保持与 Android 完全一致的契约：
  - `MediaMetadata.artwork` 传入规范化 `https://` 封面地址。
  - `navigator.mediaSession.setPositionState({ duration, playbackRate: playing ? rate : 0, position })`（防御 `position <= duration` 防浏览器抛 `TypeError`）。
  - `setActionHandler('previoustrack', canPrev ? onPrev : null)` 与 `setActionHandler('nexttrack', canNext ? onNext : null)` 动态绑定，使 Linux MPRIS2 / Windows SMTC / macOS Now Playing 与 Android 锁屏体验完全同频。

---

## 2. 模块二：视频简介富文本空降 & 评论 BV/AV 站内跳转与一键复制

### 2.1 共享富文本单色排版体系（`RichTextInline` — `VideoDetailView.vue` 简介 + `CommentItem.vue` 评论）

> **安全红线**：严格使用 `richText.ts` 输出的结构化只读数组 `RichTextSegment[]` 在 Vue 模板中逐段渲染，**严禁 `v-html`**；外部链接白名单仅允许 `https://` 与 `http://`，任何 `javascript:`、`data:`、`vbscript:` 或畸形片段 100% 降级为纯文本节点！

#### 段落片段类型与视觉定义（Light `#ffffff` & Dark `#141414` 完全统一）

| 片段类型 | 识别示例 | 视觉渲染规范（极简单色 · 零蓝字 · 零胶囊） | 交互行为 |
| :--- | :--- | :--- | :--- |
| **`timestamp`** | `03:45`、`1:02:30` | `color: var(--ink)` · `font-weight: 500` · `font-variant-numeric: tabular-nums` · 细下划线 `1px solid var(--line)` (`text-underline-offset: .22em`)，hover 时下划线转为 `var(--ink)` 并浮现 `var(--soft)` 轻底。 | 立即 `seek(ms)` 并开始/继续播放；若在 `简介` 中点击且播放器已滚出视口，平滑滚动播放器回到视口内（`prefers-reduced-motion: reduce` 时瞬间定位）。 |
| **`videoRef`** | `BV1xx411c7mD`、`av170001` | `color: var(--ink)` · `font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace` · `font-size: .88em` · `font-variant-numeric: tabular-nums` · 细下划线 `1px solid var(--line)` (`text-underline-offset: .22em`)，hover 强化下划线与 `var(--soft)` 轻底。 | 站内路由跳转 `/video/:id`（若指向当前正在播放的同一视频，静默忽略不重载）。 |
| **`link`**（仅限简介或安全白名单启用） | `https://music.example.com/...` | `color: var(--ink)` · `display: inline` · `overflow-wrap: anywhere` · 细下划线 `1px solid var(--line)`，末尾附一枚极轻单色角标符号 `↗`（`font-size: .78em; color: var(--muted); margin-left: .12em; text-decoration: none`），区分站外打开与站内 `BV` 跳转。 | 受控外部打开（`target="_blank" rel="noopener noreferrer"` 或 Electron/Native 安全外部打开桥）。 |
| **`mention`** | `@深夜音乐现场` | `color: var(--ink); font-weight: 550;`（延续评论区既有单色强调）。 | 保持既有只读或跳转语义。 |
| **`emote`** | `[热词系列_好听]` | 评论区保持 `1.28em × 1.28em` 内联表情图；视频简介不解析表情保持纯文本。 | 无交互。 |

#### 简介歌单时间戳触控舒适度设计（关键 UX 细节！）
演唱会/专辑视频的 `简介` 往往包含密集换行的曲目时间戳：
```text
00:00 晴天（不插电）
04:29 七里香
09:12 夜曲 · 伴奏版见 BV1xx411c7mD
```
- **桌面 / Pad（`> 600px`）**：`.description-body` 保持 `font-size: .85rem; line-height: 1.8; color: var(--muted); white-space: pre-wrap; overflow-wrap: anywhere;`。
- **Phone / 粗指针触屏（`<= 600px` 或 `(pointer: coarse)`）**：`.description-body` 放宽至 **`line-height: 2.05`**，且 `.rich-inline-btn`（`timestamp` / `videoRef`）提供 `padding: .2rem .22rem; margin: -.1rem .04rem;` 的隐形触控缓冲带——相邻两行时间戳纵心距达到 **`>= 28px`**（行高 ~`28px` + 链接 padding），既彻底消除密集歌单误触，又不破坏自然段落阅读韵律！
- **所有交互状态均须具备显式反馈**：
  ```css
  .rich-inline-btn {
    display: inline-flex;
    align-items: baseline;
    min-height: 0;
    padding: .05rem .18rem;
    margin: 0 .04rem;
    border: 0;
    border-radius: .15rem;
    background: transparent;
    color: var(--ink);
    font: inherit;
    line-height: 1.45;
    text-decoration: underline;
    text-decoration-thickness: 1px;
    text-decoration-color: var(--line);
    text-underline-offset: .22em;
    cursor: pointer;
    transition: background var(--motion-duration) var(--motion-easing),
                text-decoration-color var(--motion-duration) var(--motion-easing),
                opacity var(--motion-duration) var(--motion-easing);
  }
  .rich-inline-btn.is-timestamp {
    font-size: .92em;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }
  .rich-inline-btn.is-video-ref {
    font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
    font-size: .88em;
    font-variant-numeric: tabular-nums;
  }
  .rich-inline-link {
    display: inline;
    color: var(--ink);
    text-decoration: underline;
    text-decoration-thickness: 1px;
    text-decoration-color: var(--line);
    text-underline-offset: .22em;
    overflow-wrap: anywhere;
    border-radius: .15rem;
    transition: background var(--motion-duration) var(--motion-easing),
                text-decoration-color var(--motion-duration) var(--motion-easing),
                opacity var(--motion-duration) var(--motion-easing);
  }
  .rich-inline-link::after {
    content: ' ↗';
    display: inline-block;
    font-size: .78em;
    color: var(--muted);
    text-decoration: none;
  }
  .rich-inline-btn:hover,
  .rich-inline-link:hover {
    background: var(--soft);
    text-decoration-color: var(--ink);
  }
  .rich-inline-btn:active,
  .rich-inline-link:active {
    background: var(--soft);
    opacity: .72;
  }
  .rich-inline-btn:focus-visible,
  .rich-inline-link:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }
  ```
- **重要细节**：`VideoDetailView.vue` 中桌面端（`isDesktop`）与移动端（`mobileTab === 'info'`）两处 `<UiAccordion class="description" label="简介">` 统一抽离为共享子组件或共享渲染逻辑（例如 `<RichTextContent :content="detail.description" enable-links @seek="handleTimestampSeek" @open-video="emit('openVideo', $event)" />`），保证全端 100% 一致。

### 2.2 评论区轻盈 `复制` 动作（`CommentItem.vue`）

```text
根评论底部操作行（320px 同样一字排开不拥挤）：
2小时前    👍 128    💬 回复    复制    (🗑 删除 · 仅自己评论)
                                 ↓ 点击后 1.5s（零抖动定宽）
2小时前    👍 128    💬 回复   已复制   (🗑 删除)
```

- **零额外图标堆砌（铁律 4）**：`复制` 不挂额外剪贴板 SVG 图标，直接使用与 `.action-btn` 一致的 `0.76rem` `var(--muted)` 纯文字按钮，视觉重量低于 `赞` 与 `回复`，绝不抢戏。
- **零布局抖动定宽**：`.copy-btn` 设置 `min-width: 3.2em; justify-content: center;`，点击后文案由 `复制`（2 字）切换为 `已复制`（3 字）时，右侧可能存在的 `删除` 按钮 **`0px` 水平位移**！
- **状态反馈规范**：
  - 默认态：`color: var(--muted)`，`aria-label="复制评论内容"`。
  - Hover / Active：`background: var(--soft); color: var(--ink)`，`:active { opacity: .78 }`。
  - 已复制态（持续 `1500ms`，组件卸载自动 `clearTimeout`）：`class="action-btn copy-btn is-copied"` → `color: var(--ink); font-weight: 550;`，并搭配 `sr-only` `role="status"` 或 `aria-live="polite"` 让读屏器播报 `"已复制评论"`。
  - 异常兜底（剪贴板拒绝）：短暂显示 `复制失败`（`color: var(--error)`，`1500ms` 后恢复），绝不抛出未捕获异常。
- **触控热区 & `320px` 溢出验证**：
  - 复用 `.action-btn`：`min-height: 2.5rem`（`40px` Desktop/Pad）、`@media (max-width: 600px) { min-height: 2.75rem }`（`44px` Phone）。
  - **宽度实算（`320px` Phone）**：
    - 根评论 `.comment-meta` 可用宽度 `= 320 - 24(边距) - 32(头像) - 10(gap) = 254px`。
    - 内容宽：`2小时前`(42) + `👍 128`(48) + `💬 回复`(48) + `复制`(42) + `3 × 10px gap` = `210px <= 254px` → **单行轻松容纳**！
    - 嵌套子回复可用宽度 `≈ 204px`，且 `.comment-meta` 已启用 `flex-wrap: wrap`，即使同时展示 `删除` 也能自然折行且保持 **`0px` 横向溢出**。
  - `复制` 复制原始纯文本 `comment.message`（完整保留换行符、吉他和弦谱排版、时间戳与 `BV` 号，不丢失任何内容）。

---

## 3. 模块三：设置页「单曲练唱记忆」（Law 5 默认关）& Frame-07 折叠「关于与诊断」

### 3.1 「单曲练唱记忆」开关与静默恢复体验

#### 设置页位置与排布（`SettingsPageView.vue` → 第 3 组 `播放体验`）
紧邻 `断点续播` 下方，保持完全统一的 `.setting-row.is-toggle` 细线行规范：

```text
播放体验
────────────────────────────────────────────────────────
首选画质                                      自动 ⌄
首选音质                                    自动最高 ⌄
启动时恢复上次播放队列                           [○  ]
弹幕显示                                        [○  ]
字幕与互动歌词                                  [○  ]
自动连播下一首                                  [○  ]
后台迷你播放条                                  [  ●]
断点续播                                        [  ●]
单曲练唱记忆                                    [○  ]   ← NEW（严格默认 false）
按视频记住上次使用的倍速、声效场景与字幕偏移
────────────────────────────────────────────────────────
```

- **精准字段与默认态**：
  - 标题：`单曲练唱记忆`
  - 副标题（`.setting-hint`）：`按视频记住上次使用的倍速、声效场景与字幕偏移`
  - 默认值：**`false`**（Law 5：关闭态 `0` SQLite 读取、`0` 写入、`0` 运行时干扰）。
  - 交互态：沿用既有 `.setting-row.is-toggle`（`min-height: 4.25rem` Desktop/Pad、`4.5rem` Phone，整行可点，`:active { opacity: .78 }`，提交中 `:aria-busy` 防连点）。

#### 播放页恢复反馈（零新增常驻 UI！）
- 当 `rememberPerVideoPractice === true` 且重访某 `(videoId, partId)` 命中非默认练唱记忆时：
  1. 静默还原 `rate`（倍速）、`audioSceneId`（若场景仍存在；若用户已删除该场景则静默跳过不报错）、`subtitleOffsetMs`（若 `showSubtitles === true`）。
  2. 仅复用 `PlayerView.vue` 既有 `.hud-toast`（`role="status"`, `aria-live="polite"`）轻声提示一次：
     - 文案：`已恢复单曲练习设置`（9 字，持续 `2000ms`，`prefers-reduced-motion: reduce` 下立即显隐无淡入动画）。
  3. **禁止**在播放器画布、底栏、或标题旁新增任何 `"记忆中"` 徽章或常驻指示灯（铁律 2 & 4）。

---

### 3.2 静谧「关于与诊断」（Frame-07 默认折叠手风琴行）

#### 位置与默认态（`SettingsPageView.vue` → 第 4 组 `插件与存储` 最末行）
紧接 `本地缓存` 下方，严格复用 `UiAccordion`（`<m-accordion>`）与 `.setting-accordion-row`（与第 1 组 `快捷键说明` 100% 视觉同构！）：

```text
插件与存储
────────────────────────────────────────────────────────
扩展插件                              管理插件与插件数据 ›
备份与迁移                              导入备份   导出备份
本地缓存                                  42.6 MB  清理缓存
关于与诊断                                             ⌄   ← 默认收起（0 首屏干扰）
────────────────────────────────────────────────────────
```

#### 展开态布局（纯 Frame-07 无框 1px 细线键值表，零盒子嵌套）

```text
关于与诊断                                             ⌃
  应用版本                             MiaoMusic v1.0.0
  运行平台                             Desktop · Electron
  已安装插件（5）    人声分离 · 升降调 · 均衡器 · 深夜动态 · 空间混响
  本地数据概览         收藏夹 3 · 书签 8 · 场景 2 · 缓存 42.6 MB

  [ 复制诊断摘要 ]
  仅包含版本与本地统计，不含账号、Cookie 或私密路径
────────────────────────────────────────────────────────
```

#### 逐项设计规格与边界控制
1. **默认折叠 & 命令面板直达（P1）**：
   - 默认 `:open="diagnosticsOpen"`（初始 `false`）。
   - 当用户经 `Ctrl/Cmd+K` 命令面板选择 `关于与诊断` 跳转到 `/settings?section=diagnostics`（或触发对应事件）时，自动设 `diagnosticsOpen = true` 并调用 `diagnosticsRef.scrollIntoView({ behavior: reducedMotion ? 'auto' : 'smooth', block: 'center' })`，且清理 URL query 避免刷新重复滚动。
2. **4 行只读细线表（`<dl class="diag-list">`）**：
   - **应用版本**：`MiaoMusic v1.0.0`（`font-variant-numeric: tabular-nums`）。
   - **运行平台**：纯抽象标签（`Desktop · Electron` / `Android` / `Web`）——**严禁显示任何本地绝对路径、OS 用户名、主机名或完整 User-Agent！**
   - **已安装插件**：
     - 左侧标签 `已安装插件`（或带数量 `已安装插件（5）`），右侧动态列出已装插件名称与简短版本（如 `人声分离 v1.0 · 升降调 v1.0 · 均衡器 v1.0 · 深夜动态 v1.0 · 空间混响 v1.0`）；未安装时显示 `未安装扩展插件`。
     - 严禁硬编码插件清单（铁律 1），完全由 `NativeServices` / plugin registry 动态读取。
   - **本地数据概览**：单行清晰 `·` 分隔数值统计（`收藏夹 N · 书签 N · 场景 N · 缓存 XX MB`），全员 `tabular-nums`，零徽章气泡。
3. **脱敏复制动作（`.diag-footer`）**：
   - 按钮复用 `.cache-btn` 风格（`min-height: 2.5rem` Desktop/Pad、`2.75rem` Phone，`padding: .35rem .85rem`），文案：`复制诊断摘要` → 点击后切换为 `已复制脱敏摘要`（`1800ms` 后恢复），失败态显示 `复制失败`（`var(--error)`）。
   - 下方一行极轻信任微注（`.diag-privacy-note`：`0.72rem`, `var(--muted)`, `line-height: 1.5`）：`仅包含版本与本地统计，不含账号、Cookie 或私密路径`。
   - **隐私红线（与单测对齐）**：复制出的纯文本绝不包含 `SESSDATA`、`bili_jct`、`Cookie`、UID、用户名、Token 或任何文件系统路径。
4. **窄屏响应式切换（`<= 480px`，完美覆盖 `320×640` & `390×844`）**：
   ```css
   .diag-body {
     display: grid;
     gap: .85rem;
     padding: .25rem 0 .65rem;
     min-width: 0;
   }
   .diag-list {
     display: grid;
     margin: 0;
     min-width: 0;
   }
   .diag-item {
     display: flex;
     align-items: baseline;
     justify-content: space-between;
     gap: .5rem 1.25rem;
     min-height: 2.4rem;
     padding: .45rem 0;
     border-top: 1px solid var(--line);
     font-size: .8rem;
     line-height: 1.5;
     min-width: 0;
   }
   .diag-item:first-child {
     border-top: 0;
   }
   .diag-item dt {
     color: var(--muted);
     flex-shrink: 0;
     white-space: nowrap;
   }
   .diag-item dd {
     margin: 0;
     color: var(--ink);
     text-align: right;
     font-variant-numeric: tabular-nums;
     overflow-wrap: anywhere;
     min-width: 0;
   }
   .diag-footer {
     display: grid;
     justify-items: start;
     gap: .4rem;
     padding-top: .25rem;
   }
   .diag-copy-btn.is-copied {
     color: var(--ink);
     font-weight: 550;
   }
   .diag-copy-btn.is-error {
     color: var(--error);
   }
   .diag-privacy-note {
     margin: 0;
     font-size: .72rem;
     color: var(--muted);
     line-height: 1.5;
   }
   @media (max-width: 480px) {
     .diag-item {
       flex-direction: column;
       align-items: flex-start;
       gap: .15rem;
       padding: .55rem 0;
     }
     .diag-item dd {
       text-align: left;
     }
   }
   @media (max-width: 600px) {
     .diag-copy-btn {
       min-height: 2.75rem;
     }
   }
   ```
   - **溢出错防实算（`320px`）**：`.settings-page` 在 `320px` 下可用内容宽 `= 320 - 24 = 296px`。由于 `<= 480px` 时 `.diag-item` 切换为上下双行左对齐且 `dd` 开启 `overflow-wrap: anywhere`，即便 5 个插件名全部展开也严格 `<= 296px`，**`0px` 横向溢出**！

---

## 4. 模块四：v1.0 全站 9 大网格 100% 纯净封面终极收口

### 4.1 代码实查清单（精准清扫 3 处残留浮标 + 1 处失效卡片对齐）

经源码只读核查，全站目前仅余 **3 个视图** 仍向 `<VideoTile>` 传入已废弃的 `<template #actions>`（在桌面端 hover 时仍会浮现右上角白底 `×` 遮挡封面）：

| 目标文件 | 现状残留 | Sprint 10 清理方案 | 统一操作入口（已就位） |
| :--- | :--- | :--- | :--- |
| **`HistoryPageView.vue`** | 第 100 行 `<template #actions><UiButton class="remove-history">` + `.remove-history` 死样式 | 彻底删除 `<template #actions>` 与 `.remove-history` CSS（保留 `X` 图标仅用于顶部搜索框清空）。 | `VideoTile` 已传 `menu-remove-label="删除历史记录"` → `···` 单例菜单红色危险项。 |
| **`CloudHistoryView.vue`** | **额外实查发现**：第 112 行 `<template #actions><UiButton class="remove-history">` + `.remove-history` 死样式 | 彻底删除 `<template #actions>`、`.remove-history` CSS 及未用 `X` 图标导入。 | `VideoTile` 已传 `menu-remove-label="删除云端历史"` → `···` 单例菜单红色危险项。 |
| **`WatchLaterView.vue`** | 第 154 行 `<template #actions><UiButton class="remove-video">` + `.remove-video` 封面浮标样式 | 彻底删除 `<VideoTile>` 内的 `<template #actions>` 与封面浮标绝对定位规则。 | `VideoTile` 已传 `menu-remove-label="移出稍后再看"` → `···` 单例菜单红色危险项。 |
| **`WatchLaterView.vue` `.invalid-tile`** | 失效视频占位卡将 `×` 按钮 `position: absolute; top: .35rem; right: .35rem;` 压在 `.invalid-cover` 右上角。 | 将 `.invalid-tile` 卡片体改为与 `VideoTile` 完全同构的 `.invalid-caption-head`（`grid-template-columns: minmax(0, 1fr) auto; align-items: start`），把轻盈无底色 `×` 按钮（`40×40px` Desktop/Pad、`44×44px` Phone，hover 浮现 `var(--soft)`）放在**标题右侧**而非压在封面上！ | 失效视频不可播放/入队，标题右侧极简 `×` 一键移除且**0 封面遮挡**，与相邻 `VideoTile` 的 `···` 几何像素级齐平！ |
| **`VideoTile.vue`** | 残留 `<div v-if="$slots.actions" class="tile-actions">`、`.has-actions`、`.has-menu-remove` 隐藏补丁。 | 若确认全站 `0` 调用方使用 `#actions`，一并清扫 `.tile-actions` 死 DOM 与样式，并同步更新 `videoTileMenu.spec.ts` 断言封面区 `0` 删除按钮；同时新增 `:class="{ 'is-removing': removing }"`（或由父级传入 `.is-removing` class）提供删中静默反馈。 | 全站 `VideoTile` 封面彻底归零冗余插槽！ |

### 4.2 删中乐观反馈微交互（替代旧按钮 loading 旋转）
由于删除操作改为从单例 `···` 菜单触发（点击后菜单立即收起），为避免弱网删除云端历史或稍后再看时用户感觉「点了没反应」：
- 在 `HistoryPageView`、`CloudHistoryView`、`WatchLaterView` 的 `<VideoTile>` 上绑定 `:class="{ 'is-removing': model.removingId === item.videoId }"`。
- 统一样式：
  ```css
  :deep(.video-tile.is-removing) {
    opacity: .42;
    pointer-events: none;
    transition: opacity var(--motion-duration) var(--motion-easing);
  }
  ```
- 删除成功后由 `VideoTileContextMenu` 复用既有底部微提示（或列表直接丝滑移除），零额外弹窗。

### 4.3 全站 9 大视频网格 v1.0 纯净摄影验收总表

| # | 视图 | 桌面封面遮挡 | 触屏封面遮挡 | 移除/快捷操作入口 |
| :---: | :--- | :---: | :---: | :--- |
| 1 | 首页推荐 / 音乐榜 (`HomePageView`) | **0** | **0** | 标题右侧 `···` |
| 2 | 关注动态 (`FollowingPageView`) | **0** | **0** | 标题右侧 `···` |
| 3 | 搜索结果 (`SearchPageView`) | **0** | **0** | 标题右侧 `···` |
| 4 | 本地收藏 (`FavoritesPageView`) | **0** | **0** | 标题右侧 `···` → 移出收藏夹 |
| 5 | B 站云端收藏夹 (`CloudFavoritesView`) | **0** | **0** | 标题右侧 `···` |
| 6 | 稍后再看 (`WatchLaterView` 含失效卡) | **0** *(Sprint 10 收口)* | **0** | 标题右侧 `···` → 移出稍后再看（失效卡标题右侧 `×`） |
| 7 | 本地观看历史 (`HistoryPageView`) | **0** *(Sprint 10 收口)* | **0** | 标题右侧 `···` → 删除历史记录 |
| 8 | 云端观看历史 (`CloudHistoryView`) | **0** *(Sprint 10 收口)* | **0** | 标题右侧 `···` → 删除云端历史 |
| 9 | UP 主空间 (`SpacePageView`) | **0** | **0** | 标题右侧 `···` |

*(注：视频封面底部既有 `04:35` 时长微标与已看细白进度条为全站统一语义元信息，绝不包含任何角落交互按钮。)*

---

## 5. 全端 7 视口 × 双主题响应式与溢出矩阵

| 视口 | 简介富文本 | 评论 `复制` 按钮 | 设置「单曲记忆」+「关于与诊断」 | 历史 / 稍后再看纯净卡片 |
| :--- | :--- | :--- | :--- | :--- |
| **Desktop `1440×900` & `1280×800`** | `line-height: 1.8`，单色细下划线，hover 亮底+实线 | `min-height: 40px`，无图标文字按钮，`min-width: 3.2em` 零抖动 | `34rem` 居中细线列；`关于与诊断` 默认收起，展开为左右键值细线表 | 4–5 列纯净 `16:9` 封面网格，hover `0` 右上角删除块 |
| **Pad 横屏 `1138×710`** | 同上，指针粗细自适应触控缓冲 | `>= 40px` 热区，显式 `:active` 按压态 | `34rem` 居中细线列，单手轻松滚动 | 3–4 列纯净封面，`···` 固定 `0.72` 轻柔可见 |
| **Pad 竖屏 `710×1138`** | 位于移动端 `简介` Tab 内，`line-height: 2.05` 防误触 | `>= 40px` 热区，`0px` 溢出 | `34rem` 居中细线列 | 2–3 列纯净封面 |
| **Phone `390×844` & `360×800`** | `line-height: 2.05`，时间戳/BV 点按顺滑且自动回滚播放器可见 | `min-height: 44px` (`2.75rem`)，根评论单行排开 | `.diag-item` 切上下双行左对齐，`复制诊断摘要` `>= 44px` | 水平图文行（`7.5rem` 封面），`0` 封面按钮 |
| **Phone 极限 `320×640`** | 长 URL `overflow-wrap: anywhere`、`0px` 溢出 | 根评论单行 / 深层子回复自动折行、`0px` 溢出 | `.diag-item` 纵向堆叠 + `overflow-wrap: anywhere`、`0px` 溢出 | 水平图文行（`6.5rem` 封面），失效卡 `×` 在右侧、`0px` 溢出 |
| **Light (`#ffffff`) & Dark (`#141414`)** | 全使用 `--ink / --muted / --line / --soft / --focus` 语义 Token，双主题对比度 `>= 4.5:1` | 已复制态切 `--ink`，错误态切 `--error`（Light `#b44137` / Dark `#e07a70`） | 100% 沿用 Settings 现有语义 Token，零硬编码色值 | 100% 沿用 `VideoTile` 与 `VideoTileContextMenu` 双主题 Token |

---

## 6. 动效、无障碍与性能护栏（UXO Gate 预检自查）

1. **动效与 `prefers-reduced-motion: reduce`**：
   - 所有下划线、背景、透明度过渡均绑定 `var(--motion-duration) var(--motion-easing)`（在 `prefers-reduced-motion: reduce` 下自动归 `0s`）。
   - 简介点击时间戳滚动播放器至可见区域、以及命令面板跳转展开 `关于与诊断` 的 `scrollIntoView`，统一判断 `window.matchMedia('(prefers-reduced-motion: reduce)').matches` 切换 `'auto'` vs `'smooth'`。
2. **键盘与读屏无障碍（A11y）**：
   - `timestamp` 按钮：`aria-label="跳转到 03:45"`。
   - `videoRef` 按钮：`aria-label="打开视频 BV1xx411c7mD"`。
   - `link` 外链：`target="_blank" rel="noopener noreferrer"` + `aria-label="外部链接（新窗口打开）"`。
   - 评论 `复制` 按钮：点击后更新 `aria-label="已复制评论"`，配合局部/全局 `aria-live="polite"` 静默播报。
   - `关于与诊断`：使用语义 `<dl> / <dt> / <dd>` 描述列表，按钮提供清晰 `:focus-visible` `2px solid var(--focus)` 外轮廓。
3. **性能与盒模型铁律**：
   - **0** `box-sizing` 声明（严禁在任何 `.vue` `<style>` 中出现 `box-sizing`）。
   - **0** 新增滚动容器 `backdrop-filter` / `box-shadow` 动画。
   - 富文本解析通过 Vue `computed` 按评论/简介内容记忆化缓存，不随播放器 `timeupdate` 重算，确保 `rAF p99 <= 20ms` 且 `0` 个 `> 50ms` 长任务。
   - 清扫 `HistoryPageView` / `CloudHistoryView` / `WatchLaterView` 的 `#actions` 浮标 DOM 后，长历史/稍后再看网格每张卡片净减少 2 个常驻 DOM 节点，滚动与切换更加轻盈！

---

## 7. Sprint 10 视觉验收截图清单（供最终 Design Sign-Off 使用）

开发与 QA 完成实现后，请采集以下 **8 张** 黄金截图（覆盖真机小米 Pad 5 Pro + Desktop Light/Dark + Phone `320px`）：
1. `pad-s10-lockscreen-media-card-live.png` — 小米 Pad 5 Pro 真机通知栏/锁屏媒体卡片（`1:1` 封面 + 标题 + 真实 UP 主名 + 上/中/下三键 + 倍速进度）
2. `desktop-s10-description-richtext-light.png` — Desktop Light 展开 `简介`（单色细下划线时间戳 + `BV` 号 + `↗` 安全外链）
3. `desktop-s10-comment-copy-bv-dark.png` — Desktop Dark 评论区（`BV` 站内跳转链接 + `复制` / `已复制` 零抖动反馈）
4. `phone-s10-comment-copy-320.png` — Phone `320×640` 评论操作行（含根评论 + 子回复 `复制`、`>= 44px` 热区、`0px` 溢出）
5. `desktop-s10-settings-practice-and-diag-light.png` — Desktop Light 设置页（`单曲练唱记忆` 默认关 + `关于与诊断` 展开态 Frame-07 键值细线表）
6. `phone-s10-settings-diag-320-dark.png` — Phone `320×640` Dark 设置页展开 `关于与诊断`（上下双行左对齐 + `复制诊断摘要`、`0px` 溢出）
7. `desktop-s10-history-pure-covers-light.png` — Desktop Light 观看历史（本地/云端 100% 纯净封面，hover `0` 角落删除按钮）
8. `desktop-s10-watchlater-pure-covers-dark.png` — Desktop Dark 稍后再看（含正常卡 + 失效卡右侧 `×` 对齐，100% 纯净无封面遮挡）
