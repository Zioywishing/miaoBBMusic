import { hexColor4f, taffy, type TaffyStyle } from '@lim/ui-core';
import { fixed, LimNode, type Accessor, type LimChild } from '@lim/signals-runtime';
import { LimText, TextAlign } from '@lim/signals-widgets';
import { cancel, definePanel, set, slider, task } from '../../sdk/panel';

const t = taffy();
const px = t.Dimension.length;
const inset = t.LengthPercentageAuto.length;
const absolute = (x: number, y: number, w: number, h: number): TaffyStyle => ({
  position: t.Position.Absolute,
  inset: { left: inset(x), top: inset(y) },
  size: { width: px(Math.max(0, w)), height: px(h) },
});

const mint = '#6BF3CE';
const white = '#EEF4FF';
const dim = '#A6B9CC';
const height = 304;

definePanel(({ state, width, scope, hit }) => {
  const inner = () => width() - 40;
  const value = (i: number) => state().values[i] ?? 0;
  const round = (w: number, h: number, r: number, color: string) => ({
    shape: { kind: 'RRect' as const, rect: { x: 0, y: 0, width: w, height: h }, radius: r },
    underlay: [{ op: 'shape' as const, paint: { antiAlias: true, color: hexColor4f(color) } }],
  });

  function label(
    text: Accessor<string>,
    size: number,
    color: string,
    max: Accessor<number>,
    weight = 500,
  ): LimChild {
    return LimText(scope, {
      text,
      maxWidth: max,
      maxLines: fixed(1),
      fontSize: fixed(size),
      fontWeight: fixed(weight),
      lineHeight: fixed(size + 6),
      color: fixed(hexColor4f(color)),
      textAlign: fixed(TextAlign.Left),
    });
  }

  function control(index: number, y: number, title: string, scale: number) {
    const accent = index === 0 ? mint : '#B5A4FF';
    return LimNode(
      { style: () => absolute(20, y, inner(), 58) },
      LimNode(
        { style: () => absolute(0, 0, inner() - 52, 22) },
        label(
          () => title,
          14,
          white,
          () => inner() - 52,
          600,
        ),
      ),
      LimNode(
        {
          style: () => ({
            ...absolute(inner() - 52, 0, 52, 22),
            justifyContent: t.JustifyContent.End,
          }),
        },
        label(
          () => Math.round(value(index) * scale) + '%',
          14,
          accent,
          () => 52,
          700,
        ),
      ),
      LimNode(
        { style: () => absolute(0, 14, inner(), 44), ...hit(slider(index)) },
        LimNode({
          style: () => absolute(0, 19, inner(), 6),
          visual: () => round(inner(), 6, 3, '#394052'),
        }),
        LimNode({
          style: () => absolute(0, 19, inner() * value(index), 6),
          visual: () => round(inner() * value(index), 6, 3, accent),
        }),
        LimNode({
          style: () => absolute(inner() * value(index) - 8, 14, 16, 16),
          visual: () => round(16, 16, 8, white),
        }),
      ),
    );
  }

  const result = () => {
    const { running, task: report, playing, stats } = state();
    if (running) return '正在测量 · 可以关闭面板';
    if (typeof report.rmsDb === 'number' && typeof report.peakDb === 'number') {
      return 'RMS ' + report.rmsDb + '    峰值 ' + report.peakDb + ' dBFS';
    }
    if (typeof report.message === 'string') return report.message;
    if (!stats.ready) return '正在连接插件';
    return playing ? '测量输出音频的均方根和峰值' : '播放时可测量输出电平';
  };
  const presetWidth = () => (inner() - 16) / 3;
  const centered = { alignItems: t.AlignItems.Center, justifyContent: t.JustifyContent.Center };
  return {
    height,
    content: LimNode(
      {
        style: () => absolute(0, 0, width(), height),
        visual: () => round(width(), height, 18, '#181F2D'),
      },
      LimNode(
        { style: () => absolute(20, 15, inner() - 76, 24) },
        label(
          () => 'PRISM  /  M·S',
          14,
          mint,
          () => inner() - 76,
          700,
        ),
      ),
      // A pair of signal lobes expands with the side gain.
      ...Array.from({ length: 13 }, (_, i) => {
        const distance = Math.abs(i - 6);
        const bar = () => 4 + 17 * Math.exp(-0.55 * (distance - value(0) * 5) ** 2);
        return LimNode({
          style: () => absolute(width() - 84 + i * 5, 25 - bar() / 2, 3, bar()),
          visual: () => round(3, bar(), 1.5, i < 6 ? mint : '#B5A4FF'),
        });
      }),
      control(0, 52, '声场宽度', 200),
      ...[0, 0.5, 0.85].map((v, i) =>
        LimNode(
          {
            style: () => ({
              ...absolute(20 + i * (presetWidth() + 8), 106, presetWidth(), 38),
              ...centered,
            }),
            visual: () =>
              round(presetWidth(), 38, 10, Math.abs(value(0) - v) < 0.001 ? '#285B58' : '#2B3445'),
            ...hit(set(0, v)),
          },
          label(() => ['单声道', '原宽', '开阔'][i]!, 13, white, presetWidth),
        ),
      ),
      control(1, 159, '输出音量', 100),
      LimNode(
        {
          style: () => ({ ...absolute(20, 216, inner(), 44), ...centered }),
          visual: () => round(inner(), 44, 12, state().running ? '#FBC7AA' : mint),
          ...hit(() => (state().running ? cancel() : task('profile'))),
        },
        label(() => (state().running ? '取消测量' : '测量 5 秒电平'), 14, '#122438', inner, 700),
      ),
      LimNode(
        { style: () => ({ ...absolute(20, 265, inner(), 28), ...centered }) },
        label(result, 12, dim, inner),
      ),
    ),
  };
});
