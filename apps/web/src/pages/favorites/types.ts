export type FavoritesTab = 'local' | 'cloud' | 'watch-later'
export type LocalFavoriteSortKey = 'added' | 'title' | 'author' | 'duration'

export interface FavoriteNodeView {
  nodeId: string
  label: string
  nodes: FavoriteNodeView[]
  videoIds: string[]
}

export interface FavoriteVideoView {
  videoId: string
  title: string
  authorName: string
  coverUrl: string
  durationLabel: string
}

export interface CloudFolderView {
  id: number
  title: string
  coverUrl: string | null
  mediaCount: number
  isPrivate: boolean
  isDefault: boolean
}

export interface CloudVideoView {
  videoId: string
  bvid: string
  title: string
  authorName: string
  authorId?: string
  coverUrl: string
  durationLabel: string
  playCountLabel: string
  danmakuLabel?: string
  invalid: boolean
}

export interface LocalFolderOption {
  nodeId: string
  label: string
}

export interface CloudImportProgress {
  active: boolean
  phase: 'fetching' | 'importing'
  done: number
  total: number
  skipped: number
}

export interface CloudFavoritesViewModel {
  loggedIn: boolean
  foldersStatus: 'idle' | 'loading' | 'ready' | 'empty' | 'error'
  foldersError: string | null
  foldersAuthExpired: boolean
  folders: CloudFolderView[]
  selectedFolderId: number | null
  selectedFolder: CloudFolderView | null
  mobileDetailOpen: boolean
  resourcesStatus: 'idle' | 'loading' | 'ready' | 'empty' | 'error'
  resourcesError: string | null
  loadMoreError?: string | null
  videos: CloudVideoView[]
  validCount: number
  hasMore: boolean
  loadingMore: boolean
  refreshing: boolean
  searchQuery: string
  activeKeyword: string
  showSearch: boolean
  searching: boolean
  notice: string
  importDialogOpen: boolean
  importMode: 'new' | 'existing'
  importFolderName: string
  importParentNodeId: string
  importTargetNodeId: string
  localFolderOptions: LocalFolderOption[]
  importProgress: CloudImportProgress
  importError: string
}

export interface WatchLaterVideoView {
  videoId: string
  bvid: string
  aid: number | null
  partId: string | null
  title: string
  authorName: string
  authorId?: string
  coverUrl: string
  durationLabel: string
  playCountLabel: string
  progressPercent: number
  watched: boolean
  statusLabel: string
  invalid: boolean
}

export interface WatchLaterViewModel {
  loggedIn: boolean
  status: 'idle' | 'loading' | 'ready' | 'empty' | 'error'
  videos: WatchLaterVideoView[]
  total: number
  validCount: number
  watchedCount: number
  refreshing: boolean
  clearingViewed: boolean
  removingId: string
  errorMessage: string | null
  authExpired: boolean
  notice: string
}
