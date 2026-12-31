import {
  scroll,
  template,
  type PageInput,
  type Plan,
  type Snapshot,
} from '../../contracts/sections';

export {
  mountPluginDetailPage,
  type MountedPluginDetailPage,
  type PluginDetailPageAddress,
  type PluginDetailPageContext,
} from './view';

export function Plugin(_input: PageInput, _state: Snapshot): Plan {
  return { ...scroll(), [template]: () => null };
}
