import {
  scroll,
  template,
  type PageInput,
  type Plan,
  type Snapshot,
} from '../../contracts/sections';

export {
  mountHomePage,
  type HomePageAddress,
  type HomePageContext,
  type MountedHomePage,
} from './view';

export function Home(_input: PageInput, _source: Snapshot): Plan {
  return { ...scroll(), [template]: () => null };
}
