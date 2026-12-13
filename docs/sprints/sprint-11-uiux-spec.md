# MiaoMusic Sprint 11 全端 UI/UX 设计规格书（Draft · 纯血 B 站观影与社区核心体验）

- **文档状态**：Pre-Planning Draft（待 `sprint/11-...` 切出后归档至 `docs/sprints/sprint-11-uiux-spec.md`）
- **负责角色**：Lead UI/UX Designer (`studio-uiux-designer`)
- **上游依据**：
  - `scratch/sprint-11-prd-draft.md`（Sprint 11 纯血 B 站 PRD）
  - `docs/sprints/product-principles.md`（v2.1 永久产品设计宪章 · **六大铁律，含 Law 6 纯血通用 B 站客户端定位**）
  - `docs/v2/ui-reference.png`（「A · 纯白」Frame `01–08` + `#141414` Dark Mirror）
  - `docs/ui-guidelines.md` & `packages/ui/src/tokens.css`
- **覆盖矩阵**：Desktop（`1440×900` / `1280×800`）· Xiaomi Pad 5 Pro（`1138×710` 横屏 / `710×1138` 竖屏）· Phone（`390×844` / `360×800` / `320×640`）× Light（`#ffffff`）& Dark（`#141414`）

---

## 0. 六大铁律合规总览（Charter Laws 1–6 Alignment）

Sprint 11 聚焦 B 站用户每日使用频率最高的 4 项原生观影与社区能力：**长按 `2.0×` 快进**、**官方 `videoshot` 进度条画面预览**、**展开简介内的 `# 视频标签` 直搜**，以及**完整评论区（代理表情 + `UP 觉得很赞` / `置顶` + 楼中楼 `@回复`）**。

| 宪章铁律 | Sprint 11 UI/UX 硬性落实 |
| :--- | :--- |
| **Law 1 · 插件优先** | 本期 100% 属于 B 站原生观影与社区主干能力，`0` Core DSP、`0` 新增音频插件。 |
| **Law 2 · A · 纯白 & Dark Mirror** | `▸▸ 2.0× 快进中` 为哑光深色极简胶囊；`videoshot` 为克制暗底单框并合一时间/章节字幕；`# 标签` 为无边框纯文字链接；`UP 觉得很赞` 与 `置顶` 为单色编辑级微标——**0 彩色大胶囊、0 框套框、0 `backdrop-filter`**。 |
| **Law 3 · 三端一等公民** | Desktop（鼠标长按 + `→` 长按 + 悬停预览）、Pad（触屏长按 + 跟手拖动预览）、Phone（`320×640` 安全不裁切 `128×72` 缩略图与零溢出楼中楼回复框），触控热区 Pad `>= 40px`、Phone `>= 44px`。 |
| **Law 4 · 激进做减法** | 视频画布、首页、顶栏、主互动栏 **`0` 新增常驻按钮**；`简介` 折叠态 **`0` 标签 DOM**；未触碰进度条 **`0` 次 `videoshot` 请求**。 |
| **Law 5 · 选择权与默认关闭** | 严格尊重所有既有默认关闭开关（如 `showVideoChapters` 开启时才在缩略图下方拼接章节名；关闭时仅展示简洁时间）。 |
| **Law 6 · 纯血通用 B 站定位** | 全规格、文案、组件命名 100% 保持中性通用 B 站客户端语义，**零非通用垂直场景术语**。 |
| **工程红线** | **0** 非 `packages/ui/src/styles.css` 的 `box-sizing`；**0** `v-html`；显式 `:active` 按压反馈；完整 `prefers-reduced-motion: reduce` 降级；`.media-entry` `< 0.1px` 稳定；`rAF p99 <= 20ms`。 |

---

## 1. 模块一：长按画面 `2.0×` 倍速快进（`PlayerView.vue` + Desktop `→` 长按）

### 1.1 视觉呈现规范（`.fast-forward-pill`）

```text
┌──────────────────────────────────────────────────────────┐
│                   ┌──────────────────┐                   │
│                   │  ▸▸ 2.0× 快进中   │                   │
│                   └──────────────────┘                   │
│                                                          │
│                       （纯净视频画面）                      │
│                  （快进期间自动隐去冗余覆盖层）              │
└──────────────────────────────────────────────────────────┘
```

- **位置与防碰撞策略（关键！）**：
  - 居中固定于 `.player-stage` 顶部：`position: absolute; top: max(0.85rem, env(safe-area-inset-top)); left: 50%; transform: translateX(-50%); z-index: 5; pointer-events: none;`。
  - **零碰撞保障**：当 `fastForwardActive === true` 时：
    1. 不触发 `reveal()`（若原本控制栏隐藏，保持完全沉浸不弹出底栏/顶栏）；
    2. 临时柔隐 `.overlay-top` 与 `.hud-toast`（仅隐藏视觉不销毁 DOM），彻底杜绝在 `320×180px` 手机小窗或桌面端出现与标题、A-B 提示、定时提示、PiP 按钮撞车的可能！
    3. 松手瞬间恢复原状，整个过程丝滑静谧。
- **材质与排版（Light & Dark 统一暗色视频锚定，零 `backdrop-filter`）**：
  ```css
  .fast-forward-pill {
    position: absolute;
    top: max(0.85rem, env(safe-area-inset-top));
    left: 50%;
    z-index: 5;
    transform: translateX(-50%);
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    max-width: calc(100% - 1.5rem);
    padding: 0.32rem 0.78rem;
    border: 1px solid rgba(255, 255, 255, 0.16);
    border-radius: 0.25rem;
    background: rgba(14, 14, 14, 0.84);
    color: #ffffff;
    font-size: 0.78rem;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    line-height: 1.35;
    white-space: nowrap;
    pointer-events: none;
  }

  .fast-forward-chevrons {
    display: inline-flex;
    letter-spacing: -0.08em;
    opacity: 0.92;
  }

  @media (prefers-reduced-motion: no-preference) {
    .fast-forward-chevrons {
      animation: ff-pulse 1.1s ease-in-out infinite;
    }
  }

  @keyframes ff-pulse {
    0%, 100% { opacity: 0.48; }
    50% { opacity: 1; }
  }

  @media (max-width: 480px) {
    .fast-forward-pill {
      top: max(0.55rem, env(safe-area-inset-top));
      padding: 0.26rem 0.64rem;
      font-size: 0.73rem;
    }
  }
  ```
  - **纯 GPU 合成动效**：外层采用既有 `<Transition name="fade">`（`opacity` 遵循 `var(--motion-duration)`，减弱动效自动归 `0s`）；双箭头 `▸▸` 仅做 `opacity` 呼吸脉冲（`prefers-reduced-motion: reduce` 时完全静态常亮），零重排、零重绘。

### 1.2 三端手势状态机与防冲突 UX 规范
1. **触控与鼠标隔离**：
   - 在视频画布 `.stage-surface` 声明 `user-select: none; -webkit-user-select: none; -webkit-touch-callout: none;` 并在长按期间拦截 `contextmenu`（仅在触控或长按激活时 `preventDefault()`），彻底防止 Android WebView / 小米 Pad 5 Pro 弹出系统复制菜单或右键框。
   - **严禁误触范围**：控制栏 `.overlay-controls`、顶栏 `.overlay-top`、字幕层、暂停中央播放按钮均继续保留 `@pointerdown.stop`；小窗置顶模式（`desktopMini === true`）与侧边工具抽屉打开态（`sidebar !== null`）不触发长按快进。
2. **精准触发与释放**：
   - 仅当 `playing && !playbackError && !sidebar && !desktopMini`、单指（`activePointers.size === 1`）或鼠标左键（`event.button === 0`）按下时启动 `350ms` 定时器，记录起点 `(clientX, clientY)`。
   - 若 `350ms` 内移动距离 `hypot(dx, dy) > 12px` 或第二指落下 → 立即取消定时器，零影响滚动与双击。
   - 满 `350ms` 激活：保存 `savedRate = props.rate`，当 `savedRate < 2` 时发 `emit('rate', 2)`；置 `fastForwardActive = true` 与 `suppressNextClick = true`；可选静默微震反馈（`try { navigator.vibrate?.(10) } catch {}`）。
   - 任意退出信号（`pointerup`、`pointercancel`、`lostpointercapture`、`window blur`、`document visibilitychange`、`onBeforeUnmount`）触发时，瞬间清零状态并无损还原 `savedRate`，拦截抬起后 `250ms` 内的幽灵 `click` / `dblclick`（绝不误暂停、绝不误切全屏）。
3. **Desktop P1 键盘长按 `→` 统一体验（`usePlayerShortcuts.ts`）**：
   - 非输入框焦点下按下 `ArrowRight`（忽略 `event.repeat`）：启动 `350ms` 定时器；
   - 若 `< 350ms` 松开 → 执行常规 `+5s` 快进；
   - 若 `>= 350ms` 仍按住 → 进入同一 `fastForwardActive = true` 状态并呈现完全一致的 `▸▸ 2.0× 快进中` 胶囊，松开 `keyup` 或失焦立即还原原倍速（彻底消除 B 站老式网页「先跳 5 秒再倍速」的顿挫感）。
4. **读屏无障碍**：胶囊带 `role="status" aria-live="polite"`，进入态宣告 `"已切换至 2 倍速快进"`，避免反复播报。

---

## 2. 模块二：官方 B 站 `videoshot` 进度条雪碧图画面预览（`PlayerView.vue`）

### 2.1 单一统一浮层架构（合一替代 `.timeline-chapter-preview`，严禁叠两层框！）

将现有 `.timeline-chapter-preview` 升级为唯一的 **`.timeline-scrub-preview`**，根据雪碧图就绪状态平滑呈现两种形态：

#### 形态 A：有 `videoshot` 且当前雪碧图页已解码完成（画面 + 时间/章节合一）

```text
           ┌──────────────────────────┐
           │                          │  Desktop/Pad: 160 × 90 px
           │      [雪碧图精准帧画面]     │  Phone <=600: 128 × 72 px
           │                          │  border-radius: .25rem
           └──────────────────────────┘
                 03:45 · 副歌 · 乐队合奏    ← 开启章节且命中时单行柔和拼接；
                                              否则仅居中显示等宽 `03:45`
                        ▼ (隐形对齐指针)
  ──────────────────────●──────────────────────   .timeline-track
```

#### 形态 B：无 `videoshot` / 首次拉取中 / 图片加载失败（静默回落纯文字时间胶囊）

```text
                ┌─────────────────────┐
                │  03:45 · 副歌 · 乐队  │   (无章节时仅显示 `03:45`)
                └─────────────────────┘
  ──────────────────────●──────────────────────   .timeline-track
```

> **零闪烁原则**：首次悬停/拖动触发懒加载 `video.videoshot` 并用 `new Image()` 后台预解码对应 `sheetUrl`。解码完成前先呈现简洁的形态 B 纯时间浮标，解码就绪后再展示形态 A 缩略图——**绝不展示灰白空框或破图裂标**！

### 2.2 全端尺寸、垂直安全高度与水平钳位数学验证

| 视口形态 | 视频舞台最小高度 | 缩略图尺寸 (`W × H`) | 预览容器总高（含时间行 + 间距） | 进度条上方可用净高 | 边界防裁切结论 |
| :--- | :---: | :---: | :---: | :---: | :--- |
| **Desktop (`1440 / 1280`)** | `>= 420px` | **`160 × 90px`** | `90 + 4 + 22 + 8 = 124px` | `>= 340px` | 充裕，零裁切 |
| **Pad (`1138×710` / `710×1138`)** | `>= 340px` | **`160 × 90px`** | `124px` | `>= 260px` | 充裕，零裁切 |
| **Phone (`390×844` / `360×800`)** | `202–219px` | **`128 × 72px`** | `72 + 2 + 18 + 4 = 96px` | `130–147px` | 充裕，零裁切 |
| **Phone 极限 (`320×640`)** | **`180px` (`16:9`)** | **`128 × 72px`** | **`96px`**（底部间距收紧至 `4px`） | **`108px`** | **`96px <= 108px`，顶部 `12px` 留白，零裁切！** |

#### 水平钳位精确公式（`00:00` 与末尾 `0px` 越界）
- `.timeline` 位于 `.overlay-controls` 内部，其左右已拥有安全内边距（Desktop/Pad `20px`、Phone `12px`）。
- 设 `trackWidth = timelineRef.value.clientWidth`，`boxWidth = hasThumb ? (isCompact ? 128 : 160) : textBoxWidth`（文本模式下按 `min(textWidth, trackWidth)` 估算或测量）：
  ```ts
  const rawCenter = ratio * trackWidth
  const clampedLeft = Math.max(0, Math.min(trackWidth - boxWidth, rawCenter - boxWidth / 2))
  ```
- **在 `320px` 极限手机实算**：
  - `trackWidth = 320 - 24 = 296px`，`boxWidth = 128px`。
  - 拖至 `00:00`（`ratio = 0`）：`clampedLeft = 0px` → 距舞台左边缘 `12px`（`>= 8px` 达标！）。
  - 拖至末尾（`ratio = 1`）：`clampedLeft = 168px` → 距舞台右边缘 `12px`（`>= 8px` 达标！）。
  - 文本字幕行（`03:45 · 超长章节名称…`）限制 `max-width: var(--scrub-caption-max-w)`（有缩略图时与缩略图对齐，Desktop 可微宽至 `13.5rem` 并居中于缩略图但同样以舞台为界；更稳妥简洁：**直接约束在缩略图同宽 `160px` / `128px` 内单行省略 `text-overflow: ellipsis`**，在左右边界天然与缩略图严丝合缝、绝不超出舞台！无缩略图时则沿用 `max-width: min(14rem, 72%)`）。

#### 雪碧图非标准尺寸自适应裁剪 CSS（兼容竖屏/超宽屏 `img_x_size × img_y_size`）
```css
.timeline-scrub-preview {
  position: absolute;
  bottom: calc(100% + 0.45rem);
  z-index: 5;
  display: grid;
  justify-items: center;
  gap: 0.25rem;
  pointer-events: none;
}

.scrub-thumb-frame {
  width: 160px;
  height: 90px;
  overflow: hidden;
  border: 1px solid rgba(255, 255, 255, 0.18);
  border-radius: 0.25rem;
  background: #0e0e0e;
  box-shadow: 0 4px 16px rgba(0, 0, 0, 0.45);
}

.scrub-thumb-sprite {
  display: block;
  width: 100%;
  height: 100%;
  background-repeat: no-repeat;
  /* background-image / background-size / background-position 由计算属性驱动，
     background-size 按 (imgXLen * 100%) (imgYLen * 100%) 百分比自适应任意原图分辨率！ */
}

.scrub-caption {
  max-width: 160px;
  padding: 0.16rem 0.45rem;
  border: 1px solid rgba(255, 255, 255, 0.14);
  border-radius: 0.25rem;
  background: rgba(14, 14, 14, 0.88);
  color: #f5f5f5;
  font-size: 0.72rem;
  font-variant-numeric: tabular-nums;
  line-height: 1.35;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.timeline-scrub-preview.is-text-only .scrub-caption {
  max-width: min(14rem, 72vw);
  padding: 0.2rem 0.55rem;
  font-size: 0.74rem;
}

@media (max-width: 600px) {
  .timeline-scrub-preview {
    bottom: calc(100% + 0.25rem);
    gap: 0.15rem;
  }

  .scrub-thumb-frame {
    width: 128px;
    height: 72px;
  }

  .scrub-caption {
    max-width: 128px;
    padding: 0.1rem 0.35rem;
    font-size: 0.68rem;
    line-height: 1.3;
  }
}
```
> **神来之笔**：用百分比 `background-size: calc(imgXLen * 100%) calc(imgYLen * 100%)` 与百分比 `background-position`（或精确按缩放后容器像素 `W × imgXLen` × `H × imgYLen`、`-col * W` `-row * H`）映射雪碧图！推荐精确缩放像素公式：`bgSize = "${imgXLen * cardW}px ${imgYLen * cardH}px"`, `bgPos = "-${col * cardW}px -${row * cardH}px"`——无论原图是 `160×90`、`128×72` 还是其他比例，均 **100% 像素级精准对齐且完全免去 `transform: scale()` 的亚像素模糊**！

### 2.3 交互与 60fps 性能守则
- **严格懒加载**：视频起播不调用 `video.videoshot`；仅在用户首次 `pointerenter`/`pointermove`（Desktop 鼠标）或 `pointerdown`（触屏拖动）`.timeline` 时发起 1 次请求并按 `(videoId, partId)` 缓存在内存。
- **60fps 零抖动**：拖动/悬停事件经单帧 `requestAnimationFrame` 合批更新预览帧坐标；不触发整组件重排，确保 `rAF p99 <= 20ms`。
- **小窗置顶隐藏**：`desktopMini === true` 时不渲染雪碧图预览，保持 `420×276` 小窗纯净。

---

## 3. 模块三：展开「简介」内的无框视频标签（`VideoDetailView.vue`）

### 3.1 零首屏噪点与展开排版

```text
默认折叠态（观看页 0 新增元素）：
简介                                                       +
────────────────────────────────────────────────────────────

用户点击展开后：
简介                                                       −

00:00 晴天（不插电）
04:29 七里香 · 原版见 BV1xx411c7mD

────────────────────────────────────────────────────────────
# 音乐现场   # 吉他指弹   # 不插电   # 4K 60帧   # 翻唱
```

- **严格折叠隐匿（Law 4）**：`视频标签` 仅作为 `<UiAccordion class="description" label="简介">` 内部子节点渲染；未展开时 **`0` DOM / `0` 视觉占用**（并建议在首次展开 `简介` 时按需拉取 `video.tags` 或静默缓存）。
- **无简介但有标签的边界**：若 `detail.description` 为空但存在视频标签，仍允许展开 `简介` 展示标签区（正文空则不渲染多余顶部分隔线）；若两者皆空或接口失败，静默不展示标签区，不报任何错误文案。
- **单色无框 `# 标签` 样式（严禁厚灰胶囊汤！）**：
  ```css
  .video-tags {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.15rem 0.9rem;
    margin-top: 0.85rem;
    padding-top: 0.55rem;
    border-top: 1px solid var(--line);
    min-width: 0;
  }

  .video-tags.is-solo {
    margin-top: 0.4rem;
    padding-top: 0;
    border-top: 0;
  }

  .video-tag-link {
    display: inline-flex;
    align-items: center;
    gap: 0.15rem;
    max-width: 100%;
    min-height: 2.5rem;
    padding: 0.25rem 0.15rem;
    border: 0;
    border-radius: 0.18rem;
    background: transparent;
    color: var(--muted);
    font: inherit;
    font-size: 0.78rem;
    font-weight: 450;
    line-height: 1.4;
    text-align: left;
    cursor: pointer;
    transition: color var(--motion-duration) var(--motion-easing),
                background var(--motion-duration) var(--motion-easing),
                opacity var(--motion-duration) var(--motion-easing);
  }

  .video-tag-hash {
    opacity: 0.65;
    flex-shrink: 0;
  }

  .video-tag-text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .video-tag-link:hover {
    color: var(--ink);
    background: transparent;
  }

  .video-tag-link:hover .video-tag-text {
    text-decoration: underline;
    text-decoration-color: var(--ink);
    text-underline-offset: 0.22em;
  }

  .video-tag-link:active {
    background: var(--soft);
    color: var(--ink);
    opacity: 0.76;
  }

  .video-tag-link:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }

  @media (max-width: 600px) {
    .video-tags {
      gap: 0.1rem 0.75rem;
    }

    .video-tag-link {
      min-height: 2.75rem;
      padding: 0.3rem 0.2rem;
    }
  }
  ```
- **交互与防溢出**：
  - 上限渲染最多 `12` 个去重非空标签（桌面端与移动端 `简介` 共享同一片段）。
  - 点击调用 `router.push({ path: '/search', query: { q: tag.tagName } })`，无缝复用搜索页自动检索流。
  - 每个标签带 `aria-label="搜索标签 ${tag.tagName}"`（`#` 带 `aria-hidden="true"` 避免读屏器朗读 `"井号"`）。
  - 单条超长标签经 `max-width: 100%; overflow: hidden; text-overflow: ellipsis` 安全截断，确保 `320×640` 视口 **`0px` 横向溢出**。

---

## 4. 模块四：完整 B 站评论区闭环（`CommentItem.vue` & `CommentSection.vue`）

### 4.1 视觉信息层级总览（Light `#ffffff` & Dark `#141414` 通用）

```text
  (头像)  深夜拾音师   UP   置顶
          这段现场收音太干净了 [表情图] 建议直接跳 02:18
          ♥ UP 觉得很赞                              ← 极简单色低饱和，零粉红彩标！
          2小时前    👍 128    💬 回复    复制

          │  (小头像) 吉他手小王
          │          回复 @深夜拾音师 : 同感，箱琴瞬态非常舒服 [doge]
          │          1小时前   👍 14   💬 回复   复制
          │
          │          回复 @吉他手小王                ← 楼中楼定向上下文提示
          │          输入你的回复…
          │          ────────────────────────────────
          │                                 取消  [发送回复]
```

### 4.2 三项精细打磨规格

#### A. B 站官方表情图代理与破图无缝回退
- **排版尺寸**：
  ```css
  .seg-emote {
    display: inline-block;
    width: auto;
    height: 1.25em;
    max-width: 3.5rem;
    max-height: 2.25rem;
    object-fit: contain;
    vertical-align: -0.22em;
    margin: 0 0.1em;
  }

  .seg-emote-fallback {
    color: var(--muted);
    font-size: 0.92em;
  }
  ```
  - 较原固定 `1.25em × 1.25em` 改为 `width: auto; height: 1.25em; max-width: 3.5rem; max-height: 2.25rem;`，既保持正方表情（如 `[doge]`）与正文基线和谐对齐，又不压扁 B 站宽幅文字表情！
- **破图回退（`@error`）**：
  - `CommentItem.vue` 维护响应式 `failedEmotes = ref<Record<string, boolean>>({})`；一旦某表情 URL 触发 `@error`，立即原地降级渲染 `<span class="seg-emote-fallback">{{ segment.text }}</span>`（展示原始 `[doge]` 文本），彻底杜绝裂图图标与控制台噪点。

#### B. 克制单色 `置顶` 与 `UP 觉得很赞`（零粉红/橙色彩标！）
- **`置顶`**：延续既有 `.comment-header` 中的 `.tag-pin` 纯文字微标（`font-size: .7rem; font-weight: 550; color: var(--ink); letter-spacing: .02em;`），不叠加彩色外框。
- **`UP 觉得很赞` (`comment.upLiked === true`)**：
  - 独立安放于评论正文/图片下方、底部 `.comment-meta` 上方，**避免挤进 `.comment-header` 制造标题栏徽章堆砌**！
  - 纯单色极简微行：
    ```css
    .up-liked-note {
      display: inline-flex;
      align-items: center;
      gap: 0.25rem;
      margin-top: -0.05rem;
      color: var(--muted);
      font-size: 0.72rem;
      font-weight: 500;
      line-height: 1.4;
    }

    .up-liked-icon {
      width: 0.72rem;
      height: 0.72rem;
      flex-shrink: 0;
      opacity: 0.85;
    }
    ```
  - 图标使用线框单色 Lucide `Heart`（`currentColor` 随 `--muted` 自适应浅/深双主题，**严禁红/粉色填充！**）+ 文本 `UP 觉得很赞`。
  - **不受 `showCommentBadges` 隐藏**：属于作者对优质评论的真实语义互动，而非等级/IP 噪点。

#### C. 楼中楼子回复定向上下文 & `320×640` 零溢出布局
- **上下文提示行（`.reply-context-hint`）**：
  - 展开回复框时，在 `.reply-textarea` 上方展示极轻单行提示：`回复 @${comment.memberName}`（`font-size: .74rem; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap;`），保证用户键入多行文字、`placeholder` 消失后仍清楚目标对象！
  - 输入框 `placeholder` 同步简化为 `写下你的回复…`，消除重复啰嗦。
- **真实提交与乐观展示**：
  - 当回复子评论（`isSubReply === true`）提交时，遵循 B 站楼中楼协议携带准确 `root`、`parent` 及前缀 `回复 @${memberName} :`（用户已手打则不重复拼接）；
  - 乐观插入列表后，`richText.ts` 自动将 `@${memberName}` 渲染为单色加粗 `.seg-mention`（`color: var(--ink); font-weight: 550`），与刷新后服务端返回结果视觉 100% 一致。
- **`320×640` 极限窄屏防挤压精细调整**：
  ```css
  @media (max-width: 600px) {
    .comment-item {
      grid-template-columns: 2rem minmax(0, 1fr);
      gap: 0.6rem;
    }

    .avatar-btn {
      width: 2rem;
      height: 2rem;
      min-height: 2rem;
    }

    .sub-replies {
      margin-left: 0;
      padding-left: 0.65rem;
    }

    .reply-composer-actions {
      flex-wrap: wrap;
      gap: 0.4rem;
    }

    .reply-composer-actions :deep(button) {
      min-height: 2.75rem;
    }
  }
  ```
  - **`320px` 宽实算**：楼中楼子回复 `.comment-body` 可用净宽 `= 320 - 24(边距) - 32(主头像) - 10(gap) - 11(楼中楼缩进) - 26(子头像) - 9(子gap) = 208px`。
  - `.reply-textarea` 占满 `208px`（`min-width: 0; width: 100%`）；底部按钮 `取消`（`~52px`）+ `发送回复`（`~84px`）+ `6px` gap = `142px <= 208px`，轻松单行右对齐且 **`>= 44px` 触控高度、`0px` 横向溢出**！

---

## 5. 全端 7 视口 × 双主题响应式与溢出矩阵

| 视口 | 长按 `2.0×` 胶囊 | `videoshot` 进度条预览 | `简介` 内 `# 视频标签` | 评论表情 + `UP 觉得很赞` + 楼中楼 |
| :--- | :--- | :--- | :--- | :--- |
| **Desktop (`1440×900` / `1280×800`)** | 鼠标长按 + `→` 键长按；顶部居中哑光胶囊，零碰撞 | 悬停/拖动展示 `160×90` 缩略图 + 居中时间/章节 | 折叠 `0` DOM；展开无框文字行，hover 细下划线 | 代理清晰表情 + 静谧单色 `UP 觉得很赞` + 楼中楼定向回复 |
| **Pad 横屏 (`1138×710`)** | 单指长按 `350ms`，防系统菜单，`0` 误暂停 | 拖动展示 `160×90` 精准帧，左右 `>= 20px` 安全边距 | `>= 40px` 触控高度，`:active` 轻柔反馈 | `>= 40px` 热区，双主题单色克制 |
| **Pad 竖屏 (`710×1138`)** | 同上 | 同上 | 位于移动端 `简介` Tab 内，折叠 `0` DOM | 同上 |
| **Phone (`390×844` / `360×800`)** | `0.73rem` 紧凑居中胶囊，不遮视频主体 | `128×72` 紧凑缩略图，顶部留白充足 | `>= 44px` 触控高度，自然换行无胶囊堆砌 | `>= 44px` 操作按钮，楼中楼缩进优化 |
| **Phone 极限 (`320×640`)** | `max-width: calc(100% - 1.5rem)`，`0px` 溢出 | `128×72`（总高 `96px <= 108px` 可用净高），两端 `12px` 边距 `0px` 裁切 | 单条超长标签安全省略，`0px` 溢出 | 楼中楼净宽 `208px`，回复框与操作行 **`0px` 溢出** |
| **Light (`#ffffff`) & Dark (`#141414`)** | 双主题统一暗底白字锚定视频画面 | 双主题统一暗底单框锚定视频画面 | 100% 使用 `--ink / --muted / --line / --soft / --focus` | 100% 使用语义 Token，零硬编码彩标 |

---

## 6. Sprint 11 视觉验收截图清单（供最终 Design Sign-Off 使用）

开发与 QA 完成后，请采集以下 **8 张** 黄金截图（覆盖真机小米 Pad 5 Pro + Desktop Light/Dark + Phone `320px`）：
1. `pad-s11-longpress-2x-live.png` — 小米 Pad 5 Pro 真机播放中长按画面 `▸▸ 2.0× 快进中` 静谧胶囊（零碰撞、无系统菜单）
2. `pad-s11-videoshot-scrub-live.png` — 小米 Pad 5 Pro 真机拖动进度条 `160×90` 官方雪碧图画面预览 + 时间/章节合一
3. `desktop-s11-videoshot-edges-light.png` — Desktop Light 悬停进度条左/右边界缩略图（验证 `0px` 裁切与章节合一）
4. `phone-s11-videoshot-320.png` — Phone `320×640` 拖动进度条 `128×72` 缩略图（验证顶边/左右零裁切、零溢出）
5. `desktop-s11-description-tags-light.png` — Desktop Light 展开 `简介` 展示无框单色 `# 视频标签`（折叠态无干扰）
6. `desktop-s11-comments-emotes-upliked-dark.png` — Desktop Dark 评论区（代理官方表情图 + 破图文字回退 + 克制单色 `UP 觉得很赞` & `置顶`）
7. `phone-s11-subreply-composer-320-light.png` — Phone `320×640` Light 楼中楼子回复展开 `回复 @用户名` 编辑器（`>= 44px` 按钮、`0px` 溢出）
8. `desktop-s11-tag-search-jump-dark.png` — Desktop Dark 点击 `# 视频标签` 直达 `/search?q=<tag>` 真实结果页
