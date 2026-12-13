# MiaoBili 全量产品合理性大清查报告（Product Rigor Audit）

- **审查日期**：2026-12-13
- **审查范围**：`apps/web/src/pages/`（全部 15 个页面）与 `apps/web/src/components/`（全部 9 个组件域）的每一个功能、输入框、开关、按钮、标题与文案
- **审查基线**：《MiaoBili 产品宪法》Law 1–6（`docs/sprints/product-principles.md` v2.1）+ 真实用户场景与数据完整性铁律
- **审查状态**：Sprint 14 新功能冻结；本报告作为立刻执行的**全量产品清理与整改 Sprint**的唯一需求依据

---

## 0. 根因反思（不找借口）

过去连续多个 Sprint 陷入了典型的**「Feature Factory（功能工厂）」失职**：
1. **为凑功能数量而拍脑袋造假筛选**：明知 B 站评论与云端历史是游标分页接口（内存中仅 20 条），却为了“看起来功能齐全”硬塞本地搜索框与“只看 UP 主”，导致用户搜不到真实存在的内容，产品公然撒谎。
2. **只做加法不做减法、不做信息架构收口**：Sprint 13 做了 14 榜 `/ranking`，却没删 Sprint 6 首页里重复的 `音乐榜单`，更忘了给 `/ranking` 留触屏入口；设置页一路膨胀到 19 个开关，甚至出现两个互相打架的“续播”开关；播放器 `[···]` 菜单顶部重复包了一层 `扩展与工具`（`PracticeStudioPanel`）。
3. **品牌与定位清理不彻底**：从 `MiaoMusic` 转向纯血 B 站客户端 `MiaoBili`（Law 6）后，首页分区、字幕面板、队列操作、收藏夹导出、插件管理页仍大量残留“翻唱/演奏/歌单/歌词/副歌/上一首/相似电台/MiaoMusic”等音乐 App 遗留物。

以下清单不护短、不留情面，所有裁决均附**精确文件路径与行号**。

---

## 一、【立刻砍掉 / 合并】清单（P0 强制整改，共 14 项）

### A. 假本地过滤（对分页接口已加载子集做内存筛选，欺骗用户）— 立刻全砍

| 编号 | 模块与位置 | 精确代码定位 | 致命缺陷论证 | 整改指令 |
| :--- | :--- | :--- | :--- | :--- |
| **CUT-01** | 评论区「筛选已加载评论…」 | `apps/web/src/components/comments/CommentSection.vue:100, 149-150, 192-198, 599, 778-801` | 评论是游标分页加载（热门视频数千条，内存仅 20 条），只筛已加载子集毫无真实价值，直接向用户谎报“暂无匹配结果”。 | **彻底删除** `keywordFilter`、`showKeywordFilter`、`.comment-filter-bar`、`filter-empty` 及对应样式与单测。 |
| **CUT-02** | 评论区「只看 UP 主」 | `apps/web/src/components/comments/CommentSection.vue:99, 184-191, 598, 682-692, 799-801` | B 站接口不提供服务端筛选参数，按钮只扫内存中 20 条；UP 主在第 2 页回复会谎称“暂无 UP 主发言”；而 UP 置顶评论本来就在顶部并带 `UP` 标签。 | **彻底删除** `upOnly` 按钮、`.controls-divider` 分隔线及过滤逻辑。 |
| **CUT-03** | B 站云端历史「搜索历史记录」 | `apps/web/src/pages/history/components/CloudHistoryView.vue:95-126`；`apps/web/src/pages/history/hooks/useCloudHistoryPage.ts:63, 133-138, 201-212, 245` | `history.cloudList` 是 20 条/页的游标接口，根本未调服务端搜索；`useCloudHistoryPage.ts:205` 仅对内存 20 条做 `sorted.filter(...)`，搜三天前看过的视频直接撒谎“没有找到匹配记录”。 | **彻底删除** `CloudHistoryView.vue` 的 `.cloud-filter-bar`、空筛选态及 `useCloudHistoryPage.ts` 的 `keyword` 假过滤（本地 SQLite 历史为全量数据，保留，见 REF-01）。 |

### B. 重复入口、套娃包装与重复标题 — 立刻砍掉 / 合并

| 编号 | 模块与位置 | 精确代码定位 | 致命缺陷论证 | 整改指令 |
| :--- | :--- | :--- | :--- | :--- |
| **CUT-04** | 播放器 `[···]` 重复入口「扩展与工具」(`PracticeStudioPanel`) | `apps/web/src/pages/player/components/PlayerView.vue:78, 294, 459-468, 539-551, 606-619, 1945-1955, 2134-2185`；整个文件 `apps/web/src/components/player/PracticeStudioPanel.vue` | 下面已直接列出 `音效与音频插件`、`字幕`、`区间循环与书签`、`定时关闭` 4 个一级入口，顶部又多包一层 `工具 -> 扩展与工具` 重复壳子，甚至导致 `L1952` 行标题与 `L1971` 分组名同名撞车。 | **彻底删除** `PracticeStudioPanel.vue` 及 `PlayerView.vue` 的 `sidebar === studio` 与 `L1945-1955` 重复入口；保留清晰扁平的一级菜单（全屏右侧栏直接渲染当前选中的单面板）。 |
| **CUT-05** | 移动端页面重复大标题 `<h1>`（与顶栏 `.mobile-title` 12px 内重复） | `apps/web/src/components/app-shell/AppShell.vue:64-80, 127` 冲突页面：<br>• `HistoryPageView.vue:23` (`<h1>观看历史</h1>`)<br>• `DownloadsPageView.vue:68` (`<h1>离线缓存</h1>`)<br>• `MessagesPageView.vue:81` (`<h1>消息中心</h1>`)<br>• `plugins/index.vue:16` (`<h1>插件</h1>`)<br>• `SpacePageView.vue:154` (`.nav-title`) + `L185` (`<h1>UP名</h1>`) | 移动端 `AppShell` 顶栏已显示当前页名称，页面紧接着 12px 又放一个巨型 `<h1>`；`SpacePageView` 甚至出现“顶栏 `UP 主空间` + 导航条 `UP名` + 卡片 `<h1>UP名</h1>`”三重重复！ | • `HistoryPageView.vue`：顶层已有 `本地记录 \| B 站云端历史` Tab，直接移除 `<h1>观看历史</h1>`，仅保留条数与工具栏；<br>• `DownloadsPageView.vue` / `MessagesPageView.vue` / `plugins/index.vue`：在 `<= 750px`（`AppShell` 顶栏标题可见时）视觉隐藏页面 `<h1>`（可保留 `sr-only` 无障碍语义）；<br>• `SpacePageView.vue`：`.space-nav` 静止态仅保留返回按钮，不重复写 UP 名。 |
| **CUT-06** | 播放页评论区重复标题 `<h2>评论 3200</h2>` | `apps/web/src/pages/video-detail/components/VideoDetailView.vue:599-600, 741-742` vs `apps/web/src/components/comments/CommentSection.vue:665-666` | 桌面端右侧 Tab 与移动端 Tab 已显示 `评论 3.2k`，点进去正下方又重复显示 `评论 3200`（且数字格式前后不统一）。 | 给 `CommentSection` 增加 `hideHeading?: boolean`，在 `VideoDetailView` 带 Tab 场景传入 `true`，仅保留简洁的 `按热度 \| 按时间` 排序切换。 |
| **CUT-07** | 设置页快捷键手风琴套娃弹窗按钮 | `apps/web/src/pages/settings/components/SettingsPageView.vue:238-255` | 展开 `快捷键说明` 手风琴已完整渲染 `SHORTCUT_GROUPS`，底部又放一个 `在弹窗中查看快捷键一览` 按钮去弹一模一样的 `SHORTCUT_GROUPS`。 | **删除** `L250-252` 套娃按钮（键盘按 `?` 仍可直接呼出 `ShortcutHelpDialog`）。 |
| **CUT-08** | 设置页两个互相打架/货不对板的续播开关 | `apps/web/src/pages/settings/components/SettingsPageView.vue:410-422` (`showResumePrompt`, 默认关) vs `L551-569` (`resumePlayback`, 默认开)；`useVideoDetailPage.ts:368, 499` | `断点续播` 文案写着“自动记录并从上次播放位置继续”，但全仓库仅在 `useVideoDetailPage.ts:368` 用于内存会话重连，根本不从历史续播！同时 `界面精简` 里又塞了一个 `观看进度继续提示`，两个开关令用户彻底困惑。 | **合并为唯一诚实设置项**（置于「播放体验」）：移除 `界面精简` 中的 `showResumePrompt` 独立行，将续播统一为一个清晰的设置（`自动续播` 或 `继续播放提示`，并确保底层行为与文案 100% 一致）。 |

### C. 违背 Law 4（复古按钮）与 Law 1 / Law 6（音乐 App 历史遗留与过度设计）— 立刻砍掉 / 收口

| 编号 | 模块与位置 | 精确代码定位 | 致命缺陷论证 | 整改指令 |
| :--- | :--- | :--- | :--- | :--- |
| **CUT-09** | 首页残留音乐分区（`翻唱/演奏/现场`）与重复 `音乐榜单 (chartMode)` | `apps/web/src/types/feed.ts:3-35`；`apps/web/src/pages/home/components/HomePageView.vue:117-155`；`apps/web/src/components/command/commandRegistry.ts:150-186` | (1) 违背 Law 6：开启首页分类栏后 4/6 是 `音乐/翻唱/演奏/现场`；(2) 与 Sprint 13 完整的 14 榜 `/ranking` 功能重叠；(3) 反而是真正的 `/ranking` 在触屏端无入口（见 REF-02）。 | **删除** Home 中的 `chartMode`、`CHART_SUBCATEGORIES` 及 `翻唱/演奏/现场`；`首页分类栏` 改为真正全站 B 站常用分区（如 `推荐 \| 热门 \| 动画 \| 游戏 \| 知识 \| 科技 \| 音乐 \| 生活`），并清理 `commandRegistry.ts` 中 4 条指向旧 `/home?category=...` 的重复命令，全部收口到 `/ranking`。 |
| **CUT-10** | B 站云端收藏夹复古「加载更多」按钮 | `apps/web/src/pages/favorites/components/CloudFavoritesView.vue:276-280` | 违背 Law 4！`useCloudFavoritesPage.ts` 已接 `IntersectionObserver`，却仍展示手动 `<UiButton>加载更多</UiButton>`，与全站其他列表割裂。 | **删除**手动 `加载更多` 按钮，改为统一的不可见哨兵 + 加载中 `<UiSpinner />` + 仅出错时显示内联“点击重试”。 |
| **CUT-11** | 本地收藏夹「导出当前歌单 (.m3u8)」 | `apps/web/src/pages/favorites/components/FavoritesPageView.vue:120`；`apps/web/src/pages/favorites/hooks/useFavoritesPage.ts:171-189` | 音乐 App 遗留物；导出的 `.m3u8` 内嵌的是 B 站网页 URL，常规播放器根本无法直接播放，且残留“歌单”命名，违背 Law 6。JSON 全量备份已覆盖迁移需求。 | **彻底删除** `exportM3u8` 菜单项与导出逻辑，保留纯数据 `.miaobili.json` 导入/导出（兼容读取旧 `.miaomusic.json`）。 |
| **CUT-12** | 「相似电台 (Similar Radio)」概念与全部入口 | `apps/web/src/components/video/VideoInteractBar.vue:829-842`；`WatchQueuePanel.vue:68, 272-313, 678, 900`；`MiniPlayerBar.vue:270`；`useWebPlayerPage.ts:715-801` | 把音乐 App 的“电台”概念强行套壳到 B 站 `video.related` 上，与已有的「相关推荐 + 自动连播」严重重叠，却占了互动菜单、队列面板、迷你条 3 处 UI 空间，违背 Law 6。 | **彻底删除**「相似电台」模式及 3 处入口；连续播放需求统一由「自动连播」（队列结束后自动续播相关推荐）承接。 |
| **CUT-13** | 插件管理页硬编码 5 个音频插件串联说明 | `apps/web/src/pages/plugins/index.vue:16` (`音频串联顺序：人声分离 → 升降调 → 均衡器 → 深夜动态 → 空间混响`) | 严重违背 Law 1（Core 必须插件无关）与 Law 6（不得绑定音频/K 歌插件名称），用户零插件时仍硬展示。 | **彻底删除** `.plugin-chain-note` 硬编码行。 |
| **CUT-14** | 「声效场景 (Audio Scenes)」全套 CRUD 与跨页蔓延 | `apps/web/src/components/PlayerPluginList.vue:59-212, 241-365`；`CommandPalette.vue:97, 248-253`；`commandRegistry.ts:462-475`；`utils/diagnostics.ts:35` | Sprint 9 音频工作室漂移期的产物（占位符还是“场景名，如 深夜听歌”）。在纯血 B 站客户端中，为少数演示插件在核心层维护一整套 SQLite 场景管理 + 命令面板条目 + 诊断计数属于典型过度设计。 | **强烈建议精简**：仅在有活跃插件（`nodes.length > 0`）时保留极简一键「全部停用 / 直通」按钮，**砍掉**场景命名保存/管理列表、命令面板场景条目与诊断页“场景数”统计（或若 Studio Lead 明确需保留多插件快照，则至少剥离出 `CommandPalette` / `diagnostics` 并改为中性“插件组合”）。 |

---

## 二、【保留但必须修正文案 / 触发门槛 / 信息架构】清单（P1 同步整改）

### REF-01. 完整数据集的本地筛选：核验通过，但需补齐触发门槛
| 组件 | 数据来源核验 | 当前门槛 | 整改动作 |
| :--- | :--- | :--- | :--- |
| `HistoryPageView.vue:27-45`（本地观看历史） | ✅ 本地 SQLite 全量记录，筛选 100% 真实 | ❌ 无门槛（0 条或 3 条历史也显示搜索框） | 增加门槛 `model.totalCount >= 10 \|\| model.keyword.length > 0`，空/少记录时隐藏搜索框。 |
| `WatchQueuePanel.vue:354` & `PlayerQueuePanel.vue:299`（分 P / 合集 / 章节） | ✅ 均由详情/播放器接口一次性返回全量列表，筛选 100% 真实 | ✅ `>= 15` 项才显示 | 保持现有 `>= 15` 门槛与逻辑，零假筛选。 |
| `FavoritesPageView.vue:72`（本地收藏夹） | ✅ 本地 SQLite 全量记录，筛选与排序 100% 真实 | ✅ `>= 12` 项才显示 | 保持现有 `>= 12` 门槛与逻辑。 |
| `CloudFavoritesView.vue:204`（B 站云端收藏夹） | ✅ 调用真实 B 站服务端 `fav.cloud.resources({ keyword })` 搜索，100% 真实 | ✅ 仅大收藏夹显示 | 保留服务端搜索；仅按 CUT-10 删除复古“加载更多”按钮。 |
| `SpacePageView.vue:252`（搜索 TA 的投稿） | ✅ 调用真实 B 站服务端 `space.videos({ mid, keyword })` 搜索，100% 真实 | ✅ 投稿 Tab 工具栏 | 保留服务端搜索。 |
| `SubtitleLyricsPanel.vue:1089`（字幕内查找） | ✅ 当前分 P 完整 CC 字幕 cues 一次性拉取，100% 真实，且默认关闭（Law 5） | ✅ 长字幕才显示 | 保留功能，但**必须**按 REF-04 彻底清除“歌词”文案。 |

### REF-02. 修复 `/ranking`（14 榜全站排行榜）在 Pad / Phone 上的孤儿页架构缺陷 + 收纳设置页 19 开关
- **现状缺陷**：
  1. `grep /ranking` 证实全应用只有 `commandRegistry.ts`（`Ctrl+K`）链接到 `/ranking`，**触屏设备（Xiaomi Pad 5 Pro / 手机）完全没有可点击入口**，14 榜页面成了孤儿页！
  2. `SettingsPageView.vue` 膨胀到 **19 个开关 + 4 组选择 + 3 个手风琴 = 26 项控件**，其中「界面精简」单组就平铺了 12 行（含 4 行重复结构的“显示 XX 入口”）。
- **整改方案**：
  1. 在 `SettingsPageView.vue`「界面精简」内用 1 个折叠手风琴 `UiAccordion("导航栏入口定制")` 统一收纳 5 个可选主导航开关（全部默认 `false`，保证默认顶栏永远只有 4 项 `首页 / 搜索 / 历史 / 收藏`）：`动态`、`排行榜`、`直播`、`消息中心`、`离线缓存`——既把「界面精简」主屏从 12 行压到清爽 7 行，又彻底解决 `/ranking` 触屏无入口问题！
  2. 同时在「界面精简」中，当 `showComments === false` 时隐藏或禁用子开关 `评论等级与属地`（`showCommentBadges`），避免父关子开的逻辑割裂。

### REF-03. 精简 `VideoInteractBar.vue` 的「更多互动操作」菜单
- **位置**：`apps/web/src/components/video/VideoInteractBar.vue:765-888`
- **现状**：展开菜单塞了 7 项（含 1 项「相似电台」+ 3 项不同粒度的复制）。
- **整改**：随 CUT-12 砍掉「开启相似电台」，并将 3 个复制项收敛为 2 项（`复制视频链接`、`复制当前进度链接`；去掉极低频的 `仅复制 BV 号`），使菜单保持干净的 5 项：`一键三连 / 加入队列 / 稍后再看 / 复制视频链接 / 复制当前进度链接`。

### REF-04. 全仓库残留音乐 / K 歌 / `MiaoMusic` 文案彻底清零（Law 6 收尾清单）
| 文件与行号 | 当前残留文案 | 修正为纯血 B 站中性文案 |
| :--- | :--- | :--- |
| `apps/web/src/components/player/LoopPanel.vue:234` | `placeholder="片段名，如 副歌（留空自动命名）"` | `placeholder="片段名，如 重点讲解（留空自动命名）"` |
| `apps/web/src/components/subtitles/SubtitleLyricsPanel.vue:676, 731, 891, 984-1012, 1030, 1041, 1064, 1083, 1098-1135` | `字幕与歌词`、`搜歌词…`、`导入本地歌词`、`导出 .lrc`、`歌词文件`、`字幕歌词列表` | `字幕`、`搜字幕…`、`导入外挂字幕 (.srt / .lrc)`、`导出字幕`、`字幕文件`、`字幕列表` |
| `apps/web/src/pages/player/hooks/useWebPlayerPage.ts:258, 1612-1686` | `album: MiaoMusic`、`歌词文件`、`外挂歌词`、`本地歌词` | `album: MiaoBili`、`字幕文件`、`外挂字幕`、`本地字幕` |
| `apps/web/src/pages/player/components/PlayerView.vue:464, 542, 1793, 1813, 1984, 1987` | `字幕与歌词`、`上一首`、`下一首` | `字幕`、`上一个`、`下一个` |
| `apps/web/src/pages/player/hooks/usePlayerShortcuts.ts:43` | `下一首 / 上一首` | `下一个 / 上一个` |
| `apps/web/src/components/media/MiniPlayerBar.vue:290, 349` | `下一首`、`播放下一首` | `下一个`、`播放下一个` |
| `apps/web/src/components/media/VideoTileContextMenu.vue:286, 473` | `下一首播放`、`已设为下一首播放` | `下一个播放`、`已设为下一个播放` |
| `apps/web/src/components/command/commandRegistry.ts:331, 369, 382` | `播放下一首`、`字幕与歌词` | `播放下一个`、`字幕` |
| `apps/web/src/pages/settings/components/SettingsPageView.vue:511-512, 525-526` | `字幕与互动歌词`、`自动连播下一首` | `视频字幕`、`自动连播`（“当前视频结束后自动播放下一个”） |
| `apps/web/src/pages/settings/hooks/useSettingsPage.ts:240, 262` & `useFavoritesPage.ts:201, 222, 230` | `MiaoMusic 备份` | `MiaoBili 备份` |
| `apps/web/src/pages/home/components/HomePageView.vue:86` | `aria-label="发现音乐与视频"` | `aria-label="发现视频"` |
| `apps/web/src/pages/search/components/SearchPageView.vue:106` | `placeholder="搜索视频、音乐或 UP 主"` | `placeholder="搜索视频或 UP 主"` |
| `apps/web/src/components/player/AudioFocusStage.vue:3, 38` | `Music2` 图标、`人声处理` | `Headphones` 图标、中性文案 `已启用音效插件`（不绑定特定插件名） |

---

## 三、逐页与逐组件全量审查矩阵（100% 覆盖核查记录）

### 1. 全部 15 个页面
| 页面 | 路径 | 审查结论 | 关键项 |
| :--- | :--- | :--- | :--- |
| 首页 | `pages/home/` | **整改** | 默认推荐流（下拉刷新+无限滚动）合格；**砍掉** `首页分类栏` 中残留的 `翻唱/演奏/现场` 与重复 `音乐榜单 (chartMode)`（CUT-09），改 `aria-label`（REF-04）。 |
| 搜索 | `pages/search/` | **微调** | 服务端视频/UP 搜索、排序/时长筛选、热榜历史默认关闭、无限滚动均扎实；仅改 placeholder 去“音乐”（REF-04）。 |
| 视频详情/播放页 | `pages/video-detail/` | **整改** | 左侧固定视频+独立滚动、富文本简介+标签、右侧 Tab 均实用；修正评论区重复标题（CUT-06）、合并假续播开关（CUT-08）、砍互动菜单相似电台（CUT-12/REF-03）。 |
| 播放器核心 | `pages/player/` | **整改** | 长按 2×、进度条缩略图、截帧、画面比例、缓冲/重连扎实；**砍掉** `[···]` 顶部重复的 `扩展与工具` 包装层（CUT-04）、清理 `上一首/下一首/字幕与歌词/MiaoMusic`（REF-04）。 |
| 观看历史 | `pages/history/` | **重大整改** | **砍掉**云端历史假本地搜索（CUT-03）；**删除** `HistoryPageView` 冗余 `<h1>观看历史</h1>`（CUT-05）；本地 SQLite 历史搜索补 `>= 10` 门槛（REF-01）。 |
| 收藏夹 & 稍后再看 | `pages/favorites/` | **整改** | 本地收藏、云端收藏（真服务端搜索）、稍后再看均为核心刚需；**砍掉**云端收藏复古“加载更多”按钮（CUT-10）与无效 `.m3u8` 导出（CUT-11），修正备份品牌文案（REF-04）。 |
| 关注动态 | `pages/following/` | **通过** | 真实全类型动态流（全部/视频/图文 + UP 筛选 + Lightbox + 点赞 + 下拉刷新 + 无限滚动 + 默认导航关闭），设计克制无假功能。 |
| UP 主空间 | `pages/space/` | **微调** | 投稿/合集/动态 3 Tab 懒加载 + 真实服务端空间搜索，高价值；去掉 `.space-nav` 静止态重复 UP 名（CUT-05）。 |
| 全站排行榜 | `pages/ranking/` | **架构修复** | 14 榜 + 下拉刷新 + 无限滚动本身扎实，但目前触屏端零入口！通过 REF-02 补齐可定制触屏入口，并承接被砍掉的 Home 音乐榜单（CUT-09）。 |
| 直播广场 & 直播间 | `pages/live/` | **通过** | 默认导航关闭、真实 HLS 1080p + WS 弹幕互动、无重复标题（`immersive` 隐藏顶栏），干净合格。 |
| 消息中心 | `pages/messages/` | **微调** | 默认导航关闭（0 轮询）、4 分类收件箱 + 下拉刷新 + 无限滚动；仅修未登录态移动端重复 `<h1>`（CUT-05）。 |
| 离线缓存 | `pages/downloads/` | **微调** | 默认导航关闭、真实断点续传 + 配额管理；隐藏移动端重复 `<h1>离线缓存</h1>`（CUT-05）。 |
| 设置 | `pages/settings/` | **重大整改** | 合并假续播开关（CUT-08）、砍掉快捷键手风琴套娃弹窗按钮（CUT-07）、折叠收纳 5 个导航入口（REF-02）、父关子灰、清理音乐残留文案（REF-04）。 |
| 登录 | `pages/login/` | **通过** | 极简扫码登录页，零冗余。 |
| 插件管理 & 详情 | `pages/plugins/`, `plugin-detail/` | **整改** | **删除**硬编码 5 个音频插件串联说明（CUT-13）；隐藏移动端重复 `<h1>插件</h1>`（CUT-05）。 |

### 2. 全部 9 个组件域
| 组件域 | 路径 | 审查结论 | 关键项 |
| :--- | :--- | :--- | :--- |
| 应用外壳 | `components/app-shell/` | **通过** | 三端顶栏/手机底栏/安全区稳健；作为移动端唯一页面标题来源（配合 CUT-05 消除页面内重复 `<h1>`）。 |
| 评论组件 | `components/comments/` | **重大整改** | 砍掉 `keywordFilter`（CUT-01）与 `upOnly`（CUT-02），增加 `hideHeading` 消重（CUT-06）；保留官方表情、置顶、`UP 觉得很赞`、时间戳/BV 跳转、复制、删除、图片 Lightbox、回复。 |
| 动态卡片 | `components/dynamic/` | **通过** | 纯白极简图文/转发/视频动态流，复用 Lightbox，无冗余。 |
| 媒体组件 | `components/media/` | **整改** | `VideoTile` 100% 纯摄影封面合格；`MiniPlayerBar` 砍掉 `· 电台` 标记（CUT-12）并改 `上一首/下一首` 文案（REF-04）；`VideoTileContextMenu` 改 `下一个播放`（REF-04）。 |
| 播放器子面板 | `components/player/` | **重大整改** | **删除** `PracticeStudioPanel.vue`（CUT-04）；`LoopPanel` 去“副歌”（REF-04）；`AudioFocusStage` 去“人声处理”与音符图标（REF-04）；`DanmakuPanel` / `SleepTimerPanel` / `MediaInfoPanel` / `PlayerQueuePanel`（含全量分P/合集/章节 `>=15` 筛）保留。 |
| 字幕面板 | `components/subtitles/` | **整改** | 真实全量 CC 字幕 + 双语 + 偏移 + 外挂字幕保留（默认关闭）；所有“歌词”字眼改为中性“字幕”（REF-04）。 |
| 视频互动与列表 | `components/video/` | **整改** | `VideoInteractBar` 砍相似电台与多余复制项（CUT-12/REF-03）；`WatchQueuePanel` 砍相似电台（CUT-12）；`RelatedVideosList` 与 `FavoritePickerDialog` 通过。 |
| 命令面板 | `components/command/` | **整改** | 删除 4 条旧 `/home?category=...` 音乐榜单命令（CUT-09），清理 `下一首/歌词` 文案（REF-04），同步 CUT-14 精简声效场景命令。 |
| 插件列表 | `components/PlayerPluginList.vue` | **整改** | 同步 CUT-14 精简/去音乐化声效场景，仅保留插件无关的一键直通与插件启停。 |

---

## 四、《MiaoBili 产品需求论证铁律（4 问准入门槛）》

> **治理红线**：自本日起，**任何新需求、新按钮、新输入框、新开关在进入技术设计与开发前，必须在 PRD 中逐条书面回答以下 4 个问题，并经 Studio Lead 逐条审核签字**。**任意一问回答含糊、证据不足或触碰红线，Studio Lead 直接一票否决打回！**

### 第 1 问：真实用户场景与触发频次是什么？（拒绝拍脑袋）
- **必须回答**：哪个真实 B 站用户在什么具体场景下会用它？一周会用几次？没有它时用户的真实痛点有多大？
- **否决标准**：回答里出现“顺手加上”“显得更完整”“隔壁音乐 App 也有”“反正接口有这个字段”——**直接打回**。
- **反重复检查**：现有页面或开关里是否已有功能覆盖了 80% 的同类需求（如“相似电台” vs “自动连播”、“首页榜单” vs `/ranking`）？如果有，必须先合并或替换，**严禁并存两套概念**。

### 第 2 问：数据完整性是否 100% 诚实？（严禁假本地过滤铁律）
- **必须回答**：该功能依赖的数据源是**全量本地/一次性接口**，还是**分页/游标接口**？如果涉及搜索、筛选、计数、排序，是否由**真实服务端参数**或**100% 完整数据集**支撑？
- **永久零容忍红线**：
  - **绝对禁止**对游标分页接口（评论、云端历史、推荐流、动态流等）的“内存已加载子集”做任何客户端搜索框或筛选按钮！
  - 接口不支持服务端筛选，就老老实实**不做这个筛选框**——绝不允许用“筛选已加载…”这种话术自欺欺人。
  - 即使是合法的本地全量筛选（如本地历史、本地收藏、全量分 P），也必须写明合理触发门槛（如 `>= 10` 或 `>= 15` 项才渲染，小列表 0 DOM）。

### 第 3 问：Core vs. Plugin 与 Law 6 纯血 B 站边界是否清晰？
- **必须回答**：该能力是 B 站通用视频/社区/浏览核心能力，还是音视频 DSP / 视觉增强 / 垂直小众扩展？
- **永久零容忍红线**：
  - 任何 DSP、音效、频谱、调音等扩展能力**必须**独立为 `.mbplugin` 插件，Core 零硬编码插件名或串联顺序（Law 1）。
  - 任何功能、文案、占位符、图标、路由、默认值**严禁**出现音乐/K 歌/唱练漂移（如 `歌单`、`歌词`、`副歌`、`上一首/下一首`、`电台`、`练唱`）（Law 6）。

### 第 4 问：三端像素成本、触屏可达性与默认关闭门槛是什么？
- **必须回答**：
  1. **三端像素账**：在桌面（`1440×900`）、平板（`1138×710` / `710×1138`）、小屏手机（`320×640` / `390×844`）上分别增加了多少像素高度、几个可见按钮、几个设置开关？有没有与 `AppShell` 顶栏或 Tab 产生重复标题？
  2. **可达性闭环**：不依赖键盘快捷键（`Ctrl+K`），Pad 与手机用户通过哪一条清晰路径到达该页面？（严禁再出现无触屏入口的孤儿页！）
  3. **默认关闭与减法优先**：非核心主路径功能是否默认 `false`（0 DOM + 0 网络请求）？本次新增 1 个控件的同时，能否顺手精简或合并掉 1 个旧冗余？
- **否决标准**：视频默认画面新增常驻悬浮按钮、出现手动 `换一换`/`加载更多` 按钮、或未算清 `320px` 布局与设置页开关膨胀账——**直接打回**。
