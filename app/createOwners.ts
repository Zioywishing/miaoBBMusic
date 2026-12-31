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
import { createWatchStore } from './stores/watch';
import { createPlayerControlsStore } from './stores/player/controls';
import { createDrawerStore } from './stores/drawer';
import { createLiveStore } from './stores/live';
import type { DomainStores } from './stores/domains';
import { emitUiIntent } from './native/uiIntents';

import { createRouter } from './router';
import { createWrites } from './stores/writes';
import { createEvents } from './receipts';
import type { Capabilities } from './services/reads';

interface ResettableStore {
  reset(): void;
}

// One lifetime per mounted application VM. No stateful controller is created
// in a view or retained across applications. A layout remount keeps this graph.
// Non-resident page stores instantiate lazily on first access to keep cold boot minimal
// while still participating atomically in `resetUiStores()` on account switch.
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

  const instantiatedLazyStores: ResettableStore[] = [];
  function lazySingleton<T extends ResettableStore>(factory: () => T): () => T {
    let instance: T | undefined;
    return () => {
      if (instance === undefined) {
        instance = factory();
        instantiatedLazyStores.push(instance);
      }
      return instance;
    };
  }

  const getMe = lazySingleton(() => createMeStore(emitUiIntent));
  const getLogin = lazySingleton(() => createLoginStore(emitUiIntent));
  const getMessages = lazySingleton(() =>
    createMessagesStore({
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
    }),
  );
  const getPluginsCatalog = lazySingleton(() =>
    createPluginsCatalogStore({ emitIntent: emitUiIntent }),
  );
  const getPluginDetail = lazySingleton(() =>
    createPluginDetailStore({ emitIntent: emitUiIntent, overlay }),
  );
  const getHome = lazySingleton(() =>
    createHomeStore({ emitIntent: emitUiIntent, overlay, queueVisible }),
  );
  const getRanking = lazySingleton(() =>
    createRankingStore({ emitIntent: emitUiIntent, overlay, queueVisible }),
  );
  const getSearch = lazySingleton(() =>
    createSearchStore({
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
    }),
  );
  const getFavorites = lazySingleton(() =>
    createFavoritesStore({ emitIntent: emitUiIntent, queueVisible, overlay }),
  );
  const getHistory = lazySingleton(() =>
    createHistoryStore({ emitIntent: emitUiIntent, queueVisible, overlay }),
  );
  const getWatchLater = lazySingleton(() =>
    createWatchLaterStore({ emitIntent: emitUiIntent, queueVisible, overlay }),
  );
  const getFollowing = lazySingleton(() =>
    createFollowingStore({ emitIntent: emitUiIntent, overlay, queueVisible }),
  );
  const getSpace = lazySingleton(() =>
    createSpaceStore({ emitIntent: emitUiIntent, overlay, queueVisible }),
  );
  const getCollection = lazySingleton(() =>
    createCollectionStore({ emitIntent: emitUiIntent, overlay, queueVisible }),
  );
  const getGroups = lazySingleton(() => createGroupsStore({ emitIntent: emitUiIntent, overlay }));
  const getDiscussion = lazySingleton(() =>
    createDiscussionStore({ emitIntent: emitUiIntent, overlay }),
  );
  const getDynamic = lazySingleton(() =>
    createDynamicDetailStore({ emitIntent: emitUiIntent, overlay }),
  );
  const getImageViewer = lazySingleton(() =>
    createImageViewerStore({ emitIntent: emitUiIntent, overlay }),
  );
  const getWatch = lazySingleton(() => createWatchStore({ emitIntent: emitUiIntent, overlay }));
  const getPlayerControls = lazySingleton(() => createPlayerControlsStore());
  const getDrawer = lazySingleton(() => createDrawerStore({ emitIntent: emitUiIntent }));
  const getLive = lazySingleton(() => createLiveStore({ emitIntent: emitUiIntent }));

  const stores = {
    chrome,
    overlay,
    settings: settings.page,
    downloads: downloadsDomain.page,
    get me() {
      return getMe();
    },
    get login() {
      return getLogin();
    },
    get messages() {
      return getMessages();
    },
    get plugins() {
      return getPluginsCatalog();
    },
    get pluginDetail() {
      return getPluginDetail();
    },
    get home() {
      return getHome();
    },
    get ranking() {
      return getRanking();
    },
    get search() {
      return getSearch();
    },
    get favorites() {
      return getFavorites();
    },
    get history() {
      return getHistory();
    },
    get watchLater() {
      return getWatchLater();
    },
    get following() {
      return getFollowing();
    },
    get space() {
      return getSpace();
    },
    get collection() {
      return getCollection();
    },
    get groups() {
      return getGroups();
    },
    get discussion() {
      return getDiscussion();
    },
    get dynamic() {
      return getDynamic();
    },
    get imageViewer() {
      return getImageViewer();
    },
    get watch() {
      return getWatch();
    },
    get playerControls() {
      return getPlayerControls();
    },
    get drawer() {
      return getDrawer();
    },
    get live() {
      return getLive();
    },
  } as DomainStores;

  const resetUiStores = () => {
    lastTrackedSuggestGen = null;
    lastTrackedSuggestVis = false;
    resetFeedCardMenuSession();
    overlay.reset();
    chrome.cancelAllGestures();
    downloadsDomain.page.reset();
    settings.page.reset();
    for (let i = 0; i < instantiatedLazyStores.length; i++) {
      instantiatedLazyStores[i]!.reset();
    }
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
      unread,
      suggestVisible,
      queueVisible,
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
