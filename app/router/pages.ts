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
import { Downloads, mountDownloadsPage } from '../pages/Downloads';
import { Messages, model as MessagesModel, mountMessagesPage } from '../pages/Messages';
import { History, mountHistoryPage } from '../pages/History';
import { WatchLater, mountWatchLaterPage } from '../pages/WatchLater';
import { Favorites, model as FavoritesModel, mountFavoritesPage } from '../pages/Favorites';
import { title } from './titles';
import type { ShellState } from '../layouts/Shell';
import { canonical, discussion, type Dest } from './routes';
import { Login, mountLoginPage } from '../pages/Login';
import { Plugins, mountPluginsPage } from '../pages/Plugins';
import { Plugin, mountPluginDetailPage } from '../pages/Plugin';
import { type Plan, type Snapshot } from '../contracts/sections';
import { Search, model as SearchModel, addressKeys, mountSearchPage } from '../pages/Search';
import { Me, mountMePage } from '../pages/Me';
import { Home, mountHomePage } from '../pages/Home';
import { Ranking, mountRankingPage } from '../pages/Ranking';
import { Settings, model as SettingsModel, mountSettingsPage } from '../pages/Settings';
import type { Route } from './routes';
import type { Controls } from '../composables/useControls';
export type PageControls = Controls & {
  binding?: import('../contracts/sections').BoundPage;
  notice?: () => string | undefined;
  open?: () => boolean | undefined;
  presentation?: ReturnType<
    typeof import('../features/episodes/model').detailPanels
  >['presentation'];
};
type Page = {
  view: (shell: ShellState, s: Snapshot) => Plan;
  identity?: (address: Route) => unknown;
  model?: (address: Route) => PageControls | undefined;
};
export const plans: Record<Dest, Page> = {
  home: { view: Home },
  ranking: { view: Ranking },
  me: { view: Me },
  detail: { ...VideoDetail, identity: discussion },
  player: { ...Player, identity: discussion },
  later: { view: WatchLater },
  downloads: { view: Downloads },
  history: { view: History },
  login: { view: Login },
  plugins: { view: Plugins },
  plugin: { view: Plugin },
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
  favorites: {
    view: Favorites,
    model: FavoritesModel,
    identity: ({ params: p }) => [p.tab ?? 'local', p.pick, p.folderId],
  },
  messages: { view: Messages, model: MessagesModel, identity: ({ params: p }) => p.tab },
  settings: {
    view: Settings,
    model: SettingsModel,
    identity: ({ params: p }) => p.section ?? p.tab,
  },
  search: { view: Search, model: SearchModel },
};
export { addressKeys };
export function compose(state: ShellState) {
  const name = canonical(state.route as Dest);
  const route: Dest =
    name === 'dynamic' && (state.route === 'article' || state.snapshot?.community?.title)
      ? 'article'
      : name === 'plugin' && state.params?.extension && !state.snapshot?.pluginId
        ? 'plugins'
        : (name as Dest);
  if (!Object.hasOwnProperty.call(plans, route)) throw new Error('Unknown view');
  const plan = plans[route].view(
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
