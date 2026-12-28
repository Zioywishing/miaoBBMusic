<img src="brand/lim.svg" width="96" alt="LIM 三向" />

# LIM · Less is More

基于 Taffy 与 Skia 的跨端 UI 框架。[架构蓝图](docs/lim-architecture-blueprint.md) · [设计宪章](AGENTS.md)

## 渲染和输入

- 液态玻璃沿用 `GlassEffects::build_backdrop`。若宿主已将图层对齐到物理像素，可调用 `build_device_backdrop`。QuickJS 和 Luau 对应 `bindBackdrop` 和 `bindDeviceBackdrop`。两者的光学几何、模糊半径和 `spec.envelope` 都按逻辑单位传入，DPR 保持实际值。
- 在物理像素模式下，将节点原点对齐到整像素，节点缩放设为视口 DPR 的倒数，裁剪区域和绘制边界按物理像素给出。这样滤镜的输入和输出均无需再次按 DPR 重采样。普通逻辑坐标图层继续使用原接口。
- `lim-host` 的 GPU 后端按需启用 `lim-ui-core/ganesh`，仅在 GPU 画布、缩放平移变换和严格嵌套的矩形挖孔路径上使用矩形裁剪。自建 Ganesh 宿主可显式开启同一特性。
- [Android 输入桥](plugins/platform/lim-input/android/README.md)使用原生 Editable，同步文本、选区和输入法组合区。宿主负责连接生命周期与焦点。

## 缓存和分析

- [图像缓存](plugins/portable/lim-image/src/cache.rs)支持固定预算 `DecodedImageCache::new` 和按需增长的 `with_growth`。宿主通过 `set_pressure` 传入内存压力。默认预算从 256 MiB 按需增长至 512 MiB，创建时不预分配图像。
- [文本布局缓存](plugins/portable/lim-text/src/cache.rs)由调用方指定条目数和文本字节上限。键应包含会影响排版和绘制的参数，字体环境发生变化时应清空缓存。
- `lim-ui-core/profiling` 默认关闭。启用后可记录 UI 线程的嵌套耗时，并用[离线工具](tools/README.md)生成火焰图。
