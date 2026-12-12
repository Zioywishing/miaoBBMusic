# MiaoMusic Sprint 2 UXO 多端验收与对抗复测签核报告

- **审计角色**：Chief Experience Officer（用户体验官 / `studio-uxo`）
- **被测分支与产物**：`sprint/2-miniplayer-cloud-search` → `apps/web/dist`（含 `[S2-UXO-1]` 断点热修、磨砂暗色内嵌弹幕胶囊与全屏离屏复位守卫；真实 Headless Chromium + H.264/AAC MP4 媒体流）
- **实测设备矩阵（9 视口 + 双主题 + 触控仿真）**：
  - Desktop / Laptop：`1440×900`、`1366×800`、`1320×800`、`1280×800`、`1260×800`、`1240×800`（含 `#/video/video-1?part=video-1-p2` 满载 `canPrev && canNext` 态）
  - 小米 Pad 5 Pro：横屏 `1138×710`（`hasTouch: true`）& 竖屏 `710×1138`（`hasTouch: true`）
  - 手机：`390×844`、`360×800`、极限窄屏 `320×640`（`hasTouch: true`）

---

## 最终裁决：**UX APPROVED（全项通过，准予进入真机交付 / 发布）**

> **结论说明**：针对首轮验收检出的唯一阻断项 **`[S2-UXO-1]`**，热修后已对 **`1260 / 1280 / 1320 / 1366 / 1440 / 1138 / 710 / 390 / 320`** 全部 9 组视口在满载分 P（`canPrev && canNext`）态下执行真实点击与测量复验：
> - **9/9 视口 `.control-row` 严格 `0px` 溢出**（`clipped = []`），全屏与设置/插件按钮 100% 实点可开可退；
> - **内嵌弹幕输入条 `.danmaku-composer.is-inline`** 呈现极简暗色磨砂胶囊（`rgba(16, 16, 16, 0.74)` + `blur(8px)` + `rgba(255, 255, 255, 0.22)` 细描边，`width = 384px`, `overflowPx = 0px`）；
> - **全部 5 项基线 P0 回归、全部 Sprint 2 四大核心功能、63/63 页面零横向溢出、零非 `border-box`、零 Console/Page 错误与 60fps 连续滚动 (`rAF p99 = 16.8ms`) 全部通过**。

---

## 1. `[S2-UXO-1]` 热修复测证据（`#/video/video-1?part=video-1-p2`，实点全屏与设置侧栏）

| 视口 | `playerW` | `.control-row` (`scroll / client / ov`) | 可见控件数 | Hub / 插件 | 裁切项 | 全屏实点进出 | 磨砂内嵌弹幕胶囊 | `nonBB` / `docOv` / 报错 | 状态 |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| **`1260×800`** | `766px` | `742 / 742 / 0px` | `8` | `Hub✓ / 插✓` | `0`（原 `+74px`） | `进✓ 退✓` | `384px · 0px ov · blur(8px)` | `0 / 0 / 0` | **PASS** |
| **`1280×800`** | `786px` | `762 / 762 / 0px` | `8` | `Hub✓ / 插✓` | `0`（原 `+54px`） | `进✓ 退✓` | `384px · 0px ov · blur(8px)` | `0 / 0 / 0` | **PASS** |
| **`1320×800`** | `826px` | `802 / 802 / 0px` | `8` | `Hub✓ / 插✓` | `0`（原 `+14px`） | `进✓ 退✓` | `384px · 0px ov · blur(8px)` | `0 / 0 / 0` | **PASS** |
| **`1366×800`** | `864px` | `824 / 824 / 0px` | `15` (`prev/next✓`) | `直出 / 插✓` | `0` | `进✓ 退✓` | `384px · 0px ov · blur(8px)` | `0 / 0 / 0` | **PASS** |
| **`1440×900`** | `864px` | `824 / 824 / 0px` | `15` (`prev/next✓`) | `直出 / 插✓` | `0` | `进✓ 退✓` | `384px · 0px ov · blur(8px)` | `0 / 0 / 0` | **PASS** |
| **`1138×710`** | `644px` | `620 / 620 / 0px` | `8` | `Hub✓ / 插✓` | `0` | `进✓ 退✓` | 面板内输入区（`<680px`） | `0 / 0 / 0` | **PASS** |
| **`710×1138`** | `670px` | `646 / 646 / 0px` | `8` | `Hub✓ / 插✓` | `0` | `进✓ 退✓` | 面板内输入区（`<680px`） | `0 / 0 / 0` | **PASS** |
| **`390×844`** | `350px` | `334 / 334 / 0px` | `6` | `Hub✓ / 插✓` | `0` | `进✓ 退✓` | 面板内输入区 | `0 / 0 / 0` | **PASS** |
| **`320×640`** | `280px` | `264 / 264 / 0px` | `6` | `Hub✓ / 插✓` | `0` | `进✓ 退✓` | 面板内输入区 | `0 / 0 / 0` | **PASS** |

---

## 2. 基线 5 项 P0 回归 + P1/P2 验收总表

| 基线编号 | 验收项 | 实测量化证据 | 状态 |
| :--- | :--- | :--- | :---: |
| **[P0-1]** | 手机 `390 / 360 / 320` 控制栏零溢出 & 全屏/设置可达 | `390/360/320` 全部 `rowOv = 0px, clipped = 0, fsReachable = true, sidebarOpened = true` | **PASS** |
| **[P0-2]** | 小米 Pad `1138×710` / `710×1138` 统一设置 Hub 全功能可达 | 音量滑杆 (`volSlider=true`) + 8 项入口全可达；「弹幕设置与发送」可见面板与输入区且支持返回 Hub | **PASS** |
| **[P0-3]** | 历史/收藏页删除键在触控平板可见、`>=40×40px` 且暗色安全 | `hasTouch: true` 下 `opacity = 0.78`, `40×40px`；深色主题 `bg = rgba(22, 22, 22, 0.88)`, `color = #ededed` | **PASS** |
| **[P0-4]** | 时间轴 `seekPhase` 防冻结（拖动打断 & 外部跳转覆盖） | `pointerup` 清理与外部跳转覆盖均实时同步真实进度（`frozenAt18s = false`） | **PASS** |
| **[P0-5]** | 顶栏 `▷ 返回播放` 在活跃播放页与迷你播放器态去重 | 全部视口实测 `topbarReturnPlayHidden = true`（`visibility: hidden`） | **PASS** |
| **[P1-2]** | 侧栏打开不锁死播控 & `LoopPanel` 内 `A/B/X/Space` 快捷键可用 | `loopSetViaKeyboardWhileSidebarOpen = true`, `controlsWorkedWhileSidebarOpen = true`, `sidebarStillOpenAfterPlayPause = true` | **PASS** |
| **[P1-3]** | 消除内嵌双重返回键 & Pad 横屏紧凑顶栏 | 全部视口 `innerBackVisibleEmbedded = false`；`1138×710` `topbarH = 56px` | **PASS** |
| **[P1-5]** | 高频触控热区补齐 `>= 40px` | 顶栏导航/图标、进度条、搜索历史芯片与 `×`、历史/收藏删除键全部 `>= 40px` | **PASS** |

---

## 3. Sprint 2 四大核心功能与性能门禁实测

- **全局常驻迷你播放器（`1440 / 1138 / 390` 三端实测）**：
  - 跨页往返 **`0` 次 `media.resolve` 重解析**、**`0ms` 音频断流**、EQ & A-B 循环完整保持；
  - 归位 `.media-entry` 偏移 **`0.000px`**（门禁 `< 0.1px`）；
  - 底栏安全避让 **`38–70px`**（门禁 `>= 8px`）；点击关闭 `activeSources = 0`。
- **实时弹幕发送（宽屏内嵌 + 窄屏面板）**：
  - 聚焦键入 `Space / f / a` 完全隔离快捷键，聚焦 `2.7s` 锁定控件不隐藏；
  - 发送后调用 `danmaku.send`、自身弹幕高光绘制上屏、存量弹幕完整保留（`共 40 条弹幕 → 共 41 条弹幕`）。
- **B 站云端收藏夹 & 双源收藏弹窗**：本地/云端双源切换 0 溢出；播放页双源弹窗多选提交正常触发 `cloudFavorites.deal`。
- **高级搜索筛选 & UP 主搜索**：反向延迟 `[360→15ms]` 乱序锤击 **0 过期回写**；UP 关注按钮防冒泡不误跳转，点击卡片直达 `/space/:mid`。
- **性能与内存（`1138×710`）**：
  - 首页纯连续滚动 **`rAF p99 = 16.8ms`**（`0/49` 帧 `>24ms`）；
  - 播放+弹幕+评论滚动 **`rAF p99 = 16.8ms`**（`max = 16.8ms`）；
  - 迷你播放器激活态 20 次跨页导航 **`0` 次重解析**、`overlays = 0`、`domNodeDelta = +9`、强制 GC 堆 `+1.16 MB` (`6.93 → 8.09 MB`)；
  - 63/63 页面状态 **`0px` 横向溢出**、**`0` 非 `border-box`**、**`0` Console/Page 报错**。

---

## 4. 留存 Sprint 3 优化备忘（非阻断）
1. `packages/ui/src/elements.js:127` `Segmented.update()` 改为原地 diff 更新已有 `<button class="ui-segment">`，避免 `replaceChildren()` 造成的分类切换单帧 `33.3ms` 微抖动及无限加载时瞬时 detach。
2. 沿用基线报告 Sprint 3 规划：统一「练唱工作室」多 Tab 抽屉（整合人声伴奏分离、EQ、A-B 循环、升降调）+ 常驻 A-B 区间小胶囊 + `commentsStore.byVideo` LRU 淘汰 + 辅助页层级打磨。
