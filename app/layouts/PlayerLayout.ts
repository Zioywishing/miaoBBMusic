import { For } from '@lim/signals-runtime';
import {
  template,
  type ReadingPart,
  type WidgetTree,
  type PlayerPart,
} from '../contracts/sections';
import type { Box } from '../contracts/sections';
import type { PageInput, Plan, Row } from '../contracts/sections';
import { compact, railWidth, railPadding } from '../theme/metrics';

export function splitPlayer(input: PageInput, live = false) {
  const { w, h } = input;
  const frame = input.snapshot?.frame;
  const wide = !compact(w);
  const x = live ? (frame?.x ?? 0) : 0;
  const top = Math.max(0, frame?.top ?? 0, live ? (frame?.y ?? 0) : 0);
  const width = live ? (frame?.width ?? w) : w;
  const available = Math.max(1, h - top);
  const videoWidth = wide ? Math.max(1, width - railWidth(w)) : width;
  const videoHeight = wide ? available : Math.min((width * 9) / 16, available * 0.52);
  const box: Box = [x, top, videoWidth, videoHeight];
  const side: Box = wide
    ? [x + videoWidth, top, width - videoWidth, available]
    : [x, top + videoHeight, width, Math.max(1, available - videoHeight)];
  return { box, wide, side, pad: railPadding(w) };
}

type Reading = Extract<PlayerPart, { kind: 'reading' }>;
function ReadingColumn(tree: WidgetTree, read: () => Reading) {
  const sections = For({
    each: () => read().parts,
    key: (part) => part.name,
    children: (_, part) => tree.outlet(part().name),
  });
  return tree.group(
    tree.named('reading'),
    tree.lane('readingViewport', () => read().viewport, sections),
    tree.outlet('topInset'),
  );
}
function Stage(tree: WidgetTree) {
  return For({
    each: tree.items,
    key: (item) => item.key,
    children: (_, entry) => {
      if (entry().kind === 'reading') return ReadingColumn(tree, () => entry().row as Reading);
      return tree.widget(entry().key);
    },
  });
}
export function PlayerLayout(input: PageInput): Plan {
  const { box, wide, side, pad } = splitPlayer(input);
  const source = input.snapshot?.stage;
  const failed = source && !source.hero && (source.detail || (!input.loading && source.blocks > 0));
  if (failed) return { surface: 'stage', rows: [{ kind: 'videoError' }], [template]: Stage };
  const presentation = input.reading;
  const [left, top, width, height] = side;
  const bottom = source?.bottom ?? 0;
  const room = Math.max(1, height - bottom);
  const rows: Row[] = [
    { kind: 'videoAnchor', box, safe: !wide, back: input.snapshot?.attached !== true },
  ];
  if (presentation?.thread) {
    rows.push({ kind: 'videoThread', box: [left, top, width, room], pad, bottom });
  } else {
    const compose = presentation?.compose && room > 168;
    const foot = compose ? 64 : 0;
    const inset = wide ? top : 0;
    const viewport: Box = [left, wide ? 0 : top, width, Math.max(1, inset + room - foot)];
    const parts: ReadingPart[] = [{ name: 'information', gap: wide ? inset + 20 : 16 }];
    if (presentation?.tabs) {
      switch (presentation.active) {
        case 'comments':
          parts.push({ name: 'comments', gap: 0 });
          break;
        case 'queue':
          parts.push({ name: 'episodes', gap: 6 });
          break;
        case 'subtitles':
          parts.push({ name: 'subtitles', gap: 6 });
          break;
        case 'related':
          parts.push({ name: 'related', gap: 8 });
          break;
      }
      parts.push({ name: 'tabs', gap: 0 });
    }
    rows.push({
      kind: 'reading',
      box: [left, top, width, room + bottom],
      viewport,
      side: wide,
      pad,
      inset,
      parts,
      surface: !!presentation?.tabs,
    });
    if (compose)
      rows.push({
        kind: 'videoReply',
        box: [left, top + room - foot, width, foot + bottom],
        pad,
        skeleton: !presentation.loaded,
      });
  }
  return { surface: 'stage', rows, [template]: Stage };
}
