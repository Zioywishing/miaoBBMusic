# MiaoBili Sprint 22 UI/UX 视觉与交互工艺规约

- **关联 PRD**：[`docs/product/sprint-22-prd.md`](../product/sprint-22-prd.md)（分支 `sprint/22-bili-complete`，基线 `1c4f862`）
- **基线规范**：[`docs/design/ui-craft-skill.md`](./ui-craft-skill.md) · [`docs/design/design-system-v3.md`](./design-system-v3.md)（v3.0 96/100 验收水准）
- **覆盖矩阵**：5 档视口（`320×640` / `390×844` / `768×1024` / `1138×710` / `1440×900`）× 双主题（Dark Obsidian `#0E0F12` / Light Porcelain `#F6F7F9`）
- **核心设计信条**：**0 新增顶栏导航 · 0 新增视频互动钮 · 0 霓虹发光 · 0 封面角标贴纸 · 0 裸下划线框 · `320×640` 像素预算逐项算平**

---

## 0. 全局视口净宽基准与绝对红线

| 视口 | 设备形态 | `PageFrame` 净宽 | 消息卡片内净宽（`.message-row`） |
| :--- | :--- | :---: | :---: |
| `1440×900` | Desktop | `1248px` | `760px`（`max-width: 52rem` 居中阅读栏） |
| `1138×710` | Pad 横屏（小米平板 5 Pro） | `1044px` | `760px` |
| `768×1024` | Pad 竖屏 | `704px` | `664px` |
| `390×844` | Phone 标准 | `332px` | `302px` |
| `320×640` | Phone 极限窄屏（含桌面滚动条槽） | **`262px`** | **`233px`**（含 `0.85rem` 左右内边距） |

### 全量不可妥协红线（违背任一条 = Gate 3 Part A 一票否决 HOLD）
1. **严禁组件级 `box-sizing`**（`check:ui-rules`）：全局仅允许 `packages/ui/src/styles.css` 声明。
2. **严禁滚动容器使用 `backdrop-filter`**：点赞长按蓄力层、评论区、消息快捷回复区、时间表 7 天日期横向滚动条及卡片均严格 **`backdrop-filter: none`**。
3. **严禁在 `UiPopover` / `UiSelect` 任何祖先容器使用 `contain: layout` / `contain: content` / `contain: strict`**：列表网格与卡片仅允许 `contain: style`。
4. **严禁 2010 裸下划线输入框**：消息快捷回复输入框必须使用 `Surface-2` 填充 + `1px solid var(--border-subtle)` + `border-radius: 10px`（`--radius-sm`）。
5. **严禁 `v-html`**：评论 `@用户`、消息正文、时间表剧名与延播原因一律使用结构化 Vue 模板插值 `{{ }}`。
6. **所有单列网格/弹性容器防撑破**：显式声明 `grid-template-columns: minmax(0, 1fr)` 与 `min-width: 0`。
7. **封面 100% 纯摄影零贴纸**：时间表剧集海报与追番海报严禁叠放时间标签、话数角标或停更丝带。

---

## 一、Pillar 1：长按点赞「一键三连」+ 评论 `@用户` 空间直达

### 1.1 长按点赞触发「一键三连」（`apps/web/src/components/video/VideoInteractBar.vue`）

#### 零新增按钮与精确 4 阶段视觉状态机
不新增任何按钮、不改变既有 `.interact-btn` 的宽高与位置（`320×640` 互动条像素预算 `0` 变化）：

| 阶段 | 时间区间 | 状态类 / CSS 变量 | 视觉与触控工艺规范 |
| :--- | :---: | :--- | :--- |
| **1. `idle`** | 默认 | 无 | 维持既有 `Surface-2` 胶囊按钮；增加 `touch-action: pan-y; user-select: none; -webkit-user-select: none; -webkit-touch-callout: none;` 防止移动端误弹系统长按菜单且不阻断竖向页面滚动 |
| **2. `arming`** | `0–180ms` | 无（静默宽限） | **0 任何视觉变化、0 抖动、0 延迟感**；若在 `180ms` 内松手，正常触发单击 `toggleLike` |
| **3. `holding`** | `180–750ms` (`570ms`) | 点赞钮 `.is-triple-holding` + `--hold-progress: 0..1`；投币 & 收藏钮 `.is-triple-linked` | 见下方精确 SVG 蓄力环 + 柔和轮廓联动规格（**严禁霓虹 `box-shadow` 发光、严禁 `backdrop-filter`**） |
| **4. `triggered`** | 满 `750ms` | `.is-triple-burst` (`180ms`) | 抑制紧随其后的 `click`；三枚胶囊执行极轻 `scale(0.97) → scale(1)`（`transform` 合成层动画）并落入标准 `.is-active`（`--accent` `#FB7299` 语义反馈）+ 既有 `.feedback-bar` 展示 `已完成一键三连`（`2200ms` 自动淡出） |

#### 点赞钮内纯 SVG `stroke-dashoffset` 蓄力环（60fps 零重排）
在点赞钮的 `<ThumbsUp />` 图标外层包裹轻量 `<span class="like-icon-wrap">`（尺寸精确等于原图标区 `1.125rem × 1.125rem`，`0px` 布局位移），仅在 `holding` 阶段显示纯 SVG 细环：
```html
<span class="like-icon-wrap">
  <svg
    v-if="holdState === 'holding'"
    class="triple-hold-ring"
    viewBox="0 0 22 22"
    aria-hidden="true"
    data-testid="triple-hold-ring"
  >
    <circle class="hold-ring-track" cx="11" cy="11" r="9.5" />
    <circle
      class="hold-ring-arc"
      cx="11"
      cy="11"
      r="9.5"
      :style="{ strokeDashoffset: holdRingDashOffset }"
    />
  </svg>
  <ThumbsUp :fill="liked || holdState === 'holding' ? 'currentColor' : 'none'" />
</span>
```
```css
.like-icon-wrap {
  position: relative;
  display: inline-grid;
  place-items: center;
  width: 1.125rem;
  height: 1.125rem;
  flex-shrink: 0;
}

.triple-hold-ring {
  position: absolute;
  inset: -3px;
  width: calc(100% + 6px);
  height: calc(100% + 6px);
  transform: rotate(-90deg);
  pointer-events: none;
}

.hold-ring-track {
  fill: none;
  stroke: var(--border-strong);
  stroke-width: 1.75;
}

.hold-ring-arc {
  fill: none;
  stroke: var(--accent, var(--ink));
  stroke-width: 1.75;
  stroke-linecap: round;
  stroke-dasharray: 59.69; /* 2 * PI * 9.5 */
  /* 仅更新 stroke-dashoffset（或 CSS animation 570ms linear），零霓虹 filter/glow */
}

/* 点赞按钮蓄力态 & 投币/收藏柔和联动提亮 */
.interact-btn.is-triple-holding {
  border-color: var(--accent-border);
  background: var(--accent-soft);
  color: var(--accent-ink);
}

.interact-btn.is-triple-linked {
  border-color: var(--accent-border);
  background: var(--accent-soft);
  color: var(--accent-ink);
  transition:
    border-color 180ms var(--motion-easing),
    background 180ms var(--motion-easing),
    color 180ms var(--motion-easing);
}

.interact-btn.is-triple-holding svg,
.interact-btn.is-triple-linked svg {
  color: var(--accent);
}

/* 减少动态效果的无障碍静默降级：禁止环形扫动与缩放，改为清晰静态实线边框指示 */
@media (prefers-reduced-motion: reduce) {
  .triple-hold-ring {
    display: none;
  }
  .interact-btn.is-triple-holding,
  .interact-btn.is-triple-linked {
    box-shadow: inset 0 0 0 1.5px var(--accent);
  }
  .interact-btn.is-triple-burst {
    animation: none;
    transform: none;
  }
}
```
- **防误触取消机制**：`pointermove` 距起点位移 `> 12px`、`pointercancel`、`pointerleave`（鼠标离开）、`blur`、组件卸载，立即复位 `holdState = 'idle'` 并销毁计时器；`@contextmenu.prevent` 拦截移动端系统长按菜单。
- **既有入口保留**：`···` 菜单内「一键三连」保持不变，作为键盘与屏幕阅读器完整等价入口。

---

### 1.2 评论区 `@用户` 空间直达（`apps/web/src/components/comments/CommentItem.vue`）

- **100% 诚实渲染门控**：
  - 命中 `comment.mentions?.[segment.name]`（真实 `mid > 0`）→ 渲染 `<button type="button" class="mention-jump" :aria-label="\`前往 ${segment.name} 空间\`" data-testid="comment-mention-link" @click.stop="emit('openAuthor', mid)">{{ segment.text }}</button>`；
  - 未命中 → 维持既有纯文本 `<span class="seg-mention">{{ segment.text }}</span>`（绝不渲染可点击态或手型光标）。
- **优雅克制排版样式（零浮夸亮蓝/霓虹标签，兼容 `320×640` 不断词溢出）**：
  ```css
  .mention-jump {
    display: inline;
    padding: 0;
    margin: 0;
    border: 0;
    background: transparent;
    color: var(--accent-ink, var(--ink));
    font: inherit;
    font-weight: 550;
    line-height: inherit;
    text-align: left;
    text-decoration: none;
    overflow-wrap: anywhere;
    word-break: break-word;
    cursor: pointer;
    border-radius: 3px;
    transition: color var(--motion-duration) var(--motion-easing),
      opacity var(--motion-duration) var(--motion-easing);
  }

  /* 深浅双色对比度 >= 4.5:1：暗色用克制柔和暖粉/白，浅色用深玫红/深炭 */
  :global(:root[data-appearance="dark"]) .mention-jump {
    color: #F49BB4; /* on #16171C contrast ~7.8:1 (WCAG AAA) */
  }
  :global(:root[data-appearance="light"]) .mention-jump {
    color: #C23B65; /* on #FFFFFF contrast ~5.4:1 (WCAG AA+) */
  }
  @media (prefers-color-scheme: dark) {
    :global(:root[data-appearance="system"]) .mention-jump {
      color: #F49BB4;
    }
  }
  @media (prefers-color-scheme: light) {
    :global(:root[data-appearance="system"]) .mention-jump {
      color: #C23B65;
    }
  }

  .mention-jump:hover {
    text-decoration: underline;
    text-underline-offset: 2px;
    text-decoration-thickness: 1px;
  }

  .mention-jump:active {
    opacity: 0.72;
  }

  .mention-jump:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }
  ```
- **`320×640` 防溢流**：`display: inline` + `overflow-wrap: anywhere`，极长用户名（如 `@超级无敌极简客户端测试用户名_2026`）随段落自然折行，**`0px` 撑破气泡与抽屉宽度**。

---

## 二、Pillar 2：消息中心 `/messages` 原地快捷赞 & 快捷回复

### 2.1 行内轻操作区（`apps/web/src/pages/messages/components/MessagesPageView.vue`）

#### 严格 `0 DOM` 门控
仅当 `row.canInlineInteract === true`（即 `(kind === 'reply' || kind === 'at')` 且有效 `replyType ∈ {1, 11, 17}`、`rpid > 0`、`oidStr/aid/bvid` 完整）时渲染行内操作区；`like`、`system` 及已删/不可评对象 **严格 `0 DOM`**。

#### 无边框轻量操作条样式
置于 `.message-body` 底部（紧邻 `.source-excerpt` 或 `.message-content` 下方），所有交互按钮严格 `@click.stop` + `@pointerdown.stop`（杜绝点击操作时触发整行 `.message-row` 跳转或按压变暗！）：
```html
<div
  v-if="row.canInlineInteract"
  class="message-inline-actions"
  data-testid="message-inline-actions"
  @click.stop
  @pointerdown.stop
>
  <button
    type="button"
    class="msg-action-btn"
    :class="{ 'is-liked': row.liked }"
    :disabled="row.likePending"
    :aria-pressed="row.liked"
    :aria-label="row.liked ? '取消点赞该评论' : '点赞该评论'"
    data-testid="message-quick-like-btn"
    @click.stop="emit('toggleLike', row.raw)"
  >
    <ThumbsUp :fill="row.liked ? 'currentColor' : 'none'" aria-hidden="true" />
    <span>{{ row.liked ? '已赞' : '赞' }}</span>
  </button>

  <button
    type="button"
    class="msg-action-btn"
    :class="{ 'is-open': model.activeReplyId === row.id }"
    :aria-expanded="model.activeReplyId === row.id"
    aria-label="快捷回复"
    data-testid="message-quick-reply-btn"
    @click.stop="emit('toggleQuickReply', row.raw)"
  >
    <MessageSquare aria-hidden="true" />
    <span>回复</span>
  </button>

  <span
    v-if="row.replied"
    class="msg-replied-note"
    data-testid="message-replied-badge"
  >
    已回复
  </span>
</div>
```
```css
.message-inline-actions {
  display: flex;
  align-items: center;
  gap: 0.75rem;
  margin-top: 0.15rem;
  min-width: 0;
}

.msg-action-btn {
  display: inline-flex;
  align-items: center;
  gap: 0.3rem;
  min-height: 1.75rem;
  padding: 0.15rem 0.35rem;
  margin-left: -0.35rem; /* 首钮文字与上方正文左缘视觉齐平 */
  border: 0;
  border-radius: var(--radius-xs, 6px);
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  white-space: nowrap;
  cursor: pointer;
  transition:
    color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.msg-action-btn + .msg-action-btn {
  margin-left: 0;
}

.msg-action-btn svg {
  width: 0.85rem;
  height: 0.85rem;
  flex-shrink: 0;
}

.msg-action-btn:hover:not(:disabled) {
  color: var(--ink);
  background: var(--surface-2);
}

.msg-action-btn.is-liked {
  color: var(--accent);
}

.msg-action-btn.is-open {
  color: var(--ink);
  font-weight: 600;
}

.msg-action-btn:disabled {
  opacity: 0.55;
  cursor: default;
}

.msg-replied-note {
  font-size: 0.72rem;
  color: var(--muted-2, var(--muted));
  white-space: nowrap;
}

/* 触控端 >= 44px 触控高度，不挤压行间距 */
@media (max-width: 600px), (pointer: coarse) {
  .message-inline-actions {
    gap: 0.5rem;
    margin-top: 0.05rem;
    margin-bottom: -0.35rem;
  }
  .msg-action-btn {
    min-height: 2.75rem;
    padding: 0 0.45rem;
    margin-left: -0.45rem;
  }
  .msg-action-btn + .msg-action-btn {
    margin-left: 0;
  }
}
```
- **防误触按压态守卫**：将 `.message-row.is-clickable:active` 限定为仅当点击非交互子区时响应（配合 `@pointerdown.stop` + `@click.stop` 在 `.message-inline-actions` 与 `.message-quick-reply` 上），杜绝点击 `赞`/`回复`/输入文字时整行闪暗或跳走。

### 2.2 手风琴单行快捷回复区与 `320×640` 像素预算

#### 关键跨端防挤压结构：`grid-column: 1 / -1` 通栏落位！
在 `<= 600px` 窄屏下，若把回复框硬塞进 `.message-body` 内部，扣除 `34px` 头像与 `11px` 间隙后仅剩 `188px`，输入框会被挤碎！因此 **`.message-quick-reply` 必须作为 `.message-row` 的直接子元素放置**：
- **Desktop / Pad（`> 600px`）**：`grid-column: 2 / -1;`（左缘精准对齐正文，右缘直抵卡片右内边距）；
- **Phone（`<= 600px`，含 `390×844` 与 `320×640`）**：**`grid-column: 1 / -1;`**（横向吃满整行 `233px` 净宽！）。

```html
<div
  v-if="row.canInlineInteract && model.activeReplyId === row.id"
  class="message-quick-reply"
  data-testid="message-quick-reply-box"
  @click.stop
  @pointerdown.stop
>
  <div class="quick-reply-row">
    <input
      ref="quickReplyInputRef"
      type="text"
      class="quick-reply-input"
      maxlength="1000"
      :placeholder="`回复 @${row.actorName}…`"
      :aria-label="`回复 ${row.actorName}`"
      :disabled="model.replySubmitting"
      :value="model.replyDraft"
      data-testid="message-quick-reply-input"
      @input="onReplyDraftInput"
      @keydown="onReplyKeydown($event, row.raw)"
    />
    <UiButton
      class="primary quick-reply-send"
      :disabled="!model.replyDraft.trim() || model.replySubmitting"
      :loading="model.replySubmitting"
      data-testid="message-quick-reply-send"
      @click.stop="emit('submitQuickReply', row.raw)"
    >
      发送
    </UiButton>
    <button
      type="button"
      class="quick-reply-cancel"
      :disabled="model.replySubmitting"
      aria-label="取消回复"
      data-testid="message-quick-reply-cancel"
      @click.stop="emit('cancelQuickReply')"
    >
      <X class="cancel-icon" aria-hidden="true" />
      <span class="cancel-label">取消</span>
    </button>
  </div>
  <p
    v-if="model.replyError"
    class="quick-reply-error"
    role="alert"
    data-testid="message-quick-reply-error"
  >
    {{ model.replyError }}
  </p>
</div>
```

```css
.message-quick-reply {
  grid-column: 2 / -1;
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.4rem;
  margin-top: 0.25rem;
  padding-top: 0.55rem;
  border-top: 1px solid var(--border-subtle);
  min-width: 0;
}

.quick-reply-row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto auto;
  align-items: center;
  gap: 0.45rem;
  min-width: 0;
}

/* 严格 Surface-2 圆角 10px 输入框（严禁 2010 裸下划线！） */
.quick-reply-input {
  width: 100%;
  min-width: 0;
  min-height: 2.375rem;
  padding: 0 0.75rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-sm, 10px);
  background: var(--surface-2);
  color: var(--ink);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  line-height: 1.4;
  transition: border-color var(--motion-duration) var(--motion-easing);
}

.quick-reply-input:focus {
  outline: none;
  border-color: var(--border-strong);
  box-shadow: 0 0 0 2px var(--focus-ring, rgba(255, 255, 255, 0.08));
}

.quick-reply-input::placeholder {
  color: var(--ink-tertiary, var(--muted));
}

.quick-reply-send {
  min-height: 2.375rem;
  padding: 0 0.9rem;
  font-size: var(--text-meta, 0.8125rem);
  white-space: nowrap;
}

.quick-reply-cancel {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 2.375rem;
  padding: 0 0.65rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  white-space: nowrap;
  cursor: pointer;
}

.quick-reply-cancel:hover:not(:disabled) {
  background: var(--surface-2);
  color: var(--ink);
}

.quick-reply-cancel .cancel-icon {
  display: none;
  width: 0.95rem;
  height: 0.95rem;
}

.quick-reply-error {
  margin: 0;
  padding: 0.4rem 0.65rem;
  border-radius: var(--radius-xs, 8px);
  background: var(--danger-soft);
  color: var(--danger);
  font-size: var(--text-micro, 0.75rem);
  line-height: 1.45;
}

@media (max-width: 600px) {
  .message-quick-reply {
    grid-column: 1 / -1;
  }
  .quick-reply-row {
    gap: 0.35rem;
  }
  .quick-reply-input {
    min-height: 2.75rem;
    padding: 0 0.65rem;
  }
  .quick-reply-send {
    min-height: 2.75rem;
    padding: 0 0.75rem;
  }
  .quick-reply-cancel {
    width: 2.75rem;
    min-width: 2.75rem;
    min-height: 2.75rem;
    padding: 0;
  }
  .quick-reply-cancel .cancel-label {
    display: none;
  }
  .quick-reply-cancel .cancel-icon {
    display: block;
  }
}

@media (max-width: 360px) {
  .quick-reply-row {
    gap: 0.25rem;
  }
  .quick-reply-send {
    padding: 0 0.625rem;
    font-size: 0.78rem;
  }
  .quick-reply-cancel {
    width: 2.375rem;
    min-width: 2.375rem;
  }
}
```

#### `320×640`（行内净宽 `233px`）精确单行算账
- 输入框（`minmax(0, 1fr)`）：**`135px`**（`min-height: 44px`，可流畅输入并阅读 9–10 个中文字符）
- 间隙：`4px` (`0.25rem`)
- `发送` 柔和主胶囊：**`52px`**（`min-height: 44px`）
- 间隙：`4px` (`0.25rem`)
- `×` 取消图标钮：**`38px`**（`min-height: 44px`，`aria-label="取消回复"`）
- **总计：`135 + 4 + 52 + 4 + 38 = 233px === 233px`**（`overflowPx: 0`、零折行、触控达标、失败保留草稿并在下方展示柔和错误条！）。

---

## 三、Pillar 3：B 站官方「新番 / 国创每日放送时间表」

### 3.1 `PgcFollowView.vue` — 顶部分段升级与游客态免登录墙放行

#### 1. 结构调整：顶部分段上提至登录墙之上（游客直达「时间表」）
- 将 `.pgc-follow-toolbar` 移出 `v-else` 登录块，始终在顶部渲染一级三段式切换 **`追番 | 追剧 | 时间表`**（`data-testid="pgc-type-bangumi"`, `pgc-type-cinema`, `pgc-type-timeline`）：
  - 当 `activeView === 'timeline'` 时：**完全跳过 `.login-gate`**，无论登录或游客均直出 `<PgcTimelineView />`；且隐藏 `.follow-status-tabs`（`全部 · 想看 · 在看 · 看过` 仅属于追番/追剧清单，时间表下严格 **`0 DOM`**！）；
  - 当 `activeView !== 'timeline'` 且未登录/登录过期时：显示既有温和 `.login-gate`（可追加一句极轻引导：「也可切至上方「时间表」免登录浏览本周新番排期」）。

#### 2. `320×640`（净宽 `262px`）精确单行宽度算账
现有 `.follow-type-switch` 在 `<= 680px` 与 `.follow-total` 处于 Row 1：
- **`@media (max-width: 360px)` 紧凑微调**：
  ```css
  @media (max-width: 360px) {
    .follow-type-pill {
      padding: 0 0.625rem; /* 10px 左右 */
      font-size: 0.78125rem; /* 12.5px */
    }
    .follow-total {
      font-size: 0.75rem;
    }
  }
  ```
- **像素实算（`320×640` 净宽 `262px`）**：
  - `追番`：`25px (2字) + 20px (padding) = 45px`
  - `追剧`：`25px (2字) + 20px (padding) = 45px`
  - `时间表`：`37.5px (3字) + 20px (padding) = 57.5px`
  - 外框内边距 `6px` + 2 个间隙 `4px` + 边框 `2px` = `12px`
  - **`.follow-type-switch` 总宽：`45 + 45 + 57.5 + 12 = 159.5px`**
  - 右侧 `.follow-total`（如 `共 128 部`）：`~56px`（时间表视图隐藏 `.follow-total` 或由子视图展示，余量更大）
  - 间隙：`8px`
  - **Row 1 总宽：`159.5 + 8 + 56 = 223.5px <= 262px`**（剩余 **`38.5px` 宽裕呼吸空间**！严格单行零折行、零截断、`overflowPx: 0`）。

---

### 3.2 新建 `PgcTimelineView.vue` — 极简编辑风时间表工艺

位于 `apps/web/src/pages/favorites/components/PgcTimelineView.vue`（挂载于 `PgcFollowView.vue` 内 `view === 'timeline'` 分支，自带 `usePullToRefresh` 下拉强制刷新）。

#### 1. 无边框二级切换：`番剧 | 国创`（复用 Sprint 21 极简底线语言）
- 严禁再套第二层胶囊底框！采用与 `全部 · 想看 · 在看 · 看过` 完全同源的无边框文字 + `2px` 居中细底线：
  - 左：`番剧` (`types=1`, `data-testid="timeline-type-anime"`) · `国创` (`types=4`, `data-testid="timeline-type-guochuang"`)，`min-height: 2.25rem`（移动端 `2.75rem` / `44px`），`padding: 0 0.65rem`；
  - 右：当日部数静音统计（如 `当日 9 部`，`font-size: 0.78rem; color: var(--muted); font-variant-numeric: tabular-nums;`）。
  - `320×640` 占宽：`46 + 46 + 6 + 64 = 162px << 262px`（极度舒展）。

#### 2. 7 天单行横向日期条（`data-testid="pgc-timeline-days"`）
- **外层容器（`.timeline-days-wrap`）**：`position: relative; min-width: 0; overflow: hidden;`；右侧附加 `1.5rem` 渐变柔隐遮罩（`background: linear-gradient(to right, transparent, var(--bg-canvas)); pointer-events: none;`，**0 `backdrop-filter`**！）。
- **可滚轨道（`.timeline-days-rail`）**：
  - `display: flex; align-items: center; gap: 0.45rem; overflow-x: auto; overscroll-behavior-x: contain; scrollbar-width: none; padding: 0.1rem 1.25rem 0.1rem 0;`（`data-no-pull-refresh="true"`，兼容桌面端 `@wheel` 横向转换与触控滑动）。
- **单日卡片钮（`.timeline-day-btn`）**：
  ```css
  .timeline-day-btn {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.12rem;
    flex: 0 0 auto;
    min-width: 3.85rem; /* ~62px */
    min-height: 3.125rem; /* 50px >= 44px 触控区 */
    padding: 0.35rem 0.65rem;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md, 12px);
    background: var(--surface-1);
    color: var(--ink-secondary);
    font: inherit;
    white-space: nowrap;
    cursor: pointer;
    transition:
      background var(--motion-duration) var(--motion-easing),
      border-color var(--motion-duration) var(--motion-easing),
      color var(--motion-duration) var(--motion-easing);
  }

  .timeline-day-btn:hover:not(.is-active) {
    background: var(--surface-2);
    border-color: var(--border-strong);
    color: var(--ink);
  }

  /* 激活日：Design System v3.0 柔和单色反色胶囊（零荧光/刺眼纯白砖） */
  .timeline-day-btn.is-active {
    background: #181A1F;
    border-color: transparent;
    color: #FFFFFF;
  }
  :global(:root[data-appearance="dark"]) .timeline-day-btn.is-active {
    background: #EDEEF0;
    color: #111216;
  }
  @media (prefers-color-scheme: dark) {
    :global(:root[data-appearance="system"]) .timeline-day-btn.is-active {
      background: #EDEEF0;
      color: #111216;
    }
  }

  .timeline-day-week {
    font-size: 0.78125rem;
    font-weight: 600;
    line-height: 1.25;
  }

  .timeline-day-date {
    font-size: 0.7rem;
    font-variant-numeric: tabular-nums;
    line-height: 1.2;
    opacity: 0.72;
  }

  /* 非选中态的「今天」轻标：极细边框提亮，便于随时回定位 */
  .timeline-day-btn.is-today:not(.is-active) {
    border-color: var(--border-strong);
    color: var(--ink);
  }
  ```
- **自动居中**：数据加载后 `nextTick` 将 `isToday` 按钮 `scrollIntoView({ inline: 'center', block: 'nearest', behavior: 'instant' })`，默认首屏高亮居中「今天」。

#### 3. 当日放送剧集卡片（**封面 100% 纯摄影零贴纸！**）
- **自适应网格（`.timeline-grid`）**：
  - Desktop / Pad（`> 680px`）：`display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0.85rem; min-width: 0;`（Desktop `>= 1180px` 可升级 `repeat(3, minmax(0, 1fr))` 或稳妥 `repeat(auto-fill, minmax(21.5rem, 1fr))` 与 `PgcFollowView` 视觉同频！）。
  - Phone（`<= 680px`）：`grid-template-columns: minmax(0, 1fr); gap: 0.7rem;`。
- **卡片内部结构（`.timeline-card`，整卡为语义 `<button type="button">` 可点直达 `/video/ep{epId}` 或 `/video/ss{seasonId}`）**：
  - `display: grid; grid-template-columns: 4.5rem minmax(0, 1fr); gap: 0.85rem; padding: 0.8rem; border-radius: var(--radius-md, 12px); background: var(--surface-1); border: 1px solid var(--border-subtle); box-shadow: var(--shadow-sm); text-align: left; min-width: 0;`
  - **左列（纯摄影海报）**：`MediaCover` `aspect-ratio: 3 / 4`，`border-radius: 8px`，`box-shadow: inset 0 0 0 1px var(--border-inner)` — **严格 0 贴纸、0 时间水印、0 状态角标**！
  - **右列（干净三层元数据区，`display: flex; flex-direction: column; gap: 0.3rem; min-width: 0;`）**：
    1. **时间与状态行（`.timeline-card-status`）**：
       - 时间点 `{{ ep.pubTime }}`（`font-size: 0.78125rem; font-weight: 600; font-variant-numeric: tabular-nums;`：已开播 `color: var(--ink)`，待开播/停更 `color: var(--muted)`）；
       - 中点 `·`；
       - 状态文案（单行省略）：
         - `ep.delayed` → `{{ ep.delayReason || '本周停更' }}`（静音 `var(--muted)`）
         - `ep.published` → `更新至 {{ ep.pubIndex }}`（清晰 `var(--ink-secondary)`）
         - 未开播 → `{{ ep.pubIndex }} · 待开播`（静音 `var(--muted)`）
    2. **剧集标题（`.timeline-card-title`）**：2 行省略（`font-size: 0.92rem; font-weight: 600; line-height: 1.4; color: var(--ink);`）。
    3. **底部追番人数（`.timeline-card-follows`，仅 `ep.follows` 非空时渲染）**：`margin-top: auto; padding-top: 0.2rem; font-size: 0.75rem; color: var(--muted); font-variant-numeric: tabular-nums;`。
- **`320×640`（卡片净宽 `262px`）精确算账**：
  - `@media (max-width: 420px)`：`.timeline-card { grid-template-columns: 4rem minmax(0, 1fr); gap: 0.65rem; padding: 0.7rem; }`
  - 卡片内宽 `262 - 22.4 (padding) - 2 (border) = 237.6px` → 海报 `64px` (`4rem`) + 间隙 `10.4px` + 元数据列 **`163px`**（`20:00 · 更新至 第12话` 单行宽 `~128px <= 163px` 完整不截断！2 行标题展示 ~22 个中文字符，`overflowPx: 0`）。
- **加载 / 空日 / 错误态**：
  - 加载态：4 张结构匹配的 `Surface-1` 骨架卡（`3:4` 封面骨架 + 3 行文字骨架）；
  - 空日态：`Surface-1` 圆角提示卡「当天暂无排期更新」；
  - 错误态：`Surface-1` 错误卡（文案走 `humanizeAppError`）+ 克制次级 `Surface-2`「重试」按钮。

### 3.3 `Ctrl+K` 命令面板直达（`apps/web/src/components/command/commandRegistry.ts`）
- 新增命令条目：
  - `id: 'nav:pgc-timeline'`
  - `title: '每日新番时间表'`
  - `keywords: ['timeline', 'schedule', 'bangumi', 'anime', 'guochuang', '时间表', '新番', '番剧', '国创', '排期', '放送']`
  - `run: () => ctx.navigate({ path: '/favorites', query: { tab: 'pgc-follow', view: 'timeline' } })`
- 复用既有 `CommandPalette.vue` 视觉风格，0 额外样式负担。

---

## 四、推荐 `data-testid` 契约清单（单测 & Gate 3 验收对齐）

| 模块 / 组件 | 推荐 `data-testid` |
| :--- | :--- |
| **Pillar 1** `VideoInteractBar.vue` | `interact-like-btn`、`triple-hold-ring`、`interact-coin-btn`、`interact-favorite-btn` |
| **Pillar 1** `CommentItem.vue` | `comment-mention-link`（仅命中真实 MID）、`comment-mention-text`（无 MID 纯文本） |
| **Pillar 2** `MessagesPageView.vue` | `message-inline-actions`、`message-quick-like-btn`、`message-quick-reply-btn`、`message-replied-badge`、`message-quick-reply-box`、`message-quick-reply-input`、`message-quick-reply-send`、`message-quick-reply-cancel`、`message-quick-reply-error` |
| **Pillar 3** `PgcFollowView.vue` | `pgc-type-bangumi`、`pgc-type-cinema`、`pgc-type-timeline` |
| **Pillar 3** `PgcTimelineView.vue` | `pgc-timeline-view`、`timeline-type-anime`、`timeline-type-guochuang`、`pgc-timeline-days`、`timeline-day-btn-{date}`、`pgc-timeline-list`、`pgc-timeline-card`、`pgc-timeline-empty`、`pgc-timeline-error` |

---

## 五、Gate 3 实屏视觉验收自检表（签发门槛：`>= 90/100` 且 Part A `8/8 PASS`）
- [ ] **Pillar 1**：长按点赞 `0–180ms` 静默无变化、`180–750ms` SVG 单色蓄力环 + 投币/收藏柔和联动提亮（0 霓虹发光、0 `backdrop-filter`）、`prefers-reduced-motion` 静默实线框降级；评论命中 MID `@用户` 可点且深浅双色对比度 `>= 4.5:1`，无 MID 保持纯文本、`320×640` 不断词溢流。
- [ ] **Pillar 2**：`/messages` `reply`/`at` 行内仅展示极轻 `赞` + `回复`（`like`/`system`/无效目标严格 `0 DOM`）；手风琴单行快捷回复在 `320×640` 通栏展开（`Surface-2` 圆角 `10px` 框、0 裸下划线、`0px` 溢出、触控 `>= 44px`、点击不触发行跳转）。
- [ ] **Pillar 3**：`PgcFollowView` `追番 | 追剧 | 时间表` 在 `320×640` 单行不折行（`223.5px <= 262px`）；游客态切「时间表」免登录墙直出排期；`番剧 | 国创` 无边框切换 + 7 天横向日期条（居中「今天」、0 `backdrop-filter`）+ 剧集海报 100% 纯摄影零贴纸 + 元数据 `tabular-nums` 对齐；`Ctrl+K` 可搜「每日新番时间表」直达。
- [ ] **全局红线**：`check:ui-rules` PASS（0 越界 `box-sizing`）、0 滚动 `backdrop-filter`、0 `contain: layout` 包裹 `UiPopover`、0 `v-html`、全 5 视口 `overflowPx === 0`、0 英文裸错泄漏。
