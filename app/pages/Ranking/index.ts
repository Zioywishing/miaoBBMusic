import {
  scroll,
  template,
  type PageInput,
  type Plan,
  type Snapshot,
} from '../../contracts/sections';

export {
  mountRankingPage,
  type RankingPageAddress,
  type RankingPageContext,
  type MountedRankingPage,
} from './view';

export function Ranking(_input: PageInput, _source: Snapshot): Plan {
  return { ...scroll(), [template]: () => null };
}
