import { template, type WidgetTree } from '../../contracts/sections';
function CommentsPanel(tree: WidgetTree) {
  return tree.group(tree.named('discussionRail'), tree.named('discussionBar'));
}
import type { PageInput, Plan } from '../../contracts/sections';
export function Comments(p: PageInput): Plan {
  const f = p.snapshot?.frame;
  const x = f?.x ?? 0,
    w = f?.width ?? p.w,
    top = f?.top ?? 0,
    rail = Math.min(w, 780);
  const y = top + 52;
  return {
    [template]: CommentsPanel,
    surface: 'discussion',
    rows: [
      {
        kind: 'discussionRail',
        side: false,
        pad: w <= 750 ? 16 : 24,
        box: [x + (w - rail) / 2, y, rail, Math.max(1, p.h - y)],
      },
      { kind: 'discussionBar', box: [x, top, w, 52], title: '评论', menu: false },
    ],
  };
}

export { discussionPane as model } from '../../features/discussion/pane';
