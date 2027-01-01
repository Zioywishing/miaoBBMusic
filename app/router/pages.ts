import { mountDownloadsPage } from '../pages/Downloads';
import { mountMessagesPage } from '../pages/Messages';
import { mountHistoryPage } from '../pages/History';
import { mountWatchLaterPage } from '../pages/WatchLater';
import { mountFavoritesPage } from '../pages/Favorites';
import { mountFollowingPage } from '../pages/Following';
import { mountSpacePage } from '../pages/Space';
import { mountCollectionPage } from '../pages/Collection';
import { mountGroupsPage } from '../pages/Groups';
import { mountDynamicPage } from '../pages/Dynamic';
import { mountArticlePage } from '../pages/Article';
import { mountCommentsPage } from '../pages/Comments';
import { mountImagePage } from '../pages/Image';
import { mountVideoDetailPage } from '../pages/VideoDetail';
import { mountLivePage } from '../pages/Live';
import { roomControls } from '../pages/Live/chat';
import { videoPage } from '../features/episodes/model';
import { title } from './titles';
import type { ShellState } from '../layouts/Shell';
import { canonical, discussion, numberKey, type Dest, type Route } from './routes';
import { mountLoginPage } from '../pages/Login';
import { mountPluginsPage } from '../pages/Plugins';
import { mountPluginDetailPage } from '../pages/Plugin';
import { addressKeys, mountSearchPage } from '../pages/Search';
import { mountMePage } from '../pages/Me';
import { mountHomePage } from '../pages/Home';
import { mountRankingPage } from '../pages/Ranking';
import { mountSettingsPage } from '../pages/Settings';
import { sections as settingsSections } from '../pages/Settings/definitions';
import type { Controls } from '../composables/useControls';
import type { DomainStores } from '../stores/domains';

export type ScopeControls = Controls & {
  binding?: import('../contracts/sections').BoundPage;
  presentation?: ReturnType<typeof videoPage>['presentation'];
};

export function routeScopeFor(route: Route): {
  readonly identity: unknown;
  readonly createControls: () => ScopeControls | undefined;
} {
  if (route.name === 'detail' || route.name === 'player') {
    return {
      identity: discussion(route),
      createControls: () => videoPage(),
    };
  }
  if (route.name === 'live') {
    const roomId = route.params.roomId;
    return {
      identity: roomId,
      createControls: () => (numberKey(roomId) !== '0' ? roomControls() : undefined),
    };
  }
  return {
    identity: undefined,
    createControls: () => undefined,
  };
}

export { addressKeys };

export type NativePageAddress = ShellState & {
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly loadFailure?: import('../contracts/loadFailure').LoadFailure | null | undefined;
  readonly generation: string;
};

export interface NativePageContext {
  readonly address: import('@lim/signals-runtime').Accessor<NativePageAddress>;
  readonly dark: import('@lim/signals-runtime').Accessor<boolean>;
  readonly reduced: import('@lim/signals-runtime').Accessor<boolean>;
  readonly interactions: import('@lim/signals-widgets').InteractionRegistry;
  readonly stores: DomainStores;
  readonly readingAlphaSlot?: import('@lim/ui-core').SlotHandle<'scalar'> | undefined;
}

export interface MountedNativePage {
  readonly node: import('@lim/signals-runtime').LimChild;
  readonly sync: (address: NativePageAddress) => void;
}

export type NativePageRoute =
  | 'home'
  | 'ranking'
  | 'search'
  | 'favorites'
  | 'history'
  | 'later'
  | 'me'
  | 'settings'
  | 'login'
  | 'messages'
  | 'downloads'
  | 'plugins'
  | 'plugin'
  | 'following'
  | 'space'
  | 'collection'
  | 'groups'
  | 'dynamic'
  | 'article'
  | 'comments'
  | 'image'
  | 'detail'
  | 'player'
  | 'live';

export interface NativePageMeta {
  readonly title: string;
  readonly surface: 'scroll' | 'stage' | 'stream';
  readonly fade: boolean;
  readonly keyboard: boolean;
}

export function nativePageMeta(route: NativePageRoute, state: ShellState): NativePageMeta {
  let heading = title(state);
  if (route === 'settings') {
    const raw =
      typeof state.params?.section === 'string'
        ? state.params.section
        : typeof state.params?.tab === 'string'
          ? state.params.tab
          : '';
    heading = Object.prototype.hasOwnProperty.call(settingsSections, raw)
      ? settingsSections[raw as keyof typeof settingsSections]
      : '设置';
  } else if (route === 'plugins') {
    heading = '插件管理';
  } else if (route === 'article') {
    heading = state.snapshot?.dynamicData?.title || '专栏详情';
  } else if (route === 'dynamic') {
    heading = '动态详情';
  } else if (route === 'comments') {
    heading = '评论';
  } else if (route === 'image') {
    heading = '查看图片';
  } else if (route === 'detail' || route === 'player') {
    heading = state.snapshot?.watchData?.detail?.title || title(state);
  } else if (route === 'live') {
    heading = state.snapshot?.liveData?.room?.title || title(state);
  }
  const isLiveRoom =
    route === 'live' &&
    (numberKey(state.params?.roomId) !== '0' || state.snapshot?.liveData?.mode === 'room');
  const surface: NativePageMeta['surface'] =
    route === 'detail' || route === 'player' ? 'stage' : isLiveRoom ? 'stream' : 'scroll';
  const keyboard = route === 'search';
  const suppressFade =
    surface !== 'scroll' ||
    route === 'image' ||
    route === 'dynamic' ||
    route === 'article' ||
    route === 'comments';
  return {
    title: heading,
    surface,
    keyboard,
    fade: !suppressFade && (!keyboard || state.params?.searchResults === true),
  };
}

export function nativePageComposition(route: NativePageRoute, state: ShellState) {
  const meta = nativePageMeta(route, state);
  return {
    surface: meta.surface,
    title: meta.title,
    fade: meta.fade,
    keyboard: meta.keyboard,
  };
}

export function isNativePage(route: string): boolean {
  if (route === 'article') return true;
  switch (canonical(route as Dest)) {
    case 'home':
    case 'ranking':
    case 'search':
    case 'favorites':
    case 'history':
    case 'later':
    case 'me':
    case 'settings':
    case 'login':
    case 'messages':
    case 'downloads':
    case 'plugins':
    case 'plugin':
    case 'following':
    case 'space':
    case 'collection':
    case 'groups':
    case 'dynamic':
    case 'comments':
    case 'image':
    case 'detail':
    case 'player':
    case 'live':
      return true;
    default:
      return false;
  }
}

export function resolveNativeRoute(
  state: Pick<ShellState, 'route' | 'snapshot'>,
): NativePageRoute | null {
  if (state.route === 'article') return 'article';
  const name = canonical(state.route as Dest);
  if (name === 'plugin') {
    return state.snapshot?.pluginId ? 'plugin' : 'plugins';
  }
  if (name === 'dynamic' && state.snapshot?.dynamicData?.isArticle === true) {
    return 'article';
  }
  switch (name) {
    case 'home':
    case 'ranking':
    case 'search':
    case 'favorites':
    case 'history':
    case 'later':
    case 'me':
    case 'settings':
    case 'login':
    case 'messages':
    case 'downloads':
    case 'plugins':
    case 'following':
    case 'space':
    case 'collection':
    case 'groups':
    case 'dynamic':
    case 'comments':
    case 'image':
    case 'detail':
    case 'player':
    case 'live':
      return name;
    default:
      return null;
  }
}

export function mountNativePage(
  scope: import('@lim/signals-runtime').Scope,
  route: string,
  ctx: NativePageContext,
): MountedNativePage | null {
  if (route === 'article') {
    return mountArticlePage(scope, ctx);
  }
  switch (canonical(route as Dest)) {
    case 'home':
      return mountHomePage(scope, ctx);
    case 'ranking':
      return mountRankingPage(scope, ctx);
    case 'search':
      return mountSearchPage(scope, ctx);
    case 'favorites':
      return mountFavoritesPage(scope, ctx);
    case 'history':
      return mountHistoryPage(scope, ctx);
    case 'later':
      return mountWatchLaterPage(scope, ctx);
    case 'me':
      return mountMePage(scope, ctx);
    case 'settings':
      return mountSettingsPage(scope, ctx);
    case 'login':
      return mountLoginPage(scope, ctx);
    case 'messages':
      return mountMessagesPage(scope, ctx);
    case 'downloads':
      return mountDownloadsPage(scope, ctx);
    case 'plugins':
      return mountPluginsPage(scope, ctx);
    case 'plugin':
      return mountPluginDetailPage(scope, ctx);
    case 'following':
      return mountFollowingPage(scope, ctx);
    case 'space':
      return mountSpacePage(scope, ctx);
    case 'collection':
      return mountCollectionPage(scope, ctx);
    case 'groups':
      return mountGroupsPage(scope, ctx);
    case 'dynamic':
      return mountDynamicPage(scope, ctx);
    case 'comments':
      return mountCommentsPage(scope, ctx);
    case 'image':
      return mountImagePage(scope, ctx);
    case 'detail':
    case 'player':
      return mountVideoDetailPage(scope, ctx);
    case 'live':
      return mountLivePage(scope, ctx);
    default:
      return null;
  }
}
