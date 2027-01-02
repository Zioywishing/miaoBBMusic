import { HitMode, SlotKind, skia, taffy, type SlotHandle } from '@lim/ui-core';
import {
  For,
  LimNode,
  computed,
  createSlot,
  fixed,
  type Scope,
  type Accessor,
} from '@lim/signals-runtime';
import type { MediaCue, TracksWindow } from '../../contracts/tracks';
import type { PlayerStageProjection } from '../../contracts/player';
import { hostStageSurface, type GlyphRun } from '../../native/stageSurface';
import { bindMotionMapping, type MotionMappingBuilder } from '../../native/motionMapping';
import { color4f } from '../../theme/tokens';
import { inInterval, shapeRuns } from './danmakuLayout';

export function subtitleRuns(window: TracksWindow, width: number) {
  const { primary, secondary, from, to } = window;
  const edges = new Set([from, to]);
  for (const line of [...primary, ...secondary]) {
    if (line.from > from && line.from < to) edges.add(line.from);
    if (line.to > from && line.to < to) edges.add(line.to);
  }
  const sorted = [...edges].sort((a, b) => a - b);
  function at(lines: readonly MediaCue[], t: number) {
    for (let i = lines.length - 1; i >= 0; i--) {
      const line = lines[i]!;
      if (line.from <= t && line.to > t) return line.text;
    }
    return '';
  }
  const intervals: MediaCue[] = [];
  for (let i = 1; i < sorted.length; i++) {
    const t = sorted[i - 1]!,
      end = sorted[i]!;
    const a = at(primary, t),
      b = at(secondary, t);
    const text = a && b && a !== b ? a + '\n' + b : a || b;
    if (!text) continue;
    const last = intervals[intervals.length - 1];
    if (last && last.text === text && last.to === t) last.to = end;
    else intervals.push({ text, from: t, to: end });
  }
  return intervals.map((cue) => {
    const run: GlyphRun = {
      text: cue.text,
      width: Math.ceil(width * 0.91),
      font: 'Noto Sans CJK SC',
      weight: 700,
      size: Math.max(15, Math.min(26, width / 43)),
      center: true,
      color: 0xffffffff,
      lines: 0,
      outline: 0,
      stroke: 0,
    };
    return { ...cue, run };
  });
}

export function glyphNode(run: GlyphRun, width: number, height: number, x = 0, y = 0) {
  const t = taffy();
  return LimNode({
    style: fixed({
      position: t.Position.Absolute,
      inset: { left: t.LengthPercentageAuto.length(x), top: t.LengthPercentageAuto.length(y) },
      size: { width: t.Dimension.length(width), height: t.Dimension.length(height) },
    }),
    onMountNode(node) {
      hostStageSurface()?.attachRun?.(node, run);
    },
  });
}

export function subtitleTransform(
  m: MotionMappingBuilder,
  rect: SlotHandle<'vec4'>,
  alpha: SlotHandle<'scalar'>,
  matrix: SlotHandle<'matrix'>,
  width: number,
  box: number,
  textHeight: number,
) {
  const w = m.read(rect, 2),
    h = m.read(rect, 3);
  const scale = m.clamp(m.div(w, Math.max(1, width)), 0.65, 1.6);
  const lift = m.lerp(m.mul(h, 0.06), m.clamp(m.mul(h, 0.22), 42, 90), m.read(alpha));
  const x = m.add(m.read(rect), m.mul(0.5, m.sub(w, m.mul(box, scale))));
  const y = m.add(m.read(rect, 1), m.max(0, m.sub(m.sub(h, m.mul(textHeight, scale)), lift)));
  m.write(matrix, scale, 0, x, 0, scale, m.sub(y, m.mul(2, scale)));
}

export interface MediaLayerProps {
  stage: Accessor<PlayerStageProjection>;
  width: Accessor<number>;
  height: Accessor<number>;
  rect: SlotHandle<'vec4'>;
  playback: SlotHandle<'vec4'>;
  origin: SlotHandle<'vec4'>;
  bars: SlotHandle<'scalar'>;
}

export function SubtitleLayer(p: MediaLayerProps) {
  const t = taffy();
  const rows = computed(() => {
    const st = p.stage(),
      w = st.tracksWindow,
      width = p.width();
    if (!st.active || st.live || !st.subtitlesEnabled || !w || width <= 0) return [];
    const cues = subtitleRuns(w, width);
    const metrics = shapeRuns(cues.map((c) => c.run));
    return cues.map((c, i) => ({
      ...c,
      width,
      box: Math.min(width, metrics[i]!.width + 16),
      height: metrics[i]!.height,
    }));
  });
  return For({
    each: rows,
    key: (c) => JSON.stringify(c),
    children: (scope: Scope, item) => {
      const row = item();
      const alpha = createSlot(scope, SlotKind.Scalar, 0);
      const matrix = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
      bindMotionMapping(scope, (m) => {
        m.write(alpha.handle, inInterval(m, m.read(p.playback), row.from, row.to));
        subtitleTransform(m, p.rect, p.bars, matrix.handle, row.width, row.box, row.height);
      });
      return LimNode(
        {
          style: fixed({
            position: t.Position.Absolute,
            inset: {
              left: t.LengthPercentageAuto.length(0),
              top: t.LengthPercentageAuto.length(0),
            },
            size: {
              width: t.Dimension.length(row.box),
              height: t.Dimension.length(row.height + 4),
            },
          }),
          visual: fixed({
            hit: HitMode.IgnoreSubtree,
            transform: matrix.handle,
            layer: { opacity: alpha.handle },
            shape: { kind: 'SelfRRect', radius: 5 },
            underlay: [
              { op: 'shape', paint: { color: color4f('#000000', 168 / 255), antiAlias: true } },
            ],
          }),
        },
        glyphNode(row.run, row.run.width, row.height, (row.box - row.run.width) / 2, 2),
      );
    },
  });
}
