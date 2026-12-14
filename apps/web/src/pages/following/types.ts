import type { DynamicFeedItem, DynamicFeedType } from '@/types/dynamic'

export interface FollowingUpView {
  mid: string
  name: string
  avatarUrl: string
  initial: string
  hasUpdate: boolean
}

export interface FollowingLiveUserView {
  mid: string
  name: string
  avatarUrl: string
  initial: string
  roomId: number
  title: string
}

export interface FollowingVideoView {
  dynamicId: string
  videoId: string
  title: string
  authorName: string
  authorId?: string
  coverUrl: string
  durationLabel: string
  playCountLabel: string
  pubTimeLabel: string
}

export interface FollowingPageViewModel {
  loggedIn: boolean
  ups: FollowingUpView[]
  liveUsers?: FollowingLiveUserView[]
  selectedMid: string | null
  selectedUpName: string
  feedType: DynamicFeedType
  status: 'idle' | 'loading' | 'ready' | 'empty' | 'error'
  videos: FollowingVideoView[]
  dynamics: DynamicFeedItem[]
  hasMore: boolean
  refreshing: boolean
  loadingMore: boolean
  errorMessage: string | null
  loadMoreError: string | null
  likingIds: ReadonlySet<string>
  likeFeedback: string
}
