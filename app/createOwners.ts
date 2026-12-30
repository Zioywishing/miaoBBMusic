import { Suggestions } from './pages/Search/composables/useSuggestions';
import { createPlugins } from './features/plugins';
import { createDownloads } from './stores/downloads';
import { createSocial } from './features/community';
import { createDocuments } from './features/documents';
import { createUpdater } from './features/update';
import { createOverlays } from './stores/notifications';
import { Settings } from './stores/settings';
import { createSession } from './stores/session';
import { createPlayer } from './stores/player';
import { createComposer } from './features/discussion/composer';
import { FavoriteDrafts } from './features/favorites/selection';
import { createLibrary } from './features/library';
import { PageScopes } from './router/scopes';
import { createMediaTray } from './features/playback/trayOwner';

import { createRouter } from './router';
import { createWrites } from './stores/writes';
import { createEvents } from './receipts';
import type { Capabilities } from './services/reads';

// One lifetime per mounted application VM. No stateful controller is created
// in a view or retained across applications. A layout remount keeps this graph.
export function createOwners(api: Capabilities) {
  const updater = createUpdater();
  const social = createSocial();
  const documents = createDocuments();
  const downloads = createDownloads();
  const tray = createMediaTray();
  const dialogs = createOverlays(tray.mount);
  function overlays(e: Parameters<typeof dialogs>[0]) {
    const result = dialogs(e);
    if (e.op === 'show') updater({ type: e.kind === 'update' ? 'show' : 'close' });
    if (e.op === 'close' || e.op === 'take') updater({ type: 'close' });
    if (e.op === 'dispose') updater({ type: 'dispose' });
    if (e.op === 'show') return { ...(result as { capture: boolean }), stamp: tray.version() };
    return result;
  }
  const settings = new Settings();
  const player = createPlayer(settings, tray.release);
  const plugins = createPlugins();
  const favorites = new FavoriteDrafts();
  const composer = createComposer();
  const writes = createWrites();
  const views = new PageScopes(tray);
  const navigation = createRouter((route) => {
    favorites.enter(
      route.name === 'favorites' && typeof route.params.pick === 'string' ? route.params.pick : '',
    );
  }, views);
  const reset = () => {
    favorites.reset();
    navigation({ op: 'clear' });
    overlays({ op: 'dispose' });
    social({ type: 'resetAccount' });
    plugins({ type: 'resetAccount' });
    downloads({ op: 'reset' });
    documents({ type: 'cancel' });
    composer({ type: 'leave' });
    writes({ op: 'reset' });
  };
  const { suggestVisible, unread, ...events } = createEvents(api, Suggestions);
  const session = createSession(settings, () => {
    reset();
    events.dispatch_batch({ type: 'reset' });
  });
  return {
    selectors: {
      expiration: session.expiration,
      dialogPresentation: dialogs.presentation,
      unread,
      notice: () => views.messageNotice(),
      suggestVisible,
      queue: player.queue.presentation,
      presentation: () => views.presentation(),
      pageBinding: () => views.binding(),
      preferenceValues: () => settings.values,
      queueVisible: () => settings.display().queue,
      reading: settings.reading,
      searchOpen: () => views.searchOpen(),
    },
    ...events,
    dispatch_batch(e: Parameters<typeof events.dispatch_batch>[0]) {
      if (e.type === 'close') {
        reset();
        plugins({ type: 'dispose' });
        settings.invalidate();
      }
      return events.dispatch_batch(e);
    },
    session,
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
