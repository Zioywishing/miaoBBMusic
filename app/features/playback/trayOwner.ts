import { signal } from '@lim/signals-runtime';
import { bindControls } from '../../composables/useControls';
import { createTray } from './tray';
import type { Intent, TrayIntent } from '../../contracts/controls';
import { drawerSection } from './drawer';
const scopes = {
  chooseList: 'queue',
  chooseSeason: 'queue',
  findEpisode: 'queue',
  drawerReorder: 'queue',
  openQueue: 'queue',
  findSubtitle: 'subtitles',
  aspect: 'display',
  mirror: 'display',
  scenes: 'plugins',
  pluginOrder: 'plugins',
  downloadAudio: 'download',
  downloadQuality: 'download',
  chooseDownloads: 'download',
  danmakuMode: 'danmaku',
  danmakuColor: 'danmaku',
} as const satisfies Record<TrayIntent['kind'], ReturnType<typeof drawerSection>>;
const commands = Object.keys(scopes) as TrayIntent['kind'][];
export function createMediaTray() {
  const active = signal<ReturnType<typeof createTray> | undefined>(undefined);
  const section = signal<ReturnType<typeof drawerSection> | undefined>(undefined);
  let version = 0;
  function mount(tab: string | undefined) {
    if (tab !== undefined && !active()) active(createTray());
    const next = tab === undefined ? undefined : drawerSection(tab);
    if (next !== section()) version++;
    section(next);
  }
  function release() {
    version++;
    active(undefined);
    section(undefined);
  }
  const model = bindControls<TrayIntent>(
    commands,
    (e) => active()?.apply(e),
    () => active()?.view() ?? {},
  );
  return {
    mount,
    release,
    version: () => version,
    read: model.read,
    accept: (e: Intent, stamp?: number) =>
      stamp === version &&
      Object.prototype.hasOwnProperty.call(scopes, e.kind) &&
      section() === scopes[e.kind as TrayIntent['kind']] &&
      model.accept(e),
  };
}
