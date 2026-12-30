import type { PageInput, Snapshot } from '../../contracts/sections';
import { access, shelf } from '../../features/library/Shelf';
export function Favorites(p: PageInput, s: Snapshot) {
  const { gate, external } = access(p, s);
  const tab = p.params?.tab;
  const picker = (p.params?.pick || s.library?.organize) && !gate;
  return shelf(
    p,
    s,
    picker
      ? { kind: 'folderPicker', cloud: tab === 'cloud' }
      : tab === 'cloud'
        ? { kind: 'cloudFolders', external }
        : tab === 'pgc' || tab === 'timeline'
          ? { kind: 'subscriptions', timeline: tab === 'timeline' }
          : { kind: 'localFolders' },
    1248,
  );
}

import { folderFilter } from './model';
export function model({ params }: import('../../router/routes').Route) {
  return !params.pick && (!params.tab || params.tab === 'local') ? folderFilter() : undefined;
}
