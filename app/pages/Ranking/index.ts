import { feed } from '../../features/videoFeed/grid';
import type { PageInput, Snapshot } from '../../contracts/sections';
export function Ranking({ w }: PageInput, source: Snapshot) {
  return feed(true, w, source);
}
