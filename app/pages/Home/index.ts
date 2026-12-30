import { feed } from '../../features/videoFeed/grid';
import type { PageInput, Snapshot } from '../../contracts/sections';
export function Home({ w }: PageInput, source: Snapshot) {
  return feed(false, w, source);
}
