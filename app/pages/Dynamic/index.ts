import { articleLayout } from '../../features/discussion/DiscussionLayout';
import type { PageInput } from '../../contracts/sections';

export function Dynamic(p: PageInput) {
  return articleLayout(p, '动态详情');
}

export { discussionPane as model } from '../../features/discussion/pane';
