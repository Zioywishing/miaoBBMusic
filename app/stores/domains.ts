/**
 * Shared type contract for the single application-scoped domain store graph
 * constructed in `app/createOwners.ts` and injected into mounted pure-TS pages
 * via `NativePageContext.stores`.
 *
 * Isolating this interface here prevents circular imports between
 * `app/createOwners.ts`, `app/router/pages.ts`, and `app/pages/*`.
 */

import type { ChromeStore } from './chrome';
import type { CollectionStore } from './collection';
import type { DiscussionStore } from './discussion';
import type { DownloadsPageStore } from './downloads';
import type { DrawerStore } from './drawer';
import type { DynamicDetailStore } from './dynamic';
import type { FavoritesStore } from './favorites';
import type { HomeStore, RankingStore } from './feed';
import type { FollowingStore } from './following';
import type { GroupsStore } from './groups';
import type { HistoryStore } from './history';
import type { ImageViewerStore } from './imageViewer';
import type { LiveStore } from './live';
import type { LoginStore } from './login';
import type { MeStore } from './me';
import type { MessagesStore } from './messages';
import type { TsOverlayStore } from './overlay';
import type { PlayerControlsStore } from './player/controls';
import type { PluginDetailStore, PluginsCatalogStore } from './plugins';
import type { SearchStore } from './search';
import type { SettingsStore } from './settings';
import type { SpaceStore } from './space';
import type { WatchStore } from './watch';
import type { WatchLaterStore } from './watchLater';

export interface DomainStores {
  readonly chrome: ChromeStore;
  readonly overlay: TsOverlayStore;
  readonly me: MeStore;
  readonly login: LoginStore;
  readonly messages: MessagesStore;
  readonly settings: SettingsStore;
  readonly downloads: DownloadsPageStore;
  readonly plugins: PluginsCatalogStore;
  readonly pluginDetail: PluginDetailStore;
  readonly home: HomeStore;
  readonly ranking: RankingStore;
  readonly search: SearchStore;
  readonly favorites: FavoritesStore;
  readonly history: HistoryStore;
  readonly watchLater: WatchLaterStore;
  readonly following: FollowingStore;
  readonly space: SpaceStore;
  readonly collection: CollectionStore;
  readonly groups: GroupsStore;
  readonly discussion: DiscussionStore;
  readonly dynamic: DynamicDetailStore;
  readonly imageViewer: ImageViewerStore;
  readonly watch: WatchStore;
  readonly playerControls: PlayerControlsStore;
  readonly drawer: DrawerStore;
  readonly live: LiveStore;
}
