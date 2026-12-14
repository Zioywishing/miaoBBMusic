import type {
  BootstrapSnapshotDto,
  NativeMethodMap as CoreWireMethods,
  SettingsDto as BaseSettingsDto,
  SettingsPatchDto as BaseSettingsPatchDto,
  VideoDetailDto as BaseVideoDetailDto,
  VideoSummaryDto as BaseVideoSummaryDto,
} from './generated/hybrid'
import type { PluginMethodMap } from './plugin-methods'
import type { MediaStreamInfo, WebPlayerMethods } from './player'

export type ThemeModeDto = 'system' | 'light' | 'dark'
export type PlayModeDto = 'order' | 'single' | 'loop' | 'shuffle'
export type FeedCategoryDto = 'rcmd' | 'popular' | 'rank_anime' | 'rank_game' | 'rank_knowledge' | 'rank_tech' | 'music' | 'rank_life' | 'weekly' | 'rank_music' | 'rank_cover' | 'cover' | 'performance' | 'live'
export type MobileNavPositionDto = 'auto' | 'bottom' | 'top'
export type PreferredVideoQualityDto = 'auto' | '2160p' | '1080p60' | '1080p' | '720p' | '480p'
export type PreferredAudioQualityDto = 'auto' | 'flac' | 'high' | 'standard'
export type CommentSortDto = 'hot' | 'time'
export type SpaceVideoOrderDto = 'pubdate' | 'click' | 'stow'
export type VideoInteractActionDto = 'like' | 'unlike' | 'coin' | 'triple' | 'follow' | 'unfollow'
export type SearchVideoOrderDto = 'totalrank' | 'click' | 'pubdate' | 'dm' | 'stow'
export type SearchPubtimeRangeDto = 'all' | '1d' | '7d' | '180d'
export type SearchUserOrderDto = 'default' | 'fans' | 'level'
export type SearchUserTypeDto = 0 | 1 | 2 | 3
export type CloudFavoriteSortOrderDto = 'mtime' | 'view' | 'pubtime'
export type SearchVideoDurationDto = 0 | 1 | 2 | 3 | 4
export type DanmakuModeDto = 1 | 4 | 5

export interface DanmakuSettingsDto {
  enabled: boolean
  opacity: number
  area: number
  fontSize: number
  speed: number
  blockTop: boolean
  blockBottom: boolean
  blockScroll: boolean
  preventOverlap?: boolean
}

export interface SettingsDto extends BaseSettingsDto {
  themeMode?: ThemeModeDto
  autoNext?: boolean
  playMode?: PlayModeDto
  danmaku?: DanmakuSettingsDto
  subtitleEnabled?: boolean
  subtitlePreferredLan?: string
  showHomeCategories?: boolean
  showSearchDiscovery?: boolean
  showDanmaku?: boolean
  showSubtitles?: boolean
  autoPlayNext?: boolean
  enableMiniPlayer?: boolean
  showComments?: boolean
  showRelated?: boolean
  showCommentBadges?: boolean
  showResumePrompt?: boolean
  showFollowingNav?: boolean
  showRankingNav?: boolean
  lastFeedCategory?: FeedCategoryDto
  mobileNavPosition?: MobileNavPositionDto
  preferredVideoQuality?: PreferredVideoQualityDto
  preferredAudioQuality?: PreferredAudioQualityDto
  preferredLiveQuality?: number
  restoreQueueOnLaunch?: boolean
  showVideoChapters?: boolean
  showMessagesNav?: boolean
  showLiveNav?: boolean
  showDownloadsNav?: boolean
  syncCloudHistory?: boolean
  enablePlayerGestures?: boolean
}

export interface SettingsPatchDto extends BaseSettingsPatchDto {
  themeMode?: ThemeModeDto | null
  autoNext?: boolean | null
  playMode?: PlayModeDto | null
  danmaku?: DanmakuSettingsDto | null
  subtitleEnabled?: boolean | null
  subtitlePreferredLan?: string | null
  showHomeCategories?: boolean | null
  showSearchDiscovery?: boolean | null
  showDanmaku?: boolean | null
  showSubtitles?: boolean | null
  autoPlayNext?: boolean | null
  enableMiniPlayer?: boolean | null
  showComments?: boolean | null
  showRelated?: boolean | null
  showCommentBadges?: boolean | null
  showResumePrompt?: boolean | null
  showFollowingNav?: boolean | null
  showRankingNav?: boolean | null
  lastFeedCategory?: FeedCategoryDto | null
  mobileNavPosition?: MobileNavPositionDto | null
  preferredVideoQuality?: PreferredVideoQualityDto | null
  preferredAudioQuality?: PreferredAudioQualityDto | null
  preferredLiveQuality?: number | null
  restoreQueueOnLaunch?: boolean | null
  showVideoChapters?: boolean | null
  showMessagesNav?: boolean | null
  showLiveNav?: boolean | null
  showDownloadsNav?: boolean | null
  syncCloudHistory?: boolean | null
  enablePlayerGestures?: boolean | null
}

export interface VideoStatsDto {
  view: number
  like: number
  coin: number
  favorite: number
  reply: number
  danmaku: number
  share: number
}

export interface VideoRelationDto {
  liked: boolean
  coined: number
  favorited: boolean
  following: boolean
}

export interface VideoSummaryDto extends BaseVideoSummaryDto {
  aid?: number | null
  authorId?: string | null
  authorAvatar?: string | null
  danmakuCount?: number | null
  pubdate?: number | null
  rcmdReason?: string | null
  editorialNote?: string | null
}

export interface VideoSeasonEpisodeDto {
  epId: number
  aid: number
  videoId: string
  partId: string
  title: string
  durationMs: number
  coverResourceId: string
  badge?: string | null
  isPgc?: boolean
}

export interface VideoSeasonSectionDto {
  sectionId: number
  title: string
  episodes: VideoSeasonEpisodeDto[]
}

export interface VideoSeasonDto {
  seasonId: number
  title: string
  coverResourceId: string | null
  epCount: number
  sections: VideoSeasonSectionDto[]
}

export interface FollowingUpDto {
  mid: string
  name: string
  avatarResourceId: string
  hasUpdate: boolean
}

export interface FollowingLiveUserDto {
  mid: string
  name: string
  avatarResourceId: string
  avatarUrl?: string
  roomId: number
  title: string
}

export interface FollowingPortalResponseDto {
  items: FollowingUpDto[]
  liveUsers?: FollowingLiveUserDto[]
}

export interface FollowingVideoItemDto extends VideoSummaryDto {
  dynamicId: string
  pubTs: number
  pubTimeLabel: string
}

export interface WatchLaterItemDto extends VideoSummaryDto {
  partId: string | null
  progressMs: number
  progressPercent: number
  watched: boolean
  addAt: number
  invalid: boolean
}

export type CloudHistoryBusinessDto = 'archive' | 'pgc' | 'live'
export type CloudHistoryFilterTypeDto = 'all' | 'archive' | 'pgc' | 'live'

export interface CloudHistoryItemDto {
  videoId: string
  aid: number
  business?: CloudHistoryBusinessDto | string
  kid?: string
  partId: string | null
  title: string
  authorName: string
  authorId: string | null
  coverResourceId: string
  durationMs: number
  positionMs: number
  progressPercent: number
  finished: boolean
  watchedAt: number
  epId?: number | null
  seasonId?: number | null
  roomId?: number | null
  liveStatus?: number | null
  badge?: string | null
  showTitle?: string | null
}

export interface CloudHistoryPageDto {
  items: CloudHistoryItemDto[]
  max: number
  viewAt: number
  cursorBusiness?: string
  hasMore: boolean
}

export interface CloudHistorySearchPageDto {
  keyword: string
  business: string
  items: CloudHistoryItemDto[]
  page: number
  hasMore: boolean
}

export interface PgcMetaDto {
  seasonId: number
  epId: number
  mediaId: number
  seasonType: number
  seasonTitle: string
  epTitle: string
  badge?: string | null
  publishStatus: string
  ratingScore?: string | null
  following: boolean
  isPreview: boolean
  canInteract: boolean
  lastEpId?: number | null
  lastTimeMs?: number | null
  lastFinished?: boolean
  followStatus?: 1 | 2 | 3 | null
  seasons?: PgcSeasonRefDto[]
}

export interface PgcSeasonRefDto {
  seasonId: number
  seasonTitle: string
  badge?: string
  coverUrl?: string
}

export interface VideoStaffMemberDto {
  mid: string
  title: string
  name: string
  avatarUrl: string
  follower?: number
}

export interface VideoCloudProgressDto {
  positionMs: number
  cid: number | null
  finished: boolean
}

export interface VideoCloudProgressResponseDto {
  progress: VideoCloudProgressDto | null
}

export type VideoAiSummaryStatusDto = 'available' | 'empty' | 'unsupported'

export interface AiSummaryPartOutlineDto {
  timestamp: number
  content: string
}

export interface AiSummaryOutlineDto {
  title: string
  timestamp: number
  partOutline: AiSummaryPartOutlineDto[]
}

export interface VideoAiSummaryDto {
  status: VideoAiSummaryStatusDto
  summary: string
  outline: AiSummaryOutlineDto[]
}

export type EmoteBusinessDto = 'reply' | 'dynamic'

export interface EmoteItemDto {
  id: number
  text: string
  url: string | null
  size: 1 | 2
  isText: boolean
}

export interface EmotePackageDto {
  id: number
  name: string
  iconUrl: string | null
  packageType: number
  emotes: EmoteItemDto[]
}

export interface EmotePanelResultDto {
  business: EmoteBusinessDto | string
  packages: EmotePackageDto[]
}

export interface VideoDetailDto extends BaseVideoDetailDto {
  aid?: number | null
  authorId?: string | null
  authorAvatar?: string | null
  danmakuCount?: number | null
  pubdate?: number | null
  rcmdReason?: string | null
  stats?: VideoStatsDto | null
  relation?: VideoRelationDto | null
  season?: VideoSeasonDto | null
  pgc?: PgcMetaDto | null
  staff?: VideoStaffMemberDto[]
}

export interface EnrichedSearchPageDto {
  items: VideoSummaryDto[]
  nextCursor: string
  total: number
}

export interface SearchUserItemDto {
  mid: string
  name: string
  avatarResourceId: string
  sign: string
  fans: number
  videos: number
  level: number
  officialDesc: string | null
  isLive: boolean
  isFollowing: boolean
}

export interface SearchUsersPageDto {
  items: SearchUserItemDto[]
  page: number
  total: number
  nextCursor: string
  hasMore: boolean
}

export type SearchPgcTypeDto = 'media_bangumi' | 'media_ft'

export interface SearchPgcItemDto {
  seasonId: number
  mediaId: number
  title: string
  orgTitle: string
  coverResourceId: string
  seasonType: number
  seasonTypeName: string
  areas: string
  styles: string[]
  pubtime: number
  indexShow: string
  epCount: number
  score: string | null
  scoreUsers: number
  desc: string
  badge: string | null
}

export interface SearchPgcPageDto {
  searchType: SearchPgcTypeDto
  items: SearchPgcItemDto[]
  page: number
  total: number
  hasMore: boolean
}

export interface SearchLiveRoomDto {
  roomId: number
  uid: string
  title: string
  uname: string
  avatarUrl?: string
  avatarResourceId?: string
  coverUrl?: string
  coverResourceId?: string
  online: number
  cateName: string
  liveStatus: number
}

export interface SearchLiveRoomsPageDto {
  items: SearchLiveRoomDto[]
  page: number
  total: number
  hasMore: boolean
}

export type ResolvedShortLinkKindDto = 'video' | 'pgc' | 'live' | 'space' | 'unsupported'

export interface ResolvedShortLinkDto {
  resolvedUrl: string
  targetKind: ResolvedShortLinkKindDto
  videoId?: string | null
  epId?: number | null
  seasonId?: number | null
  roomId?: number | null
  mid?: string | null
  page?: number | null
  startSeconds?: number | null
}

export type PgcFollowTypeDto = 1 | 2
export type PgcFollowStatusDto = 1 | 2 | 3
export type PgcFollowStatusFilterDto = 0 | 1 | 2 | 3

export interface PgcFollowItemDto {
  seasonId: number
  mediaId: number
  title: string
  coverResourceId: string
  seasonType: number
  seasonTypeName: string
  areas: string[]
  badge: string | null
  isFinish: boolean
  totalCount: number
  indexShow: string
  progress: string
  firstEpId: number | null
  followStatus?: PgcFollowStatusFilterDto
}

export interface PgcFollowPageDto {
  followType: PgcFollowTypeDto
  followStatus?: PgcFollowStatusFilterDto
  items: PgcFollowItemDto[]
  page: number
  pageSize: number
  total: number
  hasMore: boolean
}

export type PgcTimelineTypeDto = 1 | 4

export interface PgcTimelineEpisodeDto {
  seasonId: number
  epId: number
  title: string
  coverUrl: string
  coverResourceId?: string
  pubTime: string
  pubTs: number
  pubIndex: string
  published: boolean
  delayed: boolean
  delayIndex: string
  delayReason: string
  follows: string
}

export interface PgcTimelineDayDto {
  date: string
  dateTs: number
  dayOfWeek: number
  isToday: boolean
  episodes: PgcTimelineEpisodeDto[]
}

export interface PgcTimelineResultDto {
  timelineType: PgcTimelineTypeDto
  days: PgcTimelineDayDto[]
}

export interface RelationTagDto {
  tagId: number
  name: string
  count: number
  tip: string
  isSpecial: boolean
  isDefault: boolean
}

export interface CloudFavoriteFolderDto {
  id: number
  fid: number
  mid: string
  title: string
  intro?: string | null
  coverResourceId: string | null
  mediaCount: number
  attr: number
  isPrivate: boolean
  isDefault: boolean
  favState: boolean
  ownership?: 'created' | 'collected'
  ownerName?: string | null
}

export interface CloudFavoriteVideoDto extends VideoSummaryDto {
  invalid: boolean
  favTime?: number | null
}

export interface CloudFavoriteResourcesPageDto {
  folderId: number
  title: string
  intro?: string | null
  coverResourceId: string | null
  mediaCount: number
  isSubscribed?: boolean
  items: CloudFavoriteVideoDto[]
  page: number
  pageSize: number
  hasMore: boolean
}

export interface SpaceFavoriteFoldersPageDto {
  items: CloudFavoriteFolderDto[]
  page: number
  total: number
  hasMore: boolean
  privacyHidden: boolean
}

export interface SpaceVideoCollectionPageDto {
  mid: string
  items: VideoSummaryDto[]
  privacyHidden: boolean
}

export interface WeeklySeriesIssueDto {
  number: number
  subject: string
  name: string
  label: string
}

export interface CloudFavoriteDealResponseDto {
  aid: number
  addedFolderIds: number[]
  removedFolderIds: number[]
  favorited: boolean
  prompt: boolean
}

export interface CommentEmoteDto {
  text: string
  url: string
  size?: number
}

export interface CommentItemDto {
  rpid: number
  root: number
  parent: number
  memberMid: string
  memberName: string
  memberAvatar: string
  memberLevel: number
  isUp: boolean
  isPinned: boolean
  message: string
  emotes: CommentEmoteDto[]
  pictures: string[]
  mentions?: Record<string, string>
  likeCount: number
  liked: boolean
  upLiked?: boolean
  replyCount: number
  ctime: number
  location: string | null
  repliesPreview: CommentItemDto[]
}

export interface WatchHistoryItemDto {
  videoId: string
  partId: string | null
  title: string
  authorName: string
  authorId: string | null
  coverResourceId: string
  durationMs: number
  positionMs: number
  watchedAt: number
}

export interface SpaceProfileDto {
  mid: string
  name: string
  avatarResourceId: string
  sign: string
  level: number
  fans: number
  followingCount: number
  archiveCount: number
  likeNum: number
  topPhotoResourceId: string | null
  following: boolean
}

export interface SpaceRelationUserDto {
  mid: string
  name: string
  avatarResourceId?: string
  avatarUrl?: string
  sign: string
  following: boolean
  mutual: boolean
  mtime: number
}

export interface SpaceRelationsPageDto {
  items: SpaceRelationUserDto[]
  page: number
  total: number
  hasMore: boolean
  privacyHidden: boolean
  limitedByPrivacy: boolean
}

export interface DanmakuItemDto {
  id: string
  timeMs: number
  mode: number
  fontSize: number
  color: string
  timestamp: number
  text: string
}

export interface DanmakuSendResponseDto {
  cid: number
  dmid: string
  item: DanmakuItemDto
}


export interface SubtitleTrackDto {
  id: string
  lan: string
  lanDoc: string
  isAi: boolean
  subtitleUrl: string
}

export interface VideoChapterDto {
  title: string
  fromMs: number
  toMs: number
}

export interface VideoChaptersResponseDto {
  cid: number
  chapters: VideoChapterDto[]
}

export interface VideoShotDataDto {
  available: boolean
  imgXLen: number
  imgYLen: number
  imgXSize: number
  imgYSize: number
  images: string[]
  index: number[]
}

export interface VideoTagDto {
  tagId: number
  tagName: string
}

export interface VideoTagsResponseDto {
  tags: VideoTagDto[]
}

export interface SubtitleTracksResponseDto {
  cid: number
  needLogin: boolean
  tracks: SubtitleTrackDto[]
  chapters?: VideoChapterDto[]
}

export type LocalLyricsFormatDto = 'lrc' | 'srt'

export interface StoredLocalLyricsDto {
  scopeKey: string
  videoId: string
  partId?: string | null
  label: string
  format: LocalLyricsFormatDto
  cues: SubtitleCueDto[]
  secondaryCues?: SubtitleCueDto[]
  updatedAt: number
}

export interface AudioSceneNodeDto {
  pluginId: string
  nodeId: string
  parameters?: Record<string, number>
  configuration?: Record<string, unknown>
}

export interface AudioSceneDto {
  id: string
  name: string
  createdAt: number
  updatedAt: number
  nodes: AudioSceneNodeDto[]
}

export interface DiagnosticPluginDto {
  name: string
  version: string
  enabled: boolean
}

export interface DiagnosticsCountsDto {
  folders: number
  favoriteVideos: number
  watchHistory: number
  bookmarks: number
  audioScenes: number
  localLyrics: number
}

export interface DiagnosticsSummaryDto {
  appName: string
  appVersion: string
  platform: string
  storageBytes: number
  counts: DiagnosticsCountsDto
  plugins: DiagnosticPluginDto[]
}

export interface SubtitleCueDto {
  index: number
  fromMs: number
  toMs: number
  text: string
}

export interface SubtitleFetchResponseDto {
  url: string
  cues: SubtitleCueDto[]
}

export interface PracticeBookmarkDto {
  id: string
  videoId: string
  partId: string | null
  label: string
  startMs: number
  endMs: number
  createdAt: number
}

export interface HotSearchItemDto {
  keyword: string
  showName: string
  iconResourceId: string | null
  position: number
}

export type CoreSnapshotDto = Omit<
  Pick<BootstrapSnapshotDto, 'platform' | 'auth' | 'favorites' | 'favoriteVideos' | 'settings' | 'player' | 'revision'>,
  'settings'
> & {
  settings: SettingsDto
}

export type LibraryImportModeDto = 'merge' | 'subfolder'

export interface LibraryExportStatsDto {
  folders: number
  videos: number
  bookmarks: number
  audioScenes?: number
}

export interface LibraryExportJsonResultDto {
  filename: string
  mimeType: string
  content: string
  stats: LibraryExportStatsDto
}

export interface LibraryExportM3u8ResultDto {
  filename: string
  mimeType: string
  content: string
  count: number
}

export interface LibraryImportJsonResultDto {
  importedFolders: number
  importedVideos: number
  importedBookmarks: number
  importedAudioScenes?: number
  skippedDuplicates: number
  revision: string
}

export interface SystemFileFilterDto {
  name: string
  extensions: string[]
}

export interface SystemSaveTextFileRequestDto {
  suggestedName: string
  content: string
  filters?: SystemFileFilterDto[]
}

export interface SystemSaveTextFileResultDto {
  saved: boolean
  canceled?: boolean
  supported?: boolean
}

export interface SystemOpenTextFileRequestDto {
  filters?: SystemFileFilterDto[]
  maxBytes?: number
}

export interface SystemOpenTextFileResultDto {
  canceled: boolean
  filename?: string
  content?: string
  supported?: boolean
}

export interface FeedPageDto {
  category: string
  items: VideoSummaryDto[]
  page: number
  freshIdx: number
  hasMore: boolean
  chartLabel?: string
}

export interface SavedQueueItemDto {
  videoId: string
  partId: string
  title: string
  authorName: string
  authorId?: string | null
  coverId?: string | null
  durationMs: number
}

export interface SavedQueueStateDto {
  items: SavedQueueItemDto[]
  currentIndex: number
  playMode: PlayModeDto
}

export interface StorageUsageDto {
  mediaCacheBytes: number
  totalBytes: number
}

export type SpaceCollectionKindDto = 'season' | 'series'
export type DynamicFeedTypeDto = 'all' | 'video' | 'draw'
export type DynamicItemKindDto = 'av' | 'draw' | 'forward' | 'word' | 'live' | 'pgc'
export type MessageKindDto = 'reply' | 'at' | 'like' | 'system'
export type MessageTargetKindDto = 'video' | 'dynamic' | 'other'

export interface SpaceCollectionSummaryDto {
  kind: SpaceCollectionKindDto | string
  id: number
  mid: string
  title: string
  coverUrl?: string
  coverResourceId?: string
  description: string
  total: number
  updatedAt: number
}

export interface SpaceCollectionsPageDto {
  items: SpaceCollectionSummaryDto[]
  page: number
  pageSize: number
  total: number
  hasMore: boolean
}

export interface SpaceCollectionArchivesPageDto {
  kind: SpaceCollectionKindDto | string
  id: number
  title: string
  items: VideoSummaryDto[]
  page: number
  pageSize: number
  total: number
  hasMore: boolean
}

export interface DynamicImageDto {
  url: string
  width?: number
  height?: number
}

export interface DynamicLiveCardDto {
  roomId: number
  title: string
  coverUrl: string
  areaName: string
  liveStatus: number
  online: number
  watchedText: string
}

export interface DynamicPgcCardDto {
  epId?: number | null
  seasonId?: number | null
  title: string
  coverUrl: string
  badge: string
  playText: string
  durationText: string
}

export type DynamicArticleBlockDto =
  | { kind: 'heading'; text: string }
  | { kind: 'paragraph'; text: string }
  | { kind: 'quote'; text: string }
  | { kind: 'list'; ordered: boolean; items: string[] }
  | { kind: 'image'; url: string; width: number; height: number; caption?: string | null }
  | { kind: 'code'; lang: string; content: string }
  | { kind: 'divider' }

export interface DynamicArticleDetailDto {
  id: string
  title: string
  authorMid: string
  authorName: string
  authorAvatarUrl: string
  pubTimeLabel: string
  blocks: DynamicArticleBlockDto[]
  commentIdStr?: string | null
  commentType?: number | null
  commentCount: number
  likeCount: number
}

export interface DynamicOriginItemDto {
  deleted: boolean
  deletedReason?: string | null
  id: string
  kind: DynamicItemKindDto | string
  authorMid: string
  authorName: string
  text: string
  emotes?: CommentEmoteDto[]
  video?: VideoSummaryDto | null
  images?: DynamicImageDto[]
  live?: DynamicLiveCardDto | null
  pgc?: DynamicPgcCardDto | null
  hasFullArticle?: boolean
}

export interface DynamicFeedItemDto {
  id: string
  kind: DynamicItemKindDto | string
  authorMid: string
  authorName: string
  authorAvatarUrl?: string
  authorAvatarResourceId?: string
  pubTs: number
  pubTimeLabel: string
  text: string
  emotes?: CommentEmoteDto[]
  title?: string | null
  video?: VideoSummaryDto | null
  images?: DynamicImageDto[]
  live?: DynamicLiveCardDto | null
  pgc?: DynamicPgcCardDto | null
  hasFullArticle?: boolean
  forwardCount: number
  commentCount: number
  likeCount: number
  liked: boolean
  orig?: DynamicOriginItemDto | null
  commentIdStr?: string | null
  commentType?: number | null
}

export interface DynamicFeedPageDto {
  items: DynamicFeedItemDto[]
  offset: string
  hasMore: boolean
}

export interface FollowingFeedPageDto {
  items: FollowingVideoItemDto[]
  dynamics?: DynamicFeedItemDto[]
  offset: string
  hasMore: boolean
}

export interface DynamicLikeResponseDto {
  dynamicId: string
  liked: boolean
}

export interface MessagesUnreadDto {
  reply: number
  at: number
  like: number
  system: number
  total: number
}

export interface MessageTargetDto {
  kind: MessageTargetKindDto | string
  bvid?: string | null
  aid?: number | null
  oidStr?: string | null
  replyType?: number | null
  rpid?: number | null
  rootRpid?: number | null
  title: string
  coverUrl?: string | null
  coverResourceId?: string | null
  uri?: string | null
  liked?: boolean
}

export interface MessageItemDto {
  id: number
  kind: MessageKindDto | string
  actorMid?: string | null
  actorName: string
  actorAvatarUrl?: string | null
  actorAvatarResourceId?: string | null
  extraActorsCount: number
  title?: string | null
  content: string
  sourceExcerpt?: string | null
  time: number
  target?: MessageTargetDto | null
}

export interface MessagesPageDto {
  items: MessageItemDto[]
  cursorId?: number | null
  cursorTime?: number | null
  hasMore: boolean
}

export interface BlockedKeywordRuleDto {
  id: string
  pattern: string
  isRegex: boolean
  createdAt: number
}

export interface BlockedUpRuleDto {
  mid: string
  name: string
  createdAt: number
}

export interface ContentBlocklistDto {
  keywords: BlockedKeywordRuleDto[]
  ups: BlockedUpRuleDto[]
}

export type RankingBoardIdDto =
  | 'popular'
  | 'weekly'
  | 'precious'
  | 'rank_all'
  | 'rank_anime'
  | 'rank_music'
  | 'rank_game'
  | 'rank_knowledge'
  | 'rank_tech'
  | 'rank_life'
  | 'rank_food'
  | 'rank_kichiku'
  | 'rank_cinephile'
  | 'rank_doc'

export type LiveStreamKindDto = 'hls-fmp4' | 'hls-ts' | 'flv'
export type OfflineDownloadModeDto = 'video' | 'audio'
export type OfflineDownloadStatusDto = 'queued' | 'downloading' | 'paused' | 'completed' | 'failed'

export interface SystemSaveBinaryFileRequestDto {
  suggestedName: string
  base64: string
  mimeType: string
  filters?: SystemFileFilterDto[]
}

export interface LiveRoomSummaryDto {
  roomId: number
  uid: string
  title: string
  uname: string
  avatarUrl?: string
  avatarResourceId?: string
  coverUrl?: string
  coverResourceId?: string
  online: number
  areaName: string
  parentAreaName: string
  liveStatus: number
}

export interface LiveSubAreaDto {
  id: number
  parentId: number
  name: string
  hot?: boolean
}

export interface LiveParentAreaDto {
  id: number
  name: string
  subAreas?: LiveSubAreaDto[]
}

export interface LiveRoomsPageDto {
  items: LiveRoomSummaryDto[]
  page: number
  hasMore: boolean
}

export interface LiveRoomDetailDto {
  roomId: number
  shortId: number
  uid: string
  title: string
  uname: string
  avatarUrl?: string
  avatarResourceId?: string
  coverUrl?: string
  coverResourceId?: string
  keyframeUrl?: string | null
  keyframeResourceId?: string | null
  areaName: string
  online: number
  liveStatus: number
  description: string
  liveStartTs?: number | null
  following?: boolean | null
}

export interface LiveQualityOptionDto {
  qn: number
  label: string
}

export interface LivePlayLineDto {
  index: number
  label: string
  sourceId: string
  streamUrl: string
  streamKind?: LiveStreamKindDto | string
  codec?: string
}

export interface LivePlayInfoDto {
  sourceId: string
  roomId: number
  currentQn: number
  acceptQn: LiveQualityOptionDto[]
  streamKind: LiveStreamKindDto | string
  streamUrl: string
  lines?: LivePlayLineDto[]
}

export interface LiveDanmuHostDto {
  host: string
  port: number
  wssPort: number
  wsPort: number
}

export interface LiveDanmuInfoDto {
  roomId: number
  uid: number
  token: string
  buvid: string
  hosts: LiveDanmuHostDto[]
}

export interface OfflineDownloadRecordDto {
  id: string
  videoId: string
  bvid?: string
  aid?: number | null
  partId: string
  partTitle?: string
  title: string
  authorName?: string
  creator?: string
  authorId?: string | null
  coverUrl?: string
  coverResourceId?: string
  durationMs: number
  mode: OfflineDownloadModeDto | string
  quality: number
  qualityLabel?: string
  audioQuality?: number | null
  status: OfflineDownloadStatusDto | string
  downloadedBytes: number
  totalBytes: number
  speedBytesPerSec: number
  error?: string | null
  createdAt: number
  updatedAt: number
  completedAt?: number | null
}

export interface OfflineDownloadsSnapshotDto {
  items: OfflineDownloadRecordDto[]
  totalBytes: number
  quotaBytes: number
}

type CoreMethods = Pick<
  CoreWireMethods,
  | 'system.handshake'
  | 'auth.startQrLogin'
  | 'auth.pollQrLogin'
  | 'auth.logout'
  | 'favorite.createFolder'
  | 'favorite.addVideo'
  | 'favorite.removeVideo'
  | 'favorite.renameNode'
  | 'favorite.deleteNode'
  | 'cache.clear'
>

export interface NativeMethodMap extends CoreMethods, PluginMethodMap, WebPlayerMethods {
  'search.videos': {
    request: {
      query: string
      cursor: string
      order?: SearchVideoOrderDto
      duration?: SearchVideoDurationDto
      tid?: number
      pubtimeRange?: SearchPubtimeRangeDto
    }
    response: EnrichedSearchPageDto
  }
  'search.users': {
    request: {
      query: string
      cursor?: string
      page?: number
      order?: SearchUserOrderDto
      userType?: SearchUserTypeDto
    }
    response: SearchUsersPageDto
  }
  'video.getDetail': { request: { videoId: string }; response: VideoDetailDto }
  'settings.update': { request: SettingsPatchDto; response: SettingsDto }
  'window.fullscreen': { request: { fullscreen: boolean; restore?: boolean }; response: { fullscreen: boolean; locked?: boolean } }
  'window.miniMode': { request: { enabled: boolean }; response: { enabled: boolean; supported?: boolean } }
  'window.mediaKeysActive': { request: { active: boolean }; response: { active: boolean; registered?: string[] } }
  'system.saveTextFile': { request: SystemSaveTextFileRequestDto; response: SystemSaveTextFileResultDto }
  'system.saveBinaryFile': { request: SystemSaveBinaryFileRequestDto; response: SystemSaveTextFileResultDto }
  'system.openTextFile': { request: SystemOpenTextFileRequestDto; response: SystemOpenTextFileResultDto }
  'library.exportJson': { request: Record<string, never>; response: LibraryExportJsonResultDto }
  'library.exportM3u8': { request: { nodeId: string }; response: LibraryExportM3u8ResultDto }
  'library.importJson': { request: { content: string; mode?: LibraryImportModeDto }; response: LibraryImportJsonResultDto }
  'queue.getSaved': { request: Record<string, never>; response: SavedQueueStateDto }
  'queue.save': { request: SavedQueueStateDto; response: { savedCount: number } }
  'queue.clearSaved': { request: Record<string, never>; response: { cleared: boolean } }
  'media.resolve': { request: { videoId: string; partId: string; quality?: number; audioQuality?: number; allowFlac?: boolean; allowHevc?: boolean; epId?: number }; response: { sourceId: string; videoUrl: string; audioUrl: string; durationMs: number; contentIdentity: unknown; selection?: { videoQuality: number; audioQuality: number; videoQualities: number[]; audioQualities: number[] }; streamInfo?: MediaStreamInfo | null; offline?: boolean; audioOnly?: boolean; isPreview?: boolean } }
  'media.release': { request: { sourceId: string }; response: { released: boolean } }
  'app.getBootstrapSnapshot': { request: Record<string, never>; response: CoreSnapshotDto & { storage: StorageUsageDto } }
  'app.getCoreSnapshot': { request: Record<string, never>; response: CoreSnapshotDto }
  'storage.getUsage': { request: Record<string, never>; response: StorageUsageDto }
  'app.getRawSnapshot': { request: Record<string, never>; response: { stored: Record<string, unknown>; environment: Record<string, unknown>; volatile: Record<string, unknown> } }
  'app.getStoredState': { request: { key: string }; response: { key: string; value: unknown } }
  'system.getEnvironment': { request: Record<string, never>; response: { platform: string; dataDirectory: string; pluginSdk: string; conditions: { charging?: boolean; unmetered?: boolean | null; idle?: boolean; connected?: boolean | null; interactive?: boolean; powerSave?: boolean; backgroundAllowed?: boolean; [key: string]: unknown } } }

  // Feed & recommendations
  'feed.recommended': {
    request: { category?: FeedCategoryDto; page?: number; freshIdx?: number }
    response: FeedPageDto
  }
  'feed.ranking': {
    request: { board: RankingBoardIdDto; page?: number; weeklyNumber?: number }
    response: FeedPageDto
  }
  'feed.weeklyIssues': {
    request: Record<string, never>
    response: { items: WeeklySeriesIssueDto[] }
  }
  'video.related': {
    request: { videoId: string }
    response: { videoId: string; items: VideoSummaryDto[] }
  }
  'video.interact': {
    request: { videoId?: string; action: VideoInteractActionDto; multiply?: number; selectLike?: boolean; targetMid?: string }
    response: { action: string; liked: boolean | null; coined: number | null; favorited: boolean | null; following: boolean | null; message: string | null }
  }

  // Cloud favorites (Bilibili)
  'cloudFavorites.folders': {
    request: { videoId?: string; aid?: number; mid?: string }
    response: { mid: string; folders: CloudFavoriteFolderDto[] }
  }
  'cloudFavorites.resources': {
    request: { folderId: number; page?: number; pageSize?: number; keyword?: string; order?: CloudFavoriteSortOrderDto }
    response: CloudFavoriteResourcesPageDto
  }
  'cloudFavorites.deal': {
    request: { videoId?: string; aid?: number; addFolderIds?: number[]; delFolderIds?: number[] }
    response: CloudFavoriteDealResponseDto
  }
  'cloudFavorites.create': {
    request: { title: string; intro?: string; isPrivate?: boolean }
    response: { folder: CloudFavoriteFolderDto }
  }
  'cloudFavorites.edit': {
    request: { folderId: number; title: string; intro?: string; isPrivate?: boolean; ownership?: 'created' | 'collected'; isDefault?: boolean }
    response: { folder: CloudFavoriteFolderDto }
  }
  'cloudFavorites.delete': {
    request: { folderId: number; ownership?: 'created' | 'collected'; isDefault?: boolean }
    response: { deleted: boolean; folderId: number }
  }
  'cloudFavorites.subscribe': {
    request: { folderId: number }
    response: { subscribed: boolean }
  }
  'cloudFavorites.unsubscribe': {
    request: { folderId: number }
    response: { unsubscribed: boolean }
  }
  'fav.cloud.subscribe': {
    request: { folderId: number }
    response: { subscribed: boolean }
  }
  'fav.cloud.unsubscribe': {
    request: { folderId: number }
    response: { unsubscribed: boolean }
  }
  'cloudFavorites.cleanInvalid': {
    request: { folderId: number }
    response: { cleaned: boolean }
  }
  'fav.cloud.cleanInvalid': {
    request: { folderId: number }
    response: { cleaned: boolean }
  }
  'cloudFavorites.moveResources': {
    request: { srcFolderId: number; targetFolderId: number; aids: number[] }
    response: { moved: boolean }
  }
  'fav.cloud.moveResources': {
    request: { srcFolderId: number; targetFolderId: number; aids: number[] }
    response: { moved: boolean }
  }
  'cloudFavorites.copyResources': {
    request: { srcFolderId: number; targetFolderId: number; aids: number[] }
    response: { copied: boolean }
  }
  'fav.cloud.copyResources': {
    request: { srcFolderId: number; targetFolderId: number; aids: number[] }
    response: { copied: boolean }
  }

  // PGC (Bangumi / Documentary / Movie / Drama)
  'pgc.follow': {
    request: { seasonId: number; follow: boolean }
    response: { seasonId: number; following: boolean }
  }
  'pgc.followList': {
    request: { followType?: PgcFollowTypeDto; followStatus?: PgcFollowStatusFilterDto; page?: number; pageSize?: number }
    response: PgcFollowPageDto
  }
  'pgc.followStatusUpdate': {
    request: { seasonId: number; status: PgcFollowStatusDto }
    response: { seasonId: number; status: PgcFollowStatusDto }
  }
  'pgc.updateFollowStatus': {
    request: { seasonId: number; status: PgcFollowStatusDto }
    response: { seasonId: number; status: PgcFollowStatusDto }
  }
  'pgc.timeline': {
    request: { timelineType: PgcTimelineTypeDto; before?: number; after?: number; forceRefresh?: boolean }
    response: PgcTimelineResultDto
  }
  'relation.tags': {
    request: Record<string, never>
    response: { items: RelationTagDto[] }
  }
  'relation.tagMembers': {
    request: { tagId: number; page?: number; pageSize?: number }
    response: SpaceRelationsPageDto
  }
  'relation.userTags': {
    request: { fid: string }
    response: { fid: string; tagIds: number[] }
  }
  'relation.setUserTags': {
    request: { fid: string; tagIds: number[] }
    response: { fid: string; tagIds: number[] }
  }
  'relation.createTag': {
    request: { name: string }
    response: RelationTagDto
  }
  'relation.renameTag': {
    request: { tagId: number; name: string }
    response: { updated: boolean }
  }
  'relation.deleteTag': {
    request: { tagId: number }
    response: { deleted: boolean }
  }
  'search.pgc': {
    request: { keyword: string; searchType: SearchPgcTypeDto; page?: number }
    response: SearchPgcPageDto
  }
  'search.live': {
    request: { keyword: string; page?: number }
    response: SearchLiveRoomsPageDto
  }
  'link.resolveShort': {
    request: { url: string }
    response: ResolvedShortLinkDto
  }

  // Comments
  'comments.list': {
    request: { videoId?: string; aid?: number; oidStr?: string; oid?: number | string; replyType?: number; sort?: CommentSortDto; next?: number; offset?: string }
    response: { aid: number; oidStr?: string; replyType?: number; total: number; next: number; nextOffset: string | null; isEnd: boolean; pinned: CommentItemDto | null; items: CommentItemDto[] }
  }
  'comments.replies': {
    request: { videoId?: string; aid?: number; oidStr?: string; oid?: number | string; replyType?: number; root: number; page?: number; pageSize?: number }
    response: { aid: number; oidStr?: string; replyType?: number; root: CommentItemDto | null; items: CommentItemDto[]; page: number; pageSize: number; total: number; hasMore: boolean }
  }
  'comments.post': {
    request: { videoId?: string; aid?: number; oidStr?: string; oid?: number | string; replyType?: number; message: string; root?: number; parent?: number }
    response: { comment: CommentItemDto; oidStr?: string; replyType?: number }
  }
  'comments.like': {
    request: { videoId?: string; aid?: number; oidStr?: string; oid?: number | string; replyType?: number; rpid: number; liked: boolean }
    response: { rpid: number; liked: boolean; oidStr?: string; replyType?: number }
  }
  'comments.delete': {
    request: { videoId?: string; aid?: number; oidStr?: string; oid?: number | string; replyType?: number; rpid: number }
    response: { aid: number; oidStr?: string; replyType?: number; rpid: number; deleted: boolean }
  }
  'comments.emotePanel': {
    request: { business?: EmoteBusinessDto }
    response: EmotePanelResultDto
  }

  // Following feed & UP portal
  'following.feed': {
    request: { offset?: string; hostMid?: string; feedType?: DynamicFeedTypeDto }
    response: FollowingFeedPageDto
  }
  'following.portal': {
    request: Record<string, never>
    response: FollowingPortalResponseDto
  }
  'dynamic.like': {
    request: { dynamicId: string; like: boolean }
    response: DynamicLikeResponseDto
  }
  'dynamic.detail': {
    request: { dynamicId: string }
    response: DynamicArticleDetailDto
  }

  // Watch Later (Bilibili toview)
  'watchLater.list': {
    request: Record<string, never>
    response: { total: number; items: WatchLaterItemDto[] }
  }
  'watchLater.add': {
    request: { videoId?: string; bvid?: string; aid?: number }
    response: { added: boolean }
  }
  'watchLater.remove': {
    request: { videoId?: string; aid?: number }
    response: { removed: boolean }
  }
  'watchLater.clearViewed': {
    request: Record<string, never>
    response: { cleared: boolean }
  }
  'watchLater.clearAll': {
    request: Record<string, never>
    response: { cleared: boolean }
  }
  'toview.clearAll': {
    request: Record<string, never>
    response: { cleared: boolean }
  }

  // Creator Space
  'space.profile': {
    request: { mid: string }
    response: SpaceProfileDto
  }
  'space.videos': {
    request: { mid: string; page?: number; pageSize?: number; order?: SpaceVideoOrderDto; keyword?: string }
    response: { mid: string; items: VideoSummaryDto[]; page: number; pageSize: number; total: number; hasMore: boolean }
  }
  'space.collections': {
    request: { mid: string; page?: number; pageSize?: number }
    response: SpaceCollectionsPageDto
  }
  'space.collectionArchives': {
    request: { mid: string; kind: SpaceCollectionKindDto; id: number; page?: number; pageSize?: number }
    response: SpaceCollectionArchivesPageDto
  }
  'space.dynamics': {
    request: { mid: string; offset?: string }
    response: DynamicFeedPageDto
  }
  'space.followings': {
    request: { mid: string; page?: number; pageSize?: number; keyword?: string }
    response: SpaceRelationsPageDto
  }
  'space.followers': {
    request: { mid: string; page?: number; pageSize?: number }
    response: SpaceRelationsPageDto
  }
  'space.favorites': {
    request: { mid: string; page?: number; pageSize?: number }
    response: SpaceFavoriteFoldersPageDto
  }
  'space.coinedVideos': {
    request: { mid: string }
    response: SpaceVideoCollectionPageDto
  }
  'space.likedVideos': {
    request: { mid: string }
    response: SpaceVideoCollectionPageDto
  }

  // Messages Inbox (Law 5 Default-OFF)
  'messages.unread': {
    request: Record<string, never>
    response: MessagesUnreadDto
  }
  'messages.reply': {
    request: { cursorId?: number; cursorTime?: number }
    response: MessagesPageDto
  }
  'messages.at': {
    request: { cursorId?: number; cursorTime?: number }
    response: MessagesPageDto
  }
  'messages.like': {
    request: { cursorId?: number; cursorTime?: number }
    response: MessagesPageDto
  }
  'messages.system': {
    request: { cursor?: number }
    response: MessagesPageDto
  }

  // Content Blocklist (SQLite offline)
  'blocklist.get': {
    request: Record<string, never>
    response: ContentBlocklistDto
  }
  'blocklist.addKeyword': {
    request: { pattern: string; isRegex?: boolean }
    response: ContentBlocklistDto
  }
  'blocklist.removeKeyword': {
    request: { id: string }
    response: ContentBlocklistDto
  }
  'blocklist.addUp': {
    request: { mid: string; name: string }
    response: ContentBlocklistDto
  }
  'blocklist.removeUp': {
    request: { mid: string }
    response: ContentBlocklistDto
  }

  // Danmaku
  'danmaku.list': {
    request: { cid?: number | string; partId?: string }
    response: { cid: number; items: DanmakuItemDto[] }
  }
  'danmaku.send': {
    request: {
      cid?: number | string
      partId?: string
      videoId?: string
      bvid?: string
      text: string
      timeMs: number
      color?: string | number
      mode?: DanmakuModeDto
      fontSize?: number
    }
    response: DanmakuSendResponseDto
  }


  // Official Bilibili CC Subtitles, Video Chapters & Local Lyrics
  'video.chapters': {
    request: { videoId?: string; bvid?: string; aid?: number; cid: number | string; partId?: string }
    response: VideoChaptersResponseDto
  }
  'video.cloudProgress': {
    request: { videoId?: string; bvid?: string; aid?: number; cid?: number | string; partId?: string }
    response: VideoCloudProgressResponseDto
  }
  'video.aiSummary': {
    request: { videoId?: string; bvid?: string; cid?: number | string; partId?: string; upMid?: string }
    response: VideoAiSummaryDto
  }
  'video.videoshot': {
    request: { videoId?: string; bvid?: string; aid?: number; cid: number | string }
    response: VideoShotDataDto
  }
  'video.tags': {
    request: { videoId?: string; bvid?: string; aid?: number }
    response: VideoTagsResponseDto
  }
  'subtitles.list': {
    request: { videoId?: string; bvid?: string; aid?: number; cid?: number | string; partId?: string }
    response: SubtitleTracksResponseDto
  }
  'subtitles.fetch': {
    request: { url: string; cid?: number | string; trackId?: string }
    response: SubtitleFetchResponseDto
  }
  'subtitles.local.get': {
    request: { videoId: string; partId?: string }
    response: { item: StoredLocalLyricsDto | null }
  }
  'subtitles.local.save': {
    request: {
      videoId: string
      partId?: string
      label: string
      format: LocalLyricsFormatDto
      cues: SubtitleCueDto[]
      secondaryCues?: SubtitleCueDto[]
    }
    response: { item: StoredLocalLyricsDto }
  }
  'subtitles.local.remove': {
    request: { videoId: string; partId?: string }
    response: { removed: boolean }
  }

  // Plugin-Agnostic Audio Chain Scenes
  'audioScenes.list': {
    request: Record<string, never>
    response: { items: AudioSceneDto[] }
  }
  'audioScenes.save': {
    request: { id?: string; name: string; nodes: AudioSceneNodeDto[] }
    response: { item: AudioSceneDto; items: AudioSceneDto[] }
  }
  'audioScenes.remove': {
    request: { id: string }
    response: { removed: boolean; items: AudioSceneDto[] }
  }

  // Redacted Diagnostics Summary
  'diagnostics.summary': {
    request: Record<string, never>
    response: DiagnosticsSummaryDto
  }

  // Persistent per-video Practice A-B Bookmarks
  'bookmarks.list': {
    request: { videoId: string; partId?: string }
    response: { videoId: string; items: PracticeBookmarkDto[] }
  }
  'bookmarks.save': {
    request: { videoId: string; partId?: string; label?: string; startMs: number; endMs: number }
    response: { item: PracticeBookmarkDto; items: PracticeBookmarkDto[] }
  }
  'bookmarks.remove': {
    request: { videoId?: string; partId?: string; id: string }
    response: { removedId: string; items: PracticeBookmarkDto[] }
  }

  // Search metadata & history
  'search.hot': {
    request: Record<string, never>
    response: { items: HotSearchItemDto[] }
  }
  'search.suggest': {
    request: { term: string }
    response: { term: string; items: string[] }
  }
  'search.history.list': {
    request: Record<string, never>
    response: { items: string[] }
  }
  'search.history.add': {
    request: { keyword: string }
    response: { items: string[] }
  }
  'search.history.remove': {
    request: { keyword: string }
    response: { items: string[] }
  }
  'search.history.clear': {
    request: Record<string, never>
    response: { items: string[] }
  }

  // Watch history
  'history.list': {
    request: Record<string, never>
    response: { items: WatchHistoryItemDto[] }
  }
  'history.upsert': {
    request: {
      videoId: string
      partId?: string | null
      title?: string
      authorName?: string
      authorId?: string | null
      coverUrl?: string
      coverResourceId?: string
      durationMs?: number
      positionMs?: number
      watchedAt?: number
    }
    response: { item: WatchHistoryItemDto; items: WatchHistoryItemDto[] }
  }
  'history.remove': {
    request: { videoId: string }
    response: { items: WatchHistoryItemDto[] }
  }
  'history.clear': {
    request: Record<string, never>
    response: { items: WatchHistoryItemDto[] }
  }
  'history.cloudList': {
    request: {
      type?: CloudHistoryFilterTypeDto
      max?: number
      viewAt?: number
      cursorBusiness?: string
      pageSize?: number
    }
    response: CloudHistoryPageDto
  }
  'history.cloudSearch': {
    request: {
      keyword: string
      business?: CloudHistoryFilterTypeDto
      page?: number
      pageSize?: number
    }
    response: CloudHistorySearchPageDto
  }
  'history.cloudRemove': {
    request: { kid?: string; videoId?: string; aid?: number }
    response: { removed: boolean }
  }
  'history.cloudClear': {
    request: Record<string, never>
    response: { cleared: boolean }
  }
  'history.cloudShadowGet': {
    request: Record<string, never>
    response: { paused: boolean }
  }
  'history.cloudShadowSet': {
    request: { paused: boolean }
    response: { paused: boolean }
  }
  'history.reportProgress': {
    request: { videoId: string; aid?: number; cid: number; playedTimeSec: number; ended?: boolean }
    response: { reported: boolean }
  }

  // Bilibili Live Rooms (Law 5 Default-OFF)
  'live.areas': {
    request: Record<string, never>
    response: { items: LiveParentAreaDto[] }
  }
  'live.popular': {
    request: { page?: number; parentAreaId?: number; areaId?: number }
    response: LiveRoomsPageDto
  }
  'live.followed': {
    request: { page?: number }
    response: LiveRoomsPageDto
  }
  'live.roomDetail': {
    request: { roomId: number }
    response: LiveRoomDetailDto
  }
  'live.playInfo': {
    request: { roomId: number; qn?: number }
    response: LivePlayInfoDto
  }
  'live.releasePlay': {
    request: { sourceId?: string; sourceIds?: string[] }
    response: { released: boolean; releasedCount?: number }
  }
  'live.danmuInfo': {
    request: { roomId: number }
    response: LiveDanmuInfoDto
  }
  'live.sendDanmaku': {
    request: { roomId: number; msg: string; color?: number; mode?: number }
    response: { sent: boolean }
  }

  // Resumable Local Offline Cache (Law 5 Default-OFF)
  'downloads.list': {
    request: Record<string, never>
    response: OfflineDownloadsSnapshotDto
  }
  'downloads.start': {
    request: {
      videoId: string
      partId: string
      mode: OfflineDownloadModeDto
      quality?: number
      audioQuality?: number
      title?: string
      partTitle?: string
      authorName?: string
      authorId?: string | null
      coverUrl?: string
      durationMs?: number
    }
    response: OfflineDownloadRecordDto
  }
  'downloads.pause': {
    request: { id: string }
    response: OfflineDownloadsSnapshotDto
  }
  'downloads.resume': {
    request: { id: string }
    response: OfflineDownloadsSnapshotDto
  }
  'downloads.cancel': {
    request: { id: string }
    response: OfflineDownloadsSnapshotDto
  }
  'downloads.remove': {
    request: { id: string }
    response: OfflineDownloadsSnapshotDto
  }
  'downloads.clearAll': {
    request: Record<string, never>
    response: OfflineDownloadsSnapshotDto
  }
  'downloads.setQuota': {
    request: { quotaBytes: number }
    response: OfflineDownloadsSnapshotDto
  }
}

export type NativeMethod = keyof NativeMethodMap
export type RequestOf<M extends NativeMethod> = NativeMethodMap[M]['request']
export type ResponseOf<M extends NativeMethod> = NativeMethodMap[M]['response']

export const SUBTITLES_CUES_RPC = 'subtitles.fetch' as const
