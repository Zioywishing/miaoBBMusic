export interface FollowingUpView {
  mid: string
  name: string
  avatarUrl: string
  initial: string
  hasUpdate: boolean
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
  selectedMid: string | null
  selectedUpName: string
  status: 'idle' | 'loading' | 'ready' | 'empty' | 'error'
  videos: FollowingVideoView[]
  hasMore: boolean
  refreshing: boolean
  loadingMore: boolean
  errorMessage: string | null
  loadMoreError: string | null
}
