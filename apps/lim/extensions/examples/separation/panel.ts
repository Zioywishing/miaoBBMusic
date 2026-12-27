import { hexColor4f, taffy, type TaffyStyle } from '@lim/ui-core';
import { fixed, LimNode, type Accessor } from '@lim/signals-runtime';
import { LimText, TextAlign } from '@lim/signals-widgets';
import { cancel, definePanel, set, slider, task } from '../../sdk/panel';

const t = taffy();
const px = t.Dimension.length;
const inset = t.LengthPercentageAuto.length;
const place = (x: number, y: number, w: number, h: number): TaffyStyle => ({
  position: t.Position.Absolute,
  inset: { left: inset(x), top: inset(y) },
  size: { width: px(Math.max(0, w)), height: px(h) },
});
const centered = { justifyContent: t.JustifyContent.Center, alignItems: t.AlignItems.Center };
function surface(w: number, h: number, color: string, radius = 7) {
  return {
    shape: { kind: 'RRect' as const, rect: { x: 0, y: 0, width: w, height: h }, radius },
    underlay: [{ op: 'shape' as const, paint: { antiAlias: true, color: hexColor4f(color) } }],
  };
}
const ms = (value: unknown) => (typeof value === 'number' ? Math.round(value) + ' ms' : '—');
const count = (value: unknown) =>
  typeof value === 'number' && Number.isFinite(value)
    ? String(Math.max(0, Math.floor(value)))
    : '—';
const labels: Record<string, string> = {
  idle: '等待播放',
  preparing: '正在预热',
  warming: '正在预热',
  ready: '模型已就绪',
  processing: '正在分离',
  running: '正在分离',
  buffering: '等待窗口',
  playing: '正在混音',
  disabled: '已停用',
  error: '窗口处理失败',
  stopped: '已停止',
  bypass: '原音直通',
};
definePanel(({ state, width, scope, hit }) => {
  const inner = () => Math.max(1, width() - 28);
  const dark = () => state().dark;
  const ink = () => (dark() ? '#F4F4F4' : '#191919');
  const muted = () => (dark() ? '#BABABA' : '#595959');
  const bg = () => (dark() ? '#1D1D1D' : '#F7F7F7');
  const soft = () => (dark() ? '#343434' : '#E3E3E3');
  const busy = () => state().running;
  const stats = () => state().stats;
  const playback = () => state().playing || !!stats().windowState || !!stats().windowsReady;
  const mode = () => Math.round((state().values[2] ?? 0) * 3);
  const gain = (i: number) => {
    switch (mode()) {
      case 1:
        return i === 0 ? 0 : 1;
      case 2:
        return 1;
      case 3:
        return i === 0 ? 1 : 0;
      default:
        return state().values[i] ?? (i === 0 ? 0 : 1);
    }
  };
  const text = (
    value: Accessor<string>,
    w: Accessor<number>,
    color: Accessor<string>,
    size = 13,
    weight = 500,
    lines = 1,
  ) =>
    LimText(scope, {
      text: value,
      maxWidth: w,
      maxLines: fixed(lines),
      fontSize: fixed(size),
      fontWeight: fixed(weight),
      lineHeight: fixed(size + 6),
      color: () => hexColor4f(color()),
      textAlign: fixed(TextAlign.Left),
    });
  const line = (y: number, value: Accessor<string>, strong = false, lines = 1) =>
    LimNode(
      {
        style: () => place(14, y, inner(), lines * 22),
      },
      text(value, inner, strong ? ink : muted, strong ? 14 : 12, strong ? 650 : 500, lines),
    );

  function preset(title: string, choice: number, x: number) {
    const w = () => Math.max(1, (inner() - 12) / 4);
    return LimNode(
      {
        style: () => ({ ...place(14 + x * (w() + 4), 44, w(), 44), ...centered }),
        visual: () => surface(w(), 44, mode() === choice ? ink() : soft()),
        ...hit(set(2, choice / 3)),
      },
      text(
        () => title,
        w,
        () => (mode() === choice ? bg() : ink()),
        13,
        600,
      ),
    );
  }

  function control(i: number, y: number, title: string) {
    const range = () => Math.max(1, inner() - 16);
    return LimNode(
      { style: () => place(14, y, inner(), 63) },
      LimNode(
        { style: () => place(0, 0, inner() - 56, 21) },
        text(
          () => title,
          () => inner() - 56,
          ink,
          14,
          600,
        ),
      ),
      LimNode(
        {
          style: () => ({
            ...place(inner() - 56, 0, 56, 21),
            justifyContent: t.JustifyContent.End,
          }),
        },
        text(
          () => Math.round(gain(i) * 100) + '%',
          () => 56,
          ink,
          14,
          600,
        ),
      ),
      LimNode(
        {
          style: () => place(0, 19, inner(), 44),
          ...hit(() => (mode() === 0 ? slider(i) : set(2, 0))),
        },
        LimNode({
          style: () => place(8, 20, range(), 4),
          visual: () => surface(range(), 4, dark() ? '#505050' : '#CFCFCF', 2),
        }),
        LimNode({
          style: () => place(8, 20, range() * gain(i), 4),
          visual: () => surface(range() * gain(i), 4, ink(), 2),
        }),
        LimNode({
          style: () => place(range() * gain(i), 14, 16, 16),
          visual: () => surface(16, 16, mode() === 0 ? ink() : muted(), 8),
        }),
      ),
    );
  }

  function test(id: string, title: string, x: number) {
    const w = () => Math.max(1, (inner() - 12) / 3);
    const stop = () => busy() && id === 'window';
    const record = () => id === 'cold' && playback();
    const available = () => stats().ready && !busy() && (!playback() || record());
    return LimNode(
      {
        style: () => ({ ...place(14 + x * (w() + 6), 333, w(), 44), ...centered }),
        visual: () => surface(w(), 44, stop() ? ink() : soft()),
        ...hit(() => (stop() ? cancel() : available() ? task(record() ? 'startup' : id) : null)),
      },
      text(
        () => (stop() ? '取消' : record() ? '启动记录' : title),
        w,
        () => (stop() ? bg() : available() ? ink() : muted()),
        13,
        600,
      ),
    );
  }
  function status() {
    const s = stats();
    if (!s.ready) return '正在连接模型服务';
    if (!s.windowState) return '等待播放器长窗状态';
    return Object.prototype.hasOwnProperty.call(labels, s.windowState)
      ? labels[s.windowState]!
      : String(s.windowState);
  }
  function report() {
    const r = state().task;
    if (busy()) return '正在处理，可取消任务';
    if (typeof r.error === 'string') return r.error;
    if (r.ok !== true)
      return playback() ? '播放优先，仅可查看本次启动记录。' : '点按测速时生成测试信号，不读取媒体。';
    if (r.test === 'window') return '单窗耗时 · ' + ms(r.windowMs);
    if (r.test === 'warm') return '热推理中位数 ' + ms(r.medianMs);
    const cache =
      r.cacheState === 'supplied'
        ? '已提供缓存'
        : r.cacheState === 'created'
          ? '已生成缓存'
          : r.cacheState === 'rebuilt'
            ? '已重建缓存'
            : r.cacheState === 'refreshed'
              ? '已更新缓存'
              : r.cacheState === 'fallback'
                ? '已回退重试'
                : '未缓存';
    return cache + ' · 就绪 ' + ms(r.readyMs);
  }
  const height = 439;
  return {
    height,
    content: LimNode(
      {
        style: () => place(0, 0, width(), height),
        visual: () => surface(width(), height, bg()),
      },
      line(12, status, true),
      preset('伴奏', 1, 0),
      preset('原唱', 2, 1),
      preset('只人声', 3, 2),
      preset('手动', 0, 3),
      control(0, 104, '人声'),
      control(1, 168, '伴奏'),
      line(232, () => (mode() === 0 ? '拖动滑杆调整两轨音量' : '轻点滑杆恢复手动，再拖动调整')),
      LimNode({
        style: () => place(14, 260, inner(), 1),
        visual: () => surface(inner(), 1, soft(), 0),
      }),
      line(
        270,
        () =>
          '就绪窗口 ' +
          count(stats().windowsReady) +
          '    已处理 ' +
          count(stats().processedFrames) +
          ' 帧',
      ),
      line(291, () => '已改变 ' + count(stats().changedFrames) + ' 帧'),
      test('cold', '启动耗时', 0),
      test('warm', '热测 ×3', 1),
      test('window', '测试窗', 2),
      line(388, report, false, 2),
    ),
  };
});
