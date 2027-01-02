import {
  HitMode,
  SlotKind,
  skia,
  taffy,
  type NodeHandle,
  type SlotHandle,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import {
  For,
  LimNode,
  Show,
  computed,
  createSlot,
  fixed,
  shallowArrayEqual,
  signal,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { ElevationShadow } from '../../components/ElevationShadow';
import { Text } from '../../components/Text';
import type { PlayerStageProjection } from '../../contracts/player';
import { observeNodeLayout } from '../../native/layoutMeasure';
import { createScalarTweenController } from '../../native/motion';
import {
  bindMotionMapping,
  type MotionMappingBuilder,
  type MotionValue,
} from '../../native/motionMapping';
import { displayedMs } from './PlaybackTime';
import { DURATION } from '../../theme/motion';
import { HIT_TARGET_MIN, color4f } from '../../theme/tokens';

export const THUMB_SIZE = 12;
const cy = HIT_TARGET_MIN / 2;
const CTA = '#edeef0';
const BASE = '#0e0f12';

interface TrackProps {
  readonly playbackSlot: SlotHandle<'vec4'>;
  readonly widthDeltaSlot: SlotHandle<'scalar'>;
  readonly width: Accessor<number>;
  readonly stage: Accessor<
    Pick<PlayerStageProjection, 'coarse' | 'durationMs' | 'chapters' | 'loopA' | 'loopB' | 'pip'>
  >;
  readonly scrubSlot: SlotHandle<'scalar'>;
  readonly expanded: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly hitRect: SlotHandle<'vec4'>;
  readonly dpr?: Accessor<number> | undefined;
  readonly dark?: Accessor<boolean> | undefined;
  readonly played?: (node: NodeHandle | null) => void;
  readonly buffered?: (node: NodeHandle | null) => void;
  readonly thumb?: (node: NodeHandle | null) => void;
}

export function timelineWidth(
  m: MotionMappingBuilder,
  measured: number,
  delta: SlotHandle<'scalar'>,
) {
  return m.max(1, m.add(measured, m.read(delta)));
}

export function TimelineTrack(scope: Scope, p: TrackProps): LimChild {
  const t = taffy();
  const initial = untrack(p.expanded) ? 1 : 0;
  const hover = createSlot(scope, SlotKind.Scalar, initial);
  const tween = createScalarTweenController(scope, hover.handle, {
    initial,
    curve: 'ease',
    durationSecs: DURATION.micro / 1000,
  });
  watch(
    scope,
    () => [p.expanded(), p.reduced()] as const,
    ([on, reduced]) => {
      if (reduced) tween.snap(on ? 1 : 0);
      else
        tween.start(on ? 1 : 0, {
          durationSecs: DURATION.micro / 1000,
          curve: 'ease',
          reducedMotion: false,
        });
    },
    { equals: shallowArrayEqual },
  );
  const rect = (owner: Scope) => createSlot(owner, SlotKind.Vec4, [0, 0, 0, 0]).handle;
  const rail = rect(scope),
    buffered = rect(scope),
    played = rect(scope);
  const radius = createSlot(scope, SlotKind.Scalar, 1.5).handle;
  const thumbMatrix = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity()).handle;
  const thumbOpacity = createSlot(scope, SlotKind.Scalar, 0).handle;
  const coarse = computed(() => p.stage().coarse);
  const width = (m: MotionMappingBuilder) => timelineWidth(m, p.width(), p.widthDeltaSlot);
  const ratio = (m: MotionMappingBuilder, ms: MotionValue) => {
    const duration = m.read(p.playbackSlot, 1);
    return m.select(duration, m.clamp(m.div(ms, m.max(1, duration)), 0, 1), 0);
  };
  bindMotionMapping(scope, (m) => {
    const w = width(m),
      amount = m.read(hover.handle);
    const r = m.add(1.5, amount);
    const progress = ratio(m, displayedMs(m, p.playbackSlot, p.scrubSlot));
    const top = m.sub(cy, r),
      h = m.mul(r, 2);
    m.write(p.hitRect, 0, 0, w, HIT_TARGET_MIN);
    m.write(radius, r);
    m.write(rail, 0, top, w, h);
    m.write(buffered, 0, top, m.mul(w, ratio(m, m.read(p.playbackSlot, 2))), h);
    m.write(played, 0, top, m.mul(w, progress), h);
    const alpha = coarse() ? 1 : amount;
    const scale = m.lerp(0.85, 1, alpha);
    const inset = m.mul(THUMB_SIZE / 2, m.sub(1, scale));
    const x = m.mul(m.max(0, m.sub(w, THUMB_SIZE)), progress);
    m.write(thumbOpacity, alpha);
    m.write(thumbMatrix, scale, 0, m.add(x, inset), 0, scale, inset);
  });

  const overlay = fixed<TaffyStyle>({
    position: t.Position.Absolute,
    inset: { left: t.LengthPercentageAuto.length(0), top: t.LengthPercentageAuto.length(0) },
    size: { width: t.Dimension.percent(1), height: t.Dimension.percent(1) },
  });
  const fill = (
    box: SlotHandle<'vec4'>,
    r: number | SlotHandle<'scalar'>,
    color: string,
    alpha: number,
    onNode?: (n: NodeHandle | null) => void,
  ) =>
    LimNode({
      style: overlay,
      visual: fixed<VisualSpec>({
        hit: HitMode.IgnoreSubtree,
        shape: { kind: 'SlotRRect', rect: box, radius: r },
        content: [{ op: 'shape', paint: { color: color4f(color, alpha), antiAlias: true } }],
      }),
      onMountNode: (h) => onNode?.(h),
      onUnmountNode: () => onNode?.(null),
    });
  const chapters = computed(() => {
    const st = p.stage();
    if (st.pip) return [];
    return st.chapters
      .filter((ch) => ch.fromMs > 0 && ch.fromMs < st.durationMs)
      .map((ch, i) => ({ fromMs: ch.fromMs, key: `${ch.fromMs}:${i}` }));
  });
  const loopA = computed(() =>
    !p.stage().pip && p.stage().durationMs > 0 ? p.stage().loopA : null,
  );
  const loopB = computed(() => (loopA() !== null ? p.stage().loopB : null));
  const marker = (label: string, time: Accessor<number | null>) =>
    Show({
      when: () => time() !== null,
      children: (owner) => {
        const matrix = createSlot(owner, SlotKind.Matrix, skia().Matrix.identity()).handle;
        const measured = signal(0);
        let stop: (() => void) | undefined;
        owner.onCleanup(() => stop?.());
        bindMotionMapping(owner, (m) => {
          const x = m.mul(width(m), ratio(m, time() ?? 0));
          m.write(
            matrix,
            1,
            0,
            m.sub(x, measured() / 2),
            0,
            1,
            m.sub(cy - 20.7, m.read(hover.handle)),
          );
        });
        return LimNode(
          {
            style: fixed<TaffyStyle>({
              position: t.Position.Absolute,
              inset: {
                left: t.LengthPercentageAuto.length(0),
                top: t.LengthPercentageAuto.length(0),
              },
              display: t.Display.Flex,
              alignItems: t.AlignItems.Center,
              size: { height: t.Dimension.length(14.04) },
              padding: {
                left: t.LengthPercentage.length(4.8),
                right: t.LengthPercentage.length(4.8),
              },
            }),
            visual: fixed<VisualSpec>({
              hit: HitMode.IgnoreSubtree,
              transform: matrix,
              shape: { kind: 'SelfRRect', radius: 4 },
              underlay: [{ op: 'shape', paint: { color: color4f(CTA), antiAlias: true } }],
            }),
            onMountNode: (h) => {
              stop = observeNodeLayout(h, (box) => measured(box.width));
            },
            onUnmountNode: () => stop?.(),
          },
          Text(owner, {
            text: fixed(label),
            fontSize: fixed(10.4),
            fontWeight: fixed(700),
            color: fixed(color4f(BASE)),
            maxLines: fixed(1),
          }),
        );
      },
    });
  return [
    fill(rail, radius, '#ffffff', 0.22),
    fill(buffered, radius, '#ffffff', 0.34, p.buffered),
    fill(played, radius, '#f2f3f5', 1, p.played),
    For({
      each: chapters,
      key: (ch) => ch.key,
      children: (child, ch) => {
        const box = rect(child);
        bindMotionMapping(child, (m) => {
          const x = m.mul(width(m), m.clamp(ratio(m, ch().fromMs), 0.005, 0.995));
          const h = m.lerp(5, 7.2, m.read(hover.handle));
          m.write(box, m.sub(x, 0.75), m.sub(cy, m.mul(h, 0.5)), 1.5, h);
        });
        return fill(box, 0.75, BASE, 0.72);
      },
    }),
    Show({
      when: () => loopB() !== null,
      children: (child) => {
        const range = rect(child),
          r = createSlot(child, SlotKind.Scalar, 2.5).handle;
        bindMotionMapping(child, (m) => {
          const w = width(m),
            start = ratio(m, loopA() ?? 0),
            end = ratio(m, loopB() ?? 0);
          const half = m.add(2.5, m.read(hover.handle));
          m.write(r, half);
          m.write(
            range,
            m.mul(w, start),
            m.sub(cy, half),
            m.mul(w, m.max(0.005, m.sub(end, start))),
            m.mul(2, half),
          );
        });
        return fill(range, r, CTA, 0.68);
      },
    }),
    marker('A', loopA),
    marker('B', loopB),
    LimNode(
      {
        style: fixed<TaffyStyle>({
          position: t.Position.Absolute,
          inset: {
            left: t.LengthPercentageAuto.length(0),
            top: t.LengthPercentageAuto.length(cy - THUMB_SIZE / 2),
          },
          size: { width: t.Dimension.length(THUMB_SIZE), height: t.Dimension.length(THUMB_SIZE) },
        }),
        visual: fixed<VisualSpec>({
          hit: HitMode.IgnoreSubtree,
          transform: thumbMatrix,
          layer: { opacity: thumbOpacity },
          shape: { kind: 'SelfRRect', radius: THUMB_SIZE / 2 },
          content: [{ op: 'shape', paint: { color: color4f('#ffffff'), antiAlias: true } }],
        }),
        onMountNode: (h) => p.thumb?.(h),
        onUnmountNode: () => p.thumb?.(null),
      },
      ElevationShadow(scope, {
        level: fixed('thumb'),
        dark: p.dark ?? fixed(true),
        dpr: p.dpr,
        width: fixed(THUMB_SIZE),
        height: fixed(THUMB_SIZE),
        radius: fixed(THUMB_SIZE / 2),
      }),
    ),
  ];
}
