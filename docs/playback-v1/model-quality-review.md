> 历史方案：当前 Web 流水线以 [plugin-pipeline](../plugin-pipeline/README.md) 为准，本文不再作为实现或验收约束。

# 模型效果基线试听（等待人工结论）

这些是获 CC BY 3.0 授权的评测混音及同模型渐进输出，未做额外响度归一化。每段 30 秒；原声、模型伴奏、参考伴奏可对比。来源与修改说明见 [素材署名](test-media-attribution.md)。

固定模型：UVR_MDXNET_KARA。当前 FLAC 编码回归为零，但不代表模型没有人声残留或乐器损伤。Stay 片段特意选择模型较弱的区间，没有删除失败区间。此处等待的是模型效果是否可作为验收基线；设备、性能与功能门禁仍须分别完成。

## rich · 10～40 秒

模型相对参考 SI-SDR 12.24 dB；相对原混音改善 7.93 dB。

- [原混音](/home/miaospring/Documents/code/javascript/miaoBBMusic/artifacts/playback-v1/model-review-r18/rich-original.wav)
- [模型生成的伴奏](/home/miaospring/Documents/code/javascript/miaoBBMusic/artifacts/playback-v1/model-review-r18/rich-instrumental.wav)
- [参考伴奏](/home/miaospring/Documents/code/javascript/miaoBBMusic/artifacts/playback-v1/model-review-r18/rich-reference.wav)

## where · 10～40 秒

模型相对参考 SI-SDR 8.17 dB；相对原混音改善 8.99 dB。

- [原混音](/home/miaospring/Documents/code/javascript/miaoBBMusic/artifacts/playback-v1/model-review-r18/where-original.wav)
- [模型生成的伴奏](/home/miaospring/Documents/code/javascript/miaoBBMusic/artifacts/playback-v1/model-review-r18/where-instrumental.wav)
- [参考伴奏](/home/miaospring/Documents/code/javascript/miaoBBMusic/artifacts/playback-v1/model-review-r18/where-reference.wav)

## stay · 130～160 秒

模型相对参考 SI-SDR 7.59 dB；相对原混音改善 -2.75 dB。

- [原混音](/home/miaospring/Documents/code/javascript/miaoBBMusic/artifacts/playback-v1/model-review-r18/stay-original.wav)
- [模型生成的伴奏](/home/miaospring/Documents/code/javascript/miaoBBMusic/artifacts/playback-v1/model-review-r18/stay-instrumental.wav)
- [参考伴奏](/home/miaospring/Documents/code/javascript/miaoBBMusic/artifacts/playback-v1/model-review-r18/stay-reference.wav)

结论：PENDING。未获得人工试听确认，不标记 MODEL-01 通过。
