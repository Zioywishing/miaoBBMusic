import { WebPipeline } from '@/playback/WebPipeline'
import { SUBTITLES_CUES_RPC } from '@contracts/app-methods'
import type {
  AudioSceneDto,
  AudioSceneNodeDto,
  CloudFavoriteFolderDto,
  CloudFavoriteSortOrderDto,
  CloudFavoriteVideoDto,
  CloudHistoryFilterTypeDto,
  CloudHistoryItemDto,
  CommentEmoteDto,
  CommentItemDto,
  ContentBlocklistDto,
  CoreSnapshotDto,
  DanmakuItemDto,
  DiagnosticsSummaryDto,
  DynamicArticleBlockDto,
  DynamicArticleDetailDto,
  DynamicFeedItemDto,
  DynamicImageDto,
  DynamicLiveCardDto,
  DynamicOriginItemDto,
  DynamicPgcCardDto,
  EmoteBusinessDto,
  EmoteItemDto,
  EmotePackageDto,
  EmotePanelResultDto,
  EnrichedSearchPageDto,
  FollowingLiveUserDto,
  FollowingUpDto,
  FollowingVideoItemDto,
  HotSearchItemDto,
  LiveDanmuInfoDto,
  LiveParentAreaDto,
  LivePlayInfoDto,
  LiveRoomDetailDto,
  LiveRoomSummaryDto,
  MessageItemDto,
  OfflineDownloadRecordDto,
  OfflineDownloadsSnapshotDto,
  MessagesPageDto,
  MessagesUnreadDto,
  MessageTargetDto,
  PgcFollowItemDto,
  PgcFollowStatusDto,
  PgcFollowStatusFilterDto,
  PgcFollowTypeDto,
  PgcTimelineDayDto,
  PgcTimelineEpisodeDto,
  PgcTimelineTypeDto,
  RelationTagDto,
  PgcMetaDto,
  PgcSeasonRefDto,
  ResolvedShortLinkDto,
  SearchLiveRoomDto,
  SearchPgcItemDto,
  PracticeBookmarkDto,
  SavedQueueStateDto,
  SearchUserItemDto,
  SettingsDto,
  SettingsPatchDto,
  SpaceCollectionSummaryDto,
  SpaceProfileDto,
  SpaceRelationUserDto,
  StoredLocalLyricsDto,
  VideoAiSummaryDto,
  VideoChapterDto,
  VideoDetailDto,
  VideoShotDataDto,
  VideoStaffMemberDto,
  VideoTagDto,
  VideoSeasonDto,
  VideoSummaryDto,
  WatchHistoryItemDto,
  WeeklySeriesIssueDto,
  WatchLaterItemDto,
} from '@contracts/app-methods'
import type {
  ProcessingGraphEdge,
  ProcessingNodeSelection,
  WebPlayerMethods,
  WebPlayerOpen,
} from '@contracts/player'
import type {
  BootstrapSnapshotDto,
  FavoriteNodeDto,
  FavoriteVideoDto,
  HybridErrorDto,
  PlayerSessionDto,
} from '@contracts/generated/hybrid'
import type { NativeTransport } from '@/hybrid/NativeTransport'
import {
  AppError,
  type AppEvent,
  type AppSettings,
  type AppSnapshot,
  type AudioScene,
  type AudioSceneNode,
  type AudioSceneSaveInput,
  type DiagnosticsSummary,
  type AuthState,
  type FavoriteTreeNode,
  type FavoriteVideoModel,
  type MobileNavPosition,
  type PreferredAudioQuality,
  type PreferredVideoQuality,
  type PgcMeta,
  type PgcSeasonRef,
  type PlayerSession,
  type ResolvedShortLink,
  type SearchDuration,
  type SearchTid,
  type SearchLiveRoomItem,
  type SearchLiveRoomsPage,
  type SearchPgcItem,
  type SearchPgcPage,
  type SearchPgcType,
  type SearchOrder,
  type SearchPubtimeRange,
  type SearchUserOrder,
  type SearchUserType,
  type SearchResultModel,
  type SearchUserItem,
  type SearchUsersPageModel,
  type SpaceCollectionArchivesPage,
  type SpaceCollectionKind,
  type SpaceCollectionsPage,
  type SpaceCollectionSummary,
  type ThemeMode,
  type VideoAiSummary,
  type VideoAiSummaryStatus,
  type VideoCardModel,
  type VideoDetailModel,
  type VideoInteractInput,
  type VideoInteractResult,
  type VideoSeason,
  type VideoShotData,
  type VideoStaffMember,
  type VideoTag,
} from '@/types/app'
import type {
  PgcFollowItem,
  PgcFollowPage,
  PgcFollowType,
  PgcFollowStatus,
  PgcFollowStatusFilter,
  PgcTimelineDay,
  PgcTimelineEpisode,
  PgcTimelineResult,
  PgcTimelineType,
} from '@/types/pgcFollow'
import type {
  CloudFavoriteCreateInput,
  CloudFavoriteDealResult,
  CloudFavoriteEditInput,
  CloudFavoriteMoveCopyInput,
  CloudFavoriteFolder,
  CloudFavoriteOwnership,
  CloudFavoriteResourceItem,
  CloudFavoriteSortOrder,
  CloudFavoriteResourcesPageModel,
} from '@/types/cloudFavorites'
import type {
  CommentEmoteMap,
  CommentModel,
  CommentRepliesPageModel,
  CommentSort,
  CommentTargetInput,
  CommentsPageModel,
  EmoteBusiness,
  EmoteItem,
  EmotePackage,
  EmotePanelResult,
} from '@/types/comments'
import {
  DEFAULT_DANMAKU_SETTINGS,
  type DanmakuListModel,
  type DanmakuOverlayItem,
  type DanmakuSendInput,
  type DanmakuSendResult,
  type DanmakuSettings,
} from '@/types/danmaku'
import type { FeedCategory, FeedPageModel } from '@/types/feed'
import type { FollowingFeedPageModel, FollowingLiveUser, FollowingPortalModel, FollowingUp, FollowingVideoItem } from '@/types/following'
import type {
  CloudHistoryBusiness,
  CloudHistoryFilterType,
  CloudHistoryItem,
  CloudHistoryPageModel,
  CloudHistorySearchPageModel,
  CloudHistoryShadowResult,
  HotSearchItem,
  WatchHistoryItem,
  WatchHistoryUpsertInput,
  VideoCloudProgress,
} from '@/types/history'
import type {
  LibraryExportJsonResult,
  LibraryExportM3u8Result,
  LibraryImportJsonResult,
  LibraryImportMode,
  SystemOpenTextFileInput,
  SystemOpenTextFileResult,
  SystemSaveTextFileInput,
  SystemSaveTextFileResult,
} from '@/types/library'
import type { WatchLaterItem, WatchLaterListModel } from '@/types/watchLater'
import type { PlayMode, SavedQueueState } from '@/types/queue'
import type { PracticeBookmark, PracticeBookmarkSaveInput } from '@/types/bookmarks'
import type { RelationTag, SpaceFavoriteFoldersPage, SpaceVideoCollectionPage, SpaceProfileModel, SpaceRelationsPage, SpaceRelationUser, SpaceVideoOrder, SpaceVideosPageModel } from '@/types/space'
import type { LocalLyricsEntry, LocalLyricsSaveInput, SubtitleFetchModel, SubtitleTracksModel, VideoChapter, VideoChaptersModel } from '@/types/subtitles'
import type { ContentBlocklist } from '@/types/blocklist'
import type {
  DynamicArticleBlock,
  DynamicArticleDetail,
  DynamicFeedItem,
  DynamicFeedPage,
  DynamicFeedType,
  DynamicImage,
  DynamicItemKind,
  DynamicLikeResult,
  DynamicLiveCard,
  DynamicOriginItem,
  DynamicPgcCard,
  RichFollowingFeedPageModel,
} from '@/types/dynamic'
import type {
  MessageItem,
  MessageKind,
  MessagesPage,
  MessagesUnread,
  MessageTarget,
  MessageTargetKind,
} from '@/types/messages'
import {
  DEFAULT_OFFLINE_QUOTA_BYTES,
  type OfflineDownloadMode,
  type OfflineDownloadRecord,
  type OfflineDownloadsSnapshot,
  type OfflineDownloadStartInput,
  type OfflineDownloadStatus,
} from '@/types/downloads'
import type {
  LiveDanmuInfo,
  LiveParentArea,
  LivePlayInfo,
  LivePlayLine,
  LiveRoomDetail,
  LiveRoomsPage,
  LiveRoomSummary,
  LiveStreamKind,
} from '@/types/live'
import { RANKING_BOARD_IDS, type RankingBoardId, type RankingFeedPageModel, type WeeklySeriesIssue } from '@/types/ranking'

const VALID_THEME_MODES = new Set<ThemeMode>(['system', 'light', 'dark'])
const VALID_PLAY_MODES = new Set<PlayMode>(['order', 'single', 'loop', 'shuffle'])
const VALID_FEED_CATEGORIES = new Set<FeedCategory>(['rcmd', 'popular', 'rank_anime', 'rank_game', 'rank_knowledge', 'rank_tech', 'music', 'rank_life'])
const VALID_MOBILE_NAV_POSITIONS = new Set<MobileNavPosition>(['auto', 'bottom', 'top'])
const VALID_VIDEO_QUALITY_PREFS = new Set<PreferredVideoQuality>(['auto', '2160p', '1080p60', '1080p', '720p', '480p'])
const VALID_AUDIO_QUALITY_PREFS = new Set<PreferredAudioQuality>(['auto', 'flac', 'high', 'standard'])
const VALID_LIVE_QUALITY_PREFS = new Set<number>([0, 80, 150, 250, 400, 10_000, 20_000, 25_000, 30_000])

function mapVideo(dto: VideoSummaryDto): VideoCardModel {
  const video: VideoCardModel = {
    videoId: dto.id,
    bvid: dto.bvid,
    title: dto.title,
    authorName: dto.creator,
    durationMs: dto.durationMs,
    plays: dto.playCount,
    coverId: dto.coverResourceId,
    tone: dto.tone,
  }
  if (dto.aid !== undefined) video.aid = dto.aid
  if (dto.authorId !== undefined) video.authorId = dto.authorId
  if (dto.authorAvatar !== undefined) video.authorAvatar = dto.authorAvatar
  if (dto.danmakuCount !== undefined) video.danmakuCount = dto.danmakuCount
  if (dto.pubdate !== undefined) video.pubdate = dto.pubdate
  if (dto.rcmdReason !== undefined) video.rcmdReason = dto.rcmdReason
  if (dto.editorialNote !== undefined) video.editorialNote = dto.editorialNote
  return video
}

function mapSeason(dto: VideoSeasonDto): VideoSeason {
  return {
    seasonId: dto.seasonId,
    title: dto.title,
    coverId: dto.coverResourceId ?? null,
    epCount: dto.epCount,
    sections: (dto.sections ?? []).map((section) => ({
      sectionId: section.sectionId,
      title: section.title,
      episodes: (section.episodes ?? []).map((ep) => ({
        epId: ep.epId,
        aid: ep.aid,
        videoId: ep.videoId,
        partId: ep.partId,
        title: ep.title,
        durationMs: ep.durationMs,
        coverId: ep.coverResourceId,
        badge: ep.badge ?? null,
        isPgc: Boolean(ep.isPgc),
      })),
    })),
  }
}

function mapPgcMeta(dto: PgcMetaDto): PgcMeta {
  return {
    seasonId: dto.seasonId,
    epId: dto.epId,
    mediaId: dto.mediaId ?? 0,
    seasonType: dto.seasonType ?? 1,
    seasonTitle: dto.seasonTitle ?? '',
    epTitle: dto.epTitle ?? '',
    badge: dto.badge ?? null,
    publishStatus: dto.publishStatus ?? '',
    ratingScore: dto.ratingScore ?? null,
    following: Boolean(dto.following),
    isPreview: Boolean(dto.isPreview),
    canInteract: Boolean(dto.canInteract),
    ...(dto.lastEpId !== undefined ? { lastEpId: typeof dto.lastEpId === 'number' && dto.lastEpId > 0 ? dto.lastEpId : null } : {}),
    ...(dto.lastTimeMs !== undefined ? { lastTimeMs: typeof dto.lastTimeMs === 'number' && dto.lastTimeMs > 0 ? dto.lastTimeMs : null } : {}),
    ...(dto.lastFinished !== undefined ? { lastFinished: Boolean(dto.lastFinished) } : {}),
    ...(dto.followStatus !== undefined ? { followStatus: dto.followStatus === 1 || dto.followStatus === 2 || dto.followStatus === 3 ? dto.followStatus : null } : {}),
    ...(Array.isArray(dto.seasons)
      ? {
          seasons: dto.seasons
            .filter((item): item is PgcSeasonRefDto => Boolean(item && Number(item.seasonId) > 0))
            .map((item): PgcSeasonRef => ({
              seasonId: Number(item.seasonId),
              seasonTitle: item.seasonTitle ?? '',
              badge: item.badge ?? '',
              coverUrl: item.coverUrl ?? '',
            })),
        }
      : {}),
  }
}

function mapVideoStaffMember(dto: VideoStaffMemberDto): VideoStaffMember {
  return {
    mid: String(dto.mid ?? ''),
    title: dto.title ?? '',
    name: dto.name ?? '',
    avatarUrl: dto.avatarUrl ?? '',
    follower: Math.max(0, Number(dto.follower) || 0),
  }
}

function mapDetail(dto: VideoDetailDto): VideoDetailModel {
  const detail: VideoDetailModel = {
    ...mapVideo(dto),
    description: dto.description,
    parts: dto.parts.map((part) => ({ partId: part.id, label: part.title, durationMs: part.durationMs })),
  }
  if (dto.stats !== undefined) detail.stats = dto.stats ? { ...dto.stats } : null
  if (dto.relation !== undefined) detail.relation = dto.relation ? { ...dto.relation } : null
  if (dto.season !== undefined) detail.season = dto.season ? mapSeason(dto.season) : null
  if (dto.pgc !== undefined) detail.pgc = dto.pgc ? mapPgcMeta(dto.pgc) : null
  if (Array.isArray(dto.staff)) detail.staff = dto.staff.map(mapVideoStaffMember)
  return detail
}

function mapFollowingLiveUser(dto: FollowingLiveUserDto): FollowingLiveUser {
  return {
    mid: dto.mid,
    name: dto.name,
    avatarId: dto.avatarResourceId || dto.avatarUrl || '',
    roomId: Math.max(0, Number(dto.roomId) || 0),
    title: dto.title ?? '',
  }
}

function mapFollowingUp(dto: FollowingUpDto): FollowingUp {
  return {
    mid: dto.mid,
    name: dto.name,
    avatarId: dto.avatarResourceId,
    hasUpdate: Boolean(dto.hasUpdate),
  }
}

function mapFollowingVideo(dto: FollowingVideoItemDto): FollowingVideoItem {
  return {
    ...mapVideo(dto),
    dynamicId: dto.dynamicId,
    pubTs: dto.pubTs,
    pubTimeLabel: dto.pubTimeLabel,
  }
}

function mapWatchLaterItem(dto: WatchLaterItemDto): WatchLaterItem {
  return {
    ...mapVideo(dto),
    partId: dto.partId ?? null,
    progressMs: dto.progressMs,
    progressPercent: dto.progressPercent,
    watched: Boolean(dto.watched),
    addAt: dto.addAt,
    invalid: Boolean(dto.invalid),
  }
}

function mapCloudHistoryBusiness(raw?: string): CloudHistoryBusiness {
  if (raw === 'pgc' || raw === 'live' || raw === 'archive') return raw
  return 'archive'
}

function mapCloudHistoryFilterType(raw?: string): CloudHistoryFilterType {
  if (raw === 'archive' || raw === 'pgc' || raw === 'live') return raw
  return 'all'
}

function mapCloudHistoryItem(dto: CloudHistoryItemDto): CloudHistoryItem {
  const business = mapCloudHistoryBusiness(dto.business)
  const fallbackKid =
    business === 'live'
      ? `live_${dto.roomId ?? 0}`
      : `${business}_${dto.aid ?? 0}`
  return {
    videoId: dto.videoId,
    aid: dto.aid,
    business,
    kid: dto.kid && dto.kid.length > 0 ? dto.kid : fallbackKid,
    partId: dto.partId ?? null,
    title: dto.title,
    authorName: dto.authorName,
    authorId: dto.authorId ?? null,
    coverId: dto.coverResourceId,
    durationMs: dto.durationMs,
    positionMs: dto.positionMs,
    progressPercent: dto.progressPercent,
    finished: Boolean(dto.finished),
    watchedAt: dto.watchedAt,
    epId: dto.epId ?? null,
    seasonId: dto.seasonId ?? null,
    roomId: dto.roomId ?? null,
    liveStatus: dto.liveStatus ?? null,
    badge: dto.badge ?? null,
    showTitle: dto.showTitle ?? null,
  }
}

function mapSearch(dto: EnrichedSearchPageDto): SearchResultModel {
  return { videos: dto.items.map(mapVideo), nextCursor: dto.nextCursor, total: dto.total }
}

function mapSearchUser(dto: SearchUserItemDto): SearchUserItem {
  return {
    mid: dto.mid,
    name: dto.name,
    avatarId: dto.avatarResourceId,
    sign: dto.sign,
    fans: dto.fans,
    videos: dto.videos,
    level: dto.level,
    officialDesc: dto.officialDesc ?? null,
    isLive: Boolean(dto.isLive),
    isFollowing: Boolean(dto.isFollowing),
  }
}

function mapCloudFavoriteFolder(dto: CloudFavoriteFolderDto): CloudFavoriteFolder {
  const ownership: CloudFavoriteOwnership = dto.ownership === 'collected' ? 'collected' : 'created'
  return {
    id: dto.id,
    fid: dto.fid,
    mid: dto.mid,
    title: dto.title,
    intro: dto.intro ?? null,
    coverId: dto.coverResourceId ?? null,
    mediaCount: dto.mediaCount,
    attr: dto.attr,
    isPrivate: Boolean(dto.isPrivate),
    isDefault: Boolean(dto.isDefault),
    favState: Boolean(dto.favState),
    ownership,
    ownerName: dto.ownerName ?? null,
  }
}

function mapCloudFavoriteVideo(dto: CloudFavoriteVideoDto): CloudFavoriteResourceItem {
  const item: CloudFavoriteResourceItem = {
    ...mapVideo(dto),
    invalid: Boolean(dto.invalid),
  }
  if (dto.favTime !== undefined) item.favTime = dto.favTime
  return item
}

function mapFavorite(dto: FavoriteNodeDto): FavoriteTreeNode {
  return { nodeId: dto.id, label: dto.name, videoIds: [...dto.videoIds], nodes: dto.children.map(mapFavorite) }
}

function mapFavoriteVideo(dto: FavoriteVideoDto): FavoriteVideoModel {
  return {
    videoId: dto.id,
    bvid: dto.bvid,
    title: dto.title,
    authorName: dto.creator,
    durationMs: dto.durationMs,
    coverId: dto.coverResourceId,
  }
}

function mapPlayer(dto: PlayerSessionDto | null): PlayerSession | null {
  if (!dto) return null
  return {
    sessionId: dto.id,
    videoId: dto.videoId,
    partId: dto.partId,
    title: dto.title,
    authorName: dto.creator,
    durationMs: dto.durationMs,
    positionMs: dto.positionMs,
    playing: dto.playing,
    quality: dto.quality,
  }
}

function mapDanmakuSettings(raw?: Partial<DanmakuSettings> | null): DanmakuSettings {
  if (!raw || typeof raw !== 'object') return { ...DEFAULT_DANMAKU_SETTINGS }
  return {
    enabled: typeof raw.enabled === 'boolean' ? raw.enabled : DEFAULT_DANMAKU_SETTINGS.enabled,
    opacity: typeof raw.opacity === 'number' && Number.isFinite(raw.opacity) ? raw.opacity : DEFAULT_DANMAKU_SETTINGS.opacity,
    area: typeof raw.area === 'number' && Number.isFinite(raw.area) ? raw.area : DEFAULT_DANMAKU_SETTINGS.area,
    fontSize: typeof raw.fontSize === 'number' && Number.isFinite(raw.fontSize) ? raw.fontSize : DEFAULT_DANMAKU_SETTINGS.fontSize,
    speed: typeof raw.speed === 'number' && Number.isFinite(raw.speed) ? raw.speed : DEFAULT_DANMAKU_SETTINGS.speed,
    blockTop: typeof raw.blockTop === 'boolean' ? raw.blockTop : DEFAULT_DANMAKU_SETTINGS.blockTop,
    blockBottom: typeof raw.blockBottom === 'boolean' ? raw.blockBottom : DEFAULT_DANMAKU_SETTINGS.blockBottom,
    blockScroll: typeof raw.blockScroll === 'boolean' ? raw.blockScroll : DEFAULT_DANMAKU_SETTINGS.blockScroll,
    preventOverlap: typeof raw.preventOverlap === 'boolean' ? raw.preventOverlap : DEFAULT_DANMAKU_SETTINGS.preventOverlap,
  }
}

function mapSettings(dto: SettingsDto): AppSettings {
  const hasValidTheme = dto.themeMode !== undefined && VALID_THEME_MODES.has(dto.themeMode)
  const themeMode: ThemeMode = hasValidTheme
    ? dto.themeMode!
    : dto.followSystem
      ? 'system'
      : 'light'
  const followSystem = hasValidTheme ? themeMode === 'system' : Boolean(dto.followSystem)
  const playMode: PlayMode = dto.playMode !== undefined && VALID_PLAY_MODES.has(dto.playMode) ? dto.playMode : 'order'
  const autoPlayNext = typeof dto.autoPlayNext === 'boolean'
    ? dto.autoPlayNext
    : typeof dto.autoNext === 'boolean'
      ? dto.autoNext
      : false
  const showSubtitles = typeof dto.showSubtitles === 'boolean'
    ? dto.showSubtitles
    : typeof dto.subtitleEnabled === 'boolean'
      ? dto.subtitleEnabled
      : false
  const showDanmaku = typeof dto.showDanmaku === 'boolean' ? dto.showDanmaku : false
  const danmaku = mapDanmakuSettings(dto.danmaku)
  if (!showDanmaku) {
    danmaku.enabled = false
  } else if (dto.danmaku === undefined || dto.danmaku === null) {
    danmaku.enabled = true
  }

  return {
    resumePlayback: typeof dto.resumePlayback === 'boolean' ? dto.resumePlayback : true,
    followSystem,
    themeMode,
    autoNext: autoPlayNext,
    autoPlayNext,
    playMode,
    danmaku,
    subtitleEnabled: showSubtitles,
    showSubtitles,
    subtitlePreferredLan: typeof dto.subtitlePreferredLan === 'string' && dto.subtitlePreferredLan.trim() ? dto.subtitlePreferredLan.trim() : 'zh-CN',
    showHomeCategories: typeof dto.showHomeCategories === 'boolean' ? dto.showHomeCategories : false,
    showSearchDiscovery: typeof dto.showSearchDiscovery === 'boolean' ? dto.showSearchDiscovery : false,
    showDanmaku,
    enableMiniPlayer: typeof dto.enableMiniPlayer === 'boolean' ? dto.enableMiniPlayer : true,
    showComments: typeof dto.showComments === 'boolean' ? dto.showComments : true,
    showRelated: typeof dto.showRelated === 'boolean' ? dto.showRelated : true,
    showCommentBadges: typeof dto.showCommentBadges === 'boolean' ? dto.showCommentBadges : false,
    showResumePrompt: typeof dto.showResumePrompt === 'boolean' ? dto.showResumePrompt : false,
    showFollowingNav: typeof dto.showFollowingNav === 'boolean' ? dto.showFollowingNav : false,
    showRankingNav: typeof dto.showRankingNav === 'boolean' ? dto.showRankingNav : false,
    lastFeedCategory: dto.lastFeedCategory !== undefined && VALID_FEED_CATEGORIES.has(dto.lastFeedCategory as FeedCategory)
      ? (dto.lastFeedCategory as FeedCategory)
      : 'rcmd',
    mobileNavPosition: dto.mobileNavPosition !== undefined && VALID_MOBILE_NAV_POSITIONS.has(dto.mobileNavPosition)
      ? dto.mobileNavPosition
      : 'auto',
    preferredVideoQuality: dto.preferredVideoQuality !== undefined && VALID_VIDEO_QUALITY_PREFS.has(dto.preferredVideoQuality)
      ? dto.preferredVideoQuality
      : 'auto',
    preferredAudioQuality: dto.preferredAudioQuality !== undefined && VALID_AUDIO_QUALITY_PREFS.has(dto.preferredAudioQuality)
      ? dto.preferredAudioQuality
      : 'auto',
    preferredLiveQuality: typeof dto.preferredLiveQuality === 'number' && VALID_LIVE_QUALITY_PREFS.has(dto.preferredLiveQuality)
      ? dto.preferredLiveQuality
      : 0,
    restoreQueueOnLaunch: typeof dto.restoreQueueOnLaunch === 'boolean' ? dto.restoreQueueOnLaunch : false,
    showVideoChapters: typeof dto.showVideoChapters === 'boolean' ? dto.showVideoChapters : false,
    showMessagesNav: typeof dto.showMessagesNav === 'boolean' ? dto.showMessagesNav : false,
    showLiveNav: typeof dto.showLiveNav === 'boolean' ? dto.showLiveNav : false,
    showDownloadsNav: typeof dto.showDownloadsNav === 'boolean' ? dto.showDownloadsNav : false,
    syncCloudHistory: typeof dto.syncCloudHistory === 'boolean' ? dto.syncCloudHistory : true,
    enablePlayerGestures: typeof dto.enablePlayerGestures === 'boolean' ? dto.enablePlayerGestures : true,
  }
}

function mapEmotes(raw: readonly CommentEmoteDto[] | null | undefined): CommentEmoteMap {
  const emotes: CommentEmoteMap = {}
  for (const emote of raw ?? []) {
    if (emote?.text && emote.url) {
      emotes[emote.text] = {
        text: emote.text,
        url: emote.url,
        size: emote.size === 2 ? 2 : 1,
      }
    }
  }
  return emotes
}

function normalizeDynamicKind(raw: string | undefined): DynamicItemKind {
  if (raw === 'av' || raw === 'draw' || raw === 'forward' || raw === 'word' || raw === 'live' || raw === 'pgc') return raw
  return 'word'
}

function mapDynamicImage(dto: DynamicImageDto): DynamicImage {
  return {
    url: typeof dto.url === 'string' ? dto.url : '',
    width: typeof dto.width === 'number' && Number.isFinite(dto.width) && dto.width > 0 ? Math.round(dto.width) : 0,
    height: typeof dto.height === 'number' && Number.isFinite(dto.height) && dto.height > 0 ? Math.round(dto.height) : 0,
  }
}

function mapDynamicLiveCard(dto: DynamicLiveCardDto): DynamicLiveCard {
  return {
    roomId: Math.max(0, Number(dto.roomId) || 0),
    title: dto.title ?? '',
    coverUrl: dto.coverUrl ?? '',
    areaName: dto.areaName ?? '',
    liveStatus: Number(dto.liveStatus) === 1 ? 1 : 0,
    online: Math.max(0, Number(dto.online) || 0),
    watchedText: dto.watchedText ?? '',
  }
}

function mapDynamicPgcCard(dto: DynamicPgcCardDto): DynamicPgcCard {
  return {
    epId: typeof dto.epId === 'number' && Number.isFinite(dto.epId) && dto.epId > 0 ? Math.floor(dto.epId) : null,
    seasonId: typeof dto.seasonId === 'number' && Number.isFinite(dto.seasonId) && dto.seasonId > 0 ? Math.floor(dto.seasonId) : null,
    title: dto.title ?? '',
    coverUrl: dto.coverUrl ?? '',
    badge: dto.badge ?? '',
    playText: dto.playText ?? '',
    durationText: dto.durationText ?? '',
  }
}

function mapDynamicArticleBlock(dto: DynamicArticleBlockDto): DynamicArticleBlock | null {
  if (!dto || typeof dto !== 'object') return null
  switch (dto.kind) {
    case 'heading':
      return { kind: 'heading', text: String(dto.text ?? '') }
    case 'paragraph':
      return { kind: 'paragraph', text: String(dto.text ?? '') }
    case 'quote':
      return { kind: 'quote', text: String(dto.text ?? '') }
    case 'list':
      return {
        kind: 'list',
        ordered: Boolean(dto.ordered),
        items: Array.isArray(dto.items) ? dto.items.map((entry) => String(entry ?? '')).filter(Boolean) : [],
      }
    case 'image':
      return {
        kind: 'image',
        url: String(dto.url ?? ''),
        width: Math.max(0, Number(dto.width) || 0),
        height: Math.max(0, Number(dto.height) || 0),
        caption: typeof dto.caption === 'string' && dto.caption.trim() ? dto.caption.trim() : null,
      }
    case 'code':
      return { kind: 'code', lang: String(dto.lang ?? ''), content: String(dto.content ?? '') }
    case 'divider':
      return { kind: 'divider' }
    default:
      return null
  }
}

function mapDynamicArticleDetail(dto: DynamicArticleDetailDto): DynamicArticleDetail {
  return {
    id: dto.id ?? '',
    title: dto.title ?? '',
    authorMid: dto.authorMid ?? '',
    authorName: dto.authorName ?? '',
    authorAvatarUrl: dto.authorAvatarUrl ?? '',
    pubTimeLabel: dto.pubTimeLabel ?? '',
    blocks: (dto.blocks ?? [])
      .map(mapDynamicArticleBlock)
      .filter((block): block is DynamicArticleBlock => block !== null),
    commentIdStr: typeof dto.commentIdStr === 'string' && dto.commentIdStr.trim() ? dto.commentIdStr.trim() : null,
    commentType: typeof dto.commentType === 'number' && Number.isFinite(dto.commentType) && dto.commentType > 0 ? Math.floor(dto.commentType) : null,
    commentCount: Math.max(0, Number(dto.commentCount) || 0),
    likeCount: Math.max(0, Number(dto.likeCount) || 0),
  }
}

function mapDynamicOrigin(dto: DynamicOriginItemDto): DynamicOriginItem {
  return {
    deleted: Boolean(dto.deleted),
    deletedReason: dto.deletedReason ?? null,
    id: dto.id ?? '',
    kind: normalizeDynamicKind(dto.kind),
    authorMid: dto.authorMid ?? '',
    authorName: dto.authorName ?? '',
    text: dto.text ?? '',
    emotes: mapEmotes(dto.emotes),
    video: dto.video ? mapVideo(dto.video) : null,
    images: (dto.images ?? []).map(mapDynamicImage).filter((img) => img.url.length > 0),
    live: dto.live ? mapDynamicLiveCard(dto.live) : null,
    pgc: dto.pgc ? mapDynamicPgcCard(dto.pgc) : null,
    hasFullArticle: Boolean(dto.hasFullArticle),
  }
}

function mapDynamicFeedItem(dto: DynamicFeedItemDto): DynamicFeedItem {
  return {
    id: dto.id,
    kind: normalizeDynamicKind(dto.kind),
    authorMid: dto.authorMid ?? '',
    authorName: dto.authorName ?? '',
    authorAvatarUrl: dto.authorAvatarResourceId || dto.authorAvatarUrl || '',
    pubTs: typeof dto.pubTs === 'number' && Number.isFinite(dto.pubTs) ? dto.pubTs : 0,
    pubTimeLabel: dto.pubTimeLabel ?? '',
    text: dto.text ?? '',
    emotes: mapEmotes(dto.emotes),
    title: dto.title ?? null,
    video: dto.video ? mapVideo(dto.video) : null,
    images: (dto.images ?? []).map(mapDynamicImage).filter((img) => img.url.length > 0),
    live: dto.live ? mapDynamicLiveCard(dto.live) : null,
    pgc: dto.pgc ? mapDynamicPgcCard(dto.pgc) : null,
    hasFullArticle: Boolean(dto.hasFullArticle),
    forwardCount: Math.max(0, Number(dto.forwardCount) || 0),
    commentCount: Math.max(0, Number(dto.commentCount) || 0),
    likeCount: Math.max(0, Number(dto.likeCount) || 0),
    liked: Boolean(dto.liked),
    orig: dto.orig ? mapDynamicOrigin(dto.orig) : null,
    commentIdStr: typeof dto.commentIdStr === 'string' && dto.commentIdStr.trim() ? dto.commentIdStr.trim() : null,
    commentType: typeof dto.commentType === 'number' && Number.isFinite(dto.commentType) && dto.commentType > 0 ? Math.floor(dto.commentType) : null,
  }
}

function mapSearchLiveRoom(dto: SearchLiveRoomDto): SearchLiveRoomItem {
  return {
    roomId: Number(dto.roomId) || 0,
    uid: String(dto.uid ?? ''),
    title: dto.title ?? '',
    uname: dto.uname ?? '',
    avatarUrl: dto.avatarResourceId || dto.avatarUrl || '',
    coverUrl: dto.coverResourceId || dto.coverUrl || '',
    online: Math.max(0, Number(dto.online) || 0),
    cateName: dto.cateName ?? '',
    liveStatus: Number(dto.liveStatus) || 0,
  }
}

function mapLiveParentArea(dto: LiveParentAreaDto): LiveParentArea {
  const parentId = Number(dto.id) || 0
  return {
    id: parentId,
    name: dto.name ?? '',
    subAreas: (dto.subAreas ?? [])
      .filter((sub) => Number(sub.id) > 0 && Boolean(sub.name?.trim()))
      .map((sub) => ({
        id: Number(sub.id) || 0,
        parentId: Number(sub.parentId) || parentId,
        name: sub.name.trim(),
        hot: Boolean(sub.hot),
      })),
  }
}

function mapSpaceRelationUser(dto: SpaceRelationUserDto): SpaceRelationUser {
  return {
    mid: String(dto.mid ?? ''),
    name: dto.name ?? '',
    avatarId: dto.avatarResourceId || dto.avatarUrl || '',
    sign: dto.sign ?? '',
    following: Boolean(dto.following),
    mutual: Boolean(dto.mutual),
    mtime: Math.max(0, Number(dto.mtime) || 0),
  }
}

function mapSearchPgcItem(dto: SearchPgcItemDto): SearchPgcItem {
  return {
    seasonId: Number(dto.seasonId) || 0,
    mediaId: Number(dto.mediaId) || 0,
    title: dto.title ?? '',
    orgTitle: dto.orgTitle ?? '',
    coverId: dto.coverResourceId ?? '',
    seasonType: Number(dto.seasonType) || 0,
    seasonTypeName: dto.seasonTypeName ?? '',
    areas: dto.areas ?? '',
    styles: Array.isArray(dto.styles) ? dto.styles.filter((s): s is string => typeof s === 'string' && s.length > 0) : [],
    pubtime: Math.max(0, Number(dto.pubtime) || 0),
    indexShow: dto.indexShow ?? '',
    epCount: Math.max(0, Number(dto.epCount) || 0),
    score: dto.score ?? null,
    scoreUsers: Math.max(0, Number(dto.scoreUsers) || 0),
    desc: dto.desc ?? '',
    badge: dto.badge ?? null,
  }
}

function mapPgcFollowItem(dto: PgcFollowItemDto): PgcFollowItem {
  return {
    seasonId: Number(dto.seasonId) || 0,
    mediaId: Number(dto.mediaId) || 0,
    title: dto.title ?? '',
    coverId: dto.coverResourceId ?? '',
    seasonType: Number(dto.seasonType) || 0,
    seasonTypeName: dto.seasonTypeName ?? '',
    areas: Array.isArray(dto.areas) ? dto.areas.filter((s): s is string => typeof s === 'string' && s.length > 0) : [],
    badge: dto.badge ?? null,
    isFinish: Boolean(dto.isFinish),
    totalCount: typeof dto.totalCount === 'number' && Number.isFinite(dto.totalCount) ? dto.totalCount : 0,
    indexShow: dto.indexShow ?? '',
    progress: dto.progress ?? '',
    firstEpId: typeof dto.firstEpId === 'number' && dto.firstEpId > 0 ? dto.firstEpId : null,
    ...(dto.followStatus !== undefined
      ? {
          followStatus:
            dto.followStatus === 1 || dto.followStatus === 2 || dto.followStatus === 3
              ? dto.followStatus
              : 0,
        }
      : {}),
  }
}

function mapRelationTag(dto: RelationTagDto): RelationTag {
  const tagId = Number(dto.tagId) || 0
  return {
    tagId,
    name: dto.name ?? '',
    count: Math.max(0, Number(dto.count) || 0),
    tip: dto.tip ?? '',
    isSpecial: Boolean(dto.isSpecial) || tagId === -10,
    isDefault: Boolean(dto.isDefault) || tagId === 0,
  }
}

function mapResolvedShortLink(dto: ResolvedShortLinkDto): ResolvedShortLink {
  const kind = dto.targetKind === 'video' || dto.targetKind === 'pgc' || dto.targetKind === 'live' || dto.targetKind === 'space'
    ? dto.targetKind
    : 'unsupported'
  return {
    resolvedUrl: dto.resolvedUrl ?? '',
    targetKind: kind,
    videoId: dto.videoId ?? null,
    epId: typeof dto.epId === 'number' && dto.epId > 0 ? dto.epId : null,
    seasonId: typeof dto.seasonId === 'number' && dto.seasonId > 0 ? dto.seasonId : null,
    roomId: typeof dto.roomId === 'number' && dto.roomId > 0 ? dto.roomId : null,
    mid: dto.mid ?? null,
    page: typeof dto.page === 'number' && dto.page > 0 ? dto.page : null,
    startSeconds: typeof dto.startSeconds === 'number' && dto.startSeconds >= 0 ? dto.startSeconds : null,
  }
}

function mapSpaceCollection(dto: SpaceCollectionSummaryDto): SpaceCollectionSummary {
  const cover = dto.coverResourceId || dto.coverUrl || ''
  return {
    kind: dto.kind === 'series' ? 'series' : 'season',
    id: Number(dto.id) || 0,
    mid: dto.mid ?? '',
    title: dto.title ?? '',
    coverUrl: cover,
    coverId: cover,
    description: dto.description ?? '',
    total: Math.max(0, Number(dto.total) || 0),
    updatedAt: Math.max(0, Number(dto.updatedAt) || 0),
  }
}

function mapMessagesUnread(dto: MessagesUnreadDto | null | undefined): MessagesUnread {
  const reply = Math.max(0, Number(dto?.reply) || 0)
  const at = Math.max(0, Number(dto?.at) || 0)
  const like = Math.max(0, Number(dto?.like) || 0)
  const system = Math.max(0, Number(dto?.system) || 0)
  const sum = reply + at + like + system
  const total = typeof dto?.total === 'number' && Number.isFinite(dto.total) && dto.total >= 0
    ? Math.max(Math.floor(dto.total), sum)
    : sum
  return { reply, at, like, system, total }
}

function mapWeeklySeriesIssue(dto: WeeklySeriesIssueDto): WeeklySeriesIssue {
  const num = Math.max(0, Number(dto.number) || 0)
  const name = dto.name ?? ''
  const subject = dto.subject ?? ''
  const label = dto.label && dto.label.trim().length > 0
    ? dto.label
    : (name.trim().length > 0 ? name : `第 ${num} 期`)
  return {
    number: num,
    subject,
    name,
    label,
  }
}

function mapMessageTarget(dto: MessageTargetDto): MessageTarget {
  const kind: MessageTargetKind = dto.kind === 'video' || dto.kind === 'dynamic' ? dto.kind : 'other'
  const oidStr = typeof dto.oidStr === 'string' && dto.oidStr.trim().length > 0
    ? dto.oidStr.trim()
    : (typeof dto.aid === 'number' && Number.isFinite(dto.aid) && dto.aid > 0 ? String(dto.aid) : null)
  const replyType = typeof dto.replyType === 'number' && Number.isFinite(dto.replyType) && dto.replyType > 0
    ? dto.replyType
    : null
  return {
    kind,
    bvid: dto.bvid ?? null,
    aid: typeof dto.aid === 'number' && Number.isFinite(dto.aid) ? dto.aid : null,
    oidStr,
    replyType,
    rpid: typeof dto.rpid === 'number' && Number.isFinite(dto.rpid) ? dto.rpid : null,
    rootRpid: typeof dto.rootRpid === 'number' && Number.isFinite(dto.rootRpid) ? dto.rootRpid : null,
    title: dto.title ?? '',
    coverUrl: dto.coverResourceId ?? dto.coverUrl ?? null,
    uri: dto.uri ?? null,
    liked: Boolean(dto.liked),
  }
}

function mapMessageItem(dto: MessageItemDto): MessageItem {
  const kind: MessageKind =
    dto.kind === 'reply' || dto.kind === 'at' || dto.kind === 'like' || dto.kind === 'system'
      ? dto.kind
      : 'system'
  return {
    id: Number(dto.id) || 0,
    kind,
    actorMid: dto.actorMid ?? null,
    actorName: dto.actorName ?? '',
    actorAvatarUrl: dto.actorAvatarResourceId ?? dto.actorAvatarUrl ?? null,
    extraActorsCount: Math.max(0, Number(dto.extraActorsCount) || 0),
    title: dto.title ?? null,
    content: dto.content ?? '',
    sourceExcerpt: dto.sourceExcerpt ?? null,
    time: Math.max(0, Number(dto.time) || 0),
    target: dto.target ? mapMessageTarget(dto.target) : null,
  }
}

function mapMessagesPage(dto: MessagesPageDto): MessagesPage {
  return {
    items: (dto.items ?? []).map(mapMessageItem),
    cursorId: typeof dto.cursorId === 'number' && Number.isFinite(dto.cursorId) ? dto.cursorId : null,
    cursorTime: typeof dto.cursorTime === 'number' && Number.isFinite(dto.cursorTime) ? dto.cursorTime : null,
    hasMore: Boolean(dto.hasMore),
  }
}

function mapLiveRoomSummary(dto: LiveRoomSummaryDto): LiveRoomSummary {
  return {
    roomId: Number(dto.roomId) || 0,
    uid: String(dto.uid ?? ''),
    title: dto.title ?? '',
    uname: dto.uname ?? '',
    avatarUrl: dto.avatarResourceId || dto.avatarUrl || '',
    coverUrl: dto.coverResourceId || dto.coverUrl || '',
    online: Math.max(0, Number(dto.online) || 0),
    areaName: dto.areaName ?? '',
    parentAreaName: dto.parentAreaName ?? '',
    liveStatus: Number(dto.liveStatus) || 0,
  }
}

function mapLiveRoomDetail(dto: LiveRoomDetailDto): LiveRoomDetail {
  return {
    roomId: Number(dto.roomId) || 0,
    shortId: Number(dto.shortId) || 0,
    uid: String(dto.uid ?? ''),
    title: dto.title ?? '',
    uname: dto.uname ?? '',
    avatarUrl: dto.avatarResourceId || dto.avatarUrl || '',
    coverUrl: dto.coverResourceId || dto.coverUrl || '',
    keyframeUrl: dto.keyframeResourceId ?? dto.keyframeUrl ?? null,
    areaName: dto.areaName ?? '',
    online: Math.max(0, Number(dto.online) || 0),
    liveStatus: Number(dto.liveStatus) || 0,
    description: dto.description ?? '',
    liveStartTs: typeof dto.liveStartTs === 'number' && Number.isFinite(dto.liveStartTs) && dto.liveStartTs > 0
      ? Math.floor(dto.liveStartTs)
      : null,
    following: typeof dto.following === 'boolean' ? dto.following : null,
  }
}

function normalizeLiveStreamKind(raw: string | undefined): LiveStreamKind {
  if (raw === 'hls-fmp4' || raw === 'hls-ts' || raw === 'flv') return raw
  return 'hls-fmp4'
}

function mapLivePlayInfo(dto: LivePlayInfoDto): LivePlayInfo {
  const sourceId = dto.sourceId ?? ''
  const streamUrl = dto.streamUrl ?? ''
  const fallbackKind = normalizeLiveStreamKind(dto.streamKind)
  const rawLines = Array.isArray(dto.lines) ? dto.lines : []
  const lines: LivePlayLine[] = rawLines.length > 0
    ? rawLines.map((line, idx) => ({
        index: typeof line.index === 'number' ? line.index : idx,
        label: line.label || (idx === 0 ? '主线' : `线路 ${idx + 1}`),
        sourceId: line.sourceId ?? '',
        streamUrl: line.streamUrl ?? '',
        streamKind: line.streamKind ? normalizeLiveStreamKind(line.streamKind) : fallbackKind,
        codec: typeof line.codec === 'string' && line.codec.trim() ? line.codec.trim() : 'avc',
      }))
    : (streamUrl
        ? [{ index: 0, label: '主线', sourceId, streamUrl, streamKind: fallbackKind, codec: 'avc' }]
        : [])
  return {
    sourceId,
    roomId: Number(dto.roomId) || 0,
    currentQn: Number(dto.currentQn) || 0,
    acceptQn: (dto.acceptQn ?? []).map((q) => ({ qn: Number(q.qn) || 0, label: String(q.label ?? '') })),
    streamKind: normalizeLiveStreamKind(dto.streamKind),
    streamUrl,
    lines,
  }
}

function mapLiveDanmuInfo(dto: LiveDanmuInfoDto): LiveDanmuInfo {
  return {
    roomId: Number(dto.roomId) || 0,
    uid: Math.max(0, Number(dto.uid) || 0),
    token: dto.token ?? '',
    buvid: dto.buvid ?? '',
    hosts: (dto.hosts ?? [])
      .filter((h) => h && typeof h.host === 'string' && h.host.trim().length > 0)
      .map((h) => ({
        host: h.host.trim(),
        port: Number(h.port) || 2243,
        wssPort: Number(h.wssPort) || 443,
        wsPort: Number(h.wsPort) || 2244,
      })),
  }
}

function normalizeDownloadMode(raw: string | undefined): OfflineDownloadMode {
  return raw === 'audio' ? 'audio' : 'video'
}

function normalizeDownloadStatus(raw: string | undefined): OfflineDownloadStatus {
  if (raw === 'queued' || raw === 'downloading' || raw === 'paused' || raw === 'completed' || raw === 'failed') {
    return raw
  }
  return 'queued'
}

function inferDownloadQualityLabel(mode: OfflineDownloadMode, quality: number, explicit?: string): string {
  if (explicit && explicit.trim()) return explicit.trim()
  if (mode === 'audio') return '仅音频'
  if (quality >= 120) return '4K'
  if (quality >= 116) return '1080P60'
  if (quality >= 80) return '1080P'
  if (quality >= 64) return '720P'
  if (quality >= 32) return '480P'
  return quality > 0 ? `${quality}P` : '视频'
}

function mapOfflineDownloadRecord(dto: OfflineDownloadRecordDto): OfflineDownloadRecord {
  const mode = normalizeDownloadMode(dto.mode)
  const quality = Math.max(0, Number(dto.quality) || 0)
  const status = normalizeDownloadStatus(dto.status)
  const updatedAt = Math.max(0, Number(dto.updatedAt) || 0)
  return {
    id: String(dto.id ?? ''),
    videoId: String(dto.videoId ?? ''),
    bvid: String(dto.bvid || dto.videoId || ''),
    aid: typeof dto.aid === 'number' && Number.isFinite(dto.aid) ? dto.aid : null,
    partId: String(dto.partId ?? ''),
    partTitle: String(dto.partTitle ?? ''),
    title: String(dto.title ?? ''),
    authorName: String(dto.authorName || dto.creator || ''),
    authorId: dto.authorId ?? null,
    coverUrl: dto.coverResourceId || dto.coverUrl || '',
    durationMs: Math.max(0, Number(dto.durationMs) || 0),
    mode,
    quality,
    qualityLabel: inferDownloadQualityLabel(mode, quality, dto.qualityLabel),
    audioQuality: Math.max(0, Number(dto.audioQuality) || 0),
    status,
    downloadedBytes: Math.max(0, Number(dto.downloadedBytes) || 0),
    totalBytes: Math.max(0, Number(dto.totalBytes) || 0),
    speedBytesPerSec: Math.max(0, Number(dto.speedBytesPerSec) || 0),
    error: dto.error ?? null,
    createdAt: Math.max(0, Number(dto.createdAt) || 0),
    updatedAt,
    completedAt:
      typeof dto.completedAt === 'number' && Number.isFinite(dto.completedAt)
        ? dto.completedAt
        : status === 'completed'
          ? updatedAt
          : null,
  }
}

function mapOfflineDownloadsSnapshot(dto: OfflineDownloadsSnapshotDto | null | undefined): OfflineDownloadsSnapshot {
  const items = (dto?.items ?? []).map(mapOfflineDownloadRecord)
  return {
    items,
    totalBytes: Math.max(0, Number(dto?.totalBytes) || 0),
    quotaBytes:
      typeof dto?.quotaBytes === 'number' && Number.isFinite(dto.quotaBytes) && dto.quotaBytes > 0
        ? Math.floor(dto.quotaBytes)
        : DEFAULT_OFFLINE_QUOTA_BYTES,
  }
}

function mapBlocklist(dto: ContentBlocklistDto | null | undefined): ContentBlocklist {
  return {
    keywords: (dto?.keywords ?? [])
      .filter((rule) => rule && typeof rule.pattern === 'string' && rule.pattern.trim().length > 0)
      .map((rule) => ({
        id: String(rule.id ?? ''),
        pattern: rule.pattern,
        isRegex: Boolean(rule.isRegex),
        createdAt: Math.max(0, Number(rule.createdAt) || 0),
      })),
    ups: (dto?.ups ?? [])
      .filter((up) => up && typeof up.mid === 'string' && up.mid.trim().length > 0)
      .map((up) => ({
        mid: up.mid.trim(),
        name: String(up.name ?? ''),
        createdAt: Math.max(0, Number(up.createdAt) || 0),
      })),
  }
}

function mapCommentMentions(raw: Record<string, string> | undefined): Record<string, string> | undefined {
  if (!raw || typeof raw !== 'object') return undefined
  const out: Record<string, string> = {}
  let count = 0
  for (const [uname, mid] of Object.entries(raw)) {
    const cleanName = uname.trim()
    const cleanMid = typeof mid === 'string' ? mid.trim() : ''
    if (cleanName && /^[1-9]\d*$/.test(cleanMid)) {
      out[cleanName] = cleanMid
      count += 1
    }
  }
  return count > 0 ? out : undefined
}

function mapComment(dto: CommentItemDto): CommentModel {
  const emotes = mapEmotes(dto.emotes)
  const mentions = mapCommentMentions(dto.mentions)
  return {
    rpid: dto.rpid,
    root: dto.root,
    parent: dto.parent,
    memberMid: dto.memberMid,
    memberName: dto.memberName,
    memberAvatar: dto.memberAvatar,
    memberLevel: dto.memberLevel,
    isUp: dto.isUp,
    isPinned: dto.isPinned,
    message: dto.message,
    emotes,
    pictures: [...(dto.pictures ?? [])],
    ...(mentions ? { mentions } : {}),
    likeCount: dto.likeCount,
    liked: dto.liked,
    upLiked: Boolean(dto.upLiked),
    replyCount: dto.replyCount,
    ctime: dto.ctime,
    location: dto.location ?? null,
    repliesPreview: (dto.repliesPreview ?? []).map(mapComment),
  }
}

function mapPgcTimelineEpisode(dto: PgcTimelineEpisodeDto): PgcTimelineEpisode {
  const rawFollows = (dto.follows ?? '').trim()
  return {
    seasonId: Math.max(0, Number(dto.seasonId) || 0),
    epId: Math.max(0, Number(dto.epId) || 0),
    title: dto.title ?? '',
    coverUrl: dto.coverResourceId ?? dto.coverUrl ?? '',
    pubTime: dto.pubTime ?? '',
    pubTs: Math.max(0, Number(dto.pubTs) || 0),
    pubIndex: dto.pubIndex ?? '',
    published: Boolean(dto.published),
    delayed: Boolean(dto.delayed),
    delayIndex: dto.delayIndex ?? '',
    delayReason: dto.delayReason ?? '',
    follows: rawFollows === '-' ? '' : rawFollows,
  }
}

function mapVideoAiSummary(dto: VideoAiSummaryDto | null | undefined): VideoAiSummary {
  const rawStatus = dto?.status
  const status: VideoAiSummaryStatus =
    rawStatus === 'available' || rawStatus === 'unsupported' ? rawStatus : 'empty'
  return {
    status,
    summary: typeof dto?.summary === 'string' ? dto.summary : '',
    outline: (dto?.outline ?? []).map((sec) => ({
      title: sec.title ?? '',
      timestamp: Math.max(0, Number(sec.timestamp) || 0),
      partOutline: (sec.partOutline ?? []).map((pt) => ({
        timestamp: Math.max(0, Number(pt.timestamp) || 0),
        content: pt.content ?? '',
      })),
    })),
  }
}

function mapEmotePanelItem(dto: EmoteItemDto): EmoteItem {
  const url = typeof dto.url === 'string' && dto.url.trim().length > 0 ? dto.url.trim() : null
  return {
    id: Math.max(0, Number(dto.id) || 0),
    text: dto.text ?? '',
    url,
    size: dto.size === 2 ? 2 : 1,
    isText: Boolean(dto.isText || !url),
  }
}

function mapEmotePackage(dto: EmotePackageDto): EmotePackage {
  const iconUrl = typeof dto.iconUrl === 'string' && dto.iconUrl.trim().length > 0 ? dto.iconUrl.trim() : null
  return {
    id: Math.max(0, Number(dto.id) || 0),
    name: dto.name ?? '',
    iconUrl,
    packageType: Math.max(0, Number(dto.packageType) || 0),
    emotes: (dto.emotes ?? []).map(mapEmotePanelItem),
  }
}

function mapEmotePanel(dto: EmotePanelResultDto | null | undefined): EmotePanelResult {
  const business: EmoteBusiness = dto?.business === 'dynamic' ? 'dynamic' : 'reply'
  return {
    business,
    packages: (dto?.packages ?? []).map(mapEmotePackage),
  }
}

function mapPgcTimelineDay(dto: PgcTimelineDayDto): PgcTimelineDay {
  const dow = Math.min(7, Math.max(1, Math.floor(Number(dto.dayOfWeek) || 1)))
  return {
    date: dto.date ?? '',
    dateTs: Math.max(0, Number(dto.dateTs) || 0),
    dayOfWeek: dow,
    isToday: Boolean(dto.isToday),
    episodes: (dto.episodes ?? []).map(mapPgcTimelineEpisode),
  }
}

const EMPTY_VIDEOSHOT: VideoShotData = {
  available: false,
  imgXLen: 10,
  imgYLen: 10,
  imgXSize: 160,
  imgYSize: 90,
  images: [],
  index: [],
}

function mapVideoshot(dto: VideoShotDataDto | null | undefined): VideoShotData {
  if (!dto || typeof dto !== 'object') {
    return { ...EMPTY_VIDEOSHOT, images: [], index: [] }
  }
  const images = Array.isArray(dto.images)
    ? dto.images.filter((url): url is string => typeof url === 'string' && url.length > 0)
    : []
  const index = Array.isArray(dto.index)
    ? dto.index.filter((sec): sec is number => typeof sec === 'number' && Number.isFinite(sec) && sec >= 0)
    : []
  const imgXLen = typeof dto.imgXLen === 'number' && Number.isFinite(dto.imgXLen) && dto.imgXLen > 0 ? Math.floor(dto.imgXLen) : 10
  const imgYLen = typeof dto.imgYLen === 'number' && Number.isFinite(dto.imgYLen) && dto.imgYLen > 0 ? Math.floor(dto.imgYLen) : 10
  const imgXSize = typeof dto.imgXSize === 'number' && Number.isFinite(dto.imgXSize) && dto.imgXSize > 0 ? Math.floor(dto.imgXSize) : 160
  const imgYSize = typeof dto.imgYSize === 'number' && Number.isFinite(dto.imgYSize) && dto.imgYSize > 0 ? Math.floor(dto.imgYSize) : 90
  return {
    available: Boolean(dto.available) && images.length > 0,
    imgXLen,
    imgYLen,
    imgXSize,
    imgYSize,
    images,
    index,
  }
}

function mapVideoTags(tags: readonly VideoTagDto[] | null | undefined): VideoTag[] {
  if (!Array.isArray(tags)) return []
  const out: VideoTag[] = []
  for (const tag of tags) {
    if (!tag || typeof tag.tagName !== 'string') continue
    const tagName = tag.tagName.trim()
    if (!tagName) continue
    const tagId = typeof tag.tagId === 'number' && Number.isFinite(tag.tagId) ? tag.tagId : 0
    out.push({ tagId, tagName })
  }
  return out
}

function mapHistoryItem(dto: WatchHistoryItemDto): WatchHistoryItem {
  return {
    videoId: dto.videoId,
    partId: dto.partId ?? null,
    title: dto.title,
    authorName: dto.authorName,
    authorId: dto.authorId ?? null,
    coverId: dto.coverResourceId,
    durationMs: dto.durationMs,
    positionMs: dto.positionMs,
    watchedAt: dto.watchedAt,
  }
}

function mapSpaceProfile(dto: SpaceProfileDto): SpaceProfileModel {
  return {
    mid: dto.mid,
    name: dto.name,
    avatarId: dto.avatarResourceId,
    sign: dto.sign,
    level: dto.level,
    fans: dto.fans,
    followingCount: dto.followingCount,
    archiveCount: dto.archiveCount,
    likeNum: dto.likeNum,
    topPhotoId: dto.topPhotoResourceId ?? null,
    following: dto.following,
  }
}

function mapDanmakuItem(dto: DanmakuItemDto): DanmakuOverlayItem {
  return {
    id: dto.id,
    timeMs: dto.timeMs,
    mode: dto.mode,
    fontSize: dto.fontSize,
    color: dto.color,
    text: dto.text,
    timestamp: dto.timestamp,
  }
}

function mapChapter(dto: VideoChapterDto): VideoChapter {
  return {
    title: dto.title,
    fromMs: dto.fromMs,
    toMs: dto.toMs,
  }
}

function mapLocalLyrics(dto: StoredLocalLyricsDto): LocalLyricsEntry {
  return {
    scopeKey: dto.scopeKey,
    videoId: dto.videoId,
    partId: dto.partId ?? null,
    label: dto.label,
    format: dto.format === 'srt' ? 'srt' : 'lrc',
    cues: (dto.cues ?? []).map((cue) => ({
      index: cue.index,
      fromMs: cue.fromMs,
      toMs: cue.toMs,
      text: cue.text,
    })),
    secondaryCues: (dto.secondaryCues ?? []).map((cue) => ({
      index: cue.index,
      fromMs: cue.fromMs,
      toMs: cue.toMs,
      text: cue.text,
    })),
    updatedAt: dto.updatedAt,
  }
}

function mapAudioSceneNode(dto: AudioSceneNodeDto): AudioSceneNode {
  return {
    pluginId: dto.pluginId,
    nodeId: dto.nodeId,
    ...(dto.parameters ? { parameters: { ...dto.parameters } } : {}),
    ...(dto.configuration ? { configuration: { ...dto.configuration } } : {}),
  }
}

function mapDiagnosticsSummary(dto: DiagnosticsSummaryDto): DiagnosticsSummary {
  return {
    appName: dto.appName || 'MiaoMusic',
    appVersion: dto.appVersion || '1.0.0',
    platform: dto.platform || 'browser',
    storageBytes: Math.max(0, Number(dto.storageBytes) || 0),
    counts: {
      folders: Math.max(0, Number(dto.counts?.folders) || 0),
      favoriteVideos: Math.max(0, Number(dto.counts?.favoriteVideos) || 0),
      watchHistory: Math.max(0, Number(dto.counts?.watchHistory) || 0),
      bookmarks: Math.max(0, Number(dto.counts?.bookmarks) || 0),
      audioScenes: Math.max(0, Number(dto.counts?.audioScenes) || 0),
      localLyrics: Math.max(0, Number(dto.counts?.localLyrics) || 0),
    },
    plugins: (dto.plugins ?? []).map((plugin) => ({
      name: String(plugin.name ?? ''),
      version: String(plugin.version ?? ''),
      enabled: Boolean(plugin.enabled),
    })),
  }
}

function mapAudioScene(dto: AudioSceneDto): AudioScene {
  return {
    id: dto.id,
    name: dto.name,
    createdAt: dto.createdAt,
    updatedAt: dto.updatedAt,
    nodes: (dto.nodes ?? []).map(mapAudioSceneNode),
  }
}

function mapBookmark(dto: PracticeBookmarkDto): PracticeBookmark {
  return {
    id: dto.id,
    videoId: dto.videoId,
    partId: dto.partId ?? null,
    label: dto.label,
    startMs: dto.startMs,
    endMs: dto.endMs,
    createdAt: dto.createdAt,
  }
}

function mapHotSearch(dto: HotSearchItemDto): HotSearchItem {
  return {
    keyword: dto.keyword,
    showName: dto.showName,
    iconId: dto.iconResourceId ?? null,
    position: dto.position,
  }
}

function mapCore(dto: CoreSnapshotDto) {
  return {
    platform: dto.platform,
    authStatus: dto.auth.status,
    user: mapAuth(dto.auth).user,
    favoriteTree: mapFavorite(dto.favorites),
    favoriteVideos: dto.favoriteVideos.map(mapFavoriteVideo),
    settings: mapSettings(dto.settings),
    player: mapPlayer(dto.player),
    revision: dto.revision,
  }
}

function mapAuth(dto: BootstrapSnapshotDto['auth']): AuthState {
  return {
    status: dto.status,
    user: dto.user ? { userId: dto.user.id, displayName: dto.user.name, avatarId: dto.user.avatarResourceId } : null,
  }
}

function isUnsupportedNativeMethod(error: unknown): boolean {
  if (error instanceof AppError) {
    if (error.code === 'METHOD_NOT_FOUND' || error.code === 'NATIVE_HOST_UNAVAILABLE') return true
    return error.message.includes('METHOD_NOT_FOUND') || error.message.includes('NATIVE_HOST_UNAVAILABLE')
  }
  if (error instanceof Error) {
    return error.message.includes('METHOD_NOT_FOUND') || error.message.includes('NATIVE_HOST_UNAVAILABLE')
  }
  return false
}

function isFileTooLargeError(error: unknown): boolean {
  if (error instanceof AppError) {
    return error.code === 'FILE_TOO_LARGE' || error.code === 'BACKUP_TOO_LARGE' || error.message.includes('FILE_TOO_LARGE')
  }
  if (error instanceof Error) {
    return error.message.includes('FILE_TOO_LARGE')
  }
  return false
}

async function call<T>(operation: () => Promise<T>): Promise<T> {
  try {
    return await operation()
  } catch (error) {
    if (error instanceof AppError) throw error
    const nativeError = error as Partial<HybridErrorDto>
    if (typeof nativeError.code === 'string') throw new AppError(nativeError.code, nativeError.retryable === true, nativeError.message)
    throw new AppError('UNEXPECTED_ERROR', false, error instanceof Error ? error.message : undefined)
  }
}

export class NativeServices {
  static readonly #PLUGINS_LIST_CACHE_TTL_MS = 2_000
  readonly #pipelineFactory: (transport: NativeTransport) => WebPipeline
  #web: WebPipeline | undefined
  #pluginsListInFlight: Promise<{ items: import('@contracts/plugin-methods').InstalledPlugin[] }> | null = null
  #pluginsListCache: {
    value: { items: import('@contracts/plugin-methods').InstalledPlugin[] }
    expiresAt: number
  } | null = null

  get webPipeline() { return this.#web ??= this.#pipelineFactory(this.#createPipelineTransport()) }

  #createPipelineTransport(): NativeTransport {
    const base = this.#transport
    const listPluginsCached = () => this.#listPluginsCached()
    return new Proxy(base, {
      get(target, prop, receiver) {
        if (prop === 'request') {
          return (method: string, payload?: unknown) => {
            if (method === 'plugins.list') return listPluginsCached()
            return (target.request as (m: string, p?: unknown) => Promise<unknown>)(method, payload)
          }
        }
        const value = Reflect.get(target, prop, receiver)
        return typeof value === 'function' ? value.bind(target) : value
      },
    })
  }

  #invalidatePluginsListCache(): void {
    this.#pluginsListCache = null
    this.#pluginsListInFlight = null
    if (this.#web && typeof this.#web.invalidatePluginsListCache === 'function') {
      this.#web.invalidatePluginsListCache()
    }
  }

  #listPluginsCached(): Promise<{ items: import('@contracts/plugin-methods').InstalledPlugin[] }> {
    const now = Date.now()
    if (this.#pluginsListCache && now < this.#pluginsListCache.expiresAt) {
      return Promise.resolve({ items: [...this.#pluginsListCache.value.items] })
    }
    if (this.#pluginsListInFlight) {
      return this.#pluginsListInFlight.then((res) => ({ items: [...res.items] }))
    }
    const request = this.#transport.request('plugins.list', {}).then(
      (res) => {
        if (this.#pluginsListInFlight === request) {
          this.#pluginsListInFlight = null
          this.#pluginsListCache = {
            value: { items: [...res.items] },
            expiresAt: Date.now() + NativeServices.#PLUGINS_LIST_CACHE_TTL_MS,
          }
        }
        return res
      },
      (err) => {
        if (this.#pluginsListInFlight === request) {
          this.#pluginsListInFlight = null
        }
        throw err
      },
    )
    this.#pluginsListInFlight = request
    return request.then((res) => ({ items: [...res.items] }))
  }

  async #mutatePlugins<T>(operation: () => Promise<T>): Promise<T> {
    this.#invalidatePluginsListCache()
    try {
      return await operation()
    } finally {
      this.#invalidatePluginsListCache()
    }
  }
  #videoReady: Promise<unknown> | undefined
  readonly player = {
    reportOutputFailure: (error: string) => this.webPipeline.request('player.reportOutputFailure', { error }),
    fullscreen: (fullscreen: boolean, restore = false) => this.webPipeline.request('player.fullscreen', { fullscreen, restore }),
    visibility: (visible: boolean) => this.webPipeline.request('player.visibility', { visible }),
    attachVideo: () => this.#videoReady ??= this.webPipeline.request('player.attachVideo', {}).catch(error => { this.#videoReady = undefined; throw error }),
    detachVideo: async () => { this.#videoReady = undefined; return this.webPipeline.request('player.detachVideo', {}) },
    layout: (rect: { x: number; y: number; width: number; height: number; visible: boolean }) => this.webPipeline.request('player.videoLayout', rect),
    open: (request: WebPlayerOpen) => this.webPipeline.request('player.open', request),
    snapshot: () => this.webPipeline.request('player.snapshot', {}),
    play: () => this.webPipeline.request('player.play', {}),
    pause: () => this.webPipeline.request('player.pause', {}),
    stop: () => this.webPipeline.request('player.stop', {}),
    seek: (positionMs: number) => this.webPipeline.request('player.seek', { positionMs }),
    volume: (volume: number) => this.webPipeline.request('player.volume', { volume }),
    rate: (rate: number) => this.webPipeline.request('player.rate', { rate }),
    setGraph: (nodes: ProcessingNodeSelection[], edges: ProcessingGraphEdge[], expectedRevision?: number) => this.webPipeline.request('player.setGraph', { nodes, edges, expectedRevision }),
    setNodes: (nodes: ProcessingNodeSelection[], expectedRevision?: number) => this.webPipeline.request('player.setNodes', { nodes, expectedRevision }),
    graph: (): Promise<WebPlayerMethods['player.getGraph']['response']> => this.webPipeline.request('player.getGraph', {}),
    captureFramePng: (): Promise<Blob | null> =>
      typeof this.webPipeline.captureFramePng === 'function'
        ? this.webPipeline.captureFramePng()
        : Promise.resolve(null),
  }
  readonly #transport: NativeTransport
  readonly #listeners = new Set<(event: AppEvent) => void | Promise<void>>()
  #eventSequence = 0

  constructor(transport: NativeTransport, pipelineFactory: (transport: NativeTransport) => WebPipeline = transport => new WebPipeline(transport)) {
    this.#transport = transport
    this.#pipelineFactory = pipelineFactory
    this.#transport.subscribe((event) => {
      void this.#emit({ topic: event.topic, sequence: this.#nextSequence(), payload: (event as { payload?: unknown }).payload })
    })
  }

  readonly events = {
    subscribe: (listener: (event: AppEvent) => void | Promise<void>): (() => void) => {
      this.#listeners.add(listener)
      return () => this.#listeners.delete(listener)
    },
  }

  #handshake: Promise<void> | undefined
  private handshake(): Promise<void> {
    return this.#handshake ??= this.#transport.request('system.handshake', {
      webBuildVersion: '0.2.0', protocolMinVersion: 1, protocolMaxVersion: 1,
    }).then(result => {
      if (result.selectedProtocolVersion !== 1) throw { code: 'PROTOCOL_VERSION_MISMATCH', retryable: false }
    }).catch(error => { this.#handshake = undefined; throw error })
  }

  readonly app = {
    getBootstrapSnapshot: (): Promise<AppSnapshot> => this.#call(async () => {
      await this.handshake()
      const dto = await this.#transport.request('app.getBootstrapSnapshot', {}); void this.webPipeline.activate('startup'); return { ...mapCore(dto), storage: dto.storage }
    }),
    getCoreSnapshot: () => this.#call(async () => {
      await this.handshake()
      return mapCore(await this.#transport.request('app.getCoreSnapshot', {}))
    }),
  }

  readonly plugins = {
    call: (id: string, method: string, payload: Record<string, unknown> = {}) => this.webPipeline.pluginCall(id, method, payload),
    addRepository: (owner: string, repository: string) => this.#mutatePlugins(() => this.#transport.request('plugins.addRepository', { source: { owner, repository, includePrerelease: false } })),
    checkUpdate: (id: string, force = false) => this.#mutatePlugins(() => this.#transport.request('plugins.checkUpdate', { id, force })),
    pinVersion: (plugin: import('@contracts/plugin-methods').InstalledPlugin, version: string | null) => this.#mutatePlugins(() => this.#transport.request('plugins.subscribe', { id: plugin.manifest.id, source: { ...plugin.source!, pinnedVersion: version } })),
    downloadUpdate: (id: string) => this.#mutatePlugins(() => this.#transport.request('plugins.downloadUpdate', { id })),
    list: () => this.#listPluginsCached(),
    importLocal: async () => {
      const { path } = await this.#transport.request('plugins.pickImport', {})
      return path ? this.#mutatePlugins(() => this.#transport.request('plugins.import', { path })) : null
    },
    setEnabled: (id: string, enabled: boolean) => this.#mutatePlugins(() => this.webPipeline.mutatePlugin('plugins.setEnabled', { id, enabled })),
    activatePending: (id: string) => this.#mutatePlugins(() => this.webPipeline.mutatePlugin('plugins.activatePending', { id })),
    panel: (id: string) => this.#transport.request('plugins.panel', { id }),
    uninstall: (id: string, deleteData = false) => this.#mutatePlugins(() => this.webPipeline.mutatePlugin('plugins.uninstall', { id, deleteData })),
  }

  readonly storage = {
    usage: () =>
      this.#call(async () => {
        const dto = await this.#transport.request('storage.getUsage', {})
        return {
          mediaCacheBytes: typeof dto?.mediaCacheBytes === 'number' && Number.isFinite(dto.mediaCacheBytes) ? dto.mediaCacheBytes : 0,
          totalBytes: typeof dto?.totalBytes === 'number' && Number.isFinite(dto.totalBytes) ? dto.totalBytes : 0,
        }
      }),
  }

  readonly auth = {
    startQrLogin: () => this.#mutate('auth.changed', () => this.#transport.request('auth.startQrLogin', {})),
    pollQrLogin: (): Promise<AuthState> => this.#mutate('auth.changed', async () => mapAuth(await this.#transport.request('auth.pollQrLogin', {}))),
    logout: (): Promise<AuthState> => this.#mutate('auth.changed', async () => mapAuth(await this.#transport.request('auth.logout', {}))),
  }

  readonly feed = {
    recommended: (category: FeedCategory = 'rcmd', page = 1, freshIdx = 1): Promise<FeedPageModel> =>
      this.#call(async () => {
        const dto = await this.#transport.request('feed.recommended', { category, page, freshIdx })
        const normalizedCategory: FeedCategory = VALID_FEED_CATEGORIES.has(dto.category as FeedCategory)
          ? (dto.category as FeedCategory)
          : category
        return {
          category: normalizedCategory,
          items: dto.items.map(mapVideo),
          page: dto.page,
          freshIdx: dto.freshIdx,
          hasMore: dto.hasMore,
          ...(typeof dto.chartLabel === 'string' && dto.chartLabel ? { chartLabel: dto.chartLabel } : {}),
        }
      }),
    weeklyIssues: (): Promise<WeeklySeriesIssue[]> =>
      this.#call(async () => {
        const dto = await this.#transport.request('feed.weeklyIssues', {})
        return (dto.items ?? []).map(mapWeeklySeriesIssue)
      }),
    ranking: (
      boardOrInput: RankingBoardId | { board: RankingBoardId; page?: number; weeklyNumber?: number },
      pageArg = 1,
      weeklyNumberArg?: number,
    ): Promise<RankingFeedPageModel> => {
      const board = typeof boardOrInput === 'string' ? boardOrInput : boardOrInput.board
      const page = typeof boardOrInput === 'string' ? pageArg : (boardOrInput.page ?? 1)
      const weeklyNumber = typeof boardOrInput === 'string' ? weeklyNumberArg : boardOrInput.weeklyNumber
      return this.#call(async () => {
        const dto = await this.#transport.request('feed.ranking', {
          board,
          page,
          ...(weeklyNumber !== undefined && weeklyNumber > 0 ? { weeklyNumber } : {}),
        })
        const normalizedBoard: RankingBoardId = RANKING_BOARD_IDS.has(dto.category as RankingBoardId)
          ? (dto.category as RankingBoardId)
          : board
        return {
          board: normalizedBoard,
          items: (dto.items ?? []).map(mapVideo),
          page: dto.page ?? page,
          hasMore: Boolean(dto.hasMore),
          ...(typeof dto.chartLabel === 'string' && dto.chartLabel ? { chartLabel: dto.chartLabel } : {}),
        }
      })
    },
  }

  readonly live = {
    areas: (): Promise<LiveParentArea[]> =>
      this.#call(async () => {
        const dto = await this.#transport.request('live.areas', {})
        return (dto.items ?? []).map(mapLiveParentArea)
      }),
    popular: (input: number | { page?: number; parentAreaId?: number; areaId?: number } = 1): Promise<LiveRoomsPage> => {
      const page = typeof input === 'number' ? input : (input?.page ?? 1)
      const parentAreaId = typeof input === 'number' ? undefined : input?.parentAreaId
      const areaId = typeof input === 'number' ? undefined : input?.areaId
      return this.#call(async () => {
        const dto = await this.#transport.request('live.popular', {
          page,
          ...(parentAreaId !== undefined ? { parentAreaId } : {}),
          ...(areaId !== undefined && areaId > 0 ? { areaId } : {}),
        })
        return {
          items: (dto.items ?? []).map(mapLiveRoomSummary),
          page: dto.page ?? page,
          hasMore: Boolean(dto.hasMore),
        }
      })
    },
    followed: (page = 1): Promise<LiveRoomsPage> =>
      this.#call(async () => {
        const dto = await this.#transport.request('live.followed', { page })
        return {
          items: (dto.items ?? []).map(mapLiveRoomSummary),
          page: dto.page ?? page,
          hasMore: Boolean(dto.hasMore),
        }
      }),
    roomDetail: (roomId: number): Promise<LiveRoomDetail> =>
      this.#call(async () => mapLiveRoomDetail(await this.#transport.request('live.roomDetail', { roomId }))),
    playInfo: (roomId: number, qn?: number): Promise<LivePlayInfo> =>
      this.#call(async () =>
        mapLivePlayInfo(await this.#transport.request('live.playInfo', qn !== undefined ? { roomId, qn } : { roomId })),
      ),
    releasePlay: (
      input: string | { sourceId?: string; sourceIds?: string[] },
    ): Promise<{ released: boolean; releasedCount?: number }> => {
      const payload = typeof input === 'string' ? { sourceId: input } : input
      return this.#call(() => this.#transport.request('live.releasePlay', payload))
    },
    danmuInfo: (roomId: number): Promise<LiveDanmuInfo> =>
      this.#call(async () => mapLiveDanmuInfo(await this.#transport.request('live.danmuInfo', { roomId }))),
    sendDanmaku: (input: { roomId: number; msg: string; color?: number; mode?: number }): Promise<{ sent: boolean }> =>
      this.#call(() => this.#transport.request('live.sendDanmaku', input)),
  }

  readonly downloads = {
    list: (): Promise<OfflineDownloadsSnapshot> =>
      this.#call(async () => mapOfflineDownloadsSnapshot(await this.#transport.request('downloads.list', {}))),
    start: (input: OfflineDownloadStartInput): Promise<OfflineDownloadRecord> =>
      this.#call(async () => mapOfflineDownloadRecord(await this.#transport.request('downloads.start', input))),
    pause: (id: string): Promise<OfflineDownloadsSnapshot> =>
      this.#call(async () => {
        const res = await this.#transport.request('downloads.pause', { id })
        if (Array.isArray(res?.items)) return mapOfflineDownloadsSnapshot(res)
        return mapOfflineDownloadsSnapshot(await this.#transport.request('downloads.list', {}))
      }),
    resume: (id: string): Promise<OfflineDownloadsSnapshot> =>
      this.#call(async () => {
        const res = await this.#transport.request('downloads.resume', { id })
        if (Array.isArray(res?.items)) return mapOfflineDownloadsSnapshot(res)
        return mapOfflineDownloadsSnapshot(await this.#transport.request('downloads.list', {}))
      }),
    cancel: (id: string): Promise<OfflineDownloadsSnapshot> =>
      this.#call(async () => {
        const res = await this.#transport.request('downloads.cancel', { id })
        if (Array.isArray(res?.items)) return mapOfflineDownloadsSnapshot(res)
        return mapOfflineDownloadsSnapshot(await this.#transport.request('downloads.list', {}))
      }),
    remove: (id: string): Promise<OfflineDownloadsSnapshot> =>
      this.#call(async () => {
        const res = await this.#transport.request('downloads.remove', { id })
        if (Array.isArray(res?.items)) return mapOfflineDownloadsSnapshot(res)
        return mapOfflineDownloadsSnapshot(await this.#transport.request('downloads.list', {}))
      }),
    clearAll: (): Promise<OfflineDownloadsSnapshot> =>
      this.#call(async () => {
        const res = await this.#transport.request('downloads.clearAll', {})
        if (Array.isArray(res?.items)) return mapOfflineDownloadsSnapshot(res)
        return mapOfflineDownloadsSnapshot(await this.#transport.request('downloads.list', {}))
      }),
    setQuota: (quotaBytes: number): Promise<OfflineDownloadsSnapshot> =>
      this.#call(async () => {
        const res = await this.#transport.request('downloads.setQuota', { quotaBytes })
        if (Array.isArray(res?.items)) return mapOfflineDownloadsSnapshot(res)
        return mapOfflineDownloadsSnapshot(await this.#transport.request('downloads.list', {}))
      }),
  }

  readonly catalog = {
    search: (input: {
      keyword: string
      cursor: string
      order?: SearchOrder
      duration?: SearchDuration
      tid?: SearchTid
      pubtimeRange?: SearchPubtimeRange
    }): Promise<SearchResultModel> =>
      this.#call(async () => mapSearch(await this.#transport.request('search.videos', {
        query: input.keyword,
        cursor: input.cursor,
        ...(input.order !== undefined ? { order: input.order } : {}),
        ...(input.duration !== undefined ? { duration: input.duration } : {}),
        ...(input.tid !== undefined && input.tid > 0 ? { tid: input.tid } : {}),
        ...(input.pubtimeRange !== undefined && input.pubtimeRange !== 'all'
          ? { pubtimeRange: input.pubtimeRange }
          : {}),
      }))),
    searchUsers: (input: {
      keyword: string
      cursor?: string
      page?: number
      order?: SearchUserOrder
      userType?: SearchUserType
    }): Promise<SearchUsersPageModel> =>
      this.#call(async () => {
        const dto = await this.#transport.request('search.users', {
          query: input.keyword,
          ...(input.cursor !== undefined ? { cursor: input.cursor } : {}),
          ...(input.page !== undefined ? { page: input.page } : {}),
          ...(input.order !== undefined && input.order !== 'default' ? { order: input.order } : {}),
          ...(input.userType !== undefined && input.userType > 0 ? { userType: input.userType } : {}),
        })
        return {
          items: dto.items.map(mapSearchUser),
          page: dto.page,
          total: dto.total,
          nextCursor: dto.nextCursor,
          hasMore: dto.hasMore,
        }
      }),
    searchPgc: (input: { keyword: string; searchType: SearchPgcType; page?: number }): Promise<SearchPgcPage> =>
      this.#call(async () => {
        const dto = await this.#transport.request('search.pgc', {
          keyword: input.keyword,
          searchType: input.searchType,
          ...(input.page !== undefined ? { page: input.page } : {}),
        })
        return {
          searchType: dto.searchType === 'media_ft' ? 'media_ft' : 'media_bangumi',
          items: (dto.items ?? []).map(mapSearchPgcItem),
          page: dto.page,
          total: dto.total,
          hasMore: Boolean(dto.hasMore),
        }
      }),
    searchLive: (input: { keyword: string; page?: number }): Promise<SearchLiveRoomsPage> =>
      this.#call(async () => {
        const dto = await this.#transport.request('search.live', {
          keyword: input.keyword,
          ...(input.page !== undefined ? { page: input.page } : {}),
        })
        return {
          items: (dto.items ?? []).map(mapSearchLiveRoom),
          page: dto.page ?? (input.page ?? 1),
          total: dto.total ?? 0,
          hasMore: Boolean(dto.hasMore),
        }
      }),
    getVideo: (videoId: string): Promise<VideoDetailModel> =>
      this.#call(async () => mapDetail(await this.#transport.request('video.getDetail', { videoId }))),
    detail: (videoId: string): Promise<VideoDetailModel> =>
      this.#call(async () => mapDetail(await this.#transport.request('video.getDetail', { videoId }))),
    related: (videoId: string): Promise<VideoCardModel[]> =>
      this.#call(async () => (await this.#transport.request('video.related', { videoId })).items.map(mapVideo)),
    interact: (params: VideoInteractInput): Promise<VideoInteractResult> =>
      this.#call(() => this.#transport.request('video.interact', params)),
    chapters: (input: { videoId?: string; bvid?: string; aid?: number; cid: number | string; partId?: string }): Promise<VideoChaptersModel> =>
      this.#call(async () => {
        const dto = await this.#transport.request('video.chapters', input)
        return {
          cid: dto.cid,
          chapters: (dto.chapters ?? []).map(mapChapter),
        }
      }),
    videoshot: (input: { videoId?: string; bvid?: string; aid?: number; cid: number | string }): Promise<VideoShotData> =>
      this.#call(async () => mapVideoshot(await this.#transport.request('video.videoshot', input))),
    tags: (input: { videoId?: string; bvid?: string; aid?: number }): Promise<VideoTag[]> =>
      this.#call(async () => mapVideoTags((await this.#transport.request('video.tags', input))?.tags)),
    cloudProgress: (input: { videoId?: string; bvid?: string; aid?: number; cid?: number | string; partId?: string }): Promise<VideoCloudProgress | null> =>
      this.#call(async () => {
        const dto = await this.#transport.request('video.cloudProgress', input)
        if (!dto?.progress) return null
        return {
          positionMs: Math.max(0, Number(dto.progress.positionMs) || 0),
          cid: typeof dto.progress.cid === 'number' && dto.progress.cid > 0 ? dto.progress.cid : null,
          finished: Boolean(dto.progress.finished),
        }
      }),
    aiSummary: (input: {
      videoId?: string
      bvid?: string
      cid?: number | string
      partId?: string
      upMid?: string
    }): Promise<VideoAiSummary> =>
      this.#call(async () => mapVideoAiSummary(await this.#transport.request('video.aiSummary', input))),
  }

  readonly cloudFavorites = {
    folders: (input: { videoId?: string; aid?: number; mid?: string } = {}): Promise<{ mid: string; folders: CloudFavoriteFolder[] }> =>
      this.#call(async () => {
        const dto = await this.#transport.request('cloudFavorites.folders', input)
        return {
          mid: dto.mid,
          folders: dto.folders.map(mapCloudFavoriteFolder),
        }
      }),
    resources: (input: {
      folderId: number
      page?: number
      pageSize?: number
      keyword?: string
      order?: CloudFavoriteSortOrder
    }): Promise<CloudFavoriteResourcesPageModel> =>
      this.#call(async () => {
        const dto = await this.#transport.request('cloudFavorites.resources', {
          folderId: input.folderId,
          ...(input.page !== undefined ? { page: input.page } : {}),
          ...(input.pageSize !== undefined ? { pageSize: input.pageSize } : {}),
          ...(input.keyword !== undefined ? { keyword: input.keyword } : {}),
          ...(input.order !== undefined ? { order: input.order as CloudFavoriteSortOrderDto } : {}),
        })
        return {
          folderId: dto.folderId,
          title: dto.title,
          intro: dto.intro ?? null,
          coverId: dto.coverResourceId ?? null,
          mediaCount: dto.mediaCount,
          isSubscribed: Boolean(dto.isSubscribed),
          items: dto.items.map(mapCloudFavoriteVideo),
          page: dto.page,
          pageSize: dto.pageSize,
          hasMore: dto.hasMore,
        }
      }),
    deal: (input: { videoId?: string; aid?: number; addFolderIds?: number[]; delFolderIds?: number[] }): Promise<CloudFavoriteDealResult> =>
      this.#call(() => this.#transport.request('cloudFavorites.deal', input)),
    create: (input: CloudFavoriteCreateInput): Promise<CloudFavoriteFolder> =>
      this.#call(async () => mapCloudFavoriteFolder((await this.#transport.request('cloudFavorites.create', input)).folder)),
    edit: (input: CloudFavoriteEditInput): Promise<CloudFavoriteFolder> =>
      this.#call(async () => mapCloudFavoriteFolder((await this.#transport.request('cloudFavorites.edit', input)).folder)),
    delete: (input: { folderId: number; ownership?: CloudFavoriteOwnership; isDefault?: boolean }): Promise<{ deleted: boolean; folderId: number }> =>
      this.#call(() => this.#transport.request('cloudFavorites.delete', input)),
    subscribe: (input: number | { folderId: number }): Promise<{ subscribed: boolean }> => {
      const folderId = typeof input === 'number' ? input : input.folderId
      return this.#call(() => this.#transport.request('cloudFavorites.subscribe', { folderId }))
    },
    unsubscribe: (input: number | { folderId: number }): Promise<{ unsubscribed: boolean }> => {
      const folderId = typeof input === 'number' ? input : input.folderId
      return this.#call(() => this.#transport.request('cloudFavorites.unsubscribe', { folderId }))
    },
    cleanInvalid: (input: number | { folderId: number }): Promise<{ cleaned: boolean }> => {
      const folderId = typeof input === 'number' ? input : input.folderId
      return this.#call(() => this.#transport.request('fav.cloud.cleanInvalid', { folderId }))
    },
    moveResources: (input: CloudFavoriteMoveCopyInput): Promise<{ moved: boolean }> =>
      this.#call(() => this.#transport.request('fav.cloud.moveResources', input)),
    copyResources: (input: CloudFavoriteMoveCopyInput): Promise<{ copied: boolean }> =>
      this.#call(() => this.#transport.request('fav.cloud.copyResources', input)),
  }

  readonly pgc = {
    follow: (input: { seasonId: number; follow: boolean }): Promise<{ seasonId: number; following: boolean }> =>
      this.#call(() => this.#transport.request('pgc.follow', input)),
    followList: (input: { followType?: PgcFollowType; followStatus?: PgcFollowStatusFilter; page?: number; pageSize?: number } = {}): Promise<PgcFollowPage> =>
      this.#call(async () => {
        const dto = await this.#transport.request('pgc.followList', {
          ...(input.followType !== undefined ? { followType: input.followType as PgcFollowTypeDto } : {}),
          ...(input.followStatus !== undefined ? { followStatus: input.followStatus as PgcFollowStatusFilterDto } : {}),
          ...(input.page !== undefined ? { page: input.page } : {}),
          ...(input.pageSize !== undefined ? { pageSize: input.pageSize } : {}),
        })
        const followStatus: PgcFollowStatusFilter =
          dto.followStatus === 1 || dto.followStatus === 2 || dto.followStatus === 3 ? dto.followStatus : 0
        return {
          followType: dto.followType === 2 ? 2 : 1,
          followStatus,
          items: (dto.items ?? []).map(mapPgcFollowItem),
          page: dto.page,
          pageSize: dto.pageSize,
          total: dto.total,
          hasMore: Boolean(dto.hasMore),
        }
      }),
    updateFollowStatus: (input: { seasonId: number; status: PgcFollowStatus }): Promise<{ seasonId: number; status: PgcFollowStatus }> =>
      this.#call(async () => {
        const dto = await this.#transport.request('pgc.followStatusUpdate', {
          seasonId: input.seasonId,
          status: input.status as PgcFollowStatusDto,
        })
        const status: PgcFollowStatus = dto.status === 1 || dto.status === 3 ? dto.status : 2
        return { seasonId: dto.seasonId, status }
      }),
    timeline: (input: {
      timelineType: PgcTimelineType
      before?: number
      after?: number
      forceRefresh?: boolean
    }): Promise<PgcTimelineResult> =>
      this.#call(async () => {
        const dto = await this.#transport.request('pgc.timeline', {
          timelineType: input.timelineType as PgcTimelineTypeDto,
          ...(input.before !== undefined ? { before: input.before } : {}),
          ...(input.after !== undefined ? { after: input.after } : {}),
          ...(input.forceRefresh !== undefined ? { forceRefresh: input.forceRefresh } : {}),
        })
        return {
          timelineType: dto.timelineType === 4 ? 4 : 1,
          days: (dto.days ?? []).map(mapPgcTimelineDay),
        }
      }),
  }

  readonly relation = {
    tags: (): Promise<RelationTag[]> =>
      this.#call(async () => ((await this.#transport.request('relation.tags', {})).items ?? []).map(mapRelationTag)),
    tagMembers: (input: { tagId: number; page?: number; pageSize?: number }): Promise<SpaceRelationsPage> =>
      this.#call(async () => {
        const dto = await this.#transport.request('relation.tagMembers', input)
        return {
          items: (dto.items ?? []).map(mapSpaceRelationUser),
          page: dto.page ?? (input.page ?? 1),
          total: dto.total ?? 0,
          hasMore: Boolean(dto.hasMore),
          privacyHidden: Boolean(dto.privacyHidden),
          limitedByPrivacy: Boolean(dto.limitedByPrivacy),
        }
      }),
    userTags: (fid: string): Promise<{ fid: string; tagIds: number[] }> =>
      this.#call(() => this.#transport.request('relation.userTags', { fid })),
    setUserTags: (input: { fid: string; tagIds: number[] }): Promise<{ fid: string; tagIds: number[] }> =>
      this.#call(() => this.#transport.request('relation.setUserTags', input)),
    createTag: (name: string): Promise<RelationTag> =>
      this.#call(async () => mapRelationTag(await this.#transport.request('relation.createTag', { name }))),
    renameTag: (input: { tagId: number; name: string }): Promise<{ updated: boolean }> =>
      this.#call(() => this.#transport.request('relation.renameTag', input)),
    deleteTag: (tagId: number): Promise<{ deleted: boolean }> =>
      this.#call(() => this.#transport.request('relation.deleteTag', { tagId })),
  }

  readonly link = {
    resolveShort: (input: string | { url: string }): Promise<ResolvedShortLink> =>
      this.#call(async () => {
        const url = typeof input === 'string' ? input : input.url
        return mapResolvedShortLink(await this.#transport.request('link.resolveShort', { url }))
      }),
  }

  readonly comments = {
    list: (params: CommentTargetInput & { sort?: CommentSort; next?: number; offset?: string }): Promise<CommentsPageModel> =>
      this.#call(async () => {
        const dto = await this.#transport.request('comments.list', params)
        return {
          aid: dto.aid,
          ...(dto.oidStr !== undefined ? { oidStr: dto.oidStr } : {}),
          ...(dto.replyType !== undefined ? { replyType: dto.replyType } : {}),
          total: dto.total,
          next: dto.next,
          nextOffset: dto.nextOffset ?? null,
          isEnd: dto.isEnd,
          pinned: dto.pinned ? mapComment(dto.pinned) : null,
          items: dto.items.map(mapComment),
        }
      }),
    replies: (params: CommentTargetInput & { root: number; page?: number; pageSize?: number }): Promise<CommentRepliesPageModel> =>
      this.#call(async () => {
        const dto = await this.#transport.request('comments.replies', params)
        return {
          aid: dto.aid,
          ...(dto.oidStr !== undefined ? { oidStr: dto.oidStr } : {}),
          ...(dto.replyType !== undefined ? { replyType: dto.replyType } : {}),
          root: dto.root ? mapComment(dto.root) : null,
          items: dto.items.map(mapComment),
          page: dto.page,
          pageSize: dto.pageSize,
          total: dto.total,
          hasMore: dto.hasMore,
        }
      }),
    post: (params: CommentTargetInput & { message: string; root?: number; parent?: number }): Promise<CommentModel> =>
      this.#call(async () => mapComment((await this.#transport.request('comments.post', params)).comment)),
    like: (params: CommentTargetInput & { rpid: number; liked: boolean }): Promise<{ rpid: number; liked: boolean }> =>
      this.#call(async () => {
        const dto = await this.#transport.request('comments.like', params)
        return { rpid: dto.rpid, liked: dto.liked }
      }),
    delete: (params: CommentTargetInput & { rpid: number }): Promise<{ aid: number; rpid: number; deleted: boolean; oidStr?: string; replyType?: number }> =>
      this.#call(() => this.#transport.request('comments.delete', params)),
    emotePanel: (input?: EmoteBusiness | { business?: EmoteBusiness }): Promise<EmotePanelResult> =>
      this.#call(async () => {
        const business: EmoteBusinessDto =
          typeof input === 'string'
            ? (input === 'dynamic' ? 'dynamic' : 'reply')
            : (input?.business === 'dynamic' ? 'dynamic' : 'reply')
        return mapEmotePanel(await this.#transport.request('comments.emotePanel', { business }))
      }),
  }

  readonly following = {
    feed: (input: { offset?: string; hostMid?: string; feedType?: DynamicFeedType } = {}): Promise<RichFollowingFeedPageModel> =>
      this.#call(async () => {
        const dto = await this.#transport.request('following.feed', input)
        return {
          items: (dto.items ?? []).map(mapFollowingVideo),
          dynamics: (dto.dynamics ?? []).map(mapDynamicFeedItem),
          offset: dto.offset ?? '',
          hasMore: Boolean(dto.hasMore),
        }
      }),
    portal: (): Promise<FollowingUp[]> =>
      this.#call(async () => (await this.#transport.request('following.portal', {})).items.map(mapFollowingUp)),
    portalWithLive: (): Promise<FollowingPortalModel> =>
      this.#call(async () => {
        const dto = await this.#transport.request('following.portal', {})
        return {
          ups: (dto.items ?? []).map(mapFollowingUp),
          liveUsers: (dto.liveUsers ?? []).map(mapFollowingLiveUser),
        }
      }),
  }

  readonly dynamic = {
    like: (dynamicId: string, like: boolean): Promise<DynamicLikeResult> =>
      this.#call(() => this.#transport.request('dynamic.like', { dynamicId, like })),
    detail: (dynamicId: string): Promise<DynamicArticleDetail> =>
      this.#call(async () => mapDynamicArticleDetail(await this.#transport.request('dynamic.detail', { dynamicId }))),
  }

  readonly watchLater = {
    list: (): Promise<WatchLaterListModel> =>
      this.#call(async () => {
        const dto = await this.#transport.request('watchLater.list', {})
        return {
          total: dto.total,
          items: dto.items.map(mapWatchLaterItem),
        }
      }),
    add: (input: { videoId?: string; bvid?: string; aid?: number }): Promise<{ added: boolean }> =>
      this.#call(() => this.#transport.request('watchLater.add', input)),
    remove: (input: { videoId?: string; aid?: number }): Promise<{ removed: boolean }> =>
      this.#call(() => this.#transport.request('watchLater.remove', input)),
    clearViewed: (): Promise<{ cleared: boolean }> =>
      this.#call(() => this.#transport.request('watchLater.clearViewed', {})),
    clearAll: (): Promise<{ cleared: boolean }> =>
      this.#call(() => this.#transport.request('watchLater.clearAll', {})),
  }

  readonly space = {
    profile: (mid: string): Promise<SpaceProfileModel> =>
      this.#call(async () => mapSpaceProfile(await this.#transport.request('space.profile', { mid }))),
    videos: (params: { mid: string; page?: number; pageSize?: number; order?: SpaceVideoOrder; keyword?: string }): Promise<SpaceVideosPageModel> =>
      this.#call(async () => {
        const dto = await this.#transport.request('space.videos', params)
        return {
          mid: dto.mid,
          items: dto.items.map(mapVideo),
          page: dto.page,
          pageSize: dto.pageSize,
          total: dto.total,
          hasMore: dto.hasMore,
        }
      }),
    collections: (params: { mid: string; page?: number; pageSize?: number }): Promise<SpaceCollectionsPage> =>
      this.#call(async () => {
        const dto = await this.#transport.request('space.collections', params)
        return {
          items: (dto.items ?? []).map(mapSpaceCollection),
          page: dto.page,
          pageSize: dto.pageSize,
          total: dto.total,
          hasMore: Boolean(dto.hasMore),
        }
      }),
    collectionArchives: (params: {
      mid: string
      kind: SpaceCollectionKind
      id: number
      page?: number
      pageSize?: number
    }): Promise<SpaceCollectionArchivesPage> =>
      this.#call(async () => {
        const dto = await this.#transport.request('space.collectionArchives', params)
        return {
          kind: dto.kind === 'series' ? 'series' : 'season',
          id: dto.id,
          title: dto.title ?? '',
          items: (dto.items ?? []).map(mapVideo),
          page: dto.page,
          pageSize: dto.pageSize,
          total: dto.total,
          hasMore: Boolean(dto.hasMore),
        }
      }),
    dynamics: (params: { mid: string; offset?: string }): Promise<DynamicFeedPage> =>
      this.#call(async () => {
        const dto = await this.#transport.request('space.dynamics', params)
        return {
          items: (dto.items ?? []).map(mapDynamicFeedItem),
          offset: dto.offset ?? '',
          hasMore: Boolean(dto.hasMore),
        }
      }),
    followings: (params: { mid: string; page?: number; pageSize?: number; keyword?: string }): Promise<SpaceRelationsPage> =>
      this.#call(async () => {
        const dto = await this.#transport.request('space.followings', params)
        return {
          items: (dto.items ?? []).map(mapSpaceRelationUser),
          page: dto.page ?? (params.page ?? 1),
          total: dto.total ?? 0,
          hasMore: Boolean(dto.hasMore),
          privacyHidden: Boolean(dto.privacyHidden),
          limitedByPrivacy: Boolean(dto.limitedByPrivacy),
        }
      }),
    followers: (params: { mid: string; page?: number; pageSize?: number }): Promise<SpaceRelationsPage> =>
      this.#call(async () => {
        const dto = await this.#transport.request('space.followers', params)
        return {
          items: (dto.items ?? []).map(mapSpaceRelationUser),
          page: dto.page ?? (params.page ?? 1),
          total: dto.total ?? 0,
          hasMore: Boolean(dto.hasMore),
          privacyHidden: Boolean(dto.privacyHidden),
          limitedByPrivacy: Boolean(dto.limitedByPrivacy),
        }
      }),
    favorites: (params: { mid: string; page?: number; pageSize?: number }): Promise<SpaceFavoriteFoldersPage> =>
      this.#call(async () => {
        const dto = await this.#transport.request('space.favorites', params)
        return {
          items: (dto.items ?? []).map(mapCloudFavoriteFolder),
          page: dto.page ?? (params.page ?? 1),
          total: dto.total ?? 0,
          hasMore: Boolean(dto.hasMore),
          privacyHidden: Boolean(dto.privacyHidden),
        }
      }),
    coinedVideos: (mid: string): Promise<SpaceVideoCollectionPage> =>
      this.#call(async () => {
        const dto = await this.#transport.request('space.coinedVideos', { mid })
        return {
          mid: dto.mid ?? mid,
          items: (dto.items ?? []).map(mapVideo),
          privacyHidden: Boolean(dto.privacyHidden),
        }
      }),
    likedVideos: (mid: string): Promise<SpaceVideoCollectionPage> =>
      this.#call(async () => {
        const dto = await this.#transport.request('space.likedVideos', { mid })
        return {
          mid: dto.mid ?? mid,
          items: (dto.items ?? []).map(mapVideo),
          privacyHidden: Boolean(dto.privacyHidden),
        }
      }),
  }

  readonly messages = {
    unread: (): Promise<MessagesUnread> =>
      this.#call(async () => mapMessagesUnread(await this.#transport.request('messages.unread', {}))),
    reply: (params: { cursorId?: number; cursorTime?: number } = {}): Promise<MessagesPage> =>
      this.#call(async () => mapMessagesPage(await this.#transport.request('messages.reply', params))),
    at: (params: { cursorId?: number; cursorTime?: number } = {}): Promise<MessagesPage> =>
      this.#call(async () => mapMessagesPage(await this.#transport.request('messages.at', params))),
    like: (params: { cursorId?: number; cursorTime?: number } = {}): Promise<MessagesPage> =>
      this.#call(async () => mapMessagesPage(await this.#transport.request('messages.like', params))),
    system: (params: { cursor?: number } = {}): Promise<MessagesPage> =>
      this.#call(async () => mapMessagesPage(await this.#transport.request('messages.system', params))),
  }

  readonly blocklist = {
    get: (): Promise<ContentBlocklist> =>
      this.#call(async () => mapBlocklist(await this.#transport.request('blocklist.get', {}))),
    addKeyword: (input: { pattern: string; isRegex?: boolean }): Promise<ContentBlocklist> =>
      this.#call(async () => mapBlocklist(await this.#transport.request('blocklist.addKeyword', input))),
    removeKeyword: (input: string | { id: string }): Promise<ContentBlocklist> =>
      this.#call(async () => {
        const id = typeof input === 'string' ? input : input.id
        return mapBlocklist(await this.#transport.request('blocklist.removeKeyword', { id }))
      }),
    addUp: (input: { mid: string; name: string }): Promise<ContentBlocklist> =>
      this.#call(async () => mapBlocklist(await this.#transport.request('blocklist.addUp', input))),
    removeUp: (input: string | { mid: string }): Promise<ContentBlocklist> =>
      this.#call(async () => {
        const mid = typeof input === 'string' ? input : input.mid
        return mapBlocklist(await this.#transport.request('blocklist.removeUp', { mid }))
      }),
  }

  readonly danmaku = {
    list: (cid: number | string): Promise<DanmakuListModel> =>
      this.#call(async () => {
        const payload = typeof cid === 'number' ? { cid } : { cid, partId: cid }
        const dto = await this.#transport.request('danmaku.list', payload)
        return {
          cid: dto.cid,
          items: dto.items.map(mapDanmakuItem),
        }
      }),
    send: (input: DanmakuSendInput): Promise<DanmakuSendResult> =>
      this.#call(async () => {
        const dto = await this.#transport.request('danmaku.send', {
          ...(input.cid !== undefined ? { cid: input.cid } : {}),
          ...(input.partId !== undefined ? { partId: input.partId } : {}),
          ...(input.videoId !== undefined ? { videoId: input.videoId } : {}),
          ...(input.bvid !== undefined ? { bvid: input.bvid } : {}),
          text: input.text,
          timeMs: Math.max(0, Math.round(input.timeMs)),
          ...(input.color !== undefined ? { color: input.color } : {}),
          ...(input.mode !== undefined ? { mode: input.mode } : {}),
          ...(input.fontSize !== undefined ? { fontSize: input.fontSize } : {}),
        })
        return {
          cid: dto.cid,
          dmid: dto.dmid,
          item: { ...mapDanmakuItem(dto.item), isSelf: true },
        }
      }),
  }


  readonly subtitles = {
    list: (input: { videoId?: string; bvid?: string; aid?: number; cid?: number | string; partId?: string }): Promise<SubtitleTracksModel> =>
      this.#call(async () => {
        const dto = await this.#transport.request('subtitles.list', input)
        return {
          cid: dto.cid,
          needLogin: Boolean(dto.needLogin),
          tracks: dto.tracks.map((track) => ({
            id: track.id,
            lan: track.lan,
            lanDoc: track.lanDoc,
            isAi: Boolean(track.isAi),
            subtitleUrl: track.subtitleUrl,
          })),
          ...(Array.isArray(dto.chapters) ? { chapters: dto.chapters.map(mapChapter) } : {}),
        }
      }),
    load: (input: { url: string; cid?: number | string; trackId?: string }): Promise<SubtitleFetchModel> =>
      this.#call(async () => {
        const dto = await this.#transport.request(SUBTITLES_CUES_RPC, input)
        return {
          url: dto.url,
          cues: dto.cues.map((cue) => ({
            index: cue.index,
            fromMs: cue.fromMs,
            toMs: cue.toMs,
            text: cue.text,
          })),
        }
      }),
    getLocal: (input: { videoId: string; partId?: string }): Promise<LocalLyricsEntry | null> =>
      this.#call(async () => {
        const dto = await this.#transport.request('subtitles.local.get', input)
        return dto.item ? mapLocalLyrics(dto.item) : null
      }),
    saveLocal: (input: LocalLyricsSaveInput): Promise<LocalLyricsEntry> =>
      this.#call(async () => {
        const dto = await this.#transport.request('subtitles.local.save', {
          videoId: input.videoId,
          ...(input.partId ? { partId: input.partId } : {}),
          label: input.label,
          format: input.format,
          cues: input.cues,
          ...(input.secondaryCues && input.secondaryCues.length > 0 ? { secondaryCues: input.secondaryCues } : {}),
        })
        return mapLocalLyrics(dto.item)
      }),
    removeLocal: (input: { videoId: string; partId?: string }): Promise<{ removed: boolean }> =>
      this.#call(() => this.#transport.request('subtitles.local.remove', input)),
  }

  readonly audioScenes = {
    list: (): Promise<AudioScene[]> =>
      this.#call(async () => (await this.#transport.request('audioScenes.list', {})).items.map(mapAudioScene)),
    save: (input: AudioSceneSaveInput): Promise<{ item: AudioScene; items: AudioScene[] }> =>
      this.#call(async () => {
        const sanitizedNodes: AudioSceneNodeDto[] = input.nodes.map((node) => ({
          pluginId: node.pluginId,
          nodeId: node.nodeId,
          ...(node.parameters ? { parameters: { ...node.parameters } } : {}),
          ...(node.configuration ? { configuration: { ...node.configuration } } : {}),
        }))
        const dto = await this.#transport.request('audioScenes.save', {
          ...(input.id ? { id: input.id } : {}),
          name: input.name,
          nodes: sanitizedNodes,
        })
        return {
          item: mapAudioScene(dto.item),
          items: dto.items.map(mapAudioScene),
        }
      }),
    remove: (id: string): Promise<{ removed: boolean; items: AudioScene[] }> =>
      this.#call(async () => {
        const dto = await this.#transport.request('audioScenes.remove', { id })
        return {
          removed: Boolean(dto.removed),
          items: dto.items.map(mapAudioScene),
        }
      }),
  }

  readonly diagnostics = {
    summary: (): Promise<DiagnosticsSummary> =>
      this.#call(async () => mapDiagnosticsSummary(await this.#transport.request('diagnostics.summary', {}))),
  }

  readonly bookmarks = {
    list: (input: { videoId: string; partId?: string }): Promise<PracticeBookmark[]> =>
      this.#call(async () => (await this.#transport.request('bookmarks.list', input)).items.map(mapBookmark)),
    save: (input: PracticeBookmarkSaveInput): Promise<{ item: PracticeBookmark; items: PracticeBookmark[] }> =>
      this.#call(async () => {
        const dto = await this.#transport.request('bookmarks.save', input)
        return {
          item: mapBookmark(dto.item),
          items: dto.items.map(mapBookmark),
        }
      }),
    remove: (input: { videoId?: string; partId?: string; id: string }): Promise<{ removedId: string; items: PracticeBookmark[] }> =>
      this.#call(async () => {
        const dto = await this.#transport.request('bookmarks.remove', input)
        return {
          removedId: dto.removedId,
          items: dto.items.map(mapBookmark),
        }
      }),
  }

  readonly searchMeta = {
    hot: (): Promise<HotSearchItem[]> =>
      this.#call(async () => (await this.#transport.request('search.hot', {})).items.map(mapHotSearch)),
    suggest: (term: string): Promise<string[]> =>
      this.#call(async () => (await this.#transport.request('search.suggest', { term })).items),
    history: (): Promise<string[]> =>
      this.#call(async () => (await this.#transport.request('search.history.list', {})).items),
    addHistory: (keyword: string): Promise<string[]> =>
      this.#call(async () => (await this.#transport.request('search.history.add', { keyword })).items),
    removeHistory: (keyword: string): Promise<string[]> =>
      this.#call(async () => (await this.#transport.request('search.history.remove', { keyword })).items),
    clearHistory: (): Promise<string[]> =>
      this.#call(async () => (await this.#transport.request('search.history.clear', {})).items),
  }

  readonly history = {
    list: (): Promise<WatchHistoryItem[]> =>
      this.#call(async () => (await this.#transport.request('history.list', {})).items.map(mapHistoryItem)),
    upsert: (entry: WatchHistoryUpsertInput): Promise<{ item: WatchHistoryItem; items: WatchHistoryItem[] }> =>
      this.#call(async () => {
        const dto = await this.#transport.request('history.upsert', {
          videoId: entry.videoId,
          partId: entry.partId,
          title: entry.title,
          authorName: entry.authorName,
          authorId: entry.authorId,
          coverUrl: entry.coverUrl,
          coverResourceId: entry.coverId,
          durationMs: entry.durationMs,
          positionMs: entry.positionMs,
          watchedAt: entry.watchedAt,
        })
        return {
          item: mapHistoryItem(dto.item),
          items: dto.items.map(mapHistoryItem),
        }
      }),
    remove: (videoId: string): Promise<WatchHistoryItem[]> =>
      this.#call(async () => (await this.#transport.request('history.remove', { videoId })).items.map(mapHistoryItem)),
    clear: (): Promise<WatchHistoryItem[]> =>
      this.#call(async () => (await this.#transport.request('history.clear', {})).items.map(mapHistoryItem)),
    cloudList: (input: {
      type?: CloudHistoryFilterType
      max?: number
      viewAt?: number
      cursorBusiness?: string
      pageSize?: number
    } = {}): Promise<CloudHistoryPageModel> =>
      this.#call(async () => {
        const dto = await this.#transport.request('history.cloudList', {
          ...(input.type !== undefined ? { type: input.type as CloudHistoryFilterTypeDto } : {}),
          ...(input.max !== undefined ? { max: input.max } : {}),
          ...(input.viewAt !== undefined ? { viewAt: input.viewAt } : {}),
          ...(input.cursorBusiness !== undefined ? { cursorBusiness: input.cursorBusiness } : {}),
          ...(input.pageSize !== undefined ? { pageSize: input.pageSize } : {}),
        })
        return {
          items: (dto.items ?? []).map(mapCloudHistoryItem),
          max: dto.max ?? 0,
          viewAt: dto.viewAt ?? 0,
          cursorBusiness: dto.cursorBusiness ?? '',
          hasMore: Boolean(dto.hasMore),
        }
      }),
    cloudSearch: (input: {
      keyword: string
      business?: CloudHistoryFilterType
      page?: number
      pageSize?: number
    }): Promise<CloudHistorySearchPageModel> =>
      this.#call(async () => {
        const dto = await this.#transport.request('history.cloudSearch', {
          keyword: input.keyword,
          ...(input.business !== undefined ? { business: input.business as CloudHistoryFilterTypeDto } : {}),
          ...(input.page !== undefined ? { page: input.page } : {}),
          ...(input.pageSize !== undefined ? { pageSize: input.pageSize } : {}),
        })
        return {
          keyword: dto.keyword ?? input.keyword,
          business: mapCloudHistoryFilterType(dto.business),
          items: (dto.items ?? []).map(mapCloudHistoryItem),
          page: dto.page ?? (input.page ?? 1),
          hasMore: Boolean(dto.hasMore),
        }
      }),
    cloudRemove: (input: { kid?: string; videoId?: string; aid?: number }): Promise<{ removed: boolean }> =>
      this.#call(() => this.#transport.request('history.cloudRemove', input)),
    cloudClear: (): Promise<{ cleared: boolean }> =>
      this.#call(() => this.#transport.request('history.cloudClear', {})),
    cloudShadowGet: (): Promise<CloudHistoryShadowResult> =>
      this.#call(async () => {
        const dto = await this.#transport.request('history.cloudShadowGet', {})
        return { paused: Boolean(dto.paused) }
      }),
    cloudShadowSet: (input: { paused: boolean } | boolean): Promise<CloudHistoryShadowResult> => {
      const paused = typeof input === 'boolean' ? input : Boolean(input.paused)
      return this.#call(async () => {
        const dto = await this.#transport.request('history.cloudShadowSet', { paused })
        return { paused: Boolean(dto.paused) }
      })
    },
    reportProgress: (input: {
      videoId: string
      aid?: number
      cid: number
      playedTimeSec: number
      ended?: boolean
    }): Promise<{ reported: boolean }> =>
      this.#call(() => this.#transport.request('history.reportProgress', input)),
  }

  readonly favorites = {
    createFolder: (input: { label: string; parentNodeId: string }) => this.#mutate('favorites.changed', () => this.#transport.request('favorite.createFolder', { name: input.label, parentId: input.parentNodeId })),
    addVideo: (input: { nodeId: string; videoId: string }) => this.#mutate('favorites.changed', () => this.#transport.request('favorite.addVideo', { folderId: input.nodeId, videoId: input.videoId })),
    removeVideo: (input: { nodeId: string; videoId: string }) => this.#mutate('favorites.changed', () => this.#transport.request('favorite.removeVideo', { folderId: input.nodeId, videoId: input.videoId })),
    renameNode: (input: { nodeId: string; label: string }) => this.#mutate('favorites.changed', () => this.#transport.request('favorite.renameNode', { nodeId: input.nodeId, name: input.label })),
    deleteNode: (nodeId: string) => this.#mutate('favorites.changed', () => this.#transport.request('favorite.deleteNode', { nodeId })),
  }

  readonly playback = {
    create: async (input: { videoId: string; partId: string }, prepared?: VideoDetailModel): Promise<PlayerSession> => {
      const video = prepared?.videoId === input.videoId ? prepared : await this.catalog.getVideo(input.videoId)
      const part = video.parts.find(part => part.partId === input.partId)
      if (!part) throw new AppError('VIDEO_PART_NOT_FOUND', false)
      return {
        sessionId: 'resource:' + crypto.randomUUID(),
        videoId: input.videoId,
        partId: input.partId,
        title: video.title,
        authorName: video.authorName,
        durationMs: part.durationMs,
        positionMs: 0,
        playing: false,
        quality: 80,
      }
    },
  }

  readonly settings = {
    update: (patch: Partial<AppSettings>): Promise<AppSettings> =>
      this.#mutate('settings.changed', async () => {
        const wirePatch: SettingsPatchDto = { ...patch }
        if (patch.themeMode !== undefined && patch.followSystem === undefined) {
          wirePatch.followSystem = patch.themeMode === 'system'
        } else if (patch.followSystem !== undefined && patch.themeMode === undefined) {
          wirePatch.themeMode = patch.followSystem ? 'system' : 'light'
        }
        if (patch.autoPlayNext !== undefined && patch.autoNext === undefined) {
          wirePatch.autoNext = patch.autoPlayNext
        } else if (patch.autoNext !== undefined && patch.autoPlayNext === undefined) {
          wirePatch.autoPlayNext = patch.autoNext
        }
        if (patch.showSubtitles !== undefined && patch.subtitleEnabled === undefined) {
          wirePatch.subtitleEnabled = patch.showSubtitles
        } else if (patch.subtitleEnabled !== undefined && patch.showSubtitles === undefined) {
          wirePatch.showSubtitles = patch.subtitleEnabled
        }
        return mapSettings(await this.#transport.request('settings.update', wirePatch))
      }),
  }

  readonly window = {
    setMiniMode: (enabled: boolean): Promise<{ enabled: boolean; supported?: boolean }> =>
      this.#call(() => this.#transport.request('window.miniMode', { enabled }))
        .catch(() => ({ enabled: false, supported: false })),
    setMediaKeysActive: (active: boolean): Promise<{ active: boolean; registered?: string[] }> =>
      this.#call(() => this.#transport.request('window.mediaKeysActive', { active }))
        .catch(() => ({ active: false })),
  }

  readonly queue = {
    getSaved: (): Promise<SavedQueueState> =>
      this.#call(async () => {
        const dto = await this.#transport.request('queue.getSaved', {})
        const playMode: PlayMode = VALID_PLAY_MODES.has(dto.playMode) ? dto.playMode : 'order'
        return {
          items: (dto.items ?? []).map((item) => ({
            videoId: item.videoId,
            partId: item.partId ?? '',
            title: item.title,
            authorName: item.authorName ?? '',
            authorId: item.authorId ?? null,
            coverId: item.coverId ?? undefined,
            durationMs: item.durationMs ?? 0,
          })),
          currentIndex: typeof dto.currentIndex === 'number' ? dto.currentIndex : -1,
          playMode,
        }
      }),
    save: (state: SavedQueueState): Promise<{ savedCount: number }> =>
      this.#call(() => {
        const payload: SavedQueueStateDto = {
          items: state.items.slice(0, 100).map((item) => ({
            videoId: item.videoId,
            partId: item.partId ?? '',
            title: item.title,
            authorName: item.authorName ?? '',
            authorId: item.authorId ?? null,
            coverId: item.coverId ?? null,
            durationMs: Math.max(0, Math.round(item.durationMs || 0)),
          })),
          currentIndex: state.currentIndex,
          playMode: VALID_PLAY_MODES.has(state.playMode) ? state.playMode : 'order',
        }
        return this.#transport.request('queue.save', payload)
      }),
    clearSaved: (): Promise<{ cleared: boolean }> =>
      this.#call(() => this.#transport.request('queue.clearSaved', {})),
  }

  readonly library = {
    exportJson: (): Promise<LibraryExportJsonResult> =>
      this.#call(() => this.#transport.request('library.exportJson', {})),
    exportM3u8: (nodeId: string): Promise<LibraryExportM3u8Result> =>
      this.#call(() => this.#transport.request('library.exportM3u8', { nodeId })),
    importJson: (input: { content: string; mode?: LibraryImportMode }): Promise<LibraryImportJsonResult> =>
      this.#mutate('favorites.changed', () => this.#transport.request('library.importJson', input)),
  }

  readonly system = {
    saveTextFile: (input: SystemSaveTextFileInput): Promise<SystemSaveTextFileResult> =>
      this.#call(() => this.#transport.request('system.saveTextFile', input))
        .catch((error) => {
          if (isUnsupportedNativeMethod(error)) return { saved: false, supported: false }
          throw error
        }),
    saveBinaryFile: (input: {
      suggestedName: string
      base64: string
      mimeType: string
      filters?: SystemSaveTextFileInput['filters']
    }): Promise<SystemSaveTextFileResult> =>
      this.#call(() => this.#transport.request('system.saveBinaryFile', input))
        .catch((error) => {
          if (isUnsupportedNativeMethod(error)) return { saved: false, supported: false }
          if (isFileTooLargeError(error)) {
            throw new AppError('FILE_TOO_LARGE', false, '导出文件不能超过 25 MB')
          }
          throw error
        }),
    openTextFile: (input: SystemOpenTextFileInput = {}): Promise<SystemOpenTextFileResult> =>
      this.#call(() => this.#transport.request('system.openTextFile', input))
        .catch((error) => {
          if (isUnsupportedNativeMethod(error)) return { canceled: true, supported: false }
          if (isFileTooLargeError(error)) {
            throw new AppError('BACKUP_TOO_LARGE', false, '备份文件不能超过 5 MB')
          }
          throw error
        }),
  }

  readonly cache = {
    clear: () => this.#call(() => this.#transport.request('cache.clear', {})),
  }

  async #emit(event: AppEvent): Promise<void> {
    if (event.topic === 'plugins' || event.topic.startsWith('plugins.')) {
      this.#invalidatePluginsListCache()
    }
    if (this.#web) void this.#web.activate(event.topic)
    await Promise.all(Array.from(this.#listeners, (listener) => listener(event)))
  }

  #nextSequence(): string {
    this.#eventSequence += 1
    return String(this.#eventSequence)
  }

  async #call<T>(operation: () => Promise<T>): Promise<T> {
    try {
      return await call(operation)
    } catch (error) {
      if (error instanceof AppError && error.code === 'AUTH_REQUIRED') {
        void this.#emit({ topic: 'auth.expired', sequence: this.#nextSequence() })
      }
      throw error
    }
  }

  async #mutate<T>(topic: string, operation: () => Promise<T>): Promise<T> {
    const result = await this.#call(operation)
    await this.#emit({ topic, sequence: this.#nextSequence() })
    return result
  }
}
