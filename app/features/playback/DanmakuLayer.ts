import { HitMode, SlotKind, engine, skia, taffy } from '@lim/ui-core';
import {
  For,
  LimNode,
  NativeResourcePhase,
  computed,
  createSlot,
  fixed,
  signal,
  untrack,
  watch,
  type Scope,
} from '@lim/signals-runtime';
import type { CommentRecord } from '../../contracts/danmaku';
import { hostStageSurface } from '../../native/stageSurface';
import { bindMotionMapping } from '../../native/motionMapping';
import { createScalarTweenController } from '../../native/motion';
import { DURATION } from '../../theme/motion';
import { color4f } from '../../theme/tokens';
import { glyphNode, type MediaLayerProps } from './SubtitleLayer';
import { layoutComments, trajectory, shapeRuns, inInterval } from './danmakuLayout';

export function createCommentLayer(scope: Scope, p: MediaLayerProps) {
  const t = taffy();
  const visible = () =>
    p.stage().active && p.stage().danmakuEnabled && (!p.stage().live || p.stage().showDanmaku);
  const initial = untrack(visible) ? 1 : 0;
  const opacity = createSlot(scope, SlotKind.Scalar, initial);
  const tween = createScalarTweenController(scope, opacity.handle, {
    initial,
    curve: 'smooth',
    durationSecs: DURATION.micro / 1000,
  });
  let room = '',
    last = 0;
  let history: CommentRecord[] = [];
  const rows = signal<ReturnType<typeof layoutComments>>([]);
  watch(
    scope,
    () => [p.stage(), p.width(), p.height()] as const,
    ([st, width, height]) => {
      const live = st.live,
        window = live ? st.liveWindow : st.tracksWindow;
      if (!st.active || width <= 0 || height <= 0) {
        rows([]);
        history = [];
        room = '';
        last = 0;
        return;
      }
      if (!window) {
        if (visible()) rows([]);
        return;
      }
      let records: readonly CommentRecord[] = st.tracksWindow?.comments ?? [];
      let from = st.tracksWindow?.from ?? 0;
      if (live && st.liveWindow) {
        const batch = st.liveWindow;
        if (room !== batch.room || (batch.comments[batch.comments.length - 1]?.id ?? last) < last) {
          history = [];
          last = 0;
          room = batch.room;
        }
        from = engine().getSlot(p.origin)[2];
        history = history.filter((r) => from - r.time <= 20000);
        for (const msg of batch.comments) {
          if (msg.id <= last) continue;
          last = msg.id;
          if (st.paused || !visible()) continue;
          history.push({
            id: msg.id,
            mode: 'scroll',
            own: msg.isSelf,
            time: from,
            text: msg.text,
            rgb: /^#[a-fA-F0-9]{6}$/.test(msg.color)
              ? Number.parseInt(msg.color.slice(1), 16)
              : 0xffffff,
          });
        }
        history = history.slice(-120);
        records = history;
      }
      if (!visible()) return;
      rows(
        layoutComments(
          records,
          window.style,
          width,
          height,
          !live && st.subtitlesEnabled,
          live,
          st.reduced,
          from,
        ),
      );
    },
    { immediate: true },
  );
  watch(
    scope,
    () => [visible(), p.stage().reduced] as const,
    ([on, reduced]) => {
      function settle() {
        if (!untrack(visible)) {
          history = [];
          rows([]);
        }
      }
      if (reduced) {
        tween.snap(on ? 1 : 0);
        settle();
      } else
        tween.start(
          on ? 1 : 0,
          { curve: 'smooth', reducedMotion: false, durationSecs: DURATION.micro / 1000 },
          settle,
        );
    },
    { equals: (a, b) => a[0] === b[0] && a[1] === b[1] },
  );
  const window = computed(() => {
    const st = p.stage();
    const range = st.live ? null : st.tracksWindow;
    const moving = rows();
    return [
      range?.from ?? 0,
      range?.to ?? 0,
      moving[0]?.from ?? 0,
      moving.reduce((end, b) => Math.max(end, b.to), 0),
    ] as const;
  });
  const absolute = (width: number, height: number) =>
    fixed({
      position: t.Position.Absolute,
      inset: { left: t.LengthPercentageAuto.length(0), top: t.LengthPercentageAuto.length(0) },
      size: { width: t.Dimension.length(width), height: t.Dimension.length(height) },
    });
  const comments = For({
    each: rows,
    key: (b) => JSON.stringify([b.record.id, b.run, b.record.own]),
    children: (child, row) => {
      const b = untrack(row);
      const matrix = createSlot(child, SlotKind.Matrix, skia().Matrix.identity());
      const alpha = createSlot(child, SlotKind.Scalar, 0);
      const sample = createSlot(child, SlotKind.Vec4, [0, 0, 0, 0]);
      const api = hostStageSurface();
      let lease = untrack(p.stage).live ? undefined : api?.bindSample?.(sample.handle);
      const dispose = () => {
        if (lease !== undefined) {
          api?.unbindSample?.(lease);
          lease = undefined;
        }
      };
      child.onCleanup(dispose);
      child.onResourceDispose(NativeResourcePhase.Reactive, dispose);
      const own = b.record.own;
      const width = b.width + (own ? 16 : 0),
        height = own ? b.run.size + 6 : b.height;
      bindMotionMapping(child, (m) => {
        const bullet = row(),
          live = p.stage().live;
        const time = live ? m.read(p.origin, 2) : m.read(p.playback);
        const path = trajectory(m, bullet, time);
        const sw = m.max(1, m.read(p.rect, 2)),
          sh = m.max(1, m.read(p.rect, 3));
        const scale = m.min(m.div(sw, Math.max(1, p.width())), m.div(sh, Math.max(1, p.height())));
        const x = m.div(path.x, Math.max(1, p.width())),
          y = bullet.y / Math.max(1, p.height());
        const a = m.mul(path.alpha, m.read(opacity.handle));
        m.write(alpha.handle, a);
        const tx = m.add(m.read(p.rect), m.sub(m.mul(x, sw), m.mul(scale, width / 2)));
        const ty = m.add(m.read(p.rect, 1), m.sub(m.mul(y, sh), m.mul(scale, height / 2)));
        m.write(matrix.handle, scale, 0, tx, 0, scale, ty);
        const half = m.div(m.mul(scale, width / 2), sw);
        const inside = m.min(m.add(x, half), m.sub(m.add(1, half), x));
        m.write(sample.handle, bullet.record.id, x, y, m.select(inside, a, 0));
      });
      return LimNode(
        {
          style: absolute(width, height),
          visual: fixed({
            hit: HitMode.IgnoreSubtree,
            transform: matrix.handle,
            layer: { opacity: alpha.handle },
            ...(own
              ? {
                  shape: { kind: 'SelfRRect' as const, radius: height / 2 },
                  underlay: [
                    {
                      op: 'shape' as const,
                      paint: {
                        color: color4f('#f2f3f5', 0.88),
                        style: 'Stroke' as const,
                        strokeWidth: 1.25,
                        antiAlias: true,
                      },
                    },
                  ],
                }
              : {}),
          }),
        },
        glyphNode(b.run, b.width, b.height, own ? 8 : 0, (height - b.height) / 2),
      );
    },
  });
  const overlays = computed(() => {
    const st = p.stage(),
      w = p.width();
    const list = st.active ? (st.controllerOverlays ?? []).filter((o) => !!o.text) : [];
    const runs = shapeRuns(
      list.map((o) => ({
        text: o.text,
        font: 'Noto Sans CJK SC',
        size: Math.max(14, Math.min(24, w / 45)),
        weight: 700,
        width: Math.ceil(w * 0.92),
        lines: 3,
        center: true,
        color: o.color ?? 0xffffffff,
        stroke: 0,
        outline: 0,
      })),
    );
    return list.map((o, i) => ({ ...o, ...runs[i]!, index: i }));
  });
  const controllers = For({
    each: overlays,
    key: (o) => JSON.stringify(o),
    children: (child, item) => {
      const o = untrack(item),
        width = Math.min(o.width + 14, untrack(p.width)),
        height = o.height + 4;
      const matrix = createSlot(child, SlotKind.Matrix, skia().Matrix.identity());
      const alpha = createSlot(child, SlotKind.Scalar, 0);
      bindMotionMapping(child, (m) => {
        const w = m.read(p.rect, 2),
          h = m.read(p.rect, 3);
        const s = m.min(m.div(w, Math.max(1, p.width())), m.div(h, Math.max(1, p.height())));
        const place = (origin: number, size: typeof w, extent: number, ratio: number) => {
          const length = m.mul(extent, s);
          return m.add(
            m.read(p.rect, origin),
            m.clamp(
              m.sub(m.mul(size, ratio), m.mul(length, 0.5)),
              0,
              m.max(0, m.sub(size, length)),
            ),
          );
        };
        m.write(alpha.handle, inInterval(m, m.read(p.playback), o.fromMs, o.toMs));
        m.write(
          matrix.handle,
          s,
          0,
          place(0, w, width, o.x ?? 0.5),
          0,
          s,
          place(1, h, height, o.y ?? 0.72),
        );
      });
      return LimNode(
        {
          style: absolute(width, height),
          visual: fixed({
            transform: matrix.handle,
            hit: HitMode.IgnoreSubtree,
            layer: { opacity: alpha.handle },
            shape: { kind: 'SelfRRect', radius: 4 },
            underlay:
              o.kind === 'danmaku'
                ? []
                : [{ op: 'shape', paint: { color: color4f('#000000', 0.6), antiAlias: true } }],
          }),
        },
        glyphNode(o.run, o.run.width, o.height, (width - o.run.width) / 2, 2),
      );
    },
  });
  return { window, comments, controllers };
}
