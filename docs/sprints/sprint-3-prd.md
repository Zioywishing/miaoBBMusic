# MiaoMusic Sprint 3 PRD — 「A · 纯白」美学重构、插件化均衡器与唱练深度体验

- **文档版本**：v2.0（已按永久产品宪章 [`docs/sprints/product-principles.md`](./product-principles.md) 修订）
- **负责角色**：Product Director (`studio-pm`)
- **最高约束**：100% 遵守 [`product-principles.md`](./product-principles.md) 两大铁律——**插件优先（EQ 与音频/可视化增强全部走 `.mbplugin`，严禁塞入 Core）** 与 **「A · 纯白」编辑级极简美学（无框细线、去徽章汤、Frame-05 纯净播放器）**。

> **宪章修订说明（v2.0）**：
> 1. 原 v1.0 中硬编码进 Core `WebPipeline` 的「频谱可视化 Canvas」**已从 Core 移除**，改由未来独立 `.mbplugin`（`plugins/visualizer`）承载；Core 内的「纯听模式（Audio Focus）」回归静谧低功耗体验（极简封面 + 当前 CC 歌词 + `player.visibility(false)` 停视频解码省电控温）。
> 2. 现有硬编码在 Core 的 10 段均衡器（`EqPanel` / `AudioEffectsChain` UI）**迁移为独立通用插件 `plugins/equalizer`（`org.miaobb.equalizer`）**，与 `plugins/separation` 一视同仁通过插件宿主加载！
> 3. 新增 **全站「A · 纯白」编辑级极简 UI 重塑** 为本迭代最高优先级 P0 交付，彻底根除框套框、徽章汤、灰槽按钮与浅色白条压视频的丑陋观感。

---

## 1. 范围划分（P0 vs P1）

| 优先级 | 模块 | 交付范围 |
| :--- | :--- | :--- |
| **P0（最高优先）** | 1. 全站「A · 纯白」极简美学重塑 | 严格对照 `ui-reference.png`（Light 纯白 / Dark 纯暗）：移除视频/UP/列表卡片外框改用留白与 `1px` 细线；消灭徽章汤改用中点纯文本；页面分段槽改为细下划线文字 Tab；搜索框改为无外框底线样式；播放器回归 Frame-05 纯净底栏且浅色模式 `DanmakuComposer` 改用深色半透明胶囊；优化浅色未勾选 `m-checkbox` 对比度与手机详情页单行标签。 |
| **P0（架构必做）** | 2. EQ 全面插件化（`plugins/equalizer`） | 将 10 段均衡器与音效预设从主应用 Core 剥离，构建为真实通用插件 `plugins/equalizer`（`org.miaobb.equalizer`，遵循 `plugin-contracts` / `plugin-sdk`），移除 Core 播放器底栏独立 EQ 图标，统一经由插件列表 `[ ··· ]` 启停与调节。 |
| **P0（必须交付）** | 3. B 站 CC 字幕 / 交互歌词练唱面板 | 拉取 `/x/player/wbi/v2` 官方与 AI 字幕轨道；多轨切换（中文/AI 中文/英文/关闭）；视频底栏智能避让字幕条（距控件 `>= 12px`）；Watch Page 与播放器侧栏共用无边框细线交互歌词面板（自动滚动高亮、手动滚动 4s 防抢、点句跳转、任意句一键「循环此句」自动设 `[fromMs-200, toMs+200]` A-B 循环）。 |
| **P0（必须交付）** | 4. 低功耗静谧纯听模式（Eco Audio Focus） | 纯粹 Core 省电听歌态：复用 `player.visibility(false)` 暂停视频帧解码（小米 Pad 5 Pro 显著降热省电），展示极简微暗封面 + 歌名/作者 + 居中当前 CC 歌词句（无 Core 频谱 Canvas 膨胀）；保持音频与已启用插件（`org.miaobb.separation` / `org.miaobb.equalizer`）0ms 断流运行；退出调用 `player.visibility(true)` 无缝恢复画面。 |
| **P0（必须交付）** | 5. 定时关闭（Sleep Timer） | 播放器 `[ ··· ]` 侧栏与 `MiniPlayerBar` 双入口；`关闭 / 15m / 30m / 45m / 60m / 播完当前视频停止`；全局倒计时显示；最后 5 秒线性音量渐弱后暂停并自动还原原始 `savedVolume`。 |
| **P0（必须交付）** | 6. 分视频练唱 A-B 片段书签 | 持久化存储于 SQLite `app_state`（离线与未登录可用）；内置于 `LoopPanel`；命名保存当前 A-B 区间（空名自动生成 `片段 MM:SS–MM:SS`）、升序展示、一键激活跳转循环、删除，跨重启 100% 恢复。 |
| **P1（弹性交付）** | 7. 全局键盘命令面板（`Ctrl/Cmd + K`） | 桌面与外接键盘平板极简无框感 `ModalDialog`：秒切路由、直搜视频/UP、切换主题、快捷控播/弹幕/字幕/定时关闭/纯听模式与打开插件面板。 |

---

## 2. 核心功能与美学验收标准（Hard Gates）

### 2.1 「A · 纯白」美学与插件化门禁（一票否决）
- [ ] **AC-UI-1（无框细线 & 去徽章汤）**：Desktop (`1440×900`)、小米 Pad 5 Pro (`1138×710` & `710×1138`)、Phone (`390×844`) 浅/深双主题下，首页、搜索、收藏、历史、观看页、设置页彻底移除框套框卡片边框与多余灰底胶囊，以充沛留白 + `1px` 细线 + 细下划线 Tab 呈现（对齐 `ui-reference.png`）。
- [ ] **AC-UI-2（Frame-05 纯净播放器）**：播放器默认底栏回归精简静谧；浅色模式下内嵌 `DanmakuComposer` 始终为深色半透明胶囊（绝不出现纯白块盖视频）；手机详情页分段标签单行清晰不折行。
- [ ] **AC-PLG-1（EQ 插件化）**：Core 内零硬编码 EQ 面板与底栏按钮；`plugins/equalizer`（`org.miaobb.equalizer`）作为真实 `.mbplugin` 在插件管理页与播放器 `[ ··· ]` 面板完整工作，可与 `plugins/separation` 协同生效。

### 2.2 唱练核心功能门禁
- [ ] **AC-SUB-1 ~ 4（CC 字幕与歌词练唱）**：真实拉取 `/x/player/wbi/v2` 轨道并切换；字幕距控制栏始终 `>= 12px`；交互歌词面板支持自动滚动高亮、手动 4s 防抢与 `回到当前句`、点句跳转、一键「循环此句」（`[fromMs-200ms, toMs+200ms]`，再点清除）。
- [ ] **AC-ECO-1 ~ 3（静谧纯听模式）**：切换纯听往返 **0ms 音频断流**；纯听态 `player.visibility(false)` 生效（0 新增解码视频帧），极简封面 + 居中当前歌词流畅呈现，已启用 `.mbplugin` 插件持续生效。
- [ ] **AC-SLP-1 ~ 4（定时关闭）**：播放器侧栏与 `MiniPlayerBar` 双入口，6 项预设全局倒计时；最后 5 秒线性淡出暂停并 **100% 还原原音量**；`播完当前视频停止` 阻断 Auto-Next；取消或关闭会话 0 定时器泄漏。
- [ ] **AC-BMK-1 ~ 4（练唱书签）**：SQLite `app_state` 按 `(videoId, partId)` 持久化，支持保存、激活循环、删除，重启后 100% 还原，离线与未登录全可用。
- [ ] **AC-CMD-1 ~ 2（P1 命令面板）**：`Ctrl/Cmd + K` 全局呼出，隔离播放器快捷键，`Esc` 归还焦点。

### 2.3 性能与工程卫生硬门槛
- `0ms` 音频断流、`rAF p99 <= 24ms`（字幕+弹幕同开）、`0` 残留 `rAF`/定时器、`0px` 横向溢出（`320px–1440px`）、`0` 非 `border-box`（`check:ui-rules` 通过）、`0` Console / Unhandled Rejection / Android `logcat` 报错。

---

## 3. 未来独立插件规划（Plugin Roadmap）
- **`plugins/visualizer`（`org.miaobb.visualizer`）**：基于 `plugin-sdk` 通用只读音频分析帧接口构建的极简黑白灰音频频谱/波形可视化插件（零侵入 Core）。
- **更多 `.mbplugin`**：响度均衡、室内混响、卡拉 OK 实时监听等全部遵循第一铁律独立交付。
