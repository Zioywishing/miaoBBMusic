import type { DynamicFeedItem, SpaceCollectionKind } from '@/types/dynamic'
import type { RelationTag, SpaceRelationTab, SpaceRelationUser, SpaceVideoOrder } from '@/types/space'

export type SpaceTab = 'videos' | 'collections' | 'favorites' | 'dynamics' | 'coins' | 'likes'
export type SpaceVideoCollectionStatus = 'idle' | 'loading' | 'ready' | 'empty' | 'privacy' | 'auth' | 'error'

export interface SpaceVideoCollectionBucketView {
  status: SpaceVideoCollectionStatus
  items: SpaceVideoView[]
  privacyHidden: boolean
  requiresLogin: boolean
  error: string | null
}
export type SpaceRelationStatus = 'idle' | 'loading' | 'ready' | 'empty' | 'error'

export interface SpaceProfileView {
  mid: string
  name: string
  avatarUrl: string
  topPhotoUrl: string | null
  sign: string
  level: number
  fansLabel: string
  followingCountLabel: string
  archiveCountLabel: string
  likeNumLabel: string
  following: boolean
}

export interface SpaceVideoView {
  videoId: string
  title: string
  authorName: string
  authorId?: string
  coverUrl: string
  durationLabel: string
  playCountLabel: string
  danmakuLabel?: string
  pubdateLabel?: string
}

export interface SpaceCollectionCardView {
  kind: SpaceCollectionKind
  id: number
  mid: string
  title: string
  coverUrl: string
  description: string
  total: number
  updatedLabel: string
}

export interface SpaceCollectionDetailView {
  kind: SpaceCollectionKind
  id: number
  title: string
  description: string
  total: number
  status: 'loading' | 'ready' | 'empty' | 'error'
  items: SpaceVideoView[]
  hasMore: boolean
  loadingMore: boolean
  error: string | null
}

export interface SpaceFavoriteFolderCardView {
  id: number
  mid: string
  title: string
  intro: string
  coverUrl: string
  mediaCount: number
  isSubscribed: boolean
}

export interface SpaceFavoriteDetailView {
  id: number
  mid: string
  title: string
  intro: string
  mediaCount: number
  isSubscribed: boolean
  subscribePending: boolean
  subscribeFeedback: string
  subscribeRequiresLogin: boolean
  status: 'loading' | 'ready' | 'empty' | 'error'
  items: SpaceVideoView[]
  hasMore: boolean
  loadingMore: boolean
  error: string | null
}

export interface SpaceRelationBucketView {
  items: SpaceRelationUser[]
  page: number
  total: number
  hasMore: boolean
  loading: boolean
  loadingMore: boolean
  status: SpaceRelationStatus
  error: string | null
  requiresLogin: boolean
  privacyHidden: boolean
  limitedByPrivacy: boolean
  loaded: boolean
}

export type FollowGroupDialogMode = 'assign' | 'manage'

export interface FollowGroupDialogState {
  open: boolean
  mode: FollowGroupDialogMode
  targetMid: string | null
  targetName: string
  loading: boolean
  saving: boolean
  creating: boolean
  mutatingTagId: number | null
  error: string
  selectedTagIds: number[]
  deleteTarget: RelationTag | null
  deleting: boolean
  deleteError: string
}

export interface SpaceRelationsViewModel {
  open: boolean
  activeTab: SpaceRelationTab
  isSelf: boolean
  currentUserMid: string | null
  ownerName: string
  followingCountLabel: string
  fansCountLabel: string
  searchKeyword: string
  appliedKeyword: string
  followings: SpaceRelationBucketView
  followers: SpaceRelationBucketView
  togglingMids: ReadonlySet<string>
  feedback: string
  feedbackRequiresLogin: boolean
  tags?: RelationTag[]
  tagsLoading?: boolean
  tagsLoaded?: boolean
  tagsError?: string | null
  activeTagId?: number | null
}

export interface SpacePageViewModel {
  mid: string
  isSelf: boolean
  isAuthenticated?: boolean
  activeTab: SpaceTab
  profileStatus: 'loading' | 'ready' | 'error'
  profile: SpaceProfileView | null
  profileError: string | null
  followPending: boolean
  followMessage: string
  followRequiresLogin: boolean
  isBlocked: boolean
  unblockPending: boolean
  order: SpaceVideoOrder
  keyword: string
  videosStatus: 'loading' | 'ready' | 'empty' | 'error'
  videos: SpaceVideoView[]
  total: number
  hasMore: boolean
  loadingMore: boolean
  videosError: string | null
  videosRequireLogin: boolean
  collectionsStatus: 'idle' | 'loading' | 'ready' | 'empty' | 'error'
  collections: SpaceCollectionCardView[]
  collectionsHasMore: boolean
  collectionsLoadingMore: boolean
  collectionsError: string | null
  activeCollection: SpaceCollectionDetailView | null
  collectionFeedback: string
  favoritesStatus: 'idle' | 'loading' | 'ready' | 'empty' | 'error'
  favorites: SpaceFavoriteFolderCardView[]
  favoritesHasMore: boolean
  favoritesLoadingMore: boolean
  favoritesPrivacyHidden: boolean
  favoritesError: string | null
  activeFavorite: SpaceFavoriteDetailView | null
  favoriteFeedback: string
  dynamicsStatus: 'idle' | 'loading' | 'ready' | 'empty' | 'error'
  dynamics: DynamicFeedItem[]
  dynamicsHasMore: boolean
  dynamicsLoadingMore: boolean
  dynamicsRefreshing: boolean
  dynamicsError: string | null
  likingDynamicIds: ReadonlySet<string>
  dynamicFeedback: string
  coins?: SpaceVideoCollectionBucketView
  likes?: SpaceVideoCollectionBucketView
}
