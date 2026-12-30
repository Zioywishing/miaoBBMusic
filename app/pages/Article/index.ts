import { articleLayout } from '../../features/discussion/DiscussionLayout';
import type { PageInput } from '../../contracts/sections';
export function Article(p: PageInput) {
  return articleLayout(p, '专栏图文');
}

export { discussionPane as model } from '../../features/discussion/pane';
