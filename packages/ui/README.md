# MiaoMusic UI

主应用与插件共用的极简 Web UI 基础。`src/tokens.css` 定义颜色、尺寸和统一动画变量；`src/styles.css` 提供语义化按钮、输入框、状态和布局样式；`src/elements.js` 提供无框架依赖的交互控件。Vue 适配位于 `apps/web/src/components/ui`，使用同一份 DOM 实现，不另建播放器主题或分支。

## 统一盒模型

全部 UI 使用 `border-box`，覆盖元素、伪元素、原生控件生成的盒子及插件 iframe，不设例外。只由 `src/styles.css` 的公共 reset 声明；组件和插件不得覆写或动态修改。完整约束见 [UI 规范](../../docs/ui-guidelines.md)。构建门禁与运行时验收均会审查。

## 主应用

从 `@/components/ui` 导入 `UiButton`、`UiIconButton`、`UiTextField`、`UiSwitch`、`UiCheckbox`、`UiRadio`、`UiSelect`、`UiSlider`、`UiSegmented`、`UiAccordion`、`UiSettingRow`、`UiDivider`、`UiProgress`、`UiSpinner`、`UiInlineMessage`、`UiEmptyState`、`UiDialog`、`UiDrawer`、`UiPopover`。可编辑控件支持 `v-model`；选择器、开关和分段选择通过 `change` 提交值，滑杆通过 `update:modelValue` 提供连续值、`change` 提供提交值。按钮支持 `loading` 状态并保留原标签。表单提交按钮显式使用 `type="submit"`。

选择项为 `{ value, label, disabled? }`。Select 保留组合框/列表框语义，支持方向键、Home、End、Enter 和 Escape；开关、复选框和滑杆使用经过统一样式处理的原生键盘控件。

## 插件

宿主在插件的沙箱 iframe 中注入同样的 CSS 和控件运行时，无需 Vue。插件打包工具也将同一份实现打进独立插件包，保证独立安装的可用性。使用 `<m-switch>`、`<m-checkbox>`、`<m-slider>`、`<m-select>`、`<m-segmented>`、`<m-accordion>`。按钮、文本输入及状态使用 `ui-button`、`ui-field`、`ui-message`、`ui-spinner` 等类。

- 开关：`.checked`、`.disabled`，监听 `change`。
- 滑杆：`.value`、`.disabled`，`min/max/step` 属性，监听 `input/change`。
- 选择器和分段选择：`.items = [{value,label}]`、`.value`、`.disabled`，监听 `change`。
- 折叠区：`label`、`.open`，监听 `toggle`。

所有交互控件都应提供 `aria-label`。内容使用常规 HTML 语义；不依赖浏览器默认控件外观。插件业务的 settings/playback 模式只决定业务内容，不参与控件实现。

颜色、字体和统一动画参数由宿主从实际容器读取，并在外观和减少动态效果变化时同步。iframe 根背景透明；播放器侧栏由播放器外壳承载半透明黑底。选择器菜单在 iframe 视口内自动选择向上或向下展开，避免增加页面高度。

## 播放器边界与验证

播放器控制栏、时间轴、上下渐变和侧栏外壳保持专用实现；侧栏内插件控件复用此库。全屏仅走原生窗口/系统栏控制，不使用 HTML Fullscreen API。返回插件列表恢复原滚动位置与焦点，不重新挂载视频画面。

运行 `npm --prefix apps/web test` 和 `npm --prefix apps/web run build`。浏览器回归运行 `node apps/mobile/cdp/check-player-sidebar.mjs`，默认使用 `/usr/bin/google-chrome`，可通过 `MIAOBB_CHROME_PATH` 指定浏览器。覆盖四档视口下的实际插件路由、iframe 控件、滚动稳定性、加载、进度条、暗色外观和减少动态效果。
