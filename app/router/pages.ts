import { Article, model as ArticleModel } from '../pages/Article';
import { Following, model as FollowingModel } from '../pages/Following';
import { Live, model as LiveModel } from '../pages/Live';
import { Space, model as SpaceModel } from '../pages/Space';
import { Groups, model as GroupsModel } from '../pages/Groups';
import { Collection, model as CollectionModel } from '../pages/Collection';
import { VideoDetail } from '../pages/VideoDetail';
import { Player } from '../pages/Player';
import { Dynamic, model as DynamicModel } from '../pages/Dynamic';
import { Comments, model as CommentsModel } from '../pages/Comments';
import { Image, model as ImageModel } from '../pages/Image';
import { mountDownloadsPage } from '../pages/Downloads';
import { mountMessagesPage } from '../pages/Messages';
import { mountHistoryPage } from '../pages/History';
import { mountWatchLaterPage } from '../pages/WatchLater';
import { mountFavoritesPage } from '../pages/Favorites';
import { title } from './titles';
import type { ShellState } from '../layouts/Shell';
import { canonical, discussion, type Dest, type Route } from './routes';
import { mountLoginPage } from '../pages/Login';
import { mountPluginsPage } from '../pages/Plugins';
import { mountPluginDetailPage } from '../pages/Plugin';
import { type Plan, type Snapshot } from '../contracts/sections';
import { addressKeys, mountSearchPage } from '../pages/Search';
import { mountMePage } from '../pages/Me';
import { mountHomePage } from '../pages/Home';
import { mountRankingPage } from '../pages/Ranking';
import { mountSettingsPage } from '../pages/Settings';
import { sections as settingsSections } from '../pages/Settings/definitions';
import type { Controls } from '../composables/useControls';
import type { DomainStores } from '../stores/domains';

export type PageControls = Controls & {
  binding?: import('../contracts/sections').BoundPage;
  presentation?: ReturnType<
    typeof import('../features/episodes/model').detailPanels
  >['presentation'];
};

type Page = {
  view: (shell: ShellState, s: Snapshot) => Plan;
  identity?: (address: Route) => unknown;
  model?: (address: Route) => PageControls | undefined;
};

// Strictly restricted to unmigrated M5/M6 legacy routes. Migrated M0–M4 pure-TS
// pages mount directly via `mountNativePage` and never invoke `compose()`.
export const plans: Partial<Record<Dest, Page>> = {
  detail: { ...VideoDetail, identity: discussion },
  player: { ...Player, identity: discussion },
  live: { view: Live, model: LiveModel, identity: ({ params: p }) => p.roomId },
  image: { view: Image, model: ImageModel },
  following: { view: Following, model: FollowingModel },
  space: { view: Space, model: SpaceModel, identity: ({ params: p }) => p.mid },
  collection: {
    view: Collection,
    model: CollectionModel,
    identity: ({ params: p }) => [p.mid, p.id],
  },
  groups: { view: Groups, model: GroupsModel, identity: ({ params: p }) => [p.mid, p.tagId] },
  comments: { view: Comments, model: CommentsModel, identity: discussion },
  dynamic: { view: Dynamic, model: DynamicModel, identity: discussion },
  article: { view: Article, model: ArticleModel, identity: ({ params: p }) => p.dynamicId },
};

export { addressKeys };

export function compose(state: ShellState) {
  const name = canonical(state.route as Dest);
  const route: Dest =
    name === 'dynamic' && (state.route === 'article' || state.snapshot?.community?.title)
      ? 'article'
      : (name as Dest);
  const entry = Object.hasOwnProperty.call(plans, route) ? plans[route] : undefined;
  if (!entry) throw new Error('Unknown view');
  const plan = entry.view(
    state,
    state.snapshot ?? {
      empty: true,
      hasGrid: false,
      next: false,
      pending: state.loading,
      authenticated: false,
      userId: '0',
    },
  );
  return {
    ...plan,
    title: plan.title ?? title(state),
    fade: plan.surface === 'scroll' && (!plan.keyboard || state.params?.searchResults === true),
  };
}

export { relationsHeading } from '../pages/Space';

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
  | 'plugin';

export interface NativePageMeta {
  readonly title: string;
  readonly surface: 'scroll';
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
  }
  const keyboard = route === 'search';
  return {
    title: heading,
    surface: 'scroll',
    keyboard,
    fade: !keyboard || state.params?.searchResults === true,
  };
}

export function nativePageComposition(route: NativePageRoute, state: ShellState) {
  const meta = nativePageMeta(route, state);
  return {
    surface: meta.surface,
    title: meta.title,
    fade: meta.fade,
    keyboard: meta.keyboard,
    pinned: null,
    rows: [],
  };
}

export function isNativePage(route: string): boolean {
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
      return true;
    default:
      return false;
  }
}

export function resolveNativeRoute(
  state: Pick<ShellState, 'route' | 'snapshot'>,
): NativePageRoute | null {
  const name = canonical(state.route as Dest);
  if (name === 'plugin') {
    return state.snapshot?.pluginId ? 'plugin' : 'plugins';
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
    default:
      return null;
  }
}
