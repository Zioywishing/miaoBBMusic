import { text, numberKey, type Params } from '../router/routes';
import type { FeedCardProjection } from './feed';
import type { Filter } from './filters';
import type { LoadIssue } from './page';

export type Tab = 'video' | 'user' | 'ft' | 'bangumi' | 'live';
export function searchTab(params: Params | null): Tab {
  const tab = text(params?.tab).trim();
  if (tab === 'users') return 'user';
  return tab === 'user' || tab === 'ft' || tab === 'bangumi' || tab === 'live' ? tab : 'video';
}
export function searchIdentity(p: Params, keys: readonly Filter[]) {
  return [
    searchTab(p),
    ...keys.map((row) => (row.wire === 'uint' ? numberKey(p[row.key]) : text(p[row.key]))),
  ];
}

export type SearchTabId = 'video' | 'bangumi' | 'ft' | 'live' | 'user';
export type SearchFilterKey = string;

export interface SearchTabProjection {
  readonly id: SearchTabId;
  readonly label: string;
  readonly active: boolean;
}

export interface SearchFilterOptionProjection {
  readonly value: string | number;
  readonly label: string;
  readonly active: boolean;
  readonly visible: boolean;
}

export interface SearchFilterRowProjection {
  readonly rail: string;
  readonly key: SearchFilterKey;
  readonly label: string;
  readonly options: readonly SearchFilterOptionProjection[];
}

export interface SearchHotItemProjection {
  readonly rank: number;
  readonly keyword: string;
  readonly showName: string;
}

export type SearchDirectJumpKind = 'video' | 'pgc' | 'live' | 'short';

export interface SearchDirectJumpProjection {
  readonly kind: SearchDirectJumpKind;
  readonly targetId: string;
  readonly displayHost: string;
  readonly displayPath: string;
  readonly part: number | null;
  readonly startSecs: number | null;
  readonly direct: boolean;
}

export interface SearchLinkTargetProjection {
  readonly title: string | null;
  readonly canOpenTarget: boolean;
}

export interface SearchLinkFallbackProjection {
  readonly query: string;
  readonly resolvedTitle: string | null;
  readonly canOpenTarget: boolean;
}

export interface SearchUserItemProjection {
  readonly index: number;
  readonly mid: string;
  readonly name: string;
  readonly avatarAsset: string;
  readonly bio: string;
  readonly fans: number;
  readonly videos: number;
  readonly isLive: boolean;
  readonly following: boolean;
  readonly followPending: boolean;
}

export interface SearchPgcItemProjection {
  readonly index: number;
  readonly seasonId: string;
  readonly mediaKey: string;
  readonly title: string;
  readonly coverAsset: string;
  readonly score: string;
  readonly seasonTypeName: string;
  readonly pubtime: number;
  readonly areas: string;
  readonly styles: readonly string[];
  readonly indexShow: string;
  readonly epCount: number;
  readonly badge: string;
  readonly desc: string;
}

export interface SearchLiveItemProjection {
  readonly index: number;
  readonly roomId: string;
  readonly uid: string;
  readonly title: string;
  readonly coverAsset: string;
  readonly avatarAsset: string;
  readonly uname: string;
  readonly isLive: boolean;
  readonly online: number;
  readonly cateName: string;
}

export interface SearchProjection {
  readonly literal: boolean;
  readonly linkFlag: boolean;
  readonly resultTab: string;
  readonly query: string;
  readonly draft: string;
  readonly editing: boolean;
  readonly composing: boolean;
  readonly activeTab: SearchTabId;
  readonly tabs: readonly SearchTabProjection[];
  readonly routeFilterOpen: boolean;
  readonly hasActiveFilters: boolean;
  readonly filterRows: readonly SearchFilterRowProjection[];
  readonly resetLabel: string;
  readonly resetEmptyLabel: string;
  readonly total: number;
  readonly unit: string;
  readonly busyText: string;
  readonly emptyText: string;
  readonly followOffLabel: string;
  readonly followOnLabel: string;
  readonly loading: boolean;
  readonly pending: boolean;
  readonly hasMore: boolean;
  readonly historyEnabled: boolean;
  readonly showDiscovery: boolean;
  readonly history: readonly string[];
  readonly hot: readonly SearchHotItemProjection[];
  readonly suggestions: readonly string[];
  readonly activeSuggestion: number | null;
  readonly directJump: SearchDirectJumpProjection | null;
  readonly linkTarget: SearchLinkTargetProjection | null;
  readonly issues: readonly LoadIssue[];
  readonly videos: readonly FeedCardProjection[];
  readonly users: readonly SearchUserItemProjection[];
  readonly pgc: readonly SearchPgcItemProjection[];
  readonly live: readonly SearchLiveItemProjection[];
  readonly imeHeight: number;
  readonly coarse: boolean;
  readonly initialScrollY: number;
}
