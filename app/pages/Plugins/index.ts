import {
  scroll,
  template,
  type PageInput,
  type Plan,
  type Snapshot,
} from '../../contracts/sections';

export {
  mountPluginsPage,
  type MountedPluginsPage,
  type PluginsPageAddress,
  type PluginsPageContext,
} from './view';

export function Plugins(_input: PageInput, _state: Snapshot): Plan {
  return { ...scroll(), [template]: () => null };
}
