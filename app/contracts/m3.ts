/**
 * Shared read-only projection contracts for M3 pure TS Signals pages:
 * `Home`, `Ranking`, and `Search`.
 *
 * Security & architecture invariants:
 * - Zero raw proxy URLs, filesystem paths, cookies, tokens, headers, or credentials.
 * - Zero Rust-formatted Chinese UI copy, count/duration/year formatting, or pure UI state.
 * - All images/covers/avatars pass through `MediaImageStore` as opaque `"m:N"` keys.
 * - All 64-bit entity IDs are serialized as strings.
 */

export interface M3PageFrame {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
  readonly top: number;
  readonly bottom: number;
}

export interface M3LoadIssue {
  readonly label: string;
  readonly detail: string;
}

// ---------------------------------------------------------------------------
// 1. Home & Ranking (Feed)
// ---------------------------------------------------------------------------

export interface FeedTabProjection {
  readonly id: string;
  readonly label: string;
  readonly active: boolean;
}

export interface FeedCardProjection {
  readonly index: number;
  readonly mediaKey: string;
  readonly coverAsset: string;
  readonly title: string;
  readonly author: string;
  readonly authorId: string;
  readonly playCount: number | null;
  readonly durationMs: number;
  readonly publishTs: number | null;
  readonly progress: number | null;
  readonly editorialNote: string;
  readonly rank: number | null;
  readonly canOpenMenu: boolean;
}

export interface WeeklyIssueOption {
  readonly number: number;
  readonly name: string;
  readonly active: boolean;
}

export interface HomeProjection {
  readonly showCategories: boolean;
  readonly activeCategory: string;
  readonly categories: readonly FeedTabProjection[];
  readonly cards: readonly FeedCardProjection[];
  readonly loading: boolean;
  readonly empty: boolean;
  readonly hasMore: boolean;
  readonly emptyMessage: string;
  readonly issues: readonly M3LoadIssue[];
  readonly coarse: boolean;
  readonly initialScrollY: number;
  readonly scrollResetToken: number;
}

export interface RankingProjection {
  readonly activeBoard: string;
  readonly boards: readonly FeedTabProjection[];
  readonly chartLabel: string;
  readonly isWeekly: boolean;
  readonly weeklyLoading: boolean;
  readonly weeklyIssues: readonly WeeklyIssueOption[];
  readonly cards: readonly FeedCardProjection[];
  readonly loading: boolean;
  readonly empty: boolean;
  readonly hasMore: boolean;
  readonly emptyMessage: string;
  readonly issues: readonly M3LoadIssue[];
  readonly coarse: boolean;
  readonly initialScrollY: number;
  readonly scrollResetToken: number;
}

// ---------------------------------------------------------------------------
// 2. Search
// ---------------------------------------------------------------------------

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
  readonly busy: boolean;
  readonly error: string | null;
  readonly direct: boolean;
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
  readonly idle: boolean;
  readonly linkPage: boolean;
  readonly fallback: boolean;
  readonly discovery: boolean;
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
  readonly linkFallback: SearchLinkFallbackProjection | null;
  readonly issues: readonly M3LoadIssue[];
  readonly videos: readonly FeedCardProjection[];
  readonly users: readonly SearchUserItemProjection[];
  readonly pgc: readonly SearchPgcItemProjection[];
  readonly live: readonly SearchLiveItemProjection[];
  readonly imeHeight: number;
  readonly coarse: boolean;
  readonly initialScrollY: number;
}
