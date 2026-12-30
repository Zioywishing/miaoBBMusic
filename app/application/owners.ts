import { createPlugins } from '../plugins';
import { createDownloads } from '../downloads';
import { createSocial } from '../social';
import { createDocuments } from '../features/documents';
import { createUpdater } from '../features/update';
import { createOverlays } from './overlays';
import { Settings } from '../account/settings';
import { createSession } from '../account/session';
import { createPlayer } from '../player/coordinator';
import { createComposer } from '../social/composer';
import { FavoriteDrafts } from '../library/favorites';
import { createLibrary } from '../library';
import { createRouter } from '../router';
import { createWrites } from './writes';
import { createEvents } from './events';
import type { Capabilities } from '../native/tasks';

// One lifetime per mounted application VM. No stateful controller is created
// in a view or retained across applications. A layout remount keeps this graph.
export function createOwners(api: Capabilities) {
  const updater = createUpdater();
  const social = createSocial();
  const documents = createDocuments();
  const downloads = createDownloads();
  const dialogs = createOverlays();
  function overlays(e: Parameters<typeof dialogs>[0]) {
    const result = dialogs(e);
    if (e.op === 'show') updater({ type: e.kind === 'update' ? 'show' : 'close' });
    if (e.op === 'close' || e.op === 'take') updater({ type: 'close' });
    if (e.op === 'dispose') updater({ type: 'dispose' });
    return result;
  }
  const settings = new Settings();
  const player = createPlayer(settings);
  const plugins = createPlugins();
  const favorites = new FavoriteDrafts();
  const composer = createComposer();
  const writes = createWrites();
  const navigation = createRouter((route) => {
    favorites.enter(
      route.name === 'favorites' && typeof route.params.pick === 'string' ? route.params.pick : '',
    );
  });
  const reset = () => {
    favorites.reset();
    navigation({ op: 'clear' });
    overlays({ op: 'dispose' });
    plugins({ type: 'resetAccount' });
    downloads({ op: 'reset' });
    documents({ type: 'cancel' });
    composer({ type: 'leave' });
    writes({ op: 'reset' });
  };
  const events = createEvents(api);
  return {
    ...events,
    dispatch_batch(e: Parameters<typeof events.dispatch_batch>[0]) {
      if (e.type === 'close') {
        reset();
        plugins({ type: 'dispose' });
        settings.invalidate();
      }
      return events.dispatch_batch(e);
    },
    session: createSession(settings, reset),
    plugins,
    downloads,
    social,
    documents,
    updater,
    overlays,
    composer,
    writes,
    navigation,
    ...player,
    library: createLibrary(favorites),
  };
}
