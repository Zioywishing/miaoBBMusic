import { ClipScope, HitMode, SlotKind, skia, taffy, type SlotHandle } from '@lim/ui-core';
import {
  For,
  LimNode,
  Show,
  computed,
  createSlot,
  fixed,
  type Accessor,
  type Scope,
} from '@lim/signals-runtime';
import { Text } from '../../components/Text';
import { Column, Row } from '../../components/Flex';
import { Image } from '../../components/Image';
import type { GestureHudProjection, PlayerStageProjection } from '../../contracts/player';
import {
  bindMotionMapping,
  type MotionMappingBuilder,
  type MotionValue,
} from '../../native/motionMapping';
import { color4f } from '../../theme/tokens';
import { inInterval } from './danmakuLayout';

type ValueSource = (m: MotionMappingBuilder) => MotionValue;
type ClockSlot = SlotHandle<'vec4'>;

export function displayedMs(
  m: MotionMappingBuilder,
  slot: ClockSlot,
  local?: SlotHandle<'scalar'>,
) {
  const override = m.read(slot, 3);
  const actual = m.select(m.add(override, 1), override, m.read(slot));
  if (!local) return actual;
  const preview = m.read(local);
  return m.select(m.add(preview, 1), preview, actual);
}

export function digit(m: MotionMappingBuilder, value: MotionValue, place: number, base = 10) {
  const integer = m.floor(m.div(value, place));
  return m.sub(integer, m.mul(base, m.floor(m.div(integer, base))));
}

const cell = 20;
const white = color4f('#f8fafc', 224 / 255);
type Part = {
  place: number;
  base?: number;
  min?: number;
  label?: string;
  symbols?: string[];
  width?: number;
};
function partWidth(part: Part) {
  return part.width ?? (part.label ? (part.label === ' / ' ? 12 : 4) : 7);
}
function spanAt(parts: Part[], seconds: number) {
  return parts.reduce((w, p) => w + (seconds >= (p.min ?? 0) ? partWidth(p) : 0), 0);
}

// A column is a pre-laid-out strip. Scrolling it behind a fixed clip changes
// the digit without changing the paragraph, node tree or measured widths.
function columns(scope: Scope, parts: Part[], source: ValueSource, dim = () => false) {
  const t = taffy();
  const span = createSlot(scope, SlotKind.Scalar, 0);
  const slots = parts.map((part) => ({
    ...part,
    width: partWidth(part),
    glyphs: part.symbols ?? (part.label ? [part.label] : Array.from('0123456789')),
    translate: createSlot(scope, SlotKind.Matrix, skia().Matrix.identity()),
    alpha: createSlot(scope, SlotKind.Scalar, 1),
  }));
  bindMotionMapping(scope, (m) => {
    let x: MotionValue = 0;
    const v = source(m);
    for (const s of slots) {
      const visible = s.min ? m.select(m.sub(s.min, v), 0, 1) : 1;
      const y = s.label ? 0 : m.mul(-cell, digit(m, v, s.place, s.base));
      m.write(s.translate.handle, 1, 0, x, 0, 1, y);
      m.write(s.alpha.handle, m.mul(visible, dim() ? 158 / 224 : 1));
      x = m.add(x, m.mul(visible, s.width));
    }
    m.write(span.handle, x);
  });
  const nodes = slots.map((s) =>
    LimNode(
      {
        style: fixed({
          position: t.Position.Absolute,
          inset: { left: t.LengthPercentageAuto.length(0), top: t.LengthPercentageAuto.length(0) },
          size: {
            width: t.Dimension.length(s.width),
            height: t.Dimension.length(cell * s.glyphs.length),
          },
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Column,
        }),
        visual: fixed({
          hit: HitMode.IgnoreSubtree,
          transform: s.translate.handle,
          layer: { opacity: s.alpha.handle },
        }),
      },
      ...s.glyphs.map((text) =>
        Text(scope, {
          text: fixed(text),
          fontWeight: fixed(500),
          fontSize: fixed(12),
          lineHeight: fixed(cell),
          maxLines: fixed(1),
          align: fixed('center'),
          color: fixed(white),
          a11yHidden: fixed(true),
          style: fixed({
            flexShrink: 0,
            size: { width: t.Dimension.length(s.width), height: t.Dimension.length(cell) },
          }),
        }),
      ),
    ),
  );
  return { nodes, span: span.handle };
}
function parts(padded: boolean) {
  return [
    { place: 360000, min: 360000 },
    { place: 36000, min: 36000 },
    { place: 3600, min: 3600 },
    { place: 1, label: ':', min: 3600 },
    { place: 600, base: 6, min: padded ? 0 : 600 },
    { place: 60, base: 10 },
    { place: 1, label: ':' },
    { place: 10, base: 6 },
    { place: 1 },
  ];
}

// Reserve the widest run once per duration. Only the native matrices move as digits carry.
function centered(
  scope: Scope,
  width: Accessor<number>,
  runs: ReturnType<typeof columns>[],
  opacity?: SlotHandle<'scalar'>,
) {
  const t = taffy();
  const shifts = runs.map(() => createSlot(scope, SlotKind.Matrix, skia().Matrix.identity()));
  bindMotionMapping(scope, (m) => {
    const spans = runs.map((run) => m.read(run.span));
    const total = spans.reduce((a, b) => m.add(a, b));
    let x = m.mul(m.sub(width(), total), 0.5);
    shifts.forEach((shift, i) => {
      m.write(shift.handle, 1, 0, x, 0, 1, 0);
      x = m.add(x, spans[i]!);
    });
  });
  return LimNode(
    {
      style: () => ({
        position: t.Position.Relative,
        flexShrink: 0,
        size: { width: t.Dimension.length(width()), height: t.Dimension.length(cell) },
      }),
      visual: fixed({
        hit: HitMode.IgnoreSubtree,
        clip: ClipScope.Children,
        ...(opacity ? { layer: { opacity } } : {}),
      }),
    },
    ...runs.map((run, i) =>
      LimNode(
        {
          style: fixed({
            position: t.Position.Absolute,
            inset: {
              left: t.LengthPercentageAuto.length(0),
              top: t.LengthPercentageAuto.length(0),
            },
            size: { width: t.Dimension.percent(1), height: t.Dimension.length(cell) },
          }),
          visual: fixed({ hit: HitMode.IgnoreSubtree, transform: shifts[i]!.handle }),
        },
        ...run.nodes,
      ),
    ),
  );
}

export function PlaybackTime(
  scope: Scope,
  value: ValueSource,
  opts: {
    total?: ClockSlot;
    showTotal?: Accessor<boolean>;
    pip?: Accessor<boolean>;
    padded?: boolean;
    durationMs?: Accessor<number>;
  } = {},
) {
  const t = taffy();
  const digits = parts(!!opts.padded);
  const elapsed = columns(scope, digits, (m) => m.floor(m.div(m.max(0, value(m)), 1000)));
  const duration = opts.durationMs;
  if (duration && !opts.total)
    return centered(
      scope,
      computed(() => spanAt(digits, duration() / 1000)),
      [elapsed],
    );
  const fill = fixed({
    position: t.Position.Absolute,
    inset: { left: t.LengthPercentageAuto.length(0), top: t.LengthPercentageAuto.length(0) },
    size: { width: t.Dimension.percent(1), height: t.Dimension.length(cell) },
  });
  return LimNode(
    {
      style: fixed({
        position: t.Position.Relative,
        size: {
          width: t.Dimension.percent(1),
          height: t.Dimension.length(cell),
        },
        flexShrink: 0,
      }),
      visual: fixed({ hit: HitMode.IgnoreSubtree, clip: ClipScope.Children }),
    },
    ...elapsed.nodes,
    Show({
      when: () => opts.total && (opts.showTotal?.() ?? true),
      children: (child) => {
        const total = columns(
          child,
          [{ place: 1, label: ' / ' }, ...parts(!!opts.padded)],
          (m) => m.floor(m.div(m.read(opts.total!, 1), 1000)),
          () => !opts.pip?.(),
        );
        const matrix = createSlot(child, SlotKind.Matrix, skia().Matrix.identity());
        bindMotionMapping(child, (m) =>
          m.write(matrix.handle, 1, 0, m.read(elapsed.span), 0, 1, 0),
        );
        return LimNode(
          { style: fill, visual: fixed({ hit: HitMode.IgnoreSubtree, transform: matrix.handle }) },
          ...total.nodes,
        );
      },
    }),
  );
}

export function paddedTimeWidth(durationMs: number) {
  return spanAt(parts(true), durationMs / 1000);
}

export function ChapterReadout(
  stage: Accessor<PlayerStageProjection>,
  value: ValueSource,
  box: { width: Accessor<number>; height?: Accessor<number> },
) {
  const t = taffy();
  const chapters = computed(() =>
    stage().chapters.map((ch, i, all) => ({
      ...ch,
      to: all[i + 1]?.fromMs ?? stage().durationMs + 1,
    })),
  );
  return LimNode(
    {
      style: () => ({
        position: t.Position.Relative,
        size: {
          width: t.Dimension.length(box.width()),
          height: t.Dimension.length(box.height?.() ?? cell),
        },
      }),
      visual: fixed({ clip: ClipScope.Children, hit: HitMode.IgnoreSubtree }),
    },
    For({
      each: chapters,
      key: (c) => c.fromMs + ':' + c.to,
      children: (scope, ch) => {
        const alpha = createSlot(scope, SlotKind.Scalar, 0);
        bindMotionMapping(scope, (m) =>
          m.write(alpha.handle, inInterval(m, value(m), ch().fromMs, ch().to)),
        );
        return LimNode(
          {
            style: fixed({
              position: t.Position.Absolute,
              inset: {
                left: t.LengthPercentageAuto.length(0),
                top: t.LengthPercentageAuto.length(0),
              },
              size: { width: t.Dimension.percent(1), height: t.Dimension.percent(1) },
            }),
            visual: fixed({ hit: HitMode.IgnoreSubtree, layer: { opacity: alpha.handle } }),
          },
          box.height
            ? Image(scope, {
                assetKey: () => ch().coverAsset ?? '',
                role: fixed('scrub'),
                width: box.width,
                height: box.height,
                radius: fixed(7),
                fit: fixed('cover'),
              })
            : Text(scope, {
                text: () => ch().title,
                align: fixed('center'),
                style: fixed({
                  size: { width: t.Dimension.percent(1), height: t.Dimension.length(cell) },
                }),
                color: fixed(white),
                fontSize: fixed(12),
                maxLines: fixed(1),
                ellipsis: fixed(true),
              }),
        );
      },
    }),
  );
}

export function GestureReadout(
  scope: Scope,
  gesture: ClockSlot,
  playback: ClockSlot,
  hud: Accessor<GestureHudProjection>,
  stage: Accessor<PlayerStageProjection>,
) {
  const t = taffy();
  const value: ValueSource = (m) => m.read(gesture, 1);
  const label = (text: string) =>
    Text(scope, {
      text: fixed(text),
      color: fixed(white),
      fontSize: fixed(14),
      fontWeight: fixed(600),
      maxLines: fixed(1),
    });
  if (hud().mode === 'seek') {
    const digits = parts(true);
    const separator = { place: 1, label: ' / ' };
    const open = { place: 1, label: ' (', width: 8 };
    const close = { place: 1, label: ')' };
    const sign = { place: 1, symbols: ['+', '-', '±'], width: 10 };
    const punctuation = spanAt([separator, open, sign, close], 0);
    const width = computed(() => {
      const ms = stage().durationMs;
      return 2 * spanAt(digits, ms / 1000) + spanAt(digits, (ms + 500) / 1000) + punctuation;
    });
    const elapsed = columns(scope, digits, (m) => m.floor(m.div(m.max(0, value(m)), 1000)));
    const total = columns(scope, [separator, ...digits, open], (m) =>
      m.floor(m.div(m.max(0, m.read(playback, 1)), 1000)),
    );
    const polarity = columns(scope, [sign], (m) => {
      const d = m.read(gesture, 2);
      return m.select(m.sub(500, m.abs(d)), 2, m.select(d, 0, 1));
    });
    const delta = columns(scope, [...digits, close], (m) =>
      m.floor(m.div(m.add(500, m.abs(m.read(gesture, 2))), 1000)),
    );
    return Column(
      scope,
      { align: 'center' },
      centered(scope, width, [elapsed, total, polarity, delta]),
      Show({
        when: () => stage().chapters.length > 0,
        children: () => ChapterReadout(stage, value, { width }),
      }),
    );
  }
  const pct: ValueSource = (m) => m.round(m.mul(100, m.clamp(value(m), 0, 1)));
  const percentParts = [
    { place: 100, min: 100 },
    { place: 10, min: 10 },
    { place: 1 },
    { place: 1, label: '%', width: 12 },
  ];
  const number = columns(scope, percentParts, pct);
  const width = spanAt(percentParts, 100);
  const volume = hud().mode === 'volume';
  const alpha = createSlot(scope, SlotKind.Scalar, 1),
    muted = createSlot(scope, SlotKind.Scalar, 0);
  bindMotionMapping(scope, (m) => {
    const audible = volume ? m.select(pct(m), 1, 0) : 1;
    m.write(alpha.handle, audible);
    m.write(muted.handle, m.sub(1, audible));
  });
  return Row(
    scope,
    { align: 'center' },
    label(volume ? '音量 ' : '亮度 '),
    LimNode(
      {
        style: fixed({
          size: { width: t.Dimension.length(width), height: t.Dimension.length(cell) },
        }),
      },
      LimNode(
        {
          style: fixed({
            position: t.Position.Absolute,
            size: { width: t.Dimension.length(width), height: t.Dimension.length(cell) },
            alignItems: t.AlignItems.Center,
            justifyContent: t.JustifyContent.Center,
          }),
          visual: fixed({ layer: { opacity: muted.handle } }),
        },
        label('静音'),
      ),
      centered(scope, () => width, [number], alpha.handle),
    ),
  );
}
