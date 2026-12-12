# UI 实现约束

修改 UI 前阅读 [当前 UI 规范](docs/ui-guidelines.md)。

- 所有 Web UI 统一使用 `box-sizing: border-box`，不设局部例外；范围包括主应用、播放器、组件库、插件 iframe、自定义元素和控件生成的盒子。
- 盒模型只由 `packages/ui/src/styles.css` 的公共 reset 声明。组件、插件和运行时代码不得重复声明或覆写，不得使用能够绕过该规则的强制重置。
- 调整宽高、padding、border 和布局约束解决尺寸问题，不能切换盒模型补偿。
- UI 变更运行 `npm --prefix apps/web run check:ui-rules` 及相关回归；共享 UI 改动还要验证插件中的实际计算样式。该检查已经接入生产构建。
- 播放器全屏由原生宿主处理，不使用 H5 Fullscreen API；动画继承全局变量。
