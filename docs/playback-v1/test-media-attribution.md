> 历史方案：当前 Web 流水线以 [plugin-pipeline](../plugin-pipeline/README.md) 为准，本文不再作为实现或验收约束。

# 真实分轨评测素材来源

素材只作为开发验收输入，不随应用发行。混音、裁剪、采样率转换和分离结果均属于评测生成的修改版本。

| 素材 | 作者及来源 | 音频授权 | 用途 |
| --- | --- | --- | --- |
| Rich — instrumental stems | [Hans Atom，ccMixter 32556](https://ccmixter.org/files/hansatom/32556) | [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/) | 乐器参考信号；压缩包中的 choir/vocoder 单独视为人声处理轨 |
| Rich — a cappella | [Adisa McKenzie，ccMixter 28618](https://ccmixter.org/files/adisa/28618) | [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/) | 真实人声参考信号 |

授权依据是各作品页面的音频许可栏，不是网站页脚的文字/图片许可。保留原作者、作品名、来源链接、许可链接；评测混音不冒充作者发行的原混音。下载元数据保存在 `artifacts/playback-v1/quality-source/`，冻结数据集时另存原始及派生文件 SHA-256、混音参数、裁剪时间。

截至当前仅确定首个来源组合，尚未建立完整多曲质量基线，也未据此宣布 MODEL-01 通过。

补充素材（尚未全部完成质量测量）：

| 素材 | 作者及来源 | 音频授权 | 用途 |
| --- | --- | --- | --- |
| Where you are now — instrumental stems | [Hans Atom，42021](https://ccmixter.org/files/hansatom/42021)，Featuring WolfFly | [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/) | 第二组真实乐器轨；choir 不并入纯伴奏参考 |
| [Rhiannon] Where You Are Now Acapella | [Ascension / Rhiannon Delpero（WolfFly），27734](https://ccmixter.org/files/ascension/27734) | [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/) | 第二组人声参考，CombinedPreview 作为修改混音输入，不冒充原版完整编曲 |
| Stay (for this Moment) — mix and stems | [Madam Snowflake，30378](https://ccmixter.org/files/snowflake/30378)，Featuring spinningmerkaba、DJRCHIVE、PorchCat | [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/) | 第三组完整歌曲、钢琴/吉他/Harmonium 与 Pella 评测输入 |
| Reach Out (Stems) | [spinningmerkaba，32919](https://ccmixter.org/files/jlbrock44/32919) | [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/) | 备用乐器素材，当前未纳入冻结测试集 |

Reach Out 原作人声条目 32917 的许可为 CC BY-NC，与乐器条目不同，当前仅保留元数据，未下载或纳入测试。不能把伴奏页面的许可套用到另一人声条目。所有新增元数据、下载 SHA-256 保存在 `artifacts/playback-v1/quality-source/`。
