import {
  scroll,
  template,
  type PageInput,
  type Plan,
  type Snapshot,
} from '../../contracts/sections';
import { sections } from './definitions';

export {
  mountSettingsPage,
  type MountedSettingsPage,
  type SettingsPageAddress,
  type SettingsPageContext,
} from './view';
export { settingsModel as model } from './blocklist';

export function Settings(p: Pick<PageInput, 'params'>, _s?: Partial<Snapshot>): Plan {
  const section = p.params?.section;
  const title =
    typeof section === 'string' && Object.prototype.hasOwnProperty.call(sections, section)
      ? sections[section as keyof typeof sections]
      : '设置';
  return { ...scroll(), title, [template]: () => null };
}
