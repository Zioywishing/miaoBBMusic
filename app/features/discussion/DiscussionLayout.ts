import { Show } from '@lim/signals-runtime';
import { template, type WidgetTree } from '../../contracts/sections';

function DiscussionLayout(tree: WidgetTree) {
  return Show({
    when: () => !compact(tree.state().w),
    children: () =>
      tree.group(
        tree.group(tree.named('articleBody'), tree.named('discussionBar')),
        tree.named('discussionRail'),
      ),
    fallback: () =>
      tree.group(
        Show({
          when: () => tree.state().snapshot?.community?.thread === true,
          children: () => tree.named('mobileThread'),
          fallback: () =>
            tree.group(
              tree.named('mobileFlow'),
              Show({
                when: () => tree.items().some((row) => row.kind === 'replyBar'),
                children: () => tree.named('replyBar'),
              }),
            ),
        }),
        tree.named('discussionBar'),
      ),
  });
}
import type { DiscussionPart } from '../../contracts/sections';
import type { PageInput, Row, Plan } from '../../contracts/sections';
import { compact, railWidth, railPadding, margin } from '../../theme/metrics';

export function articleLayout(p: PageInput, title: string): Plan {
  const f = p.snapshot?.frame;
  const x = f?.x ?? 0,
    w = f?.width ?? p.w,
    top = f?.top ?? 0,
    h = p.h;
  const pad = railPadding(p.w);
  const y = top + 52;
  const rows: Row[] = [];
  const bar = (width: number): DiscussionPart => ({
    kind: 'discussionBar',
    box: [x, top, width, 52],
    title,
    menu: true,
  });
  if (!compact(p.w)) {
    const rail = railWidth(p.w);
    const width = Math.max(1, w - rail);
    rows.push(
      {
        kind: 'articleBody',
        box: [x, 0, width, h],
        offset: y + 12,
        edge: margin(p.w),
        maxWidth: 720,
      },
      bar(width),
      {
        kind: 'discussionRail',
        side: true,
        box: [x + width, top, rail, Math.max(1, h - top)],
        pad,
      },
    );
  } else {
    const s = p.snapshot?.community;
    const room = Math.max(1, h - y - (f?.bottom ?? 0));
    if (s?.thread) rows.push({ kind: 'mobileThread', box: [x, y, w, Math.max(1, h - y)], pad });
    else {
      const footer = !s?.closed && room > 168 ? 64 : 0;
      rows.push({ kind: 'mobileFlow', box: [x, y, w, room], pad, footer });
      if (footer) rows.push({ kind: 'replyBar', box: [x, y + room - footer, w, footer], pad });
    }
    rows.push(bar(w));
  }
  return { surface: 'discussion', rows, [template]: DiscussionLayout };
}
