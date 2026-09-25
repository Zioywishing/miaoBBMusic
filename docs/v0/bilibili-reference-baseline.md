# Bilibili Adapter 实现参考基线

> 核验日期：2026-09-05  
> 用途：仅作为 miaoBBMusic `BilibiliSourceAdapter` 的实现与契约测试参考。

## 采用的活跃项目

| 项目 | 固定 commit | 最近提交 | 许可证 | 借鉴范围 |
|---|---|---|---|---|
| [amtoaer/bili-sync](https://github.com/amtoaer/bili-sync) | `cc9a77aa493471474ff2b29c88b8646cd57bf276` | 2026-09-03 | MIT | Rust HTTP Client、Cookie/WBI、凭据刷新、详情、分 P、DASH 取流、流选择、限流与失败处理 |
| [Yuelioi/bpi-rs](https://github.com/Yuelioi/bpi-rs) | `4b8d49126d34c32b0067d93d87976c3a7f97b4c5` | 2026-08-23 | MIT | 二维码登录、WBI 搜索、视频详情/分 P/播放流的类型定义与离线契约 Fixture |

实现时参考 commit 必须固定；升级参考前先比较相关接口 Fixture 和错误语义，不跟随 `main` 静默变化。

## 明确排除

- `SocialSisterYi/bilibili-API-collect` 已于 2026-01-30 归档，不能作为当前维护基线。
- `Nemo2011/bilibili-api` 已于 2026-07-06 归档，不能作为当前维护基线。
- 旧博客、未标日期的 API 汇总和多年未更新 SDK 不能单独作为实现依据。

## 第一阶段接口交叉结果

活跃参考实现当前共同支持或覆盖以下语义：

- 二维码生成：`/x/passport-login/web/qrcode/generate`
- 二维码轮询：`/x/passport-login/web/qrcode/poll`
- 登录状态/WBI 图片：`/x/web-interface/nav`
- 视频搜索：`/x/web-interface/wbi/search/type`
- 视频详情：`/x/web-interface/wbi/view`
- 分 P：`/x/player/pagelist`
- DASH/MP4 取流：`/x/player/wbi/playurl`
- Cookie 是否需要刷新、刷新与刷新确认流程。

这些路径属于 Source Adapter 内部细节，不进入 Hybrid DTO，也不向 SPA 暴露。

## 合规与安全边界

- 只请求用户正常登录状态下可访问的内容。
- 不绕过登录、会员、付费、地域、DRM、验证码或平台风控。
- 不复制、传播或实现规避访问控制的能力。
- 在线契约测试低频、手动启用；默认单元测试全部使用脱敏 Fixture。
- 平台返回风控或拒绝时立即失败并提示稍后重试，不切换伪造设备或隐藏身份规避。
- 复用第三方代码时保留 MIT 版权声明；只参考行为时仍在第三方说明中列出项目和 commit。
