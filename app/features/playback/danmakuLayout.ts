import type { CommentRecord, DanmakuStyle } from '../../contracts/danmaku';
import type { MotionMappingBuilder, MotionValue } from '../../native/motionMapping';
import { hostStageSurface, type GlyphRun } from '../../native/stageSurface';
import { DURATION } from '../../theme/motion';

export interface ShapedRun {
  run: GlyphRun;
  width: number;
  height: number;
}
export function shapeRuns(runs: readonly GlyphRun[]): ShapedRun[] {
  if (!runs.length) return [];
  const metrics = hostStageSurface()?.measureRuns?.(runs);
  if (!metrics || metrics.length !== 2 * runs.length)
    throw new Error('Missing shaped text metrics');
  return runs.map((run, i) => ({
    run,
    width: Math.ceil(metrics[i * 2]!),
    height: metrics[i * 2 + 1]!,
  }));
}

export interface Bullet extends ShapedRun {
  record: CommentRecord;
  from: number;
  to: number;
  startX: number;
  endX: number;
  y: number;
  opacity: number;
  fixed: boolean;
}

export function layoutComments(
  records: readonly CommentRecord[],
  style: DanmakuStyle,
  width: number,
  height: number,
  subtitles: boolean,
  live: boolean,
  reduced: boolean,
  from: number,
) {
  const size = live
    ? Math.min(
        36,
        Math.max(
          12,
          Math.round(style.fontSize * Math.max(0.75, Math.min(1.35, style.fontSize / 25))),
        ),
      )
    : style.fontSize;
  const speed = style.speed * (live && reduced ? 0.65 : 1);
  const travel = Math.round(7500 / speed),
    hold = Math.round(4000 / speed);
  const line = Math.round(style.fontSize * 1.38);
  const rows = live
    ? Math.max(1, Math.min(120, Math.floor(height / line)))
    : Math.max(1, Math.round((8 * 20) / style.fontSize));
  const usable = Math.max(1, rows - Number(subtitles));
  const area = Math.max(
    1,
    Math.min(usable, Math.floor((live ? height / line : rows) * style.area)),
  );
  const candidates = records.filter(
    (r) => r.time + 2 * travel > from && (r.own || style[r.mode === 'reverse' ? 'scroll' : r.mode]),
  );
  const runs = shapeRuns(
    candidates.map((r) => ({
      text: r.text.replace(/[\r\n]/g, ' '),
      font: 'Noto Sans CJK SC',
      size,
      weight: live ? 600 : 700,
      width: 16384,
      lines: 1,
      center: false,
      color: 0xff000000 + r.rgb,
      stroke: live ? Math.max(2, Math.round(size * 0.11)) : 0,
      outline: 0xd9000000,
    })),
  );
  const lanes: (Bullet | undefined)[] = Array(usable);
  const shown: Bullet[] = [];
  const active: Bullet[] = [];
  for (const [i, record] of candidates.entries()) {
    const run = runs[i]!;
    const fixed = record.mode === 'top' || record.mode === 'bottom';
    const duration = fixed ? hold : travel;
    const pad = live ? 0 : Math.max(4, width * 0.02);
    const distance = width + run.width + 2 * pad;
    const reverse = record.mode === 'reverse';
    const left = -(run.width / 2 + pad),
      right = width - left;
    const clearance = live ? 24 : width * 0.08;
    for (let k = active.length - 1; k >= 0; k--)
      if (active[k]!.to <= record.time) active.splice(k, 1);
    if (active.length >= (live ? 120 : 40)) continue;
    let best = -1,
      earliest = Infinity;
    for (let j = 0; j < area; j++) {
      const lane = record.mode === 'bottom' ? usable - 1 - j : j;
      const prev = lanes[lane];
      let available = prev?.to ?? 0;
      if (prev && !fixed && prev.record.mode === record.mode) {
        // Test the gap at entry and at the predecessor's exit. Linear travel
        // guarantees separation throughout the overlap if both ends are safe.
        const a = (prev.width + clearance) / Math.abs(prev.endX - prev.startX);
        const b = (run.width + clearance) / distance;
        available = Math.min(
          prev.to,
          prev.from + Math.ceil(duration * Math.max(live ? 0 : 0.25, a, b)),
        );
      }
      if (available <= record.time) {
        best = lane;
        break;
      }
      if ((record.own || !style.preventOverlap) && available < earliest) {
        best = lane;
        earliest = available;
      }
    }
    if (best < 0) continue;
    const bullet = {
      ...run,
      record,
      from: record.time,
      to: record.time + duration,
      startX: fixed ? width / 2 : reverse ? left : right,
      endX: fixed ? width / 2 : reverse ? right : left,
      y: live ? 4 + best * line + size / 2 : ((best + 0.5) * height) / rows,
      opacity: style.opacity,
      fixed,
    };
    lanes[best] = bullet;
    active.push(bullet);
    if (bullet.to > from) shown.push(bullet);
  }
  return shown;
}

export function inInterval(m: MotionMappingBuilder, t: MotionValue, from: number, to: number) {
  return m.select(m.sub(from, t), 0, m.select(m.sub(to, t), 1, 0));
}

export function trajectory(m: MotionMappingBuilder, b: Bullet, time: MotionValue) {
  const age = m.sub(time, b.from);
  const x = m.lerp(b.startX, b.endX, m.clamp(m.div(age, b.to - b.from), 0, 1));
  const fade = b.fixed
    ? m.curve(m.div(m.min(age, m.sub(b.to, time)), DURATION.micro), 'smooth')
    : inInterval(m, time, b.from, b.to);
  return { x, alpha: m.mul(fade, Math.round(b.opacity * 255) / 255) };
}
