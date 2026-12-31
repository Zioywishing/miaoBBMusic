import {
  scroll,
  template,
  type PageInput,
  type Plan,
  type Snapshot,
} from '../../contracts/sections';

export {
  mountDownloadsPage,
  type DownloadsPageAddress,
  type DownloadsPageContext,
  type MountedDownloadsPage,
} from './view';

export function Downloads(_input: PageInput, _state: Snapshot): Plan {
  return { ...scroll(), [template]: () => null };
}
