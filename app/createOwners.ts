import { batch, signal, untrack } from '@lim/signals-runtime';
import { Suggestions } from './pages/Search/composables/useSuggestions';
import { createPlugins } from './features/plugins';
import { createDownloadsDomain } from './stores/downloads';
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
import { resetFeedCardMenuSession } from './features/videoCard/feedMenu';
import { createChromeStore } from './stores/chrome';
import { createTsOverlayStore } from './stores/overlay';
import { createMeStore } from './stores/me';
import { createLoginStore } from './stores/login';
import { createMessagesStore } from './stores/messages';
import { createPluginDetailStore, createPluginsCatalogStore } from './stores/plugins';
import { createHomeStore, createRankingStore } from './stores/feed';
import { createSearchStore } from './stores/search';
import { createFavoritesStore } from './stores/favorites';
import { createHistoryStore } from './stores/history';
import { createWatchLaterStore } from './stores/watchLater';
import { createFollowingStore } from './stores/following';
import { createSpaceStore } from './stores/space';
import { createCollectionStore } from './stores/collection';
import { createGroupsStore } from './stores/groups';
import { createDiscussionStore } from './stores/discussion';
import { createDynamicDetailStore } from './stores/dynamic';
import { createImageViewerStore } from './stores/imageViewer';
import type { DomainStores } from './stores/domains';
import { emitUiIntent } from './native/uiIntents';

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
  const chrome = createChromeStore();
  const overlay = createTsOverlayStore(emitUiIntent);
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
  let uiMounted = false;
  let pendingUiStoreReset = false;
  const settings = new Settings({
    emitIntent: emitUiIntent,
    overlay,
    isUiMounted: () => uiMounted,
  });
  const queueVisible = () => settings.uiDisplay().queue;
  const downloadsDomain = createDownloadsDomain({
    emitIntent: emitUiIntent,
    queueVisible,
    overlay,
  });
  const downloads = downloadsDomain.rpc;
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
  const { suggestVisible, unread, ...events } = createEvents(api, Suggestions);
  type UnreadSnapshot = {
    readonly reply: number;
    readonly at: number;
    readonly like: number;
    readonly system: number;
  };
  const readUnreadSnapshot = (): UnreadSnapshot | null => {
    const counts = untrack(unread);
    return counts
      ? {
          reply: counts.reply,
          at: counts.at,
          like: counts.like,
          system: counts.system,
        }
      : null;
  };
  const sameUnreadSnapshot = (a: UnreadSnapshot | null, b: UnreadSnapshot | null): boolean =>
    a === b ||
    (a !== null &&
      b !== null &&
      a.reply === b.reply &&
      a.at === b.at &&
      a.like === b.like &&
      a.system === b.system);
  const uiUnread = signal<UnreadSnapshot | null>(null);
  const uiSuggestEpoch = signal(0);
  let lastTrackedSuggestGen: number | null = null;
  let lastTrackedSuggestVis = false;
  const me = createMeStore(emitUiIntent);
  const login = createLoginStore(emitUiIntent);
  const messages = createMessagesStore({
    emitIntent: emitUiIntent,
    unread: () => {
      if (!uiMounted) {
        const counts = unread();
        return counts
          ? {
              reply: counts.reply,
              at: counts.at,
              like: counts.like,
              system: counts.system,
            }
          : null;
      }
      return uiUnread();
    },
  });
  const pluginsCatalog = createPluginsCatalogStore({ emitIntent: emitUiIntent });
  const pluginDetail = createPluginDetailStore({ emitIntent: emitUiIntent, overlay });
  const home = createHomeStore({ emitIntent: emitUiIntent, overlay, queueVisible });
  const ranking = createRankingStore({ emitIntent: emitUiIntent, overlay, queueVisible });
  const search = createSearchStore({
    emitIntent: emitUiIntent,
    overlay,
    queueVisible,
    suggestVisible: (generation: number) => {
      if (!uiMounted) {
        return suggestVisible(generation);
      }
      uiSuggestEpoch();
      lastTrackedSuggestGen = generation;
      const vis = untrack(() => suggestVisible(generation));
      lastTrackedSuggestVis = vis;
      return vis;
    },
  });
  const favoritesStore = createFavoritesStore({ emitIntent: emitUiIntent, queueVisible, overlay });
  const history = createHistoryStore({ emitIntent: emitUiIntent, queueVisible, overlay });
  const watchLater = createWatchLaterStore({ emitIntent: emitUiIntent, queueVisible, overlay });
  const following = createFollowingStore({ emitIntent: emitUiIntent, overlay, queueVisible });
  const space = createSpaceStore({ emitIntent: emitUiIntent, overlay, queueVisible });
  const collection = createCollectionStore({ emitIntent: emitUiIntent, overlay, queueVisible });
  const groups = createGroupsStore({ emitIntent: emitUiIntent, overlay });
  const discussion = createDiscussionStore({ emitIntent: emitUiIntent, overlay });
  const dynamic = createDynamicDetailStore({ emitIntent: emitUiIntent, overlay });
  const imageViewer = createImageViewerStore({ emitIntent: emitUiIntent, overlay });
  const stores: DomainStores = {
    chrome,
    overlay,
    me,
    login,
    messages,
    settings: settings.page,
    downloads: downloadsDomain.page,
    plugins: pluginsCatalog,
    pluginDetail,
    home,
    ranking,
    search,
    favorites: favoritesStore,
    history,
    watchLater,
    following,
    space,
    collection,
    groups,
    discussion,
    dynamic,
    imageViewer,
  };
  const resetUiStores = () => {
    lastTrackedSuggestGen = null;
    lastTrackedSuggestVis = false;
    resetFeedCardMenuSession();
    overlay.reset();
    chrome.cancelAllGestures();
    downloadsDomain.page.reset();
    settings.page.reset();
    me.reset();
    login.reset();
    messages.reset();
    pluginsCatalog.reset();
    pluginDetail.reset();
    home.reset();
    ranking.reset();
    search.reset();
    favoritesStore.reset();
    history.reset();
    watchLater.reset();
    following.reset();
    space.reset();
    collection.reset();
    groups.reset();
    discussion.reset();
    dynamic.reset();
    imageViewer.reset();
  };
  const syncUiStores = () => {
    batch(() => {
      if (pendingUiStoreReset) {
        pendingUiStoreReset = false;
        resetUiStores();
      }
      settings.syncUiProjection();
      const nextUnread = readUnreadSnapshot();
      if (!sameUnreadSnapshot(untrack(uiUnread), nextUnread)) {
        uiUnread(nextUnread);
      }
      const trackedGen = lastTrackedSuggestGen;
      if (trackedGen !== null) {
        const nextVis = untrack(() => suggestVisible(trackedGen));
        if (nextVis !== lastTrackedSuggestVis) {
          lastTrackedSuggestVis = nextVis;
          uiSuggestEpoch(untrack(uiSuggestEpoch) + 1);
        }
      }
    });
  };
  const setUiMounted = (mounted: boolean) => {
    uiMounted = mounted;
    if (mounted) {
      syncUiStores();
    } else if (pendingUiStoreReset) {
      pendingUiStoreReset = false;
      resetUiStores();
    }
  };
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
    if (uiMounted) {
      pendingUiStoreReset = true;
    } else {
      resetUiStores();
    }
  };
  const session = createSession(settings, () => {
    reset();
    events.dispatch_batch({ type: 'reset' });
  });
  return {
    selectors: {
      stores,
      setUiMounted,
      syncUiStores,
      expiration: session.expiration,
      dialogPresentation: dialogs.presentation,
      unread,
      suggestVisible,
      queue: player.queue.presentation,
      presentation: () => views.presentation(),
      pageBinding: () => views.binding(),
      queueVisible,
      reading: settings.reading,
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
