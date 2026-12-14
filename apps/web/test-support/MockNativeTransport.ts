import type { FavoriteNodeDto, HybridErrorDto, HybridEventDto } from '@contracts/generated/hybrid'
import type {
  AudioSceneDto,
  AudioSceneNodeDto,
  CloudFavoriteFolderDto,
  CloudFavoriteVideoDto,
  CloudHistoryItemDto,
  CommentItemDto,
  ContentBlocklistDto,
  CoreSnapshotDto,
  DanmakuItemDto,
  DynamicFeedItemDto,
  FollowingLiveUserDto,
  FollowingUpDto,
  FollowingVideoItemDto,
  HotSearchItemDto,
  LiveParentAreaDto,
  LiveRoomSummaryDto,
  MessageItemDto,
  OfflineDownloadRecordDto,
  OfflineDownloadsSnapshotDto,
  MessagesUnreadDto,
  SpaceCollectionSummaryDto,
  NativeMethod,
  NativeMethodMap,
  PgcFollowItemDto,
  PgcTimelineDayDto,
  PgcTimelineEpisodeDto,
  RelationTagDto,
  EmotePackageDto,
  VideoAiSummaryDto,
  VideoCloudProgressDto,
  PracticeBookmarkDto,
  ResolvedShortLinkDto,
  SearchLiveRoomDto,
  SearchPgcItemDto,
  SavedQueueStateDto,
  RequestOf,
  ResponseOf,
  SearchUserItemDto,
  SettingsPatchDto,
  SpaceProfileDto,
  SpaceRelationUserDto,
  StorageUsageDto,
  StoredLocalLyricsDto,
  SubtitleCueDto,
  VideoChapterDto,
  VideoDetailDto,
  VideoRelationDto,
  VideoSeasonDto,
  VideoStaffMemberDto,
  VideoStatsDto,
  VideoSummaryDto,
  WatchHistoryItemDto,
  WatchLaterItemDto,
  WeeklySeriesIssueDto,
} from '@contracts/app-methods'
import type { NativeEventListener, NativeTransport } from '@/hybrid/NativeTransport'
import { DEFAULT_DANMAKU_SETTINGS } from '@/types/danmaku'
import { MAX_BLOCKED_KEYWORDS, MAX_BLOCKED_UPS } from '@/types/blocklist'
import { validateBlocklistPattern } from '@/utils/blocklist'
import {
  DEFAULT_OFFLINE_QUOTA_BYTES,
  MAX_OFFLINE_QUOTA_BYTES,
  MIN_OFFLINE_QUOTA_BYTES,
} from '@/types/downloads'
import { RANKING_BOARDS } from '@/types/ranking'

interface MockNativeOptions {
  jobTickMs?: number
  platform?: 'browser' | 'desktop' | 'mobile'
  includeCollectedCloudFolders?: boolean
}

function mockPhotoDataUri(label: string, accent: string): string {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="640" height="480" viewBox="0 0 640 480"><rect width="640" height="480" fill="${accent}"/><rect x="24" y="24" width="592" height="432" fill="none" stroke="rgba(255,255,255,0.22)" stroke-width="2"/><text x="320" y="248" text-anchor="middle" fill="#f5f5f5" font-family="sans-serif" font-size="28" font-weight="600">${label}</text></svg>`
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`
}

const MOCK_DYNAMIC_EMOTE_DOGE =
  'data:image/svg+xml;charset=utf-8,' +
  encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32"><circle cx="16" cy="16" r="14" fill="#2a2a2a" stroke="#f5f5f5" stroke-width="1.5"/><text x="16" y="21" text-anchor="middle" fill="#f5f5f5" font-family="sans-serif" font-size="11">D</text></svg>')

const CREATORS = [
  { mid: '10001', name: '音乐现场', avatar: 'mock-avatar-1', sign: '专注高品质现场演出与乐队排练录影。', fans: 482_000, likes: 3_210_000, videos: 186, level: 6, officialDesc: '知名音乐现场 UP 主', isLive: true },
  { mid: '10002', name: '城市留声机', avatar: 'mock-avatar-2', sign: '深夜听歌指南，收录华语与独立音乐现场。', fans: 215_000, likes: 1_580_000, videos: 94, level: 6, officialDesc: '优质音乐区创作者', isLive: false },
  { mid: '10003', name: '深夜放映室', avatar: 'mock-avatar-3', sign: '原声配乐、木吉他翻唱与不插电弹唱。', fans: 129_000, likes: 890_000, videos: 62, level: 5, officialDesc: null, isLive: false },
]

const EXTRA_SEARCH_USERS = [
  { mid: '10004', name: '原声吉他社', avatar: 'mock-avatar-1', sign: '指弹改编、木吉他教学与编曲分享。', fans: 96_400, videos: 140, level: 6, officialDesc: '音乐区知名 UP 主', isLive: false },
  { mid: '10005', name: '黑胶唱片馆', avatar: 'mock-avatar-2', sign: '老歌修复、无损黑胶转录与港乐电台。', fans: 74_200, videos: 83, level: 5, officialDesc: null, isLive: false },
  { mid: '10006', name: '不插电乐队', avatar: 'mock-avatar-3', sign: '每月一期 Livehouse 不插电专场录影。', fans: 158_000, videos: 51, level: 6, officialDesc: '认证乐队官方账号', isLive: true },
  { mid: '10007', name: '钢琴练琴房', avatar: 'mock-avatar-1', sign: '流行钢琴独奏与和弦编配演示。', fans: 43_100, videos: 112, level: 5, officialDesc: null, isLive: false },
  { mid: '10008', name: '人声实验室', avatar: 'mock-avatar-2', sign: '混音、人声分离与翻唱后期技巧。', fans: 61_800, videos: 77, level: 5, officialDesc: '音乐制作人', isLive: false },
]

const VIDEO_FIXTURES: VideoSummaryDto[] = Array.from({ length: 12 }, (_, index) => {
  const creator = CREATORS[index % CREATORS.length]!
  return {
    id: `video-${index + 1}`,
    bvid: `BV1MOCK${String(index + 1).padStart(3, '0')}`,
    aid: 100_001 + index,
    title: ['晴天 · 现场版', '一路向北 · Live', '夜曲 · 乐队现场', '最长的电影', '花海 · 音乐节版', '搁浅 · 纯享现场'][index % 6]!,
    creator: creator.name,
    authorId: creator.mid,
    authorAvatar: creator.avatar,
    durationMs: 240_000 + index * 3_000,
    playCount: 1_257_000 - index * 61_000,
    danmakuCount: 4_800 - index * 210,
    pubdate: 1_710_000_000 - index * 86_400,
    rcmdReason: index % 3 === 0 ? '百万播放现场' : index % 3 === 1 ? '音乐区热门' : null,
    coverResourceId: `mock-cover-${index + 1}`,
    tone: ['blue', 'pink', 'yellow', 'cyan', 'violet', 'orange'][index % 6]!,
  }
})

const EXTRA_CLOUD_TITLES = [
  '红豆 · 不插电翻唱',
  '稻香 · 吉他弹唱',
  '七里香 · 现场合唱',
  '告白气球 · 钢琴版',
  '枫 · 弦乐现场',
  '珊瑚海 · 双人合唱',
  '蒲公英的约定 · 弹唱',
  '青花瓷 · 民乐改编',
  '轨迹 · 演唱会纯享',
  '简单爱 · 乐队排练',
  '星晴 · 木吉他版',
  '听海 · 深夜翻唱',
] as const

const EXTRA_CLOUD_VIDEO_FIXTURES: VideoSummaryDto[] = EXTRA_CLOUD_TITLES.map((title, idx) => {
  const num = 13 + idx
  const creator = CREATORS[idx % CREATORS.length]!
  return {
    id: `video-${num}`,
    bvid: `BV1MOCK${String(num).padStart(3, '0')}`,
    aid: 100_000 + num,
    title,
    creator: creator.name,
    authorId: creator.mid,
    authorAvatar: creator.avatar,
    durationMs: 215_000 + idx * 9_000,
    playCount: 520_000 - idx * 24_000,
    danmakuCount: 2_400 - idx * 95,
    pubdate: 1_708_900_000 - idx * 86_400,
    rcmdReason: null,
    coverResourceId: `mock-cover-${(idx % 6) + 1}`,
    tone: ['blue', 'pink', 'yellow', 'cyan', 'violet', 'orange'][idx % 6]!,
  }
})

const SEASON_VIDEO_IDS = new Set(['video-1', 'video-2', 'video-3', 'video-4'])

function buildMockSeason(): VideoSeasonDto {
  const ep = (index: number, epId: number) => {
    const v = VIDEO_FIXTURES[index]!
    return {
      epId,
      aid: v.aid ?? 100_001 + index,
      videoId: v.id,
      partId: `${v.id}-part-1`,
      title: v.title,
      durationMs: v.durationMs,
      coverResourceId: v.coverResourceId,
    }
  }
  return {
    seasonId: 9_765_160,
    title: '周杰伦经典现场精选合集',
    coverResourceId: 'mock-cover-1',
    epCount: 4,
    sections: [
      {
        sectionId: 501,
        title: '经典现场篇',
        episodes: [ep(0, 9001), ep(1, 9002)],
      },
      {
        sectionId: 502,
        title: '乐队纯享篇',
        episodes: [ep(2, 9003), ep(3, 9004)],
      },
    ],
  }
}

const HOT_SEARCH_FIXTURES: HotSearchItemDto[] = [
  { keyword: '周杰伦 现场', showName: '周杰伦 现场', iconResourceId: null, position: 1 },
  { keyword: '华语乐队 Live', showName: '华语乐队 Live', iconResourceId: null, position: 2 },
  { keyword: '不插电 翻唱', showName: '不插电 翻唱', iconResourceId: null, position: 3 },
  { keyword: '木吉他指弹', showName: '木吉他指弹', iconResourceId: null, position: 4 },
  { keyword: '钢琴独奏', showName: '钢琴独奏', iconResourceId: null, position: 5 },
  { keyword: '经典粤语', showName: '经典粤语', iconResourceId: null, position: 6 },
]

interface MockCloudFolderState {
  id: number
  fid: number
  mid: string
  title: string
  intro?: string | null
  coverResourceId: string | null
  attr: number
  isPrivate: boolean
  isDefault: boolean
  ownership?: 'created' | 'collected'
  ownerName?: string | null
  videoIds: string[]
  includeInvalid?: boolean
}

function clone<T>(value: T): T {
  return structuredClone(value)
}

function hybridError(code: string, category: HybridErrorDto['category'], retryable: boolean): HybridErrorDto {
  return { code, category, retryable, traceId: `mock-trace-${code.toLowerCase()}` }
}

function findNode(root: FavoriteNodeDto, nodeId: string): FavoriteNodeDto | undefined {
  if (root.id === nodeId) return root
  for (const child of root.children) {
    const found = findNode(child, nodeId)
    if (found) return found
  }
  return undefined
}

function removeNode(root: FavoriteNodeDto, nodeId: string): boolean {
  const index = root.children.findIndex((node) => node.id === nodeId)
  if (index >= 0) {
    root.children.splice(index, 1)
    return true
  }
  return root.children.some((node) => removeNode(node, nodeId))
}

function normalizeDanmakuColor(color?: string | number): string {
  if (typeof color === 'number' && Number.isFinite(color)) {
    const clamped = Math.max(0, Math.min(0xffffff, Math.floor(color)))
    return `#${clamped.toString(16).padStart(6, '0')}`
  }
  if (typeof color === 'string') {
    const trimmed = color.trim()
    if (/^#[\da-f]{6}$/i.test(trimmed)) return trimmed.toLowerCase()
    if (/^[\da-f]{6}$/i.test(trimmed)) return `#${trimmed.toLowerCase()}`
  }
  return '#ffffff'
}

const MOCK_VIDEOSHOT_SPRITE =
  'data:image/svg+xml,' +
  encodeURIComponent(
    '<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="900" viewBox="0 0 1600 900">' +
      '<rect width="1600" height="900" fill="#1c1c1c"/>' +
      '<rect x="16" y="16" width="128" height="58" fill="#3a3a3a"/>' +
      '<rect x="176" y="16" width="128" height="58" fill="#4f4f4f"/>' +
      '<rect x="336" y="16" width="128" height="58" fill="#636363"/>' +
      '<rect x="496" y="16" width="128" height="58" fill="#777777"/>' +
      '<rect x="656" y="16" width="128" height="58" fill="#525252"/>' +
      '<rect x="816" y="16" width="128" height="58" fill="#686868"/>' +
      '<rect x="976" y="16" width="128" height="58" fill="#444444"/>' +
      '<rect x="1136" y="16" width="128" height="58" fill="#5b5b5b"/>' +
      '<rect x="1296" y="16" width="128" height="58" fill="#707070"/>' +
      '<rect x="1456" y="16" width="128" height="58" fill="#828282"/>' +
    '</svg>',
  )

const MOCK_DOGE_EMOTE =
  'data:image/svg+xml,%3Csvg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"%3E%3Ccircle cx="12" cy="12" r="10" fill="%23d4a359"/%3E%3Ccircle cx="9" cy="10" r="1.5" fill="%23111"/%3E%3Ccircle cx="15" cy="10" r="1.5" fill="%23111"/%3E%3Cpath d="M9 15c1.5 1.2 4.5 1.2 6 0" stroke="%23111" stroke-width="1.5" fill="none"/%3E%3C/svg%3E'

const MOCK_LARGE_EMOTE =
  'data:image/svg+xml,%3Csvg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 48 48"%3E%3Crect x="4" y="4" width="40" height="40" rx="8" fill="%232a2a2a"/%3E%3Ctext x="24" y="29" text-anchor="middle" fill="%23f5f5f5" font-size="14"%3E%E5%A6%99%3C/text%3E%3C/svg%3E'

function defaultCommentsForAid(aid: number): CommentItemDto[] {
  const baseRpid = aid * 100
  const reply1: CommentItemDto = {
    rpid: baseRpid + 11,
    root: baseRpid + 1,
    parent: baseRpid + 1,
    memberMid: '20002',
    memberName: '吉他手阿哲',
    memberAvatar: 'mock-avatar-2',
    memberLevel: 5,
    isUp: false,
    isPinned: false,
    message: '回复 @乐迷小安：01:23 那段前奏真的太稳了！',
    emotes: [],
    pictures: [],
    mentions: { 乐迷小安: '20001' },
    likeCount: 18,
    liked: false,
    upLiked: false,
    replyCount: 0,
    ctime: 1_710_002_000,
    location: 'IP属地：上海',
    repliesPreview: [],
  }
  return [
    {
      rpid: baseRpid + 1,
      root: 0,
      parent: 0,
      memberMid: '10001',
      memberName: '音乐现场',
      memberAvatar: 'mock-avatar-1',
      memberLevel: 6,
      isUp: true,
      isPinned: true,
      message: '感谢大家收看现场版，空降：01:23 副歌高能 [doge]',
      emotes: [{ text: '[doge]', url: MOCK_DOGE_EMOTE, size: 1 }],
      pictures: [],
      likeCount: 320,
      liked: false,
      upLiked: true,
      replyCount: 1,
      ctime: 1_710_001_000,
      location: 'IP属地：北京',
      repliesPreview: [reply1],
    },
    {
      rpid: baseRpid + 2,
      root: 0,
      parent: 0,
      memberMid: '20001',
      memberName: '乐迷小安',
      memberAvatar: 'mock-avatar-3',
      memberLevel: 4,
      isUp: false,
      isPinned: false,
      message: '02:05 乐队合奏进来的瞬间起鸡皮疙瘩了 [热词系列_妙啊]',
      emotes: [{ text: '[热词系列_妙啊]', url: MOCK_LARGE_EMOTE, size: 2 }],
      pictures: [],
      likeCount: 128,
      liked: false,
      upLiked: true,
      replyCount: 0,
      ctime: 1_710_003_000,
      location: 'IP属地：广东',
      repliesPreview: [],
    },
    {
      rpid: baseRpid + 3,
      root: 0,
      parent: 0,
      memberMid: '20003',
      memberName: '深夜循环机',
      memberAvatar: 'mock-avatar-1',
      memberLevel: 5,
      isUp: false,
      isPinned: false,
      message: '现场混音层次感极佳，循环了一晚上',
      emotes: [],
      pictures: [],
      likeCount: 64,
      liked: false,
      upLiked: false,
      replyCount: 0,
      ctime: 1_710_004_000,
      location: 'IP属地：浙江',
      repliesPreview: [],
    },
  ]
}

export class MockNativeTransport implements NativeTransport {
  readonly #listeners = new Set<NativeEventListener>()
  #sequence = 0
  #revision = 1
  #folderSequence = 0
  #commentSequence = 9_000_000
  #danmakuSequence = 80_000
  #bookmarkSequence = 0
  readonly #bookmarks = new Map<string, PracticeBookmarkDto[]>()
  #snapshot: CoreSnapshotDto & { storage: StorageUsageDto }
  readonly #relations = new Map<string, VideoRelationDto>()
  readonly #stats = new Map<string, VideoStatsDto>()
  readonly #followingMids = new Set<string>()
  readonly #unfollowedMids = new Set<string>()
  readonly #pgcFollowing = new Set<number>()
  readonly #pgcUnfollowed = new Set<number>()
  readonly #pgcFollowStatus = new Map<number, 1 | 2 | 3>([
    [23850, 2],
    [28747, 3],
    [24439, 2],
  ])
  readonly #cloudProgress = new Map<string, VideoCloudProgressDto>()
  #relationTags: Array<{ tagId: number; name: string; tip: string; isSpecial: boolean; isDefault: boolean }> = [
    { tagId: -10, name: '特别关注', tip: '特别关注的好友', isSpecial: true, isDefault: false },
    { tagId: 0, name: '默认分组', tip: '', isSpecial: false, isDefault: true },
    { tagId: 101, name: '音乐现场', tip: '', isSpecial: false, isDefault: false },
    { tagId: 102, name: '独立乐队', tip: '', isSpecial: false, isDefault: false },
  ]
  readonly #relationUserTags = new Map<string, number[]>([
    ['10001', [-10, 101]],
    ['10002', [102]],
  ])
  #nextRelationTagId = 200
  #nextCloudFolderId = 3_709_891_300
  readonly #subscribedFolderIds = new Set<number>([3_900_000_001])
  readonly #spacePublicFolders: MockCloudFolderState[] = [
    {
      id: 4_078_704_583,
      fid: 40_787_045,
      mid: '10001',
      title: '精选现场与原声歌单',
      intro: 'UP 主公开整理的高品质音乐现场与编曲解析。',
      coverResourceId: 'mock-cover-1',
      attr: 22,
      isPrivate: false,
      isDefault: false,
      videoIds: ['video-1', 'video-2', 'video-3', 'video-4', 'video-5', 'video-6'],
      ownership: 'created',
      ownerName: '音乐现场',
    },
    {
      id: 4_078_704_585,
      fid: 40_787_047,
      mid: '10001',
      title: '深夜不插电合集',
      intro: '适合深夜循环的木吉他与钢琴独奏。',
      coverResourceId: 'mock-cover-2',
      attr: 0,
      isPrivate: false,
      isDefault: true,
      videoIds: ['video-7', 'video-8', 'video-9', 'video-10'],
      ownership: 'created',
      ownerName: '音乐现场',
    },
  ]
  readonly #comments = new Map<string, CommentItemDto[]>()
  readonly #likedCommentKeys = new Map<string, boolean>()
  readonly #pgcTimelineFetches = new Map<number, number>()
  readonly #aiSummaries = new Map<string, VideoAiSummaryDto>()
  #followingLiveUsers: FollowingLiveUserDto[] | null = null
  readonly #spaceCollectionPrivacy = new Map<string, boolean>()
  readonly #videoStaffOverrides = new Map<string, VideoStaffMemberDto[]>()
  readonly #sentDanmaku = new Map<number, DanmakuItemDto[]>()
  readonly #cloudFolders: MockCloudFolderState[] = [
    {
      id: 3_709_891_227,
      fid: 37_098_912,
      mid: 'user-1',
      title: '默认收藏夹',
      coverResourceId: 'mock-cover-1',
      attr: 0,
      isPrivate: false,
      isDefault: true,
      videoIds: ['video-1', 'video-2', 'video-3'],
      includeInvalid: true,
    },
    {
      id: 3_709_891_228,
      fid: 37_098_913,
      mid: 'user-1',
      title: '现场音乐精选',
      coverResourceId: 'mock-cover-4',
      attr: 2,
      isPrivate: false,
      isDefault: false,
      videoIds: [
        'video-1', 'video-4', 'video-5', 'video-6',
        ...EXTRA_CLOUD_VIDEO_FIXTURES.map((v) => v.id),
      ],
    },
    {
      id: 3_709_891_229,
      fid: 37_098_914,
      mid: 'user-1',
      title: '私密练唱歌单',
      coverResourceId: 'mock-cover-2',
      attr: 3,
      isPrivate: true,
      isDefault: false,
      videoIds: ['video-2', 'video-7'],
    },
  ]
  #searchHistory: string[] = ['晴天 现场', '乐队纯享']
  #watchHistory: WatchHistoryItemDto[] = [
    {
      videoId: VIDEO_FIXTURES[0]!.id,
      partId: `${VIDEO_FIXTURES[0]!.id}-part-1`,
      title: VIDEO_FIXTURES[0]!.title,
      authorName: VIDEO_FIXTURES[0]!.creator,
      authorId: VIDEO_FIXTURES[0]!.authorId ?? null,
      coverResourceId: VIDEO_FIXTURES[0]!.coverResourceId,
      durationMs: VIDEO_FIXTURES[0]!.durationMs,
      positionMs: 42_000,
      watchedAt: 1_710_100_000,
    },
  ]
  #miniMode = false
  #mediaKeysActive = false
  #lastSavedFile: { filename: string; content: string } | null = null
  #savedQueue: SavedQueueStateDto = { items: [], currentIndex: -1, playMode: 'order' }
  #watchLater: WatchLaterItemDto[] = [
    {
      ...VIDEO_FIXTURES[0]!,
      partId: `${VIDEO_FIXTURES[0]!.id}-part-1`,
      progressMs: 0,
      progressPercent: 0,
      watched: false,
      addAt: Math.floor(Date.now() / 1000) - 600,
      invalid: false,
    },
    {
      ...VIDEO_FIXTURES[1]!,
      partId: `${VIDEO_FIXTURES[1]!.id}-part-1`,
      progressMs: 85_000,
      progressPercent: 35,
      watched: false,
      addAt: Math.floor(Date.now() / 1000) - 3_600,
      invalid: false,
    },
    {
      ...VIDEO_FIXTURES[2]!,
      partId: `${VIDEO_FIXTURES[2]!.id}-part-1`,
      progressMs: VIDEO_FIXTURES[2]!.durationMs,
      progressPercent: 100,
      watched: true,
      addAt: Math.floor(Date.now() / 1000) - 7_200,
      invalid: false,
    },
    {
      id: 'invalid-wl-1',
      bvid: '',
      aid: 999_101,
      title: '已失效的稍后再看视频',
      creator: '未知 UP 主',
      authorId: null,
      authorAvatar: null,
      durationMs: 0,
      playCount: 0,
      danmakuCount: 0,
      pubdate: 1_700_000_000,
      rcmdReason: null,
      coverResourceId: '',
      tone: 'gray',
      partId: null,
      progressMs: 0,
      progressPercent: 0,
      watched: false,
      addAt: Math.floor(Date.now() / 1000) - 10_800,
      invalid: true,
    },
  ]
  #cloudHistoryPaused = false
  #cloudHistory: CloudHistoryItemDto[] = [
    {
      videoId: VIDEO_FIXTURES[3]!.id,
      aid: VIDEO_FIXTURES[3]!.aid ?? 100_004,
      business: 'archive',
      kid: `archive_${VIDEO_FIXTURES[3]!.aid ?? 100_004}`,
      partId: `${VIDEO_FIXTURES[3]!.id}-part-1`,
      title: VIDEO_FIXTURES[3]!.title,
      authorName: VIDEO_FIXTURES[3]!.creator,
      authorId: VIDEO_FIXTURES[3]!.authorId ?? null,
      coverResourceId: VIDEO_FIXTURES[3]!.coverResourceId,
      durationMs: VIDEO_FIXTURES[3]!.durationMs,
      positionMs: 92_000,
      progressPercent: 37,
      finished: false,
      watchedAt: Math.floor(Date.now() / 1000) - 1_800,
      epId: null,
      seasonId: null,
      roomId: null,
      liveStatus: null,
      badge: null,
      showTitle: null,
    },
    {
      videoId: VIDEO_FIXTURES[4]!.id,
      aid: VIDEO_FIXTURES[4]!.aid ?? 100_005,
      business: 'archive',
      kid: `archive_${VIDEO_FIXTURES[4]!.aid ?? 100_005}`,
      partId: `${VIDEO_FIXTURES[4]!.id}-part-1`,
      title: VIDEO_FIXTURES[4]!.title,
      authorName: VIDEO_FIXTURES[4]!.creator,
      authorId: VIDEO_FIXTURES[4]!.authorId ?? null,
      coverResourceId: VIDEO_FIXTURES[4]!.coverResourceId,
      durationMs: VIDEO_FIXTURES[4]!.durationMs,
      positionMs: VIDEO_FIXTURES[4]!.durationMs,
      progressPercent: 100,
      finished: true,
      watchedAt: Math.floor(Date.now() / 1000) - 3_600,
      epId: null,
      seasonId: null,
      roomId: null,
      liveStatus: null,
      badge: null,
      showTitle: null,
    },
    {
      videoId: 'ep216794',
      aid: 24_439,
      business: 'pgc',
      kid: 'pgc_24439',
      partId: 'ep216794',
      title: '人生一串',
      authorName: '哔哩哔哩纪录片',
      authorId: null,
      coverResourceId: VIDEO_FIXTURES[5]!.coverResourceId,
      durationMs: 1_800_000,
      positionMs: 420_000,
      progressPercent: 23,
      finished: false,
      watchedAt: Math.floor(Date.now() / 1000) - 90_000,
      epId: 216_794,
      seasonId: 24_439,
      roomId: null,
      liveStatus: null,
      badge: '纪录片',
      showTitle: '第 1 集 无肉不欢',
    },
    {
      videoId: 'live_21452505',
      aid: 0,
      business: 'live',
      kid: 'live_21452505',
      partId: null,
      title: '深夜木吉他不插电现场',
      authorName: '音乐现场',
      authorId: '10001',
      coverResourceId: VIDEO_FIXTURES[6]!.coverResourceId,
      durationMs: 0,
      positionMs: 0,
      progressPercent: 0,
      finished: false,
      watchedAt: Math.floor(Date.now() / 1000) - 5 * 86_400,
      epId: null,
      seasonId: null,
      roomId: 21_452_505,
      liveStatus: 1,
      badge: '直播',
      showTitle: null,
    },
  ]

  readonly #localLyrics = new Map<string, StoredLocalLyricsDto>()
  #audioScenes: AudioSceneDto[] = []
  #audioSceneSequence = 0
  readonly #dynamicLikeOverrides = new Map<string, boolean>()
  #blocklist: ContentBlocklistDto = { keywords: [], ups: [] }
  #blocklistSequence = 0
  #messagesUnread: MessagesUnreadDto = { reply: 2, at: 1, like: 3, system: 1, total: 7 }
  #livePlaySources = new Set<string>()
  #livePlaySequence = 0
  #downloadsQuotaBytes = DEFAULT_OFFLINE_QUOTA_BYTES
  #downloads: OfflineDownloadRecordDto[] = [
    {
      id: 'dl-seed-1',
      videoId: VIDEO_FIXTURES[0]!.id,
      bvid: VIDEO_FIXTURES[0]!.bvid,
      aid: VIDEO_FIXTURES[0]!.aid ?? 100_001,
      partId: `${VIDEO_FIXTURES[0]!.id}-part-1`,
      partTitle: '完整现场版',
      title: VIDEO_FIXTURES[0]!.title,
      authorName: VIDEO_FIXTURES[0]!.creator,
      authorId: VIDEO_FIXTURES[0]!.authorId ?? null,
      coverUrl: VIDEO_FIXTURES[0]!.coverResourceId,
      coverResourceId: VIDEO_FIXTURES[0]!.coverResourceId,
      durationMs: VIDEO_FIXTURES[0]!.durationMs,
      mode: 'audio',
      quality: 0,
      qualityLabel: '仅音频',
      audioQuality: 30280,
      status: 'completed',
      downloadedBytes: 6_400_000,
      totalBytes: 6_400_000,
      speedBytesPerSec: 0,
      error: null,
      createdAt: 1_710_000_000_000,
      updatedAt: 1_710_000_010_000,
      completedAt: 1_710_000_010_000,
    },
  ]
  #downloadSequence = 1
  #lastSavedBinaryFile: { filename: string; mimeType: string; bytes: number } | null = null
  #lastReportedHeartbeat: { videoId: string; cid: number; playedTimeSec: number; ended: boolean } | null = null

  constructor(options: MockNativeOptions = {}) {
    this.#snapshot = {
      platform: options.platform ?? 'browser',
      auth: {
        status: 'authenticated',
        user: { id: 'user-1', name: '喵春', avatarResourceId: 'mock-avatar-1' },
      },
      favorites: {
        id: 'root',
        name: '本地收藏',
        videoIds: [],
        children: [
          { id: 'folder-ktv', name: 'KTV 必点', videoIds: ['video-1', 'video-3'], children: [] },
          { id: 'folder-live', name: 'Live 现场', videoIds: ['video-2'], children: [] },
        ],
      },
      favoriteVideos: VIDEO_FIXTURES.slice(0, 3).map((video) => ({
        id: video.id,
        bvid: video.bvid,
        title: video.title,
        creator: video.creator,
        durationMs: video.durationMs,
        coverResourceId: video.coverResourceId,
      })),
      settings: {
        resumePlayback: true,
        followSystem: true,
        themeMode: 'system',
        autoNext: false,
        autoPlayNext: false,
        playMode: 'order',
        danmaku: { ...DEFAULT_DANMAKU_SETTINGS },
        subtitleEnabled: false,
        showSubtitles: false,
        subtitlePreferredLan: 'zh-CN',
        showHomeCategories: false,
        showSearchDiscovery: false,
        showDanmaku: false,
        enableMiniPlayer: true,
        showComments: true,
        showRelated: true,
        showCommentBadges: false,
        showResumePrompt: false,
        showFollowingNav: false,
        showRankingNav: false,
        lastFeedCategory: 'rcmd',
        mobileNavPosition: 'auto',
        preferredVideoQuality: 'auto',
        preferredAudioQuality: 'auto',
        preferredLiveQuality: 0,
        restoreQueueOnLaunch: false,
        showVideoChapters: false,
        showMessagesNav: false,
        showLiveNav: false,
        showDownloadsNav: false,
        syncCloudHistory: true,
        enablePlayerGestures: true,
      },
      player: null,
      revision: '1',
      storage: { mediaCacheBytes: 210_000_000, totalBytes: 210_000_000 },
    }
    if (options.includeCollectedCloudFolders) {
      this.seedCollectedCloudFolder()
    }
  }

  seedCollectedCloudFolder(overrides: Partial<MockCloudFolderState> = {}): void {
    const id = overrides.id ?? 3_900_000_001
    if (this.#cloudFolders.some((f) => f.id === id)) return
    this.#cloudFolders.push({
      id,
      fid: overrides.fid ?? 39_000_000,
      mid: overrides.mid ?? 'user-888',
      title: overrides.title ?? '公开古典音乐收藏',
      intro: overrides.intro ?? '订阅的他人的公开收藏夹',
      coverResourceId: overrides.coverResourceId ?? 'mock-cover-3',
      attr: overrides.attr ?? 0,
      isPrivate: overrides.isPrivate ?? false,
      isDefault: false,
      ownership: 'collected',
      ownerName: overrides.ownerName ?? '古典乐策展人',
      videoIds: overrides.videoIds ?? ['video-1', 'video-2'],
    })
  }

  subscribe(listener: NativeEventListener): () => void {
    this.#listeners.add(listener)
    return () => this.#listeners.delete(listener)
  }

  async request<M extends NativeMethod>(method: M, payload: RequestOf<M>): Promise<ResponseOf<M>> {
    await Promise.resolve()
    const response = await this.#dispatch(method, payload as never)
    return clone(response) as ResponseOf<M>
  }

  async #dispatch<M extends NativeMethod>(method: M, payload: NativeMethodMap[M]['request']): Promise<NativeMethodMap[M]['response']> {
    switch (method) {
      case 'system.handshake':
        return { selectedProtocolVersion: 1, platform: this.#snapshot.platform, capabilities: ['auth', 'search', 'favorites', 'native-media-pipeline', 'plugins', 'settings', 'pgc-playback', 'cloud-favorites-crud', 'player-gestures', 'pgc-search', 'short-link-resolve', 'pgc-follow-list', 'dynamic-comments', 'cloud-history-full', 'live-search', 'live-areas', 'space-relations', 'message-focus', 'space-favorites', 'cloud-favorites-subscribe', 'search-tids', 'weekly-issues', 'live-multi-line', 'live-room-following', 'dynamic-rich-cards', 'dynamic-article-detail', 'comment-terminal-errors', 'pgc-offline-download', 'live-nested-hls-proxy', 'live-multi-format-lines', 'live-quality-pref', 'cloud-favorites-organize', 'watch-later-clear-all', 'cloud-video-progress', 'pgc-follow-status', 'relation-tags'] } as NativeMethodMap[M]['response']
      case 'app.getCoreSnapshot':
        return this.#snapshot as NativeMethodMap[M]['response']
      case 'storage.getUsage':
        return this.#snapshot.storage as NativeMethodMap[M]['response']
      case 'app.getBootstrapSnapshot':
        return this.#snapshot as NativeMethodMap[M]['response']
      case 'auth.startQrLogin':
        this.#snapshot.auth = { status: 'waiting', user: null }
        this.#bump('auth.stateChanged', this.#snapshot.auth)
        return { qrResourceId: 'data:image/svg+xml,%3Csvg xmlns="http://www.w3.org/2000/svg" width="8" height="8"%3E%3Cpath d="M0 0h8v8H0z"/%3E%3C/svg%3E', expiresAtMs: Date.now() + 180_000 } as NativeMethodMap[M]['response']
      case 'auth.pollQrLogin':
        this.#snapshot.auth = { status: 'authenticated', user: { id: 'user-1', name: '喵春', avatarResourceId: 'mock-avatar-1' } }
        this.#bump('auth.stateChanged', this.#snapshot.auth)
        return this.#snapshot.auth as NativeMethodMap[M]['response']
      case 'auth.logout':
        this.#snapshot.auth = { status: 'anonymous', user: null }
        this.#bump('auth.stateChanged', this.#snapshot.auth)
        return this.#snapshot.auth as NativeMethodMap[M]['response']
      case 'search.videos':
        return this.#search(payload as NativeMethodMap['search.videos']['request']) as NativeMethodMap[M]['response']
      case 'search.users':
        return this.#searchUsers(payload as NativeMethodMap['search.users']['request']) as NativeMethodMap[M]['response']
      case 'video.getDetail':
        return this.#videoDetail((payload as NativeMethodMap['video.getDetail']['request']).videoId) as NativeMethodMap[M]['response']
      case 'favorite.createFolder':
        return this.#createFolder(payload as NativeMethodMap['favorite.createFolder']['request']) as NativeMethodMap[M]['response']
      case 'favorite.addVideo':
        return this.#toggleFavorite(payload as NativeMethodMap['favorite.addVideo']['request'], true) as NativeMethodMap[M]['response']
      case 'favorite.removeVideo':
        return this.#toggleFavorite(payload as NativeMethodMap['favorite.removeVideo']['request'], false) as NativeMethodMap[M]['response']
      case 'favorite.renameNode':
        return this.#renameFolder(payload as NativeMethodMap['favorite.renameNode']['request']) as NativeMethodMap[M]['response']
      case 'favorite.deleteNode':
        return this.#deleteFolder((payload as NativeMethodMap['favorite.deleteNode']['request']).nodeId) as NativeMethodMap[M]['response']
      case 'cloudFavorites.folders':
        return this.#cloudFavoritesFolders(payload as NativeMethodMap['cloudFavorites.folders']['request']) as NativeMethodMap[M]['response']
      case 'cloudFavorites.resources':
        return this.#cloudFavoritesResources(payload as NativeMethodMap['cloudFavorites.resources']['request']) as NativeMethodMap[M]['response']
      case 'cloudFavorites.deal':
        return this.#cloudFavoritesDeal(payload as NativeMethodMap['cloudFavorites.deal']['request']) as NativeMethodMap[M]['response']
      case 'cloudFavorites.create':
        return this.#cloudFavoritesCreate(payload as NativeMethodMap['cloudFavorites.create']['request']) as NativeMethodMap[M]['response']
      case 'cloudFavorites.edit':
        return this.#cloudFavoritesEdit(payload as NativeMethodMap['cloudFavorites.edit']['request']) as NativeMethodMap[M]['response']
      case 'cloudFavorites.delete':
        return this.#cloudFavoritesDelete(payload as NativeMethodMap['cloudFavorites.delete']['request']) as NativeMethodMap[M]['response']
      case 'cloudFavorites.subscribe':
      case 'fav.cloud.subscribe':
        return this.#cloudFavoritesSubscribe(payload as NativeMethodMap['cloudFavorites.subscribe']['request']) as NativeMethodMap[M]['response']
      case 'cloudFavorites.unsubscribe':
      case 'fav.cloud.unsubscribe':
        return this.#cloudFavoritesUnsubscribe(payload as NativeMethodMap['cloudFavorites.unsubscribe']['request']) as NativeMethodMap[M]['response']
      case 'cloudFavorites.cleanInvalid':
      case 'fav.cloud.cleanInvalid':
        return this.#cloudFavoritesCleanInvalid(payload as NativeMethodMap['fav.cloud.cleanInvalid']['request']) as NativeMethodMap[M]['response']
      case 'cloudFavorites.moveResources':
      case 'fav.cloud.moveResources':
        return this.#cloudFavoritesMoveResources(payload as NativeMethodMap['fav.cloud.moveResources']['request']) as NativeMethodMap[M]['response']
      case 'cloudFavorites.copyResources':
      case 'fav.cloud.copyResources':
        return this.#cloudFavoritesCopyResources(payload as NativeMethodMap['fav.cloud.copyResources']['request']) as NativeMethodMap[M]['response']
      case 'pgc.follow':
        return this.#pgcFollow(payload as NativeMethodMap['pgc.follow']['request']) as NativeMethodMap[M]['response']
      case 'pgc.followList':
        return this.#pgcFollowList(payload as NativeMethodMap['pgc.followList']['request']) as NativeMethodMap[M]['response']
      case 'pgc.followStatusUpdate':
      case 'pgc.updateFollowStatus':
        return this.#pgcFollowStatusUpdate(payload as NativeMethodMap['pgc.followStatusUpdate']['request']) as NativeMethodMap[M]['response']
      case 'pgc.timeline':
        return this.#pgcTimeline(payload as NativeMethodMap['pgc.timeline']['request']) as NativeMethodMap[M]['response']
      case 'relation.tags':
        return this.#relationTagsList() as NativeMethodMap[M]['response']
      case 'relation.tagMembers':
        return this.#relationTagMembers(payload as NativeMethodMap['relation.tagMembers']['request']) as NativeMethodMap[M]['response']
      case 'relation.userTags':
        return this.#relationUserTagsQuery(payload as NativeMethodMap['relation.userTags']['request']) as NativeMethodMap[M]['response']
      case 'relation.setUserTags':
        return this.#relationSetUserTags(payload as NativeMethodMap['relation.setUserTags']['request']) as NativeMethodMap[M]['response']
      case 'relation.createTag':
        return this.#relationCreateTag(payload as NativeMethodMap['relation.createTag']['request']) as NativeMethodMap[M]['response']
      case 'relation.renameTag':
        return this.#relationRenameTag(payload as NativeMethodMap['relation.renameTag']['request']) as NativeMethodMap[M]['response']
      case 'relation.deleteTag':
        return this.#relationDeleteTag(payload as NativeMethodMap['relation.deleteTag']['request']) as NativeMethodMap[M]['response']
      case 'search.pgc':
        return this.#searchPgc(payload as NativeMethodMap['search.pgc']['request']) as NativeMethodMap[M]['response']
      case 'search.live':
        return this.#searchLive(payload as NativeMethodMap['search.live']['request']) as NativeMethodMap[M]['response']
      case 'link.resolveShort':
        return this.#resolveShortLink(payload as NativeMethodMap['link.resolveShort']['request']) as NativeMethodMap[M]['response']
      case 'media.resolve':
        return this.#mediaResolve(payload as NativeMethodMap['media.resolve']['request']) as NativeMethodMap[M]['response']
      case 'settings.update':
        return this.#updateSettings(payload as SettingsPatchDto) as NativeMethodMap[M]['response']
      case 'window.miniMode': {
        const input = payload as NativeMethodMap['window.miniMode']['request']
        this.#miniMode = Boolean(input?.enabled)
        return { enabled: this.#miniMode, supported: true } as NativeMethodMap[M]['response']
      }
      case 'queue.getSaved':
        return clone(this.#savedQueue) as NativeMethodMap[M]['response']
      case 'queue.save':
        return this.#queueSave(payload as NativeMethodMap['queue.save']['request']) as NativeMethodMap[M]['response']
      case 'queue.clearSaved': {
        const hadItems = this.#savedQueue.items.length > 0
        this.#savedQueue = { items: [], currentIndex: -1, playMode: 'order' }
        return { cleared: hadItems } as NativeMethodMap[M]['response']
      }
      case 'library.exportJson':
        return this.#libraryExportJson() as NativeMethodMap[M]['response']
      case 'library.exportM3u8':
        return this.#libraryExportM3u8(payload as NativeMethodMap['library.exportM3u8']['request']) as NativeMethodMap[M]['response']
      case 'library.importJson':
        return this.#libraryImportJson(payload as NativeMethodMap['library.importJson']['request']) as NativeMethodMap[M]['response']
      case 'system.saveTextFile':
        return this.#systemSaveTextFile(payload as NativeMethodMap['system.saveTextFile']['request']) as NativeMethodMap[M]['response']
      case 'system.saveBinaryFile':
        return this.#systemSaveBinaryFile(payload as NativeMethodMap['system.saveBinaryFile']['request']) as NativeMethodMap[M]['response']
      case 'system.openTextFile':
        return this.#systemOpenTextFile(payload as NativeMethodMap['system.openTextFile']['request']) as NativeMethodMap[M]['response']
      case 'window.mediaKeysActive': {
        const input = payload as NativeMethodMap['window.mediaKeysActive']['request']
        this.#mediaKeysActive = Boolean(input?.active)
        return {
          active: this.#mediaKeysActive,
          registered: this.#mediaKeysActive
            ? ['MediaPlayPause', 'MediaNextTrack', 'MediaPreviousTrack', 'MediaStop']
            : [],
        } as NativeMethodMap[M]['response']
      }
      case 'cache.clear':
        this.#snapshot.storage.mediaCacheBytes = 0
        this.#snapshot.storage.totalBytes = 0
        this.#bump('cache.statsChanged', { usedBytes: 0 })
        return { clearedBytes: 210_000_000 } as NativeMethodMap[M]['response']
      case 'feed.recommended':
        return this.#feedRecommended(payload as NativeMethodMap['feed.recommended']['request']) as NativeMethodMap[M]['response']
      case 'feed.ranking':
        return this.#feedRanking(payload as NativeMethodMap['feed.ranking']['request']) as NativeMethodMap[M]['response']
      case 'feed.weeklyIssues':
        return this.#feedWeeklyIssues() as NativeMethodMap[M]['response']
      case 'video.related':
        return this.#videoRelated(payload as NativeMethodMap['video.related']['request']) as NativeMethodMap[M]['response']
      case 'video.interact':
        return this.#videoInteract(payload as NativeMethodMap['video.interact']['request']) as NativeMethodMap[M]['response']
      case 'comments.list':
        return this.#commentsList(payload as NativeMethodMap['comments.list']['request']) as NativeMethodMap[M]['response']
      case 'comments.replies':
        return this.#commentsReplies(payload as NativeMethodMap['comments.replies']['request']) as NativeMethodMap[M]['response']
      case 'comments.post':
        return this.#commentsPost(payload as NativeMethodMap['comments.post']['request']) as NativeMethodMap[M]['response']
      case 'comments.like':
        return this.#commentsLike(payload as NativeMethodMap['comments.like']['request']) as NativeMethodMap[M]['response']
      case 'comments.delete':
        return this.#commentsDelete(payload as NativeMethodMap['comments.delete']['request']) as NativeMethodMap[M]['response']
      case 'comments.emotePanel':
        return this.#commentsEmotePanel(payload as NativeMethodMap['comments.emotePanel']['request']) as NativeMethodMap[M]['response']
      case 'following.feed':
        return this.#followingFeed(payload as NativeMethodMap['following.feed']['request']) as NativeMethodMap[M]['response']
      case 'following.portal':
        return this.#followingPortal() as NativeMethodMap[M]['response']
      case 'dynamic.like':
        return this.#dynamicLike(payload as NativeMethodMap['dynamic.like']['request']) as NativeMethodMap[M]['response']
      case 'dynamic.detail':
        return this.#dynamicDetail(payload as NativeMethodMap['dynamic.detail']['request']) as NativeMethodMap[M]['response']
      case 'watchLater.list':
        return this.#watchLaterList() as NativeMethodMap[M]['response']
      case 'watchLater.add':
        return this.#watchLaterAdd(payload as NativeMethodMap['watchLater.add']['request']) as NativeMethodMap[M]['response']
      case 'watchLater.remove':
        return this.#watchLaterRemove(payload as NativeMethodMap['watchLater.remove']['request']) as NativeMethodMap[M]['response']
      case 'watchLater.clearViewed':
        return this.#watchLaterClearViewed() as NativeMethodMap[M]['response']
      case 'watchLater.clearAll':
      case 'toview.clearAll':
        return this.#watchLaterClearAll() as NativeMethodMap[M]['response']
      case 'space.profile':
        return this.#spaceProfile(payload as NativeMethodMap['space.profile']['request']) as NativeMethodMap[M]['response']
      case 'space.videos':
        return this.#spaceVideos(payload as NativeMethodMap['space.videos']['request']) as NativeMethodMap[M]['response']
      case 'space.collections':
        return this.#spaceCollections(payload as NativeMethodMap['space.collections']['request']) as NativeMethodMap[M]['response']
      case 'space.collectionArchives':
        return this.#spaceCollectionArchives(payload as NativeMethodMap['space.collectionArchives']['request']) as NativeMethodMap[M]['response']
      case 'space.dynamics':
        return this.#spaceDynamics(payload as NativeMethodMap['space.dynamics']['request']) as NativeMethodMap[M]['response']
      case 'space.followings':
        return this.#spaceFollowings(payload as NativeMethodMap['space.followings']['request']) as NativeMethodMap[M]['response']
      case 'space.followers':
        return this.#spaceFollowers(payload as NativeMethodMap['space.followers']['request']) as NativeMethodMap[M]['response']
      case 'space.favorites':
        return this.#spaceFavorites(payload as NativeMethodMap['space.favorites']['request']) as NativeMethodMap[M]['response']
      case 'space.coinedVideos':
        return this.#spaceVideoCollection(payload as NativeMethodMap['space.coinedVideos']['request'], 'coined') as NativeMethodMap[M]['response']
      case 'space.likedVideos':
        return this.#spaceVideoCollection(payload as NativeMethodMap['space.likedVideos']['request'], 'liked') as NativeMethodMap[M]['response']
      case 'messages.unread':
        return this.#messagesUnreadQuery() as NativeMethodMap[M]['response']
      case 'messages.reply':
        return this.#messagesPage('reply', payload as NativeMethodMap['messages.reply']['request']) as NativeMethodMap[M]['response']
      case 'messages.at':
        return this.#messagesPage('at', payload as NativeMethodMap['messages.at']['request']) as NativeMethodMap[M]['response']
      case 'messages.like':
        return this.#messagesPage('like', payload as NativeMethodMap['messages.like']['request']) as NativeMethodMap[M]['response']
      case 'messages.system':
        return this.#messagesPage('system', payload as NativeMethodMap['messages.system']['request']) as NativeMethodMap[M]['response']
      case 'blocklist.get':
        return clone(this.#blocklist) as NativeMethodMap[M]['response']
      case 'blocklist.addKeyword':
        return this.#blocklistAddKeyword(payload as NativeMethodMap['blocklist.addKeyword']['request']) as NativeMethodMap[M]['response']
      case 'blocklist.removeKeyword':
        return this.#blocklistRemoveKeyword(payload as NativeMethodMap['blocklist.removeKeyword']['request']) as NativeMethodMap[M]['response']
      case 'blocklist.addUp':
        return this.#blocklistAddUp(payload as NativeMethodMap['blocklist.addUp']['request']) as NativeMethodMap[M]['response']
      case 'blocklist.removeUp':
        return this.#blocklistRemoveUp(payload as NativeMethodMap['blocklist.removeUp']['request']) as NativeMethodMap[M]['response']
      case 'danmaku.list':
        return this.#danmakuList(payload as NativeMethodMap['danmaku.list']['request']) as NativeMethodMap[M]['response']
      case 'danmaku.send':
        return this.#danmakuSend(payload as NativeMethodMap['danmaku.send']['request']) as NativeMethodMap[M]['response']
      case 'video.chapters':
        return this.#videoChapters(payload as NativeMethodMap['video.chapters']['request']) as NativeMethodMap[M]['response']
      case 'video.cloudProgress':
        return this.#videoCloudProgress(payload as NativeMethodMap['video.cloudProgress']['request']) as NativeMethodMap[M]['response']
      case 'video.aiSummary':
        return this.#videoAiSummary(payload as NativeMethodMap['video.aiSummary']['request']) as NativeMethodMap[M]['response']
      case 'video.videoshot':
        return this.#videoVideoshot(payload as NativeMethodMap['video.videoshot']['request']) as NativeMethodMap[M]['response']
      case 'video.tags':
        return this.#videoTags(payload as NativeMethodMap['video.tags']['request']) as NativeMethodMap[M]['response']
      case 'subtitles.list':
        return this.#subtitlesList(payload as NativeMethodMap['subtitles.list']['request']) as NativeMethodMap[M]['response']
      case 'subtitles.fetch':
        return this.#subtitlesFetch(payload as NativeMethodMap['subtitles.fetch']['request']) as NativeMethodMap[M]['response']
      case 'subtitles.local.get':
        return this.#subtitlesLocalGet(payload as NativeMethodMap['subtitles.local.get']['request']) as NativeMethodMap[M]['response']
      case 'subtitles.local.save':
        return this.#subtitlesLocalSave(payload as NativeMethodMap['subtitles.local.save']['request']) as NativeMethodMap[M]['response']
      case 'subtitles.local.remove':
        return this.#subtitlesLocalRemove(payload as NativeMethodMap['subtitles.local.remove']['request']) as NativeMethodMap[M]['response']
      case 'audioScenes.list':
        return { items: clone(this.#audioScenes) } as NativeMethodMap[M]['response']
      case 'audioScenes.save':
        return this.#audioScenesSave(payload as NativeMethodMap['audioScenes.save']['request']) as NativeMethodMap[M]['response']
      case 'audioScenes.remove':
        return this.#audioScenesRemove(payload as NativeMethodMap['audioScenes.remove']['request']) as NativeMethodMap[M]['response']
      case 'diagnostics.summary':
        return this.#diagnosticsSummary() as NativeMethodMap[M]['response']
      case 'bookmarks.list':
        return this.#bookmarksList(payload as NativeMethodMap['bookmarks.list']['request']) as NativeMethodMap[M]['response']
      case 'bookmarks.save':
        return this.#bookmarksSave(payload as NativeMethodMap['bookmarks.save']['request']) as NativeMethodMap[M]['response']
      case 'bookmarks.remove':
        return this.#bookmarksRemove(payload as NativeMethodMap['bookmarks.remove']['request']) as NativeMethodMap[M]['response']
      case 'search.hot':
        return { items: HOT_SEARCH_FIXTURES } as NativeMethodMap[M]['response']
      case 'search.suggest':
        return this.#searchSuggest(payload as NativeMethodMap['search.suggest']['request']) as NativeMethodMap[M]['response']
      case 'search.history.list':
        return { items: [...this.#searchHistory] } as NativeMethodMap[M]['response']
      case 'search.history.add':
        return this.#searchHistoryAdd(payload as NativeMethodMap['search.history.add']['request']) as NativeMethodMap[M]['response']
      case 'search.history.remove':
        return this.#searchHistoryRemove(payload as NativeMethodMap['search.history.remove']['request']) as NativeMethodMap[M]['response']
      case 'search.history.clear':
        this.#searchHistory = []
        return { items: [] } as NativeMethodMap[M]['response']
      case 'history.list':
        return { items: [...this.#watchHistory] } as NativeMethodMap[M]['response']
      case 'history.upsert':
        return this.#historyUpsert(payload as NativeMethodMap['history.upsert']['request']) as NativeMethodMap[M]['response']
      case 'history.remove':
        return this.#historyRemove(payload as NativeMethodMap['history.remove']['request']) as NativeMethodMap[M]['response']
      case 'history.clear':
        this.#watchHistory = []
        return { items: [] } as NativeMethodMap[M]['response']
      case 'history.cloudList':
        return this.#historyCloudList(payload as NativeMethodMap['history.cloudList']['request']) as NativeMethodMap[M]['response']
      case 'history.cloudSearch':
        return this.#historyCloudSearch(payload as NativeMethodMap['history.cloudSearch']['request']) as NativeMethodMap[M]['response']
      case 'history.cloudRemove':
        return this.#historyCloudRemove(payload as NativeMethodMap['history.cloudRemove']['request']) as NativeMethodMap[M]['response']
      case 'history.cloudClear':
        return this.#historyCloudClear() as NativeMethodMap[M]['response']
      case 'history.cloudShadowGet':
        return this.#historyCloudShadowGet() as NativeMethodMap[M]['response']
      case 'history.cloudShadowSet':
        return this.#historyCloudShadowSet(payload as NativeMethodMap['history.cloudShadowSet']['request']) as NativeMethodMap[M]['response']
      case 'history.reportProgress':
        return this.#historyReportProgress(payload as NativeMethodMap['history.reportProgress']['request']) as NativeMethodMap[M]['response']
      case 'live.areas':
        return this.#liveAreas() as NativeMethodMap[M]['response']
      case 'live.popular':
        return this.#livePopular(payload as NativeMethodMap['live.popular']['request']) as NativeMethodMap[M]['response']
      case 'live.followed':
        return this.#liveFollowed(payload as NativeMethodMap['live.followed']['request']) as NativeMethodMap[M]['response']
      case 'live.roomDetail':
        return this.#liveRoomDetail(payload as NativeMethodMap['live.roomDetail']['request']) as NativeMethodMap[M]['response']
      case 'live.playInfo':
        return this.#livePlayInfo(payload as NativeMethodMap['live.playInfo']['request']) as NativeMethodMap[M]['response']
      case 'live.releasePlay':
        return this.#liveReleasePlay(payload as NativeMethodMap['live.releasePlay']['request']) as NativeMethodMap[M]['response']
      case 'live.danmuInfo':
        return this.#liveDanmuInfo(payload as NativeMethodMap['live.danmuInfo']['request']) as NativeMethodMap[M]['response']
      case 'live.sendDanmaku':
        return this.#liveSendDanmaku(payload as NativeMethodMap['live.sendDanmaku']['request']) as NativeMethodMap[M]['response']
      case 'downloads.list':
        return this.#downloadsSnapshot() as NativeMethodMap[M]['response']
      case 'downloads.start':
        return this.#downloadsStart(payload as NativeMethodMap['downloads.start']['request']) as NativeMethodMap[M]['response']
      case 'downloads.pause':
        return this.#downloadsMutateStatus((payload as NativeMethodMap['downloads.pause']['request']).id, 'paused') as NativeMethodMap[M]['response']
      case 'downloads.resume':
        return this.#downloadsMutateStatus((payload as NativeMethodMap['downloads.resume']['request']).id, 'downloading') as NativeMethodMap[M]['response']
      case 'downloads.cancel':
        return this.#downloadsRemove((payload as NativeMethodMap['downloads.cancel']['request']).id) as NativeMethodMap[M]['response']
      case 'downloads.remove':
        return this.#downloadsRemove((payload as NativeMethodMap['downloads.remove']['request']).id) as NativeMethodMap[M]['response']
      case 'downloads.clearAll':
        return this.#downloadsClearAll() as NativeMethodMap[M]['response']
      case 'downloads.setQuota':
        return this.#downloadsSetQuota((payload as NativeMethodMap['downloads.setQuota']['request']).quotaBytes) as NativeMethodMap[M]['response']
      default:
        throw hybridError('METHOD_NOT_FOUND', 'validation', false)
    }
  }

  #updateSettings(patch: SettingsPatchDto): NativeMethodMap['settings.update']['response'] {
    const next = { ...this.#snapshot.settings }
    if (typeof patch.resumePlayback === 'boolean') next.resumePlayback = patch.resumePlayback
    if (typeof patch.followSystem === 'boolean') next.followSystem = patch.followSystem
    if (patch.themeMode !== undefined && patch.themeMode !== null) {
      next.themeMode = patch.themeMode
      next.followSystem = patch.themeMode === 'system'
    } else if (typeof patch.followSystem === 'boolean') {
      next.themeMode = patch.followSystem ? 'system' : 'light'
    }
    if (typeof patch.autoPlayNext === 'boolean') {
      next.autoPlayNext = patch.autoPlayNext
      next.autoNext = patch.autoPlayNext
    } else if (patch.autoPlayNext === null) {
      next.autoPlayNext = false
      next.autoNext = false
    } else if (typeof patch.autoNext === 'boolean') {
      next.autoNext = patch.autoNext
      next.autoPlayNext = patch.autoNext
    } else if (patch.autoNext === null) {
      next.autoNext = false
      next.autoPlayNext = false
    }
    if (patch.playMode !== undefined && patch.playMode !== null) next.playMode = patch.playMode
    if (patch.danmaku !== undefined && patch.danmaku !== null) {
      next.danmaku = {
        ...DEFAULT_DANMAKU_SETTINGS,
        ...clone(patch.danmaku),
        preventOverlap:
          typeof patch.danmaku.preventOverlap === 'boolean'
            ? patch.danmaku.preventOverlap
            : (next.danmaku?.preventOverlap ?? DEFAULT_DANMAKU_SETTINGS.preventOverlap),
      }
    }
    if (typeof patch.showSubtitles === 'boolean') {
      next.showSubtitles = patch.showSubtitles
      next.subtitleEnabled = patch.showSubtitles
    } else if (patch.showSubtitles === null) {
      next.showSubtitles = false
      next.subtitleEnabled = false
    } else if (typeof patch.subtitleEnabled === 'boolean') {
      next.subtitleEnabled = patch.subtitleEnabled
      next.showSubtitles = patch.subtitleEnabled
    } else if (patch.subtitleEnabled === null) {
      next.subtitleEnabled = false
      next.showSubtitles = false
    }
    if (typeof patch.subtitlePreferredLan === 'string' && patch.subtitlePreferredLan.trim()) next.subtitlePreferredLan = patch.subtitlePreferredLan.trim()
    if (typeof patch.showHomeCategories === 'boolean') next.showHomeCategories = patch.showHomeCategories
    else if (patch.showHomeCategories === null) next.showHomeCategories = false
    if (typeof patch.showSearchDiscovery === 'boolean') next.showSearchDiscovery = patch.showSearchDiscovery
    else if (patch.showSearchDiscovery === null) next.showSearchDiscovery = false
    if (typeof patch.showDanmaku === 'boolean') {
      next.showDanmaku = patch.showDanmaku
      if (!patch.showDanmaku && next.danmaku) next.danmaku = { ...next.danmaku, enabled: false }
      else if (patch.showDanmaku && patch.danmaku === undefined && next.danmaku) next.danmaku = { ...next.danmaku, enabled: true }
    } else if (patch.showDanmaku === null) {
      next.showDanmaku = false
      if (next.danmaku) next.danmaku = { ...next.danmaku, enabled: false }
    }
    if (typeof patch.enableMiniPlayer === 'boolean') next.enableMiniPlayer = patch.enableMiniPlayer
    else if (patch.enableMiniPlayer === null) next.enableMiniPlayer = true
    if (typeof patch.showComments === 'boolean') next.showComments = patch.showComments
    else if (patch.showComments === null) next.showComments = true
    if (typeof patch.showRelated === 'boolean') next.showRelated = patch.showRelated
    else if (patch.showRelated === null) next.showRelated = true
    if (typeof patch.showCommentBadges === 'boolean') next.showCommentBadges = patch.showCommentBadges
    else if (patch.showCommentBadges === null) next.showCommentBadges = false
    if (typeof patch.showResumePrompt === 'boolean') next.showResumePrompt = patch.showResumePrompt
    else if (patch.showResumePrompt === null) next.showResumePrompt = false
    if (typeof patch.showFollowingNav === 'boolean') next.showFollowingNav = patch.showFollowingNav
    else if (patch.showFollowingNav === null) next.showFollowingNav = false
    if (typeof patch.showRankingNav === 'boolean') next.showRankingNav = patch.showRankingNav
    else if (patch.showRankingNav === null) next.showRankingNav = false
    if (
      patch.lastFeedCategory === 'rcmd'
      || patch.lastFeedCategory === 'popular'
      || patch.lastFeedCategory === 'rank_anime'
      || patch.lastFeedCategory === 'rank_game'
      || patch.lastFeedCategory === 'rank_knowledge'
      || patch.lastFeedCategory === 'rank_tech'
      || patch.lastFeedCategory === 'music'
      || patch.lastFeedCategory === 'rank_life'
      || patch.lastFeedCategory === 'weekly'
      || patch.lastFeedCategory === 'rank_music'
      || patch.lastFeedCategory === 'rank_cover'
      || patch.lastFeedCategory === 'cover'
      || patch.lastFeedCategory === 'performance'
      || patch.lastFeedCategory === 'live'
    ) {
      next.lastFeedCategory = patch.lastFeedCategory
    } else if (patch.lastFeedCategory === null) {
      next.lastFeedCategory = 'rcmd'
    }
    if (
      patch.mobileNavPosition === 'auto'
      || patch.mobileNavPosition === 'bottom'
      || patch.mobileNavPosition === 'top'
    ) {
      next.mobileNavPosition = patch.mobileNavPosition
    } else if (patch.mobileNavPosition === null) {
      next.mobileNavPosition = 'auto'
    }
    if (
      patch.preferredVideoQuality === 'auto'
      || patch.preferredVideoQuality === '2160p'
      || patch.preferredVideoQuality === '1080p60'
      || patch.preferredVideoQuality === '1080p'
      || patch.preferredVideoQuality === '720p'
      || patch.preferredVideoQuality === '480p'
    ) {
      next.preferredVideoQuality = patch.preferredVideoQuality
    } else if (patch.preferredVideoQuality === null) {
      next.preferredVideoQuality = 'auto'
    }
    if (
      patch.preferredAudioQuality === 'auto'
      || patch.preferredAudioQuality === 'flac'
      || patch.preferredAudioQuality === 'high'
      || patch.preferredAudioQuality === 'standard'
    ) {
      next.preferredAudioQuality = patch.preferredAudioQuality
    } else if (patch.preferredAudioQuality === null) {
      next.preferredAudioQuality = 'auto'
    }
    if (
      typeof patch.preferredLiveQuality === 'number'
      && [0, 80, 150, 250, 400, 10_000, 20_000, 25_000, 30_000].includes(patch.preferredLiveQuality)
    ) {
      next.preferredLiveQuality = patch.preferredLiveQuality
    } else if (patch.preferredLiveQuality === null) {
      next.preferredLiveQuality = 0
    }
    if (typeof patch.restoreQueueOnLaunch === 'boolean') {
      next.restoreQueueOnLaunch = patch.restoreQueueOnLaunch
      if (!patch.restoreQueueOnLaunch) {
        this.#savedQueue = { items: [], currentIndex: -1, playMode: 'order' }
      }
    } else if (patch.restoreQueueOnLaunch === null) {
      next.restoreQueueOnLaunch = false
      this.#savedQueue = { items: [], currentIndex: -1, playMode: 'order' }
    }
    if (typeof patch.showVideoChapters === 'boolean') {
      next.showVideoChapters = patch.showVideoChapters
    } else if (patch.showVideoChapters === null) {
      next.showVideoChapters = false
    }
    if (typeof patch.showMessagesNav === 'boolean') {
      next.showMessagesNav = patch.showMessagesNav
    } else if (patch.showMessagesNav === null) {
      next.showMessagesNav = false
    }
    if (typeof patch.showLiveNav === 'boolean') {
      next.showLiveNav = patch.showLiveNav
    } else if (patch.showLiveNav === null) {
      next.showLiveNav = false
    }
    if (typeof patch.showDownloadsNav === 'boolean') {
      next.showDownloadsNav = patch.showDownloadsNav
    } else if (patch.showDownloadsNav === null) {
      next.showDownloadsNav = false
    }
    if (typeof patch.syncCloudHistory === 'boolean') {
      next.syncCloudHistory = patch.syncCloudHistory
    } else if (patch.syncCloudHistory === null) {
      next.syncCloudHistory = true
    }
    if (typeof patch.enablePlayerGestures === 'boolean') {
      next.enablePlayerGestures = patch.enablePlayerGestures
    } else if (patch.enablePlayerGestures === null) {
      next.enablePlayerGestures = true
    }
    this.#snapshot.settings = next
    this.#bump('settings.changed', this.#snapshot.settings)
    return this.#snapshot.settings
  }

  #search(payload: NativeMethodMap['search.videos']['request']): NativeMethodMap['search.videos']['response'] {
    const query = payload.query.trim()
    if (!query) throw hybridError('QUERY_REQUIRED', 'validation', false)
    if (query.toLowerCase() === 'error') throw hybridError('SOURCE_TEMPORARY', 'source', true)
    if (query.toLowerCase() === 'empty') return { items: [], nextCursor: '', total: 0 }

    const duration = payload.duration ?? 0
    let list: VideoSummaryDto[]
    if (duration === 1) {
      list = VIDEO_FIXTURES.slice(0, 8)
    } else if (duration === 2) {
      list = VIDEO_FIXTURES.slice(0, 4).map((item, idx) => ({ ...item, durationMs: 780_000 + idx * 180_000 }))
    } else if (duration === 3) {
      list = VIDEO_FIXTURES.slice(4, 7).map((item, idx) => ({ ...item, durationMs: 2_100_000 + idx * 360_000 }))
    } else if (duration === 4) {
      list = VIDEO_FIXTURES.slice(8, 10).map((item, idx) => ({ ...item, durationMs: 4_500_000 + idx * 900_000 }))
    } else {
      list = [...VIDEO_FIXTURES]
    }

    const tid = Number(payload.tid ?? 0) || 0
    if (tid > 0) {
      const mod = tid % 3
      const scoped = list.filter((_, idx) => idx % 2 === (mod === 0 ? 0 : 1))
      if (scoped.length > 0) {
        list = scoped
      }
    }

    const pubtimeRange = payload.pubtimeRange ?? 'all'
    if (pubtimeRange === '1d') {
      list = list.slice(0, Math.min(2, list.length))
    } else if (pubtimeRange === '7d') {
      list = list.slice(0, Math.min(4, list.length))
    } else if (pubtimeRange === '180d') {
      list = list.slice(0, Math.min(6, list.length))
    }

    const order = payload.order ?? 'totalrank'
    if (order === 'click') {
      list = [...list].sort((a, b) => b.playCount - a.playCount)
    } else if (order === 'pubdate') {
      list = [...list].sort((a, b) => (b.pubdate ?? 0) - (a.pubdate ?? 0))
    } else if (order === 'dm') {
      list = [...list].sort((a, b) => (b.danmakuCount ?? 0) - (a.danmakuCount ?? 0))
    } else if (order === 'stow') {
      list = [...list].sort((a, b) => ((b.danmakuCount ?? 0) * 3 + b.playCount) - ((a.danmakuCount ?? 0) * 3 + a.playCount))
    }

    const parsed = payload.cursor && payload.cursor.startsWith('page-')
      ? Math.max(1, Number.parseInt(payload.cursor.slice(5), 10) || 1)
      : 1
    const pageIndex = parsed - 1
    const start = pageIndex * 6
    const items = list.slice(start, start + 6)
    const hasMore = start + items.length < list.length
    return { items, nextCursor: hasMore ? `page-${parsed + 1}` : '', total: list.length }
  }

  #searchUsers(payload: NativeMethodMap['search.users']['request']): NativeMethodMap['search.users']['response'] {
    const query = payload.query.trim()
    if (!query) throw hybridError('QUERY_REQUIRED', 'validation', false)
    if (query.toLowerCase() === 'error') throw hybridError('SOURCE_TEMPORARY', 'source', true)
    if (query.toLowerCase() === 'empty' || query.includes('不存在')) {
      return { items: [], page: 1, total: 0, nextCursor: '', hasMore: false }
    }

    const pool: SearchUserItemDto[] = [
      ...CREATORS.map((c) => ({
        mid: c.mid,
        name: c.name,
        avatarResourceId: c.avatar,
        sign: c.sign,
        fans: c.fans + (this.#followingMids.has(c.mid) ? 1 : 0),
        videos: c.videos,
        level: c.level,
        officialDesc: c.officialDesc,
        isLive: c.isLive,
        isFollowing: this.#followingMids.has(c.mid),
      })),
      ...EXTRA_SEARCH_USERS.map((u) => ({
        mid: u.mid,
        name: u.name,
        avatarResourceId: u.avatar,
        sign: u.sign,
        fans: u.fans + (this.#followingMids.has(u.mid) ? 1 : 0),
        videos: u.videos,
        level: u.level,
        officialDesc: u.officialDesc,
        isLive: u.isLive,
        isFollowing: this.#followingMids.has(u.mid),
      })),
    ]

    pool.push({
      mid: '10099',
      name: '普通乐迷小舟',
      avatarResourceId: 'mock-avatar-3',
      sign: '日常音乐打卡',
      fans: 12,
      videos: 0,
      level: 4,
      officialDesc: null,
      isLive: false,
      isFollowing: this.#followingMids.has('10099'),
    })
    const lower = query.toLowerCase()
    const matched = pool.filter((u) => u.name.toLowerCase().includes(lower) || u.sign.toLowerCase().includes(lower))
    let list = matched.length > 0 ? [...matched] : [...pool]
    const userType = payload.userType ?? 0
    if (userType === 1) {
      list = list.filter((u) => u.videos > 0)
    } else if (userType === 2) {
      list = list.filter((u) => u.videos === 0)
    } else if (userType === 3) {
      list = list.filter((u) => Boolean(u.officialDesc && u.officialDesc.trim().length > 0))
    }
    if (payload.order === 'fans') {
      list = [...list].sort((a, b) => b.fans - a.fans)
    } else if (payload.order === 'level') {
      list = [...list].sort((a, b) => b.level - a.level || b.fans - a.fans)
    }

    const cursorPage = payload.cursor && payload.cursor.startsWith('page-')
      ? Math.max(1, Number.parseInt(payload.cursor.slice(5), 10) || 1)
      : undefined
    const page = Math.max(1, payload.page ?? cursorPage ?? 1)
    const pageSize = 6
    const start = (page - 1) * pageSize
    const items = list.slice(start, start + pageSize)
    const hasMore = start + items.length < list.length
    return {
      items,
      page,
      total: list.length,
      nextCursor: hasMore ? `page-${page + 1}` : '',
      hasMore,
    }
  }

  #findVideo(videoId: string): VideoSummaryDto | undefined {
    const trimmed = videoId.trim()
    const pool = [...VIDEO_FIXTURES, ...EXTRA_CLOUD_VIDEO_FIXTURES]
    const direct = pool.find((item) => item.id === trimmed || item.bvid === trimmed)
    if (direct) return direct
    const avMatch = /^av([1-9]\d*)$/i.exec(trimmed)
    if (avMatch) {
      const aid = Number(avMatch[1])
      const byAid = pool.find((item) => item.aid === aid)
      if (byAid) return byAid
      if (aid === 170001) return VIDEO_FIXTURES[0]
    }
    return undefined
  }

  #findVideoByAidOrId(payload: { videoId?: string; aid?: number }): VideoSummaryDto | undefined {
    if (payload.videoId) {
      const byId = this.#findVideo(payload.videoId)
      if (byId) return byId
    }
    if (typeof payload.aid === 'number' && payload.aid > 0) {
      return [...VIDEO_FIXTURES, ...EXTRA_CLOUD_VIDEO_FIXTURES].find((item) => item.aid === payload.aid)
    }
    return undefined
  }

  #getOrCreateStats(video: VideoSummaryDto): VideoStatsDto {
    let stats = this.#stats.get(video.id)
    if (!stats) {
      stats = {
        view: video.playCount,
        like: Math.round(video.playCount * 0.06),
        coin: Math.round(video.playCount * 0.02),
        favorite: Math.round(video.playCount * 0.03),
        reply: 240,
        danmaku: video.danmakuCount ?? 1200,
        share: 380,
      }
      this.#stats.set(video.id, stats)
    }
    return stats
  }

  #getOrCreateRelation(video: VideoSummaryDto): VideoRelationDto {
    let rel = this.#relations.get(video.id)
    if (!rel) {
      const favorited = this.#cloudFolders.some((folder) => folder.videoIds.includes(video.id))
      rel = { liked: false, coined: 0, favorited, following: video.authorId ? this.#followingMids.has(video.authorId) : false }
      this.#relations.set(video.id, rel)
    } else if (video.authorId) {
      rel.following = this.#followingMids.has(video.authorId)
    }
    return rel
  }

  #pgcDetail(videoId: string): VideoDetailDto | null {
    const lower = videoId.trim().toLowerCase()
    if (lower === 'ep216794' || lower === 'ep216795' || lower === 'ss24439' || videoId === 'BV16s411j727') {
      const epId = lower === 'ep216795' ? 216795 : 216794
      const cid = epId === 216795 ? '44308002' : '44308001'
      const epTitle = epId === 216795 ? '第2集 暗黑料理' : '第1集 无肉不欢'
      const following = this.#pgcFollowing.has(24439)
      const preservedId = videoId === 'BV16s411j727' ? 'BV16s411j727' : `ep${epId}`
      return {
        id: preservedId,
        bvid: preservedId,
        aid: 25241484,
        title: `《人生一串》${epTitle}`,
        creator: '哔哩哔哩纪录片',
        authorId: '7584632',
        authorAvatar: 'mock-avatar-1',
        durationMs: 1_869_000,
        playCount: 142_000_000,
        danmakuCount: 580_000,
        pubdate: 1_529_492_400,
        coverResourceId: 'mock-cover-1',
        tone: 'amber',
        description: '市井烟火气，最抚凡人心。',
        parts: [{ id: cid, title: epTitle, durationMs: 1_869_000 }],
        stats: { view: 142_000_000, like: 2_300_000, coin: 850_000, favorite: 4_100_000, reply: 98_000, danmaku: 580_000, share: 310_000 },
        relation: { liked: false, coined: 0, favorited: false, following },
        season: {
          seasonId: 24439,
          title: '人生一串',
          coverResourceId: 'mock-cover-1',
          epCount: 3,
          sections: [
            {
              sectionId: 0,
              title: '正片',
              episodes: [
                { epId: 216794, aid: 25241484, videoId: 'BV16s411j727', partId: '44308001', title: '第1集 无肉不欢', durationMs: 1_869_000, coverResourceId: 'mock-cover-1', badge: null, isPgc: true },
                { epId: 216795, aid: 25241485, videoId: 'BV16s411j728', partId: '44308002', title: '第2集 暗黑料理', durationMs: 1_845_000, coverResourceId: 'mock-cover-2', badge: '限免', isPgc: true },
              ],
            },
            {
              sectionId: 301,
              title: '预告与花絮',
              episodes: [
                { epId: 216799, aid: 25241499, videoId: 'BV16s411j799', partId: '44308099', title: '终极预告', durationMs: 95_000, coverResourceId: 'mock-cover-3', badge: '预告', isPgc: true },
              ],
            },
          ],
        },
        pgc: {
          seasonId: 24439,
          epId,
          mediaId: 102392,
          seasonType: 3,
          seasonTitle: '人生一串',
          epTitle,
          badge: null,
          publishStatus: '已完结, 全6集',
          ratingScore: '9.8',
          following,
          isPreview: false,
          canInteract: true,
          lastEpId: 216794,
          lastTimeMs: 125_000,
          lastFinished: false,
          followStatus: following ? (this.#pgcFollowStatus.get(24439) ?? 2) : null,
          seasons: [
            { seasonId: 24439, seasonTitle: '第一季', badge: '', coverUrl: 'mock-cover-1' },
            { seasonId: 28199, seasonTitle: '第二季', badge: '会员', coverUrl: 'mock-cover-2' },
            { seasonId: 39423, seasonTitle: '第三季', badge: '会员', coverUrl: 'mock-cover-3' },
          ],
        },
        staff: [],
      }
    }
    if (lower === 'ss28199' || lower === 'ep281991') {
      const following = this.#pgcFollowing.has(28199)
      return {
        id: 'ep281991',
        bvid: 'ep281991',
        aid: 28199001,
        title: '《人生一串 第二季》第1集 牙尖嘴利',
        creator: '哔哩哔哩纪录片',
        authorId: '7584632',
        authorAvatar: 'mock-avatar-1',
        durationMs: 1_920_000,
        playCount: 98_000_000,
        danmakuCount: 310_000,
        pubdate: 1_562_760_000,
        coverResourceId: 'mock-cover-2',
        tone: 'amber',
        description: '人生一串第二季回归。',
        parts: [{ id: '48199001', title: '第1集 牙尖嘴利', durationMs: 1_920_000 }],
        stats: { view: 98_000_000, like: 1_500_000, coin: 600_000, favorite: 2_800_000, reply: 54_000, danmaku: 310_000, share: 190_000 },
        relation: { liked: false, coined: 0, favorited: false, following },
        season: {
          seasonId: 28199,
          title: '人生一串 第二季',
          coverResourceId: 'mock-cover-2',
          epCount: 1,
          sections: [
            {
              sectionId: 0,
              title: '正片',
              episodes: [
                { epId: 281991, aid: 28199001, videoId: 'BV1S2PGC0001', partId: '48199001', title: '第1集 牙尖嘴利', durationMs: 1_920_000, coverResourceId: 'mock-cover-2', badge: '会员', isPgc: true },
              ],
            },
          ],
        },
        pgc: {
          seasonId: 28199,
          epId: 281991,
          mediaId: 28221300,
          seasonType: 3,
          seasonTitle: '人生一串 第二季',
          epTitle: '第1集 牙尖嘴利',
          badge: '会员',
          publishStatus: '已完结, 全6集',
          ratingScore: '9.6',
          following,
          isPreview: false,
          canInteract: true,
          lastEpId: 281991,
          lastTimeMs: null,
          lastFinished: false,
          followStatus: following ? (this.#pgcFollowStatus.get(28199) ?? 2) : null,
          seasons: [
            { seasonId: 24439, seasonTitle: '第一季', badge: '', coverUrl: 'mock-cover-1' },
            { seasonId: 28199, seasonTitle: '第二季', badge: '会员', coverUrl: 'mock-cover-2' },
            { seasonId: 39423, seasonTitle: '第三季', badge: '会员', coverUrl: 'mock-cover-3' },
          ],
        },
        staff: [],
      }
    }
    if (lower === 'ep199612' || lower === 'ss23850') {
      const following = this.#pgcFollowing.has(23850)
      return {
        id: 'ep199612',
        bvid: 'ep199612',
        aid: 25000001,
        title: '《经典番剧》第1话 序章',
        creator: '哔哩哔哩番剧',
        authorId: '928123',
        authorAvatar: 'mock-avatar-1',
        durationMs: 1_440_000,
        playCount: 8_800_000,
        danmakuCount: 92_000,
        pubdate: 1_520_000_000,
        coverResourceId: 'mock-cover-2',
        tone: 'amber',
        description: '大会员专享番剧，支持试看前段。',
        parts: [{ id: '40199612', title: '第1话 序章', durationMs: 1_440_000 }],
        stats: { view: 8_800_000, like: 320_000, coin: 110_000, favorite: 620_000, reply: 12_000, danmaku: 92_000, share: 24_000 },
        relation: { liked: false, coined: 0, favorited: false, following },
        season: {
          seasonId: 23850,
          title: '经典番剧',
          coverResourceId: 'mock-cover-2',
          epCount: 1,
          sections: [
            {
              sectionId: 0,
              title: '正片',
              episodes: [
                { epId: 199612, aid: 25000001, videoId: 'BV1VIP199612', partId: '40199612', title: '第1话 序章', durationMs: 1_440_000, coverResourceId: 'mock-cover-2', badge: '会员', isPgc: true },
              ],
            },
          ],
        },
        pgc: {
          seasonId: 23850,
          epId: 199612,
          mediaId: 100850,
          seasonType: 1,
          seasonTitle: '经典番剧',
          epTitle: '第1话 序章',
          badge: '会员',
          publishStatus: '已完结, 全12话',
          ratingScore: '9.5',
          following,
          isPreview: true,
          canInteract: true,
          lastEpId: 199612,
          lastTimeMs: 90_000,
          lastFinished: false,
          followStatus: following ? (this.#pgcFollowStatus.get(23850) ?? 2) : null,
          seasons: [],
        },
        staff: [],
      }
    }
    if (lower === 'ep999001') {
      const following = this.#pgcFollowing.has(99900)
      return {
        id: 'ep999001',
        bvid: 'ep999001',
        aid: null,
        title: '《怀旧经典老番》第1话',
        creator: '哔哩哔哩番剧',
        authorId: null,
        authorAvatar: null,
        durationMs: 1_400_000,
        playCount: 500_000,
        danmakuCount: 12_000,
        pubdate: 1_300_000_000,
        coverResourceId: 'mock-cover-3',
        tone: 'amber',
        description: '无独立 aid 的经典番剧。',
        parts: [{ id: '99900001', title: '第1话', durationMs: 1_400_000 }],
        stats: { view: 500_000, like: 0, coin: 0, favorite: 45_000, reply: 0, danmaku: 12_000, share: 1_200 },
        relation: { liked: false, coined: 0, favorited: false, following },
        season: null,
        pgc: {
          seasonId: 99900,
          epId: 999001,
          mediaId: 99900,
          seasonType: 1,
          seasonTitle: '怀旧经典老番',
          epTitle: '第1话',
          badge: null,
          publishStatus: '已完结',
          ratingScore: null,
          following,
          isPreview: false,
          canInteract: false,
          lastEpId: 999001,
          lastTimeMs: null,
          lastFinished: true,
          followStatus: following ? (this.#pgcFollowStatus.get(99900) ?? 3) : null,
        },
      }
    }
    return null
  }

  #videoDetail(videoId: string): VideoDetailDto {
    if (videoId === 'BV1CHEESE001') {
      return {
        id: 'BV1CHEESE001',
        bvid: 'BV1CHEESE001',
        aid: 555001,
        title: 'B 站课堂课程示例',
        creator: '哔哩哔哩课堂',
        authorId: '10086',
        authorAvatar: 'mock-avatar-1',
        durationMs: 1_440_000,
        playCount: 12_000,
        danmakuCount: 0,
        pubdate: 1_700_000_000,
        coverResourceId: 'mock-cover-1',
        tone: 'slate',
        description: 'B 站付费课堂课程示例（仅支持官方客户端查看）。',
        parts: [{ id: 'cheese-cid-1', title: '第1课', durationMs: 1_440_000 }],
        stats: { view: 12_000, like: 0, coin: 0, favorite: 0, reply: 0, danmaku: 0, share: 0 },
        relation: { liked: false, coined: 0, favorited: false, following: false },
        season: null,
        pgc: null,
      }
    }
    const pgc = this.#pgcDetail(videoId)
    if (pgc) return pgc
    const video = this.#findVideo(videoId)
    if (!video) throw hybridError('VIDEO_NOT_FOUND', 'source', false)
    return {
      ...video,
      description: '一段适合跟唱的高质量现场版本。选择分 P 后即可播放，也可以加入本地收藏。',
      parts: Array.from({ length: 4 }, (_, index) => ({
        id: `${video.id}-part-${index + 1}`,
        title: ['完整现场版', '舞台近景机位', '乐队纯享版', '返场特别版'][index]!,
        durationMs: video.durationMs + index * 7_000,
      })),
      stats: this.#getOrCreateStats(video),
      relation: this.#getOrCreateRelation(video),
      season: SEASON_VIDEO_IDS.has(video.id) ? buildMockSeason() : null,
      pgc: null,
      staff: this.#videoStaffOverrides.get(video.id)
        ?? (video.id === 'video-2'
          ? [
              { mid: CREATORS[0]!.mid, title: 'UP主', name: CREATORS[0]!.name, avatarUrl: CREATORS[0]!.avatar, follower: CREATORS[0]!.fans },
              { mid: CREATORS[1]!.mid, title: '剪辑', name: CREATORS[1]!.name, avatarUrl: CREATORS[1]!.avatar, follower: CREATORS[1]!.fans },
              { mid: CREATORS[2]!.mid, title: '混音', name: CREATORS[2]!.name, avatarUrl: CREATORS[2]!.avatar, follower: CREATORS[2]!.fans },
            ]
          : []),
    }
  }

  setVideoStaff(videoId: string, staff: VideoStaffMemberDto[] | null): void {
    const key = videoId.trim()
    if (!key) return
    if (staff) {
      this.#videoStaffOverrides.set(key, clone(staff))
    } else {
      this.#videoStaffOverrides.delete(key)
    }
  }

  #pgcFollow(payload: NativeMethodMap['pgc.follow']['request']): NativeMethodMap['pgc.follow']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    if (payload.follow) {
      this.#pgcFollowing.add(payload.seasonId)
      this.#pgcUnfollowed.delete(payload.seasonId)
      if (!this.#pgcFollowStatus.has(payload.seasonId)) {
        this.#pgcFollowStatus.set(payload.seasonId, 2)
      }
    } else {
      this.#pgcFollowing.delete(payload.seasonId)
      this.#pgcUnfollowed.add(payload.seasonId)
      this.#pgcFollowStatus.delete(payload.seasonId)
    }
    return { seasonId: payload.seasonId, following: Boolean(payload.follow) }
  }

  #pgcFollowStatusUpdate(payload: NativeMethodMap['pgc.followStatusUpdate']['request']): NativeMethodMap['pgc.followStatusUpdate']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    if (!payload.seasonId || payload.seasonId <= 0 || ![1, 2, 3].includes(payload.status)) {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    this.#pgcFollowing.add(payload.seasonId)
    this.#pgcUnfollowed.delete(payload.seasonId)
    this.#pgcFollowStatus.set(payload.seasonId, payload.status)
    return { seasonId: payload.seasonId, status: payload.status }
  }

  #pgcTimeline(payload: NativeMethodMap['pgc.timeline']['request']): NativeMethodMap['pgc.timeline']['response'] {
    const timelineType = payload?.timelineType
    if (timelineType !== 1 && timelineType !== 4) {
      throw hybridError('INVALID_INPUT', 'validation', false)
    }
    const before = Math.min(6, Math.max(0, Math.floor(payload.before ?? 6)))
    const after = Math.min(6, Math.max(0, Math.floor(payload.after ?? 6)))
    const prevCount = this.#pgcTimelineFetches.get(timelineType) ?? 0
    const nextCount = payload.forceRefresh ? prevCount + 1 : Math.max(1, prevCount)
    this.#pgcTimelineFetches.set(timelineType, nextCount)

    const isGuochuang = timelineType === 4
    const todayDate = new Date()
    todayDate.setHours(0, 0, 0, 0)
    const todaySec = Math.floor(todayDate.getTime() / 1000)
    const days: PgcTimelineDayDto[] = []
    for (let offset = -before; offset <= after; offset += 1) {
      const dayDate = new Date(todayDate.getTime() + offset * 86_400_000)
      const mm = String(dayDate.getMonth() + 1).padStart(2, '0')
      const dd = String(dayDate.getDate()).padStart(2, '0')
      const jsDay = dayDate.getDay()
      const dayOfWeek = jsDay === 0 ? 7 : jsDay
      const dateTs = todaySec + offset * 86_400
      const isToday = offset === 0
      let episodes: PgcTimelineEpisodeDto[] = []
      if (offset === 0) {
        episodes = isGuochuang
          ? [
              {
                seasonId: 28747,
                epId: 700_001,
                title: '凡人修仙传 · 周年篇',
                coverUrl: 'mock-cover-3',
                coverResourceId: 'mock-cover-3',
                pubTime: '11:00',
                pubTs: dateTs + 11 * 3600,
                pubIndex: '第118话',
                published: true,
                delayed: false,
                delayIndex: '',
                delayReason: '',
                follows: '912万追番',
              },
              {
                seasonId: 40_002,
                epId: 700_002,
                title: '时光代理人 · 特别篇',
                coverUrl: 'mock-cover-4',
                coverResourceId: 'mock-cover-4',
                pubTime: '20:00',
                pubTs: dateTs + 20 * 3600,
                pubIndex: '第6话',
                published: false,
                delayed: false,
                delayIndex: '',
                delayReason: '',
                follows: '',
              },
              {
                seasonId: 40_005,
                epId: 700_005,
                title: '雾山五行 · 番外篇',
                coverUrl: 'mock-cover-1',
                coverResourceId: 'mock-cover-1',
                pubTime: '22:00',
                pubTs: dateTs + 22 * 3600,
                pubIndex: '第4话',
                published: false,
                delayed: true,
                delayIndex: '第4话',
                delayReason: '本周停更一期',
                follows: '410万追番',
              },
            ]
          : [
              {
                seasonId: 23850,
                epId: 199_612,
                title: '经典番剧 · 最终章',
                coverUrl: 'mock-cover-2',
                coverResourceId: 'mock-cover-2',
                pubTime: '00:30',
                pubTs: dateTs + 1800,
                pubIndex: '第12话',
                published: true,
                delayed: false,
                delayIndex: '',
                delayReason: '',
                follows: '528万追番',
              },
              {
                seasonId: 45_001,
                epId: 800_002,
                title: '葬送的芙莉莲 第二季',
                coverUrl: 'mock-cover-1',
                coverResourceId: 'mock-cover-1',
                pubTime: '23:00',
                pubTs: dateTs + 23 * 3600,
                pubIndex: '第8话',
                published: false,
                delayed: false,
                delayIndex: '',
                delayReason: '',
                follows: '',
              },
              {
                seasonId: 45_002,
                epId: 800_003,
                title: '孤独摇滚！剧场版前篇',
                coverUrl: 'mock-cover-4',
                coverResourceId: 'mock-cover-4',
                pubTime: '23:30',
                pubTs: dateTs + 23 * 3600 + 1800,
                pubIndex: '第9话',
                published: false,
                delayed: true,
                delayIndex: '第9话',
                delayReason: '本周停更一期',
                follows: '310万追番',
              },
            ]
      } else if (offset === -1) {
        episodes = [
          {
            seasonId: isGuochuang ? 40_003 : 45_003,
            epId: isGuochuang ? 700_003 : 800_004,
            title: isGuochuang ? '灵笼 · 特别篇' : '迷宫饭',
            coverUrl: 'mock-cover-2',
            coverResourceId: 'mock-cover-2',
            pubTime: '18:00',
            pubTs: dateTs + 18 * 3600,
            pubIndex: '第5话',
            published: true,
            delayed: false,
            delayIndex: '',
            delayReason: '',
            follows: '220万追番',
          },
        ]
      } else if (offset === 1) {
        episodes = [
          {
            seasonId: isGuochuang ? 40_004 : 45_004,
            epId: isGuochuang ? 700_004 : 800_005,
            title: isGuochuang ? '沧元图 第二季' : '药屋少女的呢喃',
            coverUrl: 'mock-cover-3',
            coverResourceId: 'mock-cover-3',
            pubTime: '21:00',
            pubTs: dateTs + 21 * 3600,
            pubIndex: '第10话',
            published: false,
            delayed: false,
            delayIndex: '',
            delayReason: '',
            follows: '180万追番',
          },
        ]
      }
      days.push({
        date: `${mm}-${dd}`,
        dateTs,
        dayOfWeek,
        isToday,
        episodes,
      })
    }
    return {
      timelineType,
      days,
    }
  }

  #pgcFollowList(payload: NativeMethodMap['pgc.followList']['request']): NativeMethodMap['pgc.followList']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const followType = payload.followType === 2 ? 2 : 1
    const followStatus = payload.followStatus === 1 || payload.followStatus === 2 || payload.followStatus === 3
      ? payload.followStatus
      : 0
    const page = Math.max(1, payload.page ?? 1)
    const pageSize = Math.min(30, Math.max(1, payload.pageSize ?? 15))
    const all: PgcFollowItemDto[] = (followType === 1
      ? [
          {
            seasonId: 23850,
            mediaId: 100850,
            title: '经典番剧',
            coverResourceId: 'mock-cover-2',
            seasonType: 1,
            seasonTypeName: '番剧',
            areas: ['日本'],
            badge: '会员',
            isFinish: true,
            totalCount: 12,
            indexShow: '全12话',
            progress: '看到第3话 05:12',
            firstEpId: 199612,
            followStatus: this.#pgcFollowStatus.get(23850) ?? 2,
          },
          {
            seasonId: 28747,
            mediaId: 28229233,
            title: '凡人修仙传',
            coverResourceId: 'mock-cover-3',
            seasonType: 4,
            seasonTypeName: '国创',
            areas: ['中国大陆'],
            badge: '出品',
            isFinish: false,
            totalCount: -1,
            indexShow: '更新至第284话',
            progress: '看到第120话 08:15',
            firstEpId: 333111,
            followStatus: this.#pgcFollowStatus.get(28747) ?? 3,
          },
        ]
      : [
          {
            seasonId: 24439,
            mediaId: 102392,
            title: '人生一串',
            coverResourceId: 'mock-cover-1',
            seasonType: 3,
            seasonTypeName: '纪录片',
            areas: ['中国大陆'],
            badge: '出品',
            isFinish: true,
            totalCount: 6,
            indexShow: '全6集',
            progress: '看到第2集 12:34',
            firstEpId: 216794,
            followStatus: this.#pgcFollowStatus.get(24439) ?? 2,
          },
        ])
      .filter((item) => !this.#pgcUnfollowed.has(item.seasonId))
      .filter((item) => followStatus === 0 || item.followStatus === followStatus)
    const start = (page - 1) * pageSize
    const items = all.slice(start, start + pageSize)
    return {
      followType,
      followStatus,
      items,
      page,
      pageSize,
      total: all.length,
      hasMore: start + items.length < all.length,
    }
  }

  setCloudProgress(videoId: string, progress: VideoCloudProgressDto | null): void {
    if (progress) {
      this.#cloudProgress.set(videoId, { ...progress })
    } else {
      this.#cloudProgress.delete(videoId)
    }
  }

  #videoCloudProgress(payload: NativeMethodMap['video.cloudProgress']['request']): NativeMethodMap['video.cloudProgress']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      return { progress: null }
    }
    const key = (payload.videoId ?? payload.bvid ?? '').trim()
    if (!key) return { progress: null }
    const saved = this.#cloudProgress.get(key)
    return { progress: saved ? { ...saved } : null }
  }

  setAiSummary(bvid: string, summary: VideoAiSummaryDto | null): void {
    const key = bvid.trim()
    if (!key) return
    if (summary) {
      this.#aiSummaries.set(key, clone(summary))
    } else {
      this.#aiSummaries.delete(key)
    }
  }

  #videoAiSummary(payload: NativeMethodMap['video.aiSummary']['request']): NativeMethodMap['video.aiSummary']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const key = (payload.bvid ?? payload.videoId ?? '').trim()
    if (!key || /^ep\d+$/i.test(key) || /^ss\d+$/i.test(key)) {
      throw hybridError('INVALID_INPUT', 'validation', false)
    }
    const injected = this.#aiSummaries.get(key)
    if (injected) return clone(injected)
    if (key === 'BV1EMPTY00001' || key === 'video-empty') {
      return { status: 'empty', summary: '', outline: [] }
    }
    if (key === 'BV1UNSUP00001' || key === 'video-unsupported') {
      return { status: 'unsupported', summary: '', outline: [] }
    }
    return {
      status: 'available',
      summary: '本视频演示了不插电现场编曲的层次构建，涵盖木吉他分解和弦铺底、贝斯律动切入与副歌情绪推进。',
      outline: [
        {
          title: '前奏与器乐铺陈',
          timestamp: 18,
          partOutline: [
            { timestamp: 18, content: '原声吉他清音扫弦引入主旋律' },
            { timestamp: 64, content: '贝斯与轻打击乐加入建立稳定节拍' },
          ],
        },
        {
          title: '副歌爆发与收尾设计',
          timestamp: 128,
          partOutline: [
            { timestamp: 128, content: '全乐队合奏推向副歌高潮' },
          ],
        },
      ],
    }
  }

  #commentsEmotePanel(payload: NativeMethodMap['comments.emotePanel']['request']): NativeMethodMap['comments.emotePanel']['response'] {
    const raw = (payload?.business ?? 'reply').trim()
    const business = raw === '' ? 'reply' : raw
    if (business !== 'reply' && business !== 'dynamic') {
      throw hybridError('INVALID_INPUT', 'validation', false)
    }
    const packages: EmotePackageDto[] = [
      {
        id: 1,
        name: '小黄脸',
        iconUrl: MOCK_DOGE_EMOTE,
        packageType: 1,
        emotes: [
          { id: 101, text: '[doge]', url: MOCK_DOGE_EMOTE, size: 1, isText: false },
          { id: 102, text: '[妙啊]', url: MOCK_DOGE_EMOTE, size: 1, isText: false },
          { id: 103, text: '[笑哭]', url: MOCK_DOGE_EMOTE, size: 1, isText: false },
          { id: 104, text: '[鼓掌]', url: MOCK_DOGE_EMOTE, size: 1, isText: false },
          { id: 105, text: '[星星眼]', url: MOCK_DOGE_EMOTE, size: 1, isText: false },
        ],
      },
      {
        id: 2,
        name: '热词系列',
        iconUrl: MOCK_LARGE_EMOTE,
        packageType: 2,
        emotes: [
          { id: 201, text: '[热词系列_妙啊]', url: MOCK_LARGE_EMOTE, size: 2, isText: false },
          { id: 202, text: '[热词系列_好家伙]', url: MOCK_LARGE_EMOTE, size: 2, isText: false },
        ],
      },
      {
        id: 4,
        name: '颜文字',
        iconUrl: null,
        packageType: 4,
        emotes: [
          { id: 2185, text: '( ゜- ゜)つロ', url: null, size: 1, isText: true },
          { id: 2186, text: '(⌒▽⌒)', url: null, size: 1, isText: true },
          { id: 2187, text: '(￣▽￣)~*', url: null, size: 1, isText: true },
          { id: 2188, text: '(=・ω・=)', url: null, size: 1, isText: true },
        ],
      },
    ]
    return { business, packages }
  }

  #relationTagsList(): NativeMethodMap['relation.tags']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const selfMid = this.#snapshot.auth.user?.id ?? 'user-1'
    const followings = this.#buildRelationUsers('followings', selfMid).filter((u) => u.following)
    const items: RelationTagDto[] = this.#relationTags.map((tag) => {
      const count = followings.filter((u) => {
        const assigned = this.#relationUserTags.get(u.mid)
        if (tag.tagId === 0) {
          return !assigned || assigned.length === 0 || assigned.includes(0)
        }
        return Boolean(assigned?.includes(tag.tagId))
      }).length
      return { ...tag, count }
    })
    return { items }
  }

  #relationTagMembers(payload: NativeMethodMap['relation.tagMembers']['request']): NativeMethodMap['relation.tagMembers']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const tagId = Number(payload.tagId)
    if (!Number.isInteger(tagId)) {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    const page = Math.max(1, payload.page ?? 1)
    const pageSize = Math.max(1, Math.min(50, payload.pageSize ?? 20))
    const selfMid = this.#snapshot.auth.user?.id ?? 'user-1'
    const followings = this.#buildRelationUsers('followings', selfMid).filter((u) => u.following)
    const matched = followings.filter((u) => {
      const assigned = this.#relationUserTags.get(u.mid)
      if (tagId === 0) {
        return !assigned || assigned.length === 0 || assigned.includes(0)
      }
      return Boolean(assigned?.includes(tagId))
    })
    const start = (page - 1) * pageSize
    const items = matched.slice(start, start + pageSize)
    return {
      items,
      page,
      total: matched.length,
      hasMore: start + items.length < matched.length,
      privacyHidden: false,
      limitedByPrivacy: false,
    }
  }

  #relationUserTagsQuery(payload: NativeMethodMap['relation.userTags']['request']): NativeMethodMap['relation.userTags']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const fid = String(payload.fid ?? '').trim()
    if (!/^[0-9]+$/.test(fid)) {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    const existing = this.#relationUserTags.get(fid) ?? []
    return { fid, tagIds: existing.filter((id) => id !== 0) }
  }

  #relationSetUserTags(payload: NativeMethodMap['relation.setUserTags']['request']): NativeMethodMap['relation.setUserTags']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const fid = String(payload.fid ?? '').trim()
    if (!/^[0-9]+$/.test(fid)) {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    let normalized = Array.from(new Set((payload.tagIds ?? []).filter((id) => Number.isInteger(id))))
    if (normalized.length > 1 && normalized.includes(0)) {
      normalized = normalized.filter((id) => id !== 0)
    }
    if (normalized.length === 0) {
      normalized = [0]
    }
    this.#relationUserTags.set(fid, normalized)
    return { fid, tagIds: normalized }
  }

  #relationCreateTag(payload: NativeMethodMap['relation.createTag']['request']): NativeMethodMap['relation.createTag']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const name = String(payload.name ?? '').trim()
    const chars = Array.from(name).length
    if (chars === 0 || chars > 16) {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    if (this.#relationTags.some((t) => t.name === name)) {
      throw hybridError('RELATION_TAG_DUPLICATE', 'conflict', false)
    }
    const tagId = this.#nextRelationTagId++
    const created = { tagId, name, tip: '', isSpecial: false, isDefault: false }
    this.#relationTags.push(created)
    return { ...created, count: 0 }
  }

  #relationRenameTag(payload: NativeMethodMap['relation.renameTag']['request']): NativeMethodMap['relation.renameTag']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    if (!Number.isInteger(payload.tagId) || payload.tagId <= 0) {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    const name = String(payload.name ?? '').trim()
    const chars = Array.from(name).length
    if (chars === 0 || chars > 16) {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    const target = this.#relationTags.find((t) => t.tagId === payload.tagId)
    if (!target) {
      throw hybridError('RELATION_TAG_NOT_FOUND', 'not_found', false)
    }
    if (this.#relationTags.some((t) => t.tagId !== payload.tagId && t.name === name)) {
      throw hybridError('RELATION_TAG_DUPLICATE', 'conflict', false)
    }
    target.name = name
    return { updated: true }
  }

  #relationDeleteTag(payload: NativeMethodMap['relation.deleteTag']['request']): NativeMethodMap['relation.deleteTag']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    if (!Number.isInteger(payload.tagId) || payload.tagId <= 0) {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    const idx = this.#relationTags.findIndex((t) => t.tagId === payload.tagId)
    if (idx < 0) {
      throw hybridError('RELATION_TAG_NOT_FOUND', 'not_found', false)
    }
    this.#relationTags.splice(idx, 1)
    for (const [fid, ids] of this.#relationUserTags.entries()) {
      this.#relationUserTags.set(fid, ids.filter((id) => id !== payload.tagId))
    }
    return { deleted: true }
  }

  #searchPgc(payload: NativeMethodMap['search.pgc']['request']): NativeMethodMap['search.pgc']['response'] {
    if (payload.searchType !== 'media_bangumi' && payload.searchType !== 'media_ft') {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    const page = Math.max(1, payload.page ?? 1)
    const needle = (payload.keyword ?? '').trim().toLowerCase()
    const catalog: SearchPgcItemDto[] = payload.searchType === 'media_bangumi'
      ? [
          {
            seasonId: 28747,
            mediaId: 28229233,
            title: '凡人修仙传',
            orgTitle: 'A Record of a Mortal Journey to Immortality',
            coverResourceId: 'mock-cover-3',
            seasonType: 4,
            seasonTypeName: '国创',
            areas: '中国大陆',
            styles: ['小说改', '玄幻'],
            pubtime: 1_595_692_800,
            indexShow: '更新至第120话',
            epCount: 120,
            score: '9.7',
            scoreUsers: 280_000,
            desc: '看机智的凡人小子韩立如何稳健发展、步步为营。',
            badge: '出品',
          },
          {
            seasonId: 23850,
            mediaId: 100850,
            title: '经典番剧',
            orgTitle: 'Classic Anime',
            coverResourceId: 'mock-cover-2',
            seasonType: 1,
            seasonTypeName: '番剧',
            areas: '日本',
            styles: ['奇幻', '冒险'],
            pubtime: 1_520_000_000,
            indexShow: '全12话',
            epCount: 12,
            score: '9.5',
            scoreUsers: 42_000,
            desc: '高分口碑番剧。',
            badge: '会员专享',
          },
        ]
      : [
          {
            seasonId: 24439,
            mediaId: 102392,
            title: '人生一串',
            orgTitle: 'The Story of Chuaner',
            coverResourceId: 'mock-cover-1',
            seasonType: 3,
            seasonTypeName: '纪录片',
            areas: '中国大陆',
            styles: ['美食', '社会'],
            pubtime: 1_529_492_400,
            indexShow: '全6集',
            epCount: 6,
            score: '9.8',
            scoreUsers: 150_000,
            desc: '市井烟火气，最抚凡人心。',
            badge: '出品',
          },
        ]
    const matched = needle
      ? catalog.filter((item) =>
          item.title.toLowerCase().includes(needle)
          || item.orgTitle.toLowerCase().includes(needle)
          || item.desc.toLowerCase().includes(needle))
      : catalog
    const items = page === 1 ? (matched.length > 0 ? matched : catalog) : []
    return {
      searchType: payload.searchType,
      items,
      page,
      total: matched.length > 0 ? matched.length : catalog.length,
      hasMore: false,
    }
  }

  #resolveShortLink(payload: NativeMethodMap['link.resolveShort']['request']): ResolvedShortLinkDto {
    const raw = (payload.url ?? '').trim()
    let parsed: URL
    try {
      parsed = new URL(raw)
    } catch {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    const host = parsed.hostname.toLowerCase().replace(/\.$/, '')
    if (
      (parsed.protocol !== 'http:' && parsed.protocol !== 'https:')
      || parsed.username
      || parsed.password
      || (parsed.port && parsed.port !== '80' && parsed.port !== '443')
      || !['b23.tv', 'www.b23.tv', 'bili2233.cn'].includes(host)
    ) {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    const seg = parsed.pathname.replace(/^\/+/, '').split('/')[0] ?? ''
    if (/^ep216794$/i.test(seg)) {
      return { resolvedUrl: 'https://www.bilibili.com/bangumi/play/ep216794?t=83', targetKind: 'pgc', epId: 216794, startSeconds: 83 }
    }
    if (/^ss24439$/i.test(seg)) {
      return { resolvedUrl: 'https://www.bilibili.com/bangumi/play/ss24439', targetKind: 'pgc', seasonId: 24439 }
    }
    if (/^live\d+$/i.test(seg)) {
      const roomId = Number(seg.slice(4)) || 12345
      return { resolvedUrl: `https://live.bilibili.com/${roomId}`, targetKind: 'live', roomId }
    }
    if (/^space\d+$/i.test(seg)) {
      const mid = seg.slice(5) || '946974'
      return { resolvedUrl: `https://space.bilibili.com/${mid}`, targetKind: 'space', mid }
    }
    if (/^cheese/i.test(seg)) {
      return { resolvedUrl: 'https://www.bilibili.com/cheese/play/ep12345', targetKind: 'unsupported' }
    }
    return {
      resolvedUrl: 'https://www.bilibili.com/video/BV1MOCK001?p=2&t=45',
      targetKind: 'video',
      videoId: 'BV1MOCK001',
      page: 2,
      startSeconds: 45,
    }
  }

  #mediaResolve(payload: NativeMethodMap['media.resolve']['request']): NativeMethodMap['media.resolve']['response'] {
    if (payload.videoId === 'BV1CHEESE001') {
      throw hybridError('PLAYBACK_CHEESE_UNSUPPORTED', 'playback', false)
    }
    const isPreview = payload.videoId.toLowerCase() === 'ep199612' || payload.epId === 199612
    const quality = payload.quality ?? 80
    return {
      sourceId: `mock-src-${payload.videoId}-${payload.partId}`,
      videoUrl: 'http://127.0.0.1/mock-video.m4s',
      audioUrl: 'http://127.0.0.1/mock-audio.m4s',
      durationMs: 240_000,
      contentIdentity: { videoId: payload.videoId, partId: payload.partId, epId: payload.epId ?? null },
      selection: { videoQuality: quality, audioQuality: 30280, videoQualities: [64, 80], audioQualities: [30280] },
      streamInfo: null,
      offline: false,
      audioOnly: false,
      isPreview,
    }
  }

  #feedRecommended(payload: NativeMethodMap['feed.recommended']['request']): NativeMethodMap['feed.recommended']['response'] {
    const category = payload.category ?? 'rcmd'
    const page = Math.max(1, payload.page ?? 1)
    const freshIdx = Math.max(1, payload.freshIdx ?? 1)
    const offsets: Record<string, number> = {
      rcmd: 0,
      popular: 2,
      rank_anime: 1,
      rank_game: 3,
      rank_knowledge: 5,
      rank_tech: 7,
      music: 4,
      rank_life: 9,
      weekly: 1,
      rank_music: 3,
      rank_cover: 5,
      cover: 6,
      performance: 8,
      live: 10,
    }
    const chartLabels: Record<string, string> = {
      weekly: '2026第403期 12.04 - 12.10',
      rank_music: '音乐综合榜',
      rank_cover: '翻唱热度榜',
    }
    const isChart = category === 'weekly' || category === 'rank_music' || category === 'rank_cover'
    const shift = ((offsets[category] ?? 0) + (page - 1) * 6 + (freshIdx - 1) * 2) % VIDEO_FIXTURES.length
    const rotated = [...VIDEO_FIXTURES.slice(shift), ...VIDEO_FIXTURES.slice(0, shift)]
    const items = rotated.slice(0, isChart ? Math.min(10, rotated.length) : 6)
    return {
      category,
      items,
      page,
      freshIdx,
      hasMore: isChart ? false : page < 3,
      ...(chartLabels[category] ? { chartLabel: chartLabels[category] } : {}),
    }
  }

  #videoRelated(payload: NativeMethodMap['video.related']['request']): NativeMethodMap['video.related']['response'] {
    const items = VIDEO_FIXTURES.filter((item) => item.id !== payload.videoId && item.bvid !== payload.videoId).slice(0, 6)
    return { videoId: payload.videoId, items }
  }

  #videoInteract(payload: NativeMethodMap['video.interact']['request']): NativeMethodMap['video.interact']['response'] {
    const video = payload.videoId ? this.#findVideo(payload.videoId) : undefined
    const targetMid = payload.targetMid ?? video?.authorId ?? undefined

    if (payload.action === 'follow' || payload.action === 'unfollow') {
      if (!targetMid) throw hybridError('INVALID_PAYLOAD', 'validation', false)
      const following = payload.action === 'follow'
      if (following) {
        this.#followingMids.add(targetMid)
        this.#unfollowedMids.delete(targetMid)
      } else {
        this.#followingMids.delete(targetMid)
        this.#unfollowedMids.add(targetMid)
      }
      if (video) this.#getOrCreateRelation(video).following = following
      return { action: payload.action, liked: null, coined: null, favorited: null, following, message: null }
    }

    if (!video) throw hybridError('VIDEO_NOT_FOUND', 'source', false)
    const rel = this.#getOrCreateRelation(video)
    const stats = this.#getOrCreateStats(video)

    if (payload.action === 'like') {
      if (!rel.liked) stats.like += 1
      rel.liked = true
      return { action: 'like', liked: true, coined: rel.coined, favorited: rel.favorited, following: rel.following, message: null }
    }
    if (payload.action === 'unlike') {
      if (rel.liked) stats.like = Math.max(0, stats.like - 1)
      rel.liked = false
      return { action: 'unlike', liked: false, coined: rel.coined, favorited: rel.favorited, following: rel.following, message: null }
    }
    if (payload.action === 'coin') {
      const count = Math.min(2, Math.max(1, payload.multiply ?? 1))
      const added = Math.max(0, Math.min(2 - rel.coined, count))
      rel.coined += added
      stats.coin += added
      if (payload.selectLike && !rel.liked) {
        rel.liked = true
        stats.like += 1
      }
      return { action: 'coin', liked: rel.liked, coined: rel.coined, favorited: rel.favorited, following: rel.following, message: null }
    }
    if (payload.action === 'triple') {
      if (!rel.liked) { rel.liked = true; stats.like += 1 }
      if (rel.coined < 2) { stats.coin += 2 - rel.coined; rel.coined = 2 }
      if (!rel.favorited) { rel.favorited = true; stats.favorite += 1 }
      return { action: 'triple', liked: true, coined: rel.coined, favorited: true, following: rel.following, message: null }
    }
    throw hybridError('INVALID_ACTION', 'validation', false)
  }

  #mapMockCloudFolder(folder: MockCloudFolderState, mid: string, favState: boolean): CloudFavoriteFolderDto {
    const ownership = folder.ownership ?? 'created'
    return {
      id: folder.id,
      fid: folder.fid,
      mid: ownership === 'collected' ? folder.mid : mid,
      title: folder.title,
      intro: folder.intro ?? null,
      coverResourceId: folder.coverResourceId,
      mediaCount: folder.videoIds.length + (folder.includeInvalid ? 1 : 0),
      attr: folder.attr,
      isPrivate: folder.isPrivate,
      isDefault: folder.isDefault,
      favState,
      ownership,
      ownerName: folder.ownerName ?? null,
    }
  }

  #cloudFavoritesFolders(payload: NativeMethodMap['cloudFavorites.folders']['request']): NativeMethodMap['cloudFavorites.folders']['response'] {
    if (!payload.mid && this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const targetVideo = this.#findVideoByAidOrId(payload)
    const isPicker = Boolean(payload.videoId || (typeof payload.aid === 'number' && payload.aid > 0))
    const mid = payload.mid ?? this.#snapshot.auth.user?.id ?? 'user-1'
    const folders: CloudFavoriteFolderDto[] = this.#cloudFolders
      .filter((folder) => !isPicker || (folder.ownership ?? 'created') === 'created')
      .map((folder) =>
        this.#mapMockCloudFolder(folder, mid, targetVideo ? folder.videoIds.includes(targetVideo.id) : false),
      )
    return { mid, folders }
  }

  #cloudFavoritesCreate(payload: NativeMethodMap['cloudFavorites.create']['request']): NativeMethodMap['cloudFavorites.create']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const title = (payload.title ?? '').trim()
    const intro = (payload.intro ?? '').trim()
    if (title.length < 1 || title.length > 20 || intro.length > 200) {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    const mid = this.#snapshot.auth.user?.id ?? 'user-1'
    const id = this.#nextCloudFolderId++
    const isPrivate = Boolean(payload.isPrivate)
    const folder: MockCloudFolderState = {
      id,
      fid: Math.floor(id / 100),
      mid,
      title,
      intro: intro || null,
      coverResourceId: 'mock-cover-1',
      attr: isPrivate ? 3 : 2,
      isPrivate,
      isDefault: false,
      ownership: 'created',
      ownerName: null,
      videoIds: [],
    }
    this.#cloudFolders.push(folder)
    return { folder: this.#mapMockCloudFolder(folder, mid, false) }
  }

  #cloudFavoritesEdit(payload: NativeMethodMap['cloudFavorites.edit']['request']): NativeMethodMap['cloudFavorites.edit']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const folder = this.#cloudFolders.find((item) => item.id === payload.folderId)
    if (!folder) throw hybridError('FOLDER_NOT_FOUND', 'source', false)
    if (payload.ownership === 'collected' || folder.ownership === 'collected') {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    const title = (payload.title ?? '').trim()
    const intro = (payload.intro ?? '').trim()
    if (title.length < 1 || title.length > 20 || intro.length > 200) {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    folder.title = title
    folder.intro = intro || null
    folder.isPrivate = Boolean(payload.isPrivate)
    folder.attr = folder.isDefault ? (folder.isPrivate ? 1 : 0) : (folder.isPrivate ? 3 : 2)
    const mid = this.#snapshot.auth.user?.id ?? 'user-1'
    return { folder: this.#mapMockCloudFolder(folder, mid, false) }
  }

  #cloudFavoritesDelete(payload: NativeMethodMap['cloudFavorites.delete']['request']): NativeMethodMap['cloudFavorites.delete']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const idx = this.#cloudFolders.findIndex((item) => item.id === payload.folderId)
    if (idx < 0) throw hybridError('FOLDER_NOT_FOUND', 'source', false)
    const folder = this.#cloudFolders[idx]!
    if (payload.ownership === 'collected' || folder.ownership === 'collected' || payload.isDefault || folder.isDefault) {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    this.#cloudFolders.splice(idx, 1)
    return { deleted: true, folderId: payload.folderId }
  }

  #cloudFavoritesSubscribe(payload: NativeMethodMap['cloudFavorites.subscribe']['request']): NativeMethodMap['cloudFavorites.subscribe']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const folderId = Number(payload.folderId) || 0
    if (folderId <= 0) throw hybridError('INVALID_REQUEST', 'validation', false)
    this.#subscribedFolderIds.add(folderId)
    const pub = this.#spacePublicFolders.find((item) => item.id === folderId)
    if (pub && !this.#cloudFolders.some((item) => item.id === folderId)) {
      this.#cloudFolders.push({
        ...pub,
        ownership: 'collected',
        videoIds: [...pub.videoIds],
      })
    }
    return { subscribed: true }
  }

  #cloudFavoritesUnsubscribe(payload: NativeMethodMap['cloudFavorites.unsubscribe']['request']): NativeMethodMap['cloudFavorites.unsubscribe']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const folderId = Number(payload.folderId) || 0
    if (folderId <= 0) throw hybridError('INVALID_REQUEST', 'validation', false)
    this.#subscribedFolderIds.delete(folderId)
    const idx = this.#cloudFolders.findIndex((item) => item.id === folderId && item.ownership === 'collected')
    if (idx >= 0) {
      this.#cloudFolders.splice(idx, 1)
    }
    return { unsubscribed: true }
  }

  #cloudFavoritesCleanInvalid(payload: NativeMethodMap['fav.cloud.cleanInvalid']['request']): NativeMethodMap['fav.cloud.cleanInvalid']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const folder = this.#cloudFolders.find((item) => item.id === payload.folderId)
    if (!folder) throw hybridError('INVALID_REQUEST', 'validation', false)
    if ((folder.ownership ?? 'created') === 'collected') {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    folder.includeInvalid = false
    return { cleaned: true }
  }

  #cloudFavoritesMoveResources(payload: NativeMethodMap['fav.cloud.moveResources']['request']): NativeMethodMap['fav.cloud.moveResources']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const src = this.#cloudFolders.find((item) => item.id === payload.srcFolderId)
    const tar = this.#cloudFolders.find((item) => item.id === payload.targetFolderId)
    if (!src || !tar || src.id === tar.id) {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    if ((src.ownership ?? 'created') === 'collected' || (tar.ownership ?? 'created') === 'collected') {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    const aids = (payload.aids ?? []).filter((a) => Number.isInteger(a) && a > 0)
    if (aids.length === 0 || aids.length > 50) {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    for (const aid of aids) {
      const video = this.#findVideoByAidOrId({ aid })
      const key = video?.id ?? `aid-${aid}`
      src.videoIds = src.videoIds.filter((id) => id !== key)
      if (!tar.videoIds.includes(key)) {
        tar.videoIds.unshift(key)
      }
    }
    return { moved: true }
  }

  #cloudFavoritesCopyResources(payload: NativeMethodMap['fav.cloud.copyResources']['request']): NativeMethodMap['fav.cloud.copyResources']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const src = this.#cloudFolders.find((item) => item.id === payload.srcFolderId)
    const tar = this.#cloudFolders.find((item) => item.id === payload.targetFolderId)
    if (!src || !tar || src.id === tar.id) {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    if ((src.ownership ?? 'created') === 'collected' || (tar.ownership ?? 'created') === 'collected') {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    const aids = (payload.aids ?? []).filter((a) => Number.isInteger(a) && a > 0)
    if (aids.length === 0 || aids.length > 50) {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    let added = 0
    for (const aid of aids) {
      const video = this.#findVideoByAidOrId({ aid })
      const key = video?.id ?? `aid-${aid}`
      if (!tar.videoIds.includes(key)) {
        tar.videoIds.unshift(key)
        added += 1
      }
    }
    if (added === 0) {
      throw hybridError('FAV_ALREADY_EXISTS', 'conflict', false)
    }
    return { copied: true }
  }

  #spaceFavorites(payload: NativeMethodMap['space.favorites']['request']): NativeMethodMap['space.favorites']['response'] {
    const mid = String(payload.mid ?? '').trim()
    if (!/^[0-9]+$/.test(mid)) {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    const page = Math.max(1, payload.page ?? 1)
    const pageSize = Math.max(1, Math.min(20, payload.pageSize ?? 20))
    if (mid === '999999') {
      return { items: [], page, total: 0, hasMore: false, privacyHidden: true }
    }
    const publicPool = this.#spacePublicFolders.map((folder) => ({
      ...this.#mapMockCloudFolder(folder, mid, this.#subscribedFolderIds.has(folder.id)),
      mid,
    }))
    const start = (page - 1) * pageSize
    const items = publicPool.slice(start, start + pageSize)
    return {
      items,
      page,
      total: publicPool.length,
      hasMore: start + items.length < publicPool.length,
      privacyHidden: false,
    }
  }

  setSpaceCollectionPrivacy(mid: string, hidden: boolean): void {
    this.#spaceCollectionPrivacy.set(mid.trim(), hidden)
  }

  #spaceVideoCollection(
    payload: { mid: string },
    kind: 'coined' | 'liked',
  ): NativeMethodMap['space.coinedVideos']['response'] {
    const mid = String(payload.mid ?? '').trim()
    if (!/^[0-9]+$/.test(mid)) {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    const privacyOverride = this.#spaceCollectionPrivacy.get(mid)
    if (privacyOverride === true || (privacyOverride === undefined && (mid === '999999' || mid === '946974'))) {
      return { mid, items: [], privacyHidden: true }
    }
    const items = kind === 'coined'
      ? clone(VIDEO_FIXTURES.slice(0, 2))
      : clone(VIDEO_FIXTURES.slice(1, 4))
    return { mid, items, privacyHidden: false }
  }

  #cloudFavoritesResources(payload: NativeMethodMap['cloudFavorites.resources']['request']): NativeMethodMap['cloudFavorites.resources']['response'] {
    const folder = this.#cloudFolders.find((item) => item.id === payload.folderId)
      ?? this.#spacePublicFolders.find((item) => item.id === payload.folderId)
    if (!folder) throw hybridError('FOLDER_NOT_FOUND', 'source', false)
    const page = Math.max(1, payload.page ?? 1)
    const pageSize = Math.min(20, Math.max(1, payload.pageSize ?? 20))
    const keyword = payload.keyword?.trim().toLowerCase() ?? ''

    const all: CloudFavoriteVideoDto[] = folder.videoIds.flatMap((id, idx) => {
      const video = this.#findVideo(id)
      if (!video) return []
      return [{ ...video, invalid: false, favTime: 1_710_200_000 - idx * 3_600 }]
    })
    if (folder.includeInvalid) {
      all.push({
        id: `invalid-${folder.id}`,
        bvid: '',
        aid: 999_001,
        title: '已失效视频',
        creator: '未知 UP 主',
        authorId: null,
        authorAvatar: null,
        durationMs: 0,
        playCount: 0,
        danmakuCount: 0,
        pubdate: 1_700_000_000,
        rcmdReason: null,
        coverResourceId: '',
        tone: 'gray',
        invalid: true,
        favTime: 1_700_000_000,
      })
    }

    let filtered = keyword
      ? all.filter((item) => item.title.toLowerCase().includes(keyword) || item.creator.toLowerCase().includes(keyword))
      : [...all]
    const sortOrder = payload.order ?? 'mtime'
    if (sortOrder === 'view') {
      filtered = [...filtered].sort((a, b) => (b.playCount ?? 0) - (a.playCount ?? 0))
    } else if (sortOrder === 'pubtime') {
      filtered = [...filtered].sort((a, b) => (b.pubdate ?? 0) - (a.pubdate ?? 0))
    }
    const start = (page - 1) * pageSize
    const items = filtered.slice(start, start + pageSize)
    return {
      folderId: folder.id,
      title: folder.title,
      intro: folder.intro ?? null,
      coverResourceId: folder.coverResourceId,
      mediaCount: keyword ? filtered.length : all.length,
      isSubscribed: this.#subscribedFolderIds.has(folder.id) || folder.ownership === 'collected',
      items,
      page,
      pageSize,
      hasMore: start + items.length < filtered.length,
    }
  }

  #cloudFavoritesDeal(payload: NativeMethodMap['cloudFavorites.deal']['request']): NativeMethodMap['cloudFavorites.deal']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const video = this.#findVideoByAidOrId(payload)
    const videoKey = video?.id ?? payload.videoId ?? (payload.aid ? `aid-${payload.aid}` : '')
    if (!videoKey) throw hybridError('INVALID_PAYLOAD', 'validation', false)
    const aid = video?.aid ?? payload.aid ?? 100_001
    const addedFolderIds: number[] = []
    const removedFolderIds: number[] = []

    for (const folderId of payload.addFolderIds ?? []) {
      const folder = this.#cloudFolders.find((item) => item.id === folderId)
      if (!folder) continue
      if (!folder.videoIds.includes(videoKey)) {
        folder.videoIds.unshift(videoKey)
      }
      addedFolderIds.push(folderId)
    }
    for (const folderId of payload.delFolderIds ?? []) {
      const folder = this.#cloudFolders.find((item) => item.id === folderId)
      if (!folder) continue
      folder.videoIds = folder.videoIds.filter((id) => id !== videoKey)
      removedFolderIds.push(folderId)
    }

    const favorited = this.#cloudFolders.some((folder) => folder.videoIds.includes(videoKey))
    if (video) {
      const rel = this.#getOrCreateRelation(video)
      const stats = this.#getOrCreateStats(video)
      if (rel.favorited !== favorited) {
        stats.favorite = Math.max(0, stats.favorite + (favorited ? 1 : -1))
        rel.favorited = favorited
      }
    }
    return { aid, addedFolderIds, removedFolderIds, favorited, prompt: false }
  }

  #resolveAid(payload: { videoId?: string; aid?: number }): number {
    if (typeof payload.aid === 'number' && payload.aid > 0) return payload.aid
    if (payload.videoId) {
      const video = this.#findVideo(payload.videoId)
      if (video?.aid) return video.aid
    }
    return 100_001
  }

  #resolveCommentTarget(payload: { videoId?: string; aid?: number; oidStr?: string; oid?: number | string; replyType?: number }): { aid: number; oidStr: string; replyType: number; key: string } {
    const replyType = typeof payload.replyType === 'number' && Number.isFinite(payload.replyType) && payload.replyType >= 1 && payload.replyType <= 64
      ? Math.floor(payload.replyType)
      : 1
    if (typeof payload.oidStr === 'string' && /^\d+$/.test(payload.oidStr.trim())) {
      const oidStr = payload.oidStr.trim()
      const aid = Number(oidStr)
      return { aid: Number.isSafeInteger(aid) ? aid : 0, oidStr, replyType, key: `${replyType}:${oidStr}` }
    }
    if (payload.oid !== undefined && /^\d+$/.test(String(payload.oid).trim())) {
      const oidStr = String(payload.oid).trim()
      const aid = Number(oidStr)
      return { aid: Number.isSafeInteger(aid) ? aid : 0, oidStr, replyType, key: `${replyType}:${oidStr}` }
    }
    const aid = this.#resolveAid(payload)
    const oidStr = String(aid)
    return { aid, oidStr, replyType, key: `${replyType}:${oidStr}` }
  }

  #ensureComments(target: { aid: number; oidStr: string; replyType: number; key: string }): CommentItemDto[] {
    let list = this.#comments.get(target.key)
    if (!list) {
      if (target.replyType !== 1) {
        list = [
          {
            rpid: 880_001,
            root: 0,
            parent: 0,
            memberMid: 'user-2',
            memberName: '深夜乐评人',
            memberAvatar: 'mock-avatar-2',
            memberLevel: 6,
            isUp: false,
            isPinned: false,
            message: `动态真实评论样例 (type=${target.replyType}, oid=${target.oidStr}) [doge]`,
            emotes: [{ text: '[doge]', url: MOCK_DYNAMIC_EMOTE_DOGE, size: 1 }],
            pictures: [mockPhotoDataUri('评论配图 · 01', '#262626')],
            likeCount: 18,
            liked: false,
            upLiked: false,
            replyCount: 1,
            ctime: Math.floor(Date.now() / 1000) - 600,
            location: 'IP属地：上海',
            repliesPreview: [
              {
                rpid: 880_002,
                root: 880_001,
                parent: 880_001,
                memberMid: 'user-1',
                memberName: '喵春',
                memberAvatar: 'mock-avatar-1',
                memberLevel: 5,
                isUp: false,
                isPinned: false,
                message: '附议，这条动态现场超赞！',
                emotes: [],
                pictures: [],
                likeCount: 3,
                liked: false,
                replyCount: 0,
                ctime: Math.floor(Date.now() / 1000) - 300,
                location: 'IP属地：本地',
                repliesPreview: [],
              },
            ],
          },
        ]
      } else {
        list = defaultCommentsForAid(target.aid)
      }
      this.#comments.set(target.key, list)
    }
    return list
  }

  #commentsList(payload: NativeMethodMap['comments.list']['request']): NativeMethodMap['comments.list']['response'] {
    if (payload.oidStr === '404404' || payload.aid === 404_404) {
      throw hybridError('COMMENT_AREA_NOT_FOUND', 'not_found', false)
    }
    if (payload.oidStr === '120002' || payload.aid === 120_002) {
      throw hybridError('COMMENTS_DISABLED', 'permission', false)
    }
    const target = this.#resolveCommentTarget(payload)
    const all = this.#ensureComments(target)
    const pinned = all.find((item) => item.isPinned) ?? null
    const normal = all.filter((item) => !item.isPinned)
    const sorted = [...normal].sort((a, b) => (payload.sort === 'time' ? b.ctime - a.ctime : b.likeCount - a.likeCount))
    const offset = Math.max(0, payload.next ?? 0)
    const pageSize = 2
    const slice = sorted.slice(offset, offset + pageSize)
    const next = offset + slice.length
    const isEnd = next >= sorted.length
    return {
      aid: target.aid,
      oidStr: target.oidStr,
      replyType: target.replyType,
      total: all.length,
      next,
      nextOffset: isEnd ? null : String(next),
      isEnd,
      pinned: offset === 0 ? pinned : null,
      items: slice,
    }
  }

  #commentsReplies(payload: NativeMethodMap['comments.replies']['request']): NativeMethodMap['comments.replies']['response'] {
    if (payload.root === 999_999_999 || payload.root === 12006) {
      throw hybridError('COMMENT_NOT_FOUND', 'not_found', false)
    }
    const target = this.#resolveCommentTarget(payload)
    const all = this.#ensureComments(target)
    const root = all.find((item) => item.rpid === payload.root) ?? null
    const page = Math.max(1, payload.page ?? 1)
    const pageSize = Math.max(1, payload.pageSize ?? 10)
    const replies = root?.repliesPreview ?? []
    const start = (page - 1) * pageSize
    const items = replies.slice(start, start + pageSize)
    return {
      aid: target.aid,
      oidStr: target.oidStr,
      replyType: target.replyType,
      root,
      items,
      page,
      pageSize,
      total: replies.length,
      hasMore: start + items.length < replies.length,
    }
  }

  #commentsPost(payload: NativeMethodMap['comments.post']['request']): NativeMethodMap['comments.post']['response'] {
    const message = payload.message.trim()
    if (!message) throw hybridError('COMMENT_EMPTY', 'validation', false)
    const target = this.#resolveCommentTarget(payload)
    const all = this.#ensureComments(target)
    const root = payload.root ?? 0
    const parent = payload.parent ?? root
    const user = this.#snapshot.auth.user
    const comment: CommentItemDto = {
      rpid: ++this.#commentSequence,
      root,
      parent,
      memberMid: user?.id ?? 'user-1',
      memberName: user?.name ?? '喵春',
      memberAvatar: user?.avatarResourceId ?? 'mock-avatar-1',
      memberLevel: 5,
      isUp: false,
      isPinned: false,
      message,
      emotes: [],
      pictures: [],
      likeCount: 0,
      liked: false,
      replyCount: 0,
      ctime: Math.floor(Date.now() / 1000),
      location: 'IP属地：本地',
      repliesPreview: [],
    }
    if (root > 0) {
      const parentComment = all.find((item) => item.rpid === root)
      if (parentComment) {
        parentComment.repliesPreview.push(comment)
        parentComment.replyCount += 1
      }
    } else {
      all.unshift(comment)
    }
    return { comment, oidStr: target.oidStr, replyType: target.replyType }
  }

  #commentsLike(payload: NativeMethodMap['comments.like']['request']): NativeMethodMap['comments.like']['response'] {
    const target = this.#resolveCommentTarget(payload)
    const all = this.#ensureComments(target)
    const update = (item: CommentItemDto): boolean => {
      if (item.rpid === payload.rpid) {
        if (item.liked !== payload.liked) {
          item.liked = payload.liked
          item.likeCount = Math.max(0, item.likeCount + (payload.liked ? 1 : -1))
        }
        return true
      }
      return item.repliesPreview.some(update)
    }
    all.some(update)
    this.#likedCommentKeys.set(`${target.replyType}:${target.oidStr}:${payload.rpid}`, payload.liked)
    return { rpid: payload.rpid, liked: payload.liked, oidStr: target.oidStr, replyType: target.replyType }
  }

  #commentsDelete(payload: NativeMethodMap['comments.delete']['request']): NativeMethodMap['comments.delete']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const target = this.#resolveCommentTarget(payload)
    const all = this.#ensureComments(target)
    const topIndex = all.findIndex((item) => item.rpid === payload.rpid)
    if (topIndex >= 0) {
      all.splice(topIndex, 1)
      return { aid: target.aid, oidStr: target.oidStr, replyType: target.replyType, rpid: payload.rpid, deleted: true }
    }
    for (const parent of all) {
      const replyIndex = parent.repliesPreview.findIndex((item) => item.rpid === payload.rpid)
      if (replyIndex >= 0) {
        parent.repliesPreview.splice(replyIndex, 1)
        parent.replyCount = Math.max(0, parent.replyCount - 1)
        return { aid: target.aid, oidStr: target.oidStr, replyType: target.replyType, rpid: payload.rpid, deleted: true }
      }
    }
    return { aid: target.aid, oidStr: target.oidStr, replyType: target.replyType, rpid: payload.rpid, deleted: true }
  }

  setFollowingLiveUsers(users: FollowingLiveUserDto[] | null): void {
    this.#followingLiveUsers = users ? clone(users) : null
  }

  #followingPortal(): NativeMethodMap['following.portal']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const items: FollowingUpDto[] = CREATORS.map((creator, index) => ({
      mid: creator.mid,
      name: creator.name,
      avatarResourceId: creator.avatar,
      hasUpdate: index !== 1,
    }))
    const liveUsers: FollowingLiveUserDto[] = this.#followingLiveUsers !== null
      ? clone(this.#followingLiveUsers)
      : [
          {
            mid: CREATORS[0]!.mid,
            name: CREATORS[0]!.name,
            avatarResourceId: CREATORS[0]!.avatar,
            avatarUrl: CREATORS[0]!.avatar,
            roomId: 21_452_505,
            title: '深夜不插电木吉他弹唱',
          },
          {
            mid: CREATORS[1]!.mid,
            name: CREATORS[1]!.name,
            avatarResourceId: CREATORS[1]!.avatar,
            avatarUrl: CREATORS[1]!.avatar,
            roomId: 22_637_261,
            title: '黑胶唱片机爵士专场',
          },
        ]
    return { items, liveUsers }
  }

  #buildDynamicFixtures(filterMid?: string): DynamicFeedItemDto[] {
    const nowSec = Math.floor(Date.now() / 1000)
    const c1 = CREATORS[0]!
    const c2 = CREATORS[1]!
    const c3 = CREATORS[2]!
    const base: DynamicFeedItemDto[] = [
      {
        id: 'dyn-1',
        kind: 'av',
        authorMid: c1.mid,
        authorName: c1.name,
        authorAvatarUrl: c1.avatar,
        pubTs: nowSec - 1_200,
        pubTimeLabel: '20分钟前',
        text: '今晚的现场收音非常干净，推荐戴耳机听副歌层次 [doge]',
        emotes: [{ text: '[doge]', url: MOCK_DYNAMIC_EMOTE_DOGE, size: 1 }],
        title: null,
        video: VIDEO_FIXTURES[0]!,
        images: [],
        forwardCount: 48,
        commentCount: 286,
        likeCount: 1_240,
        liked: false,
        orig: null,
        commentIdStr: String(VIDEO_FIXTURES[0]!.aid ?? 100_001),
        commentType: 1,
      },
      {
        id: 'dyn-draw-1',
        kind: 'draw',
        authorMid: c2.mid,
        authorName: c2.name,
        authorAvatarUrl: c2.avatar,
        pubTs: nowSec - 3_600,
        pubTimeLabel: '1小时前',
        text: '巡演后台试音随拍四张，今晚会唱 BV1MOCK001 里的那首老歌 [doge] @音乐现场',
        emotes: [{ text: '[doge]', url: MOCK_DYNAMIC_EMOTE_DOGE, size: 1 }],
        title: '巡演后台试音记录',
        hasFullArticle: true,
        video: null,
        images: [
          { url: mockPhotoDataUri('试音现场 · 01', '#1c1c1c'), width: 1280, height: 960 },
          { url: mockPhotoDataUri('吉他效果器 · 02', '#262626'), width: 1280, height: 960 },
          { url: mockPhotoDataUri('调音台推子 · 03', '#303030'), width: 1280, height: 960 },
          { url: mockPhotoDataUri('观众入场 · 04', '#222222'), width: 1280, height: 960 },
        ],
        forwardCount: 32,
        commentCount: 118,
        likeCount: 865,
        liked: false,
        orig: null,
        commentIdStr: '300011',
        commentType: 11,
      },
      {
        id: 'dyn-fwd-1',
        kind: 'forward',
        authorMid: c1.mid,
        authorName: c1.name,
        authorAvatarUrl: c1.avatar,
        pubTs: nowSec - 7_200,
        pubTimeLabel: '2小时前',
        text: '这段不插电编排太稳了，分享给大家一起听。',
        emotes: [],
        title: null,
        video: null,
        images: [],
        forwardCount: 19,
        commentCount: 64,
        likeCount: 412,
        liked: false,
        orig: {
          deleted: false,
          deletedReason: null,
          id: 'dyn-orig-av-2',
          kind: 'av',
          authorMid: c2.mid,
          authorName: c2.name,
          text: '深夜留声机精选 Live',
          emotes: [],
          video: VIDEO_FIXTURES[1]!,
          images: [],
        },
        commentIdStr: '1029384756192837465',
        commentType: 17,
      },
      {
        id: 'dyn-word-1',
        kind: 'word',
        authorMid: c3.mid,
        authorName: c3.name,
        authorAvatarUrl: c3.avatar,
        pubTs: nowSec - 14_400,
        pubTimeLabel: '4小时前',
        text: [
          '本周不插电专场歌单已经整理完毕，包含六首华语经典木吉他改编。',
          '第一首是晴天现场版，第二首是一路向北。',
          '第三首是夜曲乐队排练录影，第四首是最长的电影。',
          '第五首是花海音乐节纯享，第六首是搁浅。',
          '完整录像将在周五晚八点准时更新，欢迎大家在评论区留言想听的曲目。',
          '如果喜欢这种极简的收音风格，也欢迎收藏本合集！',
        ].join('\n'),
        emotes: [],
        title: null,
        video: null,
        images: [],
        forwardCount: 14,
        commentCount: 92,
        likeCount: 530,
        liked: false,
        orig: null,
        commentIdStr: '1029384756192837466',
        commentType: 17,
      },
      {
        id: 'dyn-fwd-deleted-1',
        kind: 'forward',
        authorMid: c3.mid,
        authorName: c3.name,
        authorAvatarUrl: c3.avatar,
        pubTs: nowSec - 28_800,
        pubTimeLabel: '8小时前',
        text: '之前收藏的一条彩排花絮，好像已经下架了。',
        emotes: [],
        title: null,
        video: null,
        images: [],
        forwardCount: 2,
        commentCount: 11,
        likeCount: 45,
        liked: false,
        orig: {
          deleted: true,
          deletedReason: '原动态已被作者删除',
          id: 'dyn-gone-1',
          kind: 'word',
          authorMid: '',
          authorName: '',
          text: '',
          emotes: [],
          video: null,
          images: [],
        },
        commentIdStr: '1029384756192837467',
        commentType: 17,
      },
      {
        id: 'dyn-live-1',
        kind: 'live',
        authorMid: c1.mid,
        authorName: c1.name,
        authorAvatarUrl: c1.avatar,
        pubTs: nowSec - 21_600,
        pubTimeLabel: '6小时前',
        text: '今晚不插电歌友会已开播，欢迎来直播间点歌！',
        emotes: [],
        title: null,
        video: null,
        images: [],
        live: {
          roomId: 21_452_505,
          title: '深夜木吉他不插电弹唱 Live',
          coverUrl: mockPhotoDataUri('深夜弹唱直播间', '#1b2838'),
          areaName: '音乐现场',
          liveStatus: 1,
          online: 8_420,
          watchedText: '3.2万人看过',
        },
        pgc: null,
        hasFullArticle: false,
        forwardCount: 15,
        commentCount: 44,
        likeCount: 620,
        liked: false,
        orig: null,
      },
      {
        id: 'dyn-pgc-1',
        kind: 'pgc',
        authorMid: c2.mid,
        authorName: c2.name,
        authorAvatarUrl: c2.avatar,
        pubTs: nowSec - 28_800,
        pubTimeLabel: '8小时前',
        text: '新番第 1 话上线啦，配乐和作画都太顶了！',
        emotes: [],
        title: null,
        video: null,
        images: [],
        live: null,
        pgc: {
          epId: 216_794,
          seasonId: 24_439,
          title: '葬送的芙莉莲 第 1 话 冒险的终点',
          coverUrl: mockPhotoDataUri('番剧剧集封面', '#23293a'),
          badge: '番剧',
          playText: '128.4万播放',
          durationText: '24:00',
        },
        hasFullArticle: false,
        forwardCount: 22,
        commentCount: 108,
        likeCount: 1_540,
        liked: false,
        orig: null,
      },
    ]

    const list = filterMid ? base.filter((item) => item.authorMid === filterMid) : base
    return list.map((item) => {
      const override = this.#dynamicLikeOverrides.get(item.id)
      if (override === undefined) return clone(item)
      const delta = override === item.liked ? 0 : override ? 1 : -1
      return {
        ...clone(item),
        liked: override,
        likeCount: Math.max(0, item.likeCount + delta),
      }
    })
  }

  #followingFeed(payload: NativeMethodMap['following.feed']['request']): NativeMethodMap['following.feed']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const nowSec = Math.floor(Date.now() / 1000)
    const timeLabels = ['20分钟前', '1小时前', '3小时前', '6小时前', '昨天', '2天前']
    const targetMid = payload.hostMid?.trim() || undefined
    const feedType = payload.feedType ?? 'video'

    let allVideos: FollowingVideoItemDto[] = VIDEO_FIXTURES.map((video, index) => ({
      ...video,
      dynamicId: `dyn-${index + 1}`,
      pubTs: nowSec - (index + 1) * 3_600,
      pubTimeLabel: timeLabels[index % timeLabels.length]!,
    }))
    if (targetMid) {
      allVideos = allVideos.filter((item) => item.authorId === targetMid)
    }

    let allDynamics = this.#buildDynamicFixtures(targetMid)
    if (feedType === 'video') {
      allDynamics = allDynamics.filter((item) => item.kind === 'av' || (item.kind === 'forward' && item.orig?.kind === 'av'))
    } else if (feedType === 'draw') {
      allDynamics = allDynamics.filter((item) => item.kind === 'draw' || item.kind === 'word')
    }

    const offsetIndex = payload.offset && payload.offset.startsWith('off-')
      ? Math.max(0, Number.parseInt(payload.offset.slice(4), 10) || 0)
      : 0
    const pageSize = 6
    const items = allVideos.slice(offsetIndex, offsetIndex + pageSize)
    const dynamics = allDynamics.slice(offsetIndex, offsetIndex + pageSize)

    const activeTotal = feedType === 'video' ? allVideos.length : allDynamics.length
    const activeLen = feedType === 'video' ? items.length : dynamics.length
    const nextIndex = offsetIndex + activeLen
    const hasMore = nextIndex < activeTotal
    return {
      items,
      dynamics,
      offset: hasMore ? `off-${nextIndex}` : '',
      hasMore,
    }
  }

  #dynamicLike(payload: NativeMethodMap['dynamic.like']['request']): NativeMethodMap['dynamic.like']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const id = payload.dynamicId.trim()
    if (!id) throw hybridError('INVALID_REQUEST', 'validation', false)
    this.#dynamicLikeOverrides.set(id, Boolean(payload.like))
    return { dynamicId: id, liked: Boolean(payload.like) }
  }

  #dynamicDetail(payload: NativeMethodMap['dynamic.detail']['request']): NativeMethodMap['dynamic.detail']['response'] {
    const id = payload.dynamicId.trim()
    if (!id) throw hybridError('INVALID_REQUEST', 'validation', false)
    if (id === '404404') {
      throw hybridError('COMMENT_AREA_NOT_FOUND', 'not_found', false)
    }
    return {
      id,
      title: '巡演后台试音完整手记',
      authorMid: '10002',
      authorName: '城市留声机',
      authorAvatarUrl: 'mock-avatar-2',
      pubTimeLabel: '2026年12月13日 19:30',
      blocks: [
        { kind: 'heading', text: '一、场地拾音与话筒摆位' },
        { kind: 'paragraph', text: '本场采用双电容心形拾音搭配现场直出，关联视频见 BV1MOCK001。' },
        { kind: 'quote', text: '好听的现场，是把房间里的呼吸感原封不动留下来。' },
        { kind: 'list', ordered: false, items: ['人声话筒：U87 直进模拟前置', '吉他拾音：12 品位立体声 XY'] },
        { kind: 'image', url: mockPhotoDataUri('拾音机位图', '#1f2937'), width: 1280, height: 720, caption: '彩排拾音实拍' },
        { kind: 'code', lang: 'json', content: '{"sampleRate":48000,"channels":2}' },
        { kind: 'divider' },
      ],
      commentIdStr: id.match(/^[0-9]+$/) ? id : '300011',
      commentType: 17,
      commentCount: 28,
      likeCount: 164,
    }
  }

  #watchLaterList(): NativeMethodMap['watchLater.list']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    return {
      total: this.#watchLater.length,
      items: [...this.#watchLater],
    }
  }

  #watchLaterAdd(payload: NativeMethodMap['watchLater.add']['request']): NativeMethodMap['watchLater.add']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const video = this.#findVideoByAidOrId({ videoId: payload.videoId ?? payload.bvid, aid: payload.aid })
    const key = video?.id ?? payload.videoId ?? payload.bvid ?? (payload.aid ? `aid-${payload.aid}` : '')
    if (!key) throw hybridError('INVALID_PAYLOAD', 'validation', false)
    if (!this.#watchLater.some((item) => item.id === key || item.bvid === key || (payload.aid && item.aid === payload.aid))) {
      const base = video ?? VIDEO_FIXTURES[0]!
      this.#watchLater.unshift({
        ...base,
        id: video ? video.id : key,
        bvid: video ? video.bvid : (payload.bvid ?? key),
        aid: video?.aid ?? payload.aid ?? base.aid,
        partId: `${video ? video.id : key}-part-1`,
        progressMs: 0,
        progressPercent: 0,
        watched: false,
        addAt: Math.floor(Date.now() / 1000),
        invalid: false,
      })
    }
    return { added: true }
  }

  #watchLaterRemove(payload: NativeMethodMap['watchLater.remove']['request']): NativeMethodMap['watchLater.remove']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const video = this.#findVideoByAidOrId(payload)
    const targetId = video?.id ?? payload.videoId ?? ''
    const targetBvid = video?.bvid ?? payload.videoId ?? ''
    const targetAid = video?.aid ?? payload.aid
    this.#watchLater = this.#watchLater.filter((item) => {
      if (targetId && item.id === targetId) return false
      if (targetBvid && item.bvid === targetBvid) return false
      if (targetAid && item.aid === targetAid) return false
      return true
    })
    return { removed: true }
  }

  #watchLaterClearViewed(): NativeMethodMap['watchLater.clearViewed']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    this.#watchLater = this.#watchLater.filter((item) => !item.watched)
    return { cleared: true }
  }

  #watchLaterClearAll(): NativeMethodMap['watchLater.clearAll']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    this.#watchLater = []
    return { cleared: true }
  }

  #historyCloudList(payload: NativeMethodMap['history.cloudList']['request']): NativeMethodMap['history.cloudList']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const pageSize = Math.max(1, Math.min(30, payload.pageSize ?? 20))
    const filterType = payload.type ?? 'all'
    let list = this.#cloudHistory.filter((item) =>
      filterType === 'all' ? true : (item.business ?? 'archive') === filterType,
    )
    if (typeof payload.viewAt === 'number' && payload.viewAt > 0) {
      list = list.filter((item) => item.watchedAt < payload.viewAt!)
    } else if (typeof payload.max === 'number' && payload.max > 0) {
      const idx = list.findIndex((item) => (item.business === 'live' ? item.roomId === payload.max : item.aid === payload.max))
      if (idx >= 0) list = list.slice(idx + 1)
    }
    const items = list.slice(0, pageSize)
    const last = items[items.length - 1]
    const hasMore = items.length < list.length
    const nextMax = last ? (last.business === 'live' ? (last.roomId ?? 0) : last.aid) : 0
    return {
      items,
      max: nextMax,
      viewAt: last?.watchedAt ?? 0,
      cursorBusiness: last?.business ?? '',
      hasMore,
    }
  }

  #historyCloudSearch(payload: NativeMethodMap['history.cloudSearch']['request']): NativeMethodMap['history.cloudSearch']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const keyword = (payload.keyword ?? '').trim()
    if (!keyword) {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    const business = payload.business ?? 'all'
    const page = Math.max(1, payload.page ?? 1)
    const pageSize = Math.max(1, Math.min(30, payload.pageSize ?? 20))
    const needle = keyword.toLowerCase()
    const matched = this.#cloudHistory.filter((item) => {
      if (business !== 'all' && (item.business ?? 'archive') !== business) return false
      return (
        item.title.toLowerCase().includes(needle)
        || item.authorName.toLowerCase().includes(needle)
        || (item.showTitle ?? '').toLowerCase().includes(needle)
      )
    })
    const start = (page - 1) * pageSize
    const items = matched.slice(start, start + pageSize)
    return {
      keyword,
      business,
      items,
      page,
      hasMore: start + items.length < matched.length,
    }
  }

  #historyCloudRemove(payload: NativeMethodMap['history.cloudRemove']['request']): NativeMethodMap['history.cloudRemove']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const rawKid = (payload.kid ?? '').trim()
    if (rawKid) {
      const normalizedKid = /^[0-9]+$/.test(rawKid) ? `archive_${rawKid}` : rawKid
      if (!/^(archive|pgc|live)_[0-9]+$/.test(normalizedKid)) {
        throw hybridError('INVALID_REQUEST', 'validation', false)
      }
      this.#cloudHistory = this.#cloudHistory.filter((item) => {
        const itemKid =
          item.kid
          ?? (item.business === 'live' ? `live_${item.roomId ?? 0}` : `${item.business ?? 'archive'}_${item.aid}`)
        return itemKid !== normalizedKid
      })
      return { removed: true }
    }
    const video = this.#findVideoByAidOrId(payload)
    const targetId = video?.id ?? payload.videoId ?? ''
    const targetAid = video?.aid ?? payload.aid
    this.#cloudHistory = this.#cloudHistory.filter((item) => {
      if (targetId && item.videoId === targetId) return false
      if (targetAid && item.aid === targetAid) return false
      return true
    })
    return { removed: true }
  }

  #historyCloudClear(): NativeMethodMap['history.cloudClear']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    this.#cloudHistory = []
    return { cleared: true }
  }

  #historyCloudShadowGet(): NativeMethodMap['history.cloudShadowGet']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    return { paused: this.#cloudHistoryPaused }
  }

  #historyCloudShadowSet(payload: NativeMethodMap['history.cloudShadowSet']['request']): NativeMethodMap['history.cloudShadowSet']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    this.#cloudHistoryPaused = Boolean(payload.paused)
    return { paused: this.#cloudHistoryPaused }
  }

  #spaceProfile(payload: NativeMethodMap['space.profile']['request']): SpaceProfileDto {
    const creator = CREATORS.find((item) => item.mid === payload.mid)
    const extra = creator ? undefined : EXTRA_SEARCH_USERS.find((item) => item.mid === payload.mid)
    const target = creator ?? extra
    if (!target) throw hybridError('SPACE_NOT_FOUND', 'source', false)
    const archiveCount = VIDEO_FIXTURES.filter((video) => video.authorId === target.mid).length
    return {
      mid: target.mid,
      name: target.name,
      avatarResourceId: target.avatar,
      sign: target.sign,
      level: target.level,
      fans: target.fans + (this.#followingMids.has(target.mid) ? 1 : 0),
      followingCount: 42,
      archiveCount,
      likeNum: creator ? creator.likes : target.fans * 4,
      topPhotoResourceId: 'mock-cover-1',
      following: this.#followingMids.has(target.mid),
    }
  }

  #buildRelationUsers(kind: 'followings' | 'followers', mid: string): SpaceRelationUserDto[] {
    const all = [...CREATORS, ...EXTRA_SEARCH_USERS].filter((entry) => entry.mid !== mid)
    const ordered = kind === 'followers' ? [...all].reverse() : all
    const nowSec = Math.floor(Date.now() / 1000)
    return ordered.map((entry, idx) => {
      const defaultFollowed = kind === 'followings' ? idx < 4 : idx === 0
      const following = this.#followingMids.has(entry.mid)
        ? true
        : this.#unfollowedMids.has(entry.mid)
          ? false
          : defaultFollowed
      const mutual = following && (idx % 2 === 0)
      return {
        mid: entry.mid,
        name: entry.name,
        avatarResourceId: entry.avatar,
        avatarUrl: entry.avatar,
        sign: entry.sign,
        following,
        mutual,
        mtime: nowSec - (idx + 1) * 3_600,
      }
    })
  }

  #spaceFollowings(payload: NativeMethodMap['space.followings']['request']): NativeMethodMap['space.followings']['response'] {
    const mid = String(payload.mid ?? '').trim()
    if (!/^[0-9]+$/.test(mid)) {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    const page = Math.max(1, payload.page ?? 1)
    const pageSize = Math.max(1, Math.min(50, payload.pageSize ?? 20))
    const keyword = (payload.keyword ?? '').trim()
    if (keyword && this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    if (mid === '999999') {
      return { items: [], page, total: 0, hasMore: false, privacyHidden: true, limitedByPrivacy: false }
    }
    const isSelf = this.#snapshot.auth.user?.id === mid
    if (!isSelf && !keyword && page > 5) {
      return { items: [], page, total: 0, hasMore: false, privacyHidden: false, limitedByPrivacy: true }
    }
    let pool = this.#buildRelationUsers('followings', mid)
    if (keyword) {
      const needle = keyword.toLowerCase()
      pool = pool.filter((u) => u.name.toLowerCase().includes(needle) || u.sign.toLowerCase().includes(needle))
    }
    const start = (page - 1) * pageSize
    const items = pool.slice(start, start + pageSize)
    return {
      items,
      page,
      total: pool.length,
      hasMore: start + items.length < pool.length,
      privacyHidden: false,
      limitedByPrivacy: false,
    }
  }

  #spaceFollowers(payload: NativeMethodMap['space.followers']['request']): NativeMethodMap['space.followers']['response'] {
    const mid = String(payload.mid ?? '').trim()
    if (!/^[0-9]+$/.test(mid)) {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    const page = Math.max(1, payload.page ?? 1)
    const pageSize = Math.max(1, Math.min(50, payload.pageSize ?? 20))
    if (mid === '999999') {
      return { items: [], page, total: 0, hasMore: false, privacyHidden: true, limitedByPrivacy: false }
    }
    const isSelf = this.#snapshot.auth.user?.id === mid
    if (!isSelf && page > 5) {
      return { items: [], page, total: 0, hasMore: false, privacyHidden: false, limitedByPrivacy: true }
    }
    const pool = this.#buildRelationUsers('followers', mid)
    const start = (page - 1) * pageSize
    const items = pool.slice(start, start + pageSize)
    return {
      items,
      page,
      total: pool.length,
      hasMore: start + items.length < pool.length,
      privacyHidden: false,
      limitedByPrivacy: false,
    }
  }

  #spaceVideos(payload: NativeMethodMap['space.videos']['request']): NativeMethodMap['space.videos']['response'] {
    const page = Math.max(1, payload.page ?? 1)
    const pageSize = Math.max(1, payload.pageSize ?? 20)
    const keyword = payload.keyword?.trim().toLowerCase() ?? ''
    let list = VIDEO_FIXTURES.filter((video) => video.authorId === payload.mid)
    if (keyword) list = list.filter((video) => video.title.toLowerCase().includes(keyword))
    list = [...list].sort((a, b) => {
      if (payload.order === 'click') return b.playCount - a.playCount
      if (payload.order === 'stow') return (b.danmakuCount ?? 0) - (a.danmakuCount ?? 0)
      return (b.pubdate ?? 0) - (a.pubdate ?? 0)
    })
    const start = (page - 1) * pageSize
    const items = list.slice(start, start + pageSize)
    return {
      mid: payload.mid,
      items,
      page,
      pageSize,
      total: list.length,
      hasMore: start + items.length < list.length,
    }
  }

  #spaceCollections(payload: NativeMethodMap['space.collections']['request']): NativeMethodMap['space.collections']['response'] {
    const mid = payload.mid.trim() || '10001'
    const page = Math.max(1, payload.page ?? 1)
    const pageSize = Math.max(1, payload.pageSize ?? 20)
    const all: SpaceCollectionSummaryDto[] = [
      {
        kind: 'season',
        id: 5001,
        mid,
        title: '不插电现场精选合集',
        coverUrl: 'mock-cover-1',
        coverResourceId: 'mock-cover-1',
        description: '收录高质量不插电演出现场录影。',
        total: 6,
        updatedAt: 1_710_100_000,
      },
      {
        kind: 'season',
        id: 5002,
        mid,
        title: '乐队排练室全记录',
        coverUrl: 'mock-cover-3',
        coverResourceId: 'mock-cover-3',
        description: '排练室多机位直出与分轨混音演示。',
        total: 4,
        updatedAt: 1_709_800_000,
      },
      {
        kind: 'series',
        id: 6001,
        mid,
        title: '深夜原声吉他系列',
        coverUrl: 'mock-cover-5',
        coverResourceId: 'mock-cover-5',
        description: '精选木吉他弹唱与指弹改编视频。',
        total: 5,
        updatedAt: 1_709_500_000,
      },
    ]
    const start = (page - 1) * pageSize
    const items = all.slice(start, start + pageSize)
    return {
      items,
      page,
      pageSize,
      total: all.length,
      hasMore: start + items.length < all.length,
    }
  }

  #spaceCollectionArchives(
    payload: NativeMethodMap['space.collectionArchives']['request'],
  ): NativeMethodMap['space.collectionArchives']['response'] {
    const page = Math.max(1, payload.page ?? 1)
    const pageSize = Math.max(1, payload.pageSize ?? 20)
    const pool = payload.kind === 'series' ? VIDEO_FIXTURES.slice(4, 9) : VIDEO_FIXTURES.slice(0, 6)
    const start = (page - 1) * pageSize
    const items = pool.slice(start, start + pageSize)
    const title =
      payload.kind === 'series'
        ? '深夜原声吉他系列'
        : payload.id === 5002
          ? '乐队排练室全记录'
          : '不插电现场精选合集'
    return {
      kind: payload.kind,
      id: payload.id,
      title,
      items,
      page,
      pageSize,
      total: pool.length,
      hasMore: start + items.length < pool.length,
    }
  }

  #spaceDynamics(payload: NativeMethodMap['space.dynamics']['request']): NativeMethodMap['space.dynamics']['response'] {
    const mid = payload.mid.trim()
    let all = this.#buildDynamicFixtures(mid)
    if (all.length === 0) {
      all = this.#buildDynamicFixtures()
    }
    const offsetIndex = payload.offset && payload.offset.startsWith('off-')
      ? Math.max(0, Number.parseInt(payload.offset.slice(4), 10) || 0)
      : 0
    const pageSize = 5
    const items = all.slice(offsetIndex, offsetIndex + pageSize)
    const nextIndex = offsetIndex + items.length
    const hasMore = nextIndex < all.length
    return {
      items,
      offset: hasMore ? `off-${nextIndex}` : '',
      hasMore,
    }
  }

  #messagesUnreadQuery(): NativeMethodMap['messages.unread']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    return { ...this.#messagesUnread }
  }

  #messagesPage(
    kind: 'reply' | 'at' | 'like' | 'system',
    payload: { cursorId?: number; cursorTime?: number; cursor?: number },
  ): NativeMethodMap['messages.reply']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const nowSec = Math.floor(Date.now() / 1000)
    const resolveLiked = (replyType: number, oidStr: string, rpid: number, fallback: boolean): boolean =>
      this.#likedCommentKeys.get(`${replyType}:${oidStr}:${rpid}`) ?? fallback
    const aid0 = VIDEO_FIXTURES[0]!.aid ?? 100_001
    const aid1 = VIDEO_FIXTURES[1]!.aid ?? 100_002
    const aid2 = VIDEO_FIXTURES[2]!.aid ?? 100_003
    const byKind: Record<'reply' | 'at' | 'like' | 'system', MessageItemDto[]> = {
      reply: [
        {
          id: 9001,
          kind: 'reply',
          actorMid: '10002',
          actorName: '吉他手小王',
          actorAvatarUrl: 'mock-avatar-2',
          extraActorsCount: 0,
          title: null,
          content: '确实，02:18 切进副歌那一段的混音层次特别干净！',
          sourceExcerpt: '这段现场的鼓组收音质感太好了',
          time: nowSec - 720,
          target: {
            kind: 'video',
            bvid: VIDEO_FIXTURES[0]!.id,
            aid: aid0,
            oidStr: String(aid0),
            replyType: 1,
            rpid: 1001,
            rootRpid: 1001,
            title: VIDEO_FIXTURES[0]!.title,
            coverUrl: VIDEO_FIXTURES[0]!.coverResourceId,
            uri: `https://www.bilibili.com/video/${VIDEO_FIXTURES[0]!.bvid}`,
            liked: resolveLiked(1, String(aid0), 1001, false),
          },
        },
        {
          id: 9002,
          kind: 'reply',
          actorMid: '10003',
          actorName: '深夜放映室',
          actorAvatarUrl: 'mock-avatar-3',
          extraActorsCount: 0,
          title: null,
          content: '谢谢喜欢，下周会把完整版合集整理出来。',
          sourceExcerpt: '求这份现场歌单的完整合集！',
          time: nowSec - 7_200,
          target: {
            kind: 'video',
            bvid: VIDEO_FIXTURES[1]!.id,
            aid: aid1,
            oidStr: String(aid1),
            replyType: 1,
            rpid: 1002,
            rootRpid: 1002,
            title: VIDEO_FIXTURES[1]!.title,
            coverUrl: VIDEO_FIXTURES[1]!.coverResourceId,
            uri: `https://www.bilibili.com/video/${VIDEO_FIXTURES[1]!.bvid}`,
            liked: resolveLiked(1, String(aid1), 1002, true),
          },
        },
        {
          id: 9003,
          kind: 'reply',
          actorMid: '10002',
          actorName: '城市留声机',
          actorAvatarUrl: 'mock-avatar-2',
          extraActorsCount: 0,
          title: null,
          content: '动态里的不插电试音段落超治愈！',
          sourceExcerpt: '今晚排练室试音片段上线',
          time: nowSec - 10_800,
          target: {
            kind: 'dynamic',
            bvid: null,
            aid: null,
            oidStr: '9876543210123456789',
            replyType: 17,
            rpid: 2002,
            rootRpid: 2001,
            title: '今晚排练室试音片段上线',
            coverUrl: null,
            uri: 'https://t.bilibili.com/9876543210123456789',
            liked: resolveLiked(17, '9876543210123456789', 2002, false),
          },
        },
      ],
      at: [
        {
          id: 9101,
          kind: 'at',
          actorMid: '10001',
          actorName: '音乐现场',
          actorAvatarUrl: 'mock-avatar-1',
          extraActorsCount: 0,
          title: null,
          content: '@喵春 来看这场新的不插电现场！',
          sourceExcerpt: null,
          time: nowSec - 3_600,
          target: {
            kind: 'video',
            bvid: VIDEO_FIXTURES[2]!.id,
            aid: aid2,
            oidStr: String(aid2),
            replyType: 1,
            rpid: 1003,
            rootRpid: 1003,
            title: VIDEO_FIXTURES[2]!.title,
            coverUrl: VIDEO_FIXTURES[2]!.coverResourceId,
            uri: `https://www.bilibili.com/video/${VIDEO_FIXTURES[2]!.bvid}`,
            liked: resolveLiked(1, String(aid2), 1003, false),
          },
        },
      ],
      like: [
        {
          id: 9201,
          kind: 'like',
          actorMid: '10002',
          actorName: '城市留声机',
          actorAvatarUrl: 'mock-avatar-2',
          extraActorsCount: 5,
          title: null,
          content: '赞了你的评论',
          sourceExcerpt: '这段现场的吉他扫弦太舒服了',
          time: nowSec - 1_800,
          target: {
            kind: 'video',
            bvid: VIDEO_FIXTURES[0]!.id,
            aid: aid0,
            oidStr: String(aid0),
            replyType: 1,
            rpid: 1001,
            rootRpid: 1001,
            title: VIDEO_FIXTURES[0]!.title,
            coverUrl: VIDEO_FIXTURES[0]!.coverResourceId,
            uri: `https://www.bilibili.com/video/${VIDEO_FIXTURES[0]!.bvid}`,
            liked: false,
          },
        },
      ],
      system: [
        {
          id: 9301,
          kind: 'system',
          actorMid: null,
          actorName: '系统通知',
          actorAvatarUrl: null,
          extraActorsCount: 0,
          title: '账号安全提醒',
          content: '你的 Bilibili 账号近期已完成新设备登录验证，如非本人操作请及时检查账号安全设置。',
          sourceExcerpt: null,
          time: nowSec - 86_400,
          target: null,
        },
      ],
    }
    const items = payload.cursorId || payload.cursor ? [] : byKind[kind]
    return {
      items,
      cursorId: null,
      cursorTime: null,
      hasMore: false,
    }
  }

  #blocklistAddKeyword(payload: NativeMethodMap['blocklist.addKeyword']['request']): ContentBlocklistDto {
    const pattern = (payload.pattern ?? '').trim()
    const isRegex = Boolean(payload.isRegex)
    const check = validateBlocklistPattern(pattern, isRegex)
    if (!check.ok) {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    const lowered = pattern.toLowerCase()
    const exists = this.#blocklist.keywords.some(
      (rule) => rule.isRegex === isRegex && rule.pattern.toLowerCase() === lowered,
    )
    if (!exists) {
      if (this.#blocklist.keywords.length >= MAX_BLOCKED_KEYWORDS) {
        throw hybridError('INVALID_REQUEST', 'validation', false)
      }
      this.#blocklist.keywords.unshift({
        id: `kw-${++this.#blocklistSequence}`,
        pattern,
        isRegex,
        createdAt: Date.now(),
      })
    }
    return clone(this.#blocklist)
  }

  #blocklistRemoveKeyword(payload: NativeMethodMap['blocklist.removeKeyword']['request']): ContentBlocklistDto {
    const id = (payload.id ?? '').trim()
    this.#blocklist.keywords = this.#blocklist.keywords.filter((rule) => rule.id !== id)
    return clone(this.#blocklist)
  }

  #blocklistAddUp(payload: NativeMethodMap['blocklist.addUp']['request']): ContentBlocklistDto {
    const mid = (payload.mid ?? '').trim()
    if (!mid) {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    const name = (payload.name ?? '').trim() || `UID ${mid}`
    const existing = this.#blocklist.ups.find((up) => up.mid === mid)
    if (existing) {
      existing.name = name
    } else {
      if (this.#blocklist.ups.length >= MAX_BLOCKED_UPS) {
        throw hybridError('INVALID_REQUEST', 'validation', false)
      }
      this.#blocklist.ups.unshift({
        mid,
        name,
        createdAt: Date.now(),
      })
    }
    return clone(this.#blocklist)
  }

  #blocklistRemoveUp(payload: NativeMethodMap['blocklist.removeUp']['request']): ContentBlocklistDto {
    const mid = (payload.mid ?? '').trim()
    this.#blocklist.ups = this.#blocklist.ups.filter((up) => up.mid !== mid)
    return clone(this.#blocklist)
  }

  #resolveCid(payload: { cid?: number | string; partId?: string }): number {
    const raw = payload.cid ?? payload.partId ?? 1001
    return typeof raw === 'number' ? raw : Number.parseInt(String(raw).replace(/\D+/g, ''), 10) || 1001
  }

  #danmakuList(payload: NativeMethodMap['danmaku.list']['request']): NativeMethodMap['danmaku.list']['response'] {
    const numeric = this.#resolveCid(payload)
    const base: DanmakuItemDto[] = [
      { id: `${numeric}-1`, timeMs: 1_500, mode: 1, fontSize: 25, color: '#ffffff', timestamp: 1_710_000_100, text: '前排听歌打卡' },
      { id: `${numeric}-2`, timeMs: 4_200, mode: 5, fontSize: 25, color: '#ffd966', timestamp: 1_710_000_200, text: '高能预警！' },
      { id: `${numeric}-3`, timeMs: 8_800, mode: 1, fontSize: 25, color: '#ffffff', timestamp: 1_710_000_300, text: '这个现场音质太通透了' },
      { id: `${numeric}-4`, timeMs: 14_000, mode: 4, fontSize: 22, color: '#e6e6e6', timestamp: 1_710_000_400, text: '吉他 solo 封神' },
    ]
    const extra = this.#sentDanmaku.get(numeric) ?? []
    const items = [...base, ...extra].sort((a, b) => a.timeMs - b.timeMs)
    return { cid: numeric, items }
  }

  #danmakuSend(payload: NativeMethodMap['danmaku.send']['request']): NativeMethodMap['danmaku.send']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const text = payload.text.trim()
    if (!text || text.length > 100) {
      throw hybridError('INVALID_PAYLOAD', 'validation', false)
    }
    const cid = this.#resolveCid(payload)
    const dmid = `dm-${++this.#danmakuSequence}`
    const item: DanmakuItemDto = {
      id: dmid,
      timeMs: Math.max(0, Math.round(payload.timeMs)),
      mode: payload.mode ?? 1,
      fontSize: payload.fontSize ?? 25,
      color: normalizeDanmakuColor(payload.color),
      timestamp: Math.floor(Date.now() / 1000),
      text,
    }
    const list = this.#sentDanmaku.get(cid) ?? []
    list.push(item)
    this.#sentDanmaku.set(cid, list)
    return { cid, dmid, item }
  }

  #chaptersFor(payload: { videoId?: string; bvid?: string; cid?: number | string; partId?: string }, cid: number): VideoChapterDto[] {
    const hasFixtureChapters =
      cid === 11
      || cid === 1001
      || payload.videoId === 'video-1'
      || payload.bvid === 'BV1MOCK001'
      || payload.partId === 'video-1-part-1'
    if (!hasFixtureChapters) return []
    return [
      { title: '前奏', fromMs: 0, toMs: 45_000 },
      { title: '主歌 · 晴天', fromMs: 45_000, toMs: 100_000 },
      { title: '副歌', fromMs: 100_000, toMs: 165_000 },
      { title: '尾奏', fromMs: 165_000, toMs: 240_000 },
    ]
  }

  #videoChapters(payload: NativeMethodMap['video.chapters']['request']): NativeMethodMap['video.chapters']['response'] {
    const cid = this.#resolveCid(payload)
    return {
      cid,
      chapters: this.#chaptersFor(payload, cid),
    }
  }

  #videoVideoshot(payload: NativeMethodMap['video.videoshot']['request']): NativeMethodMap['video.videoshot']['response'] {
    const cid = this.#resolveCid(payload)
    if (cid === 999_999) {
      return {
        available: false,
        imgXLen: 10,
        imgYLen: 10,
        imgXSize: 160,
        imgYSize: 90,
        images: [],
        index: [],
      }
    }
    return {
      available: true,
      imgXLen: 10,
      imgYLen: 10,
      imgXSize: 160,
      imgYSize: 90,
      images: [MOCK_VIDEOSHOT_SPRITE],
      index: [0, 20, 40, 60, 90, 120, 150, 180, 210, 230],
    }
  }

  #videoTags(_payload: NativeMethodMap['video.tags']['request']): NativeMethodMap['video.tags']['response'] {
    return {
      tags: [
        { tagId: 1001, tagName: '原创音乐' },
        { tagId: 1002, tagName: '现场Live' },
        { tagId: 1003, tagName: '吉他指弹' },
        { tagId: 1004, tagName: '高清MV' },
      ],
    }
  }

  #subtitlesList(payload: NativeMethodMap['subtitles.list']['request']): NativeMethodMap['subtitles.list']['response'] {
    const cid = this.#resolveCid(payload)
    const chapters = this.#chaptersFor(payload, cid)
    if (this.#snapshot.auth.status !== 'authenticated') {
      return { cid, needLogin: true, tracks: [], ...(chapters.length > 0 ? { chapters } : {}) }
    }
    return {
      cid,
      needLogin: false,
      ...(chapters.length > 0 ? { chapters } : {}),
      tracks: [
        {
          id: `${cid}-zh-cn`,
          lan: 'zh-CN',
          lanDoc: '中文（简体）',
          isAi: false,
          subtitleUrl: `https://aisubtitle.hdslb.com/bfs/subtitle/mock-${cid}-zh-CN.json`,
        },
        {
          id: `${cid}-ai-zh`,
          lan: 'ai-zh',
          lanDoc: '中文（自动生成）',
          isAi: true,
          subtitleUrl: `https://aisubtitle.hdslb.com/bfs/subtitle/mock-${cid}-ai-zh.json`,
        },
      ],
    }
  }

  #subtitlesFetch(payload: NativeMethodMap['subtitles.fetch']['request']): NativeMethodMap['subtitles.fetch']['response'] {
    const url = payload.url.trim()
    if (!url || !url.startsWith('https://')) throw hybridError('INVALID_PAYLOAD', 'validation', false)
    const isAi = url.includes('ai-zh')
    const lines = isAi
      ? ['（前奏木吉他进入）', '故事的小黄花 从出生那年就飘着', '童年的荡秋千 随记忆一直晃到现在', '吹着前奏望着天空', '我想起花瓣试着掉落', '为你翘课的那一天 花落的那一天', '教室的那一间 我怎么看不见', '消失的下雨天 我好想再淋一遍']
      : ['故事的小黄花 从出生那年就飘着', '童年的荡秋千 随记忆一直晃到现在', 'Re So So Si Do Si La', 'So La Si Si Si Si La Si La So', '吹着前奏望着天空 我想起花瓣试着掉落', '为你翘课的那一天 花落的那一天', '教室的那一间 我怎么看不见', '消失的下雨天 我好想再淋一遍']
    const cues: SubtitleCueDto[] = lines.map((text, index) => ({
      index,
      fromMs: 1_000 + index * 5_500,
      toMs: 5_800 + index * 5_500,
      text,
    }))
    return { url, cues }
  }

  #bookmarkBucketKey(videoId: string, partId?: string | null): string {
    return `${videoId.trim()}::${(partId ?? '').trim()}`
  }

  #formatBookmarkTime(ms: number): string {
    const totalSeconds = Math.max(0, Math.floor(ms / 1_000))
    const m = Math.floor(totalSeconds / 60)
    const s = totalSeconds % 60
    return `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`
  }

  #bookmarksList(payload: NativeMethodMap['bookmarks.list']['request']): NativeMethodMap['bookmarks.list']['response'] {
    const videoId = payload.videoId.trim()
    if (!videoId) throw hybridError('INVALID_PAYLOAD', 'validation', false)
    const key = this.#bookmarkBucketKey(videoId, payload.partId)
    return { videoId, items: [...(this.#bookmarks.get(key) ?? [])] }
  }

  #bookmarksSave(payload: NativeMethodMap['bookmarks.save']['request']): NativeMethodMap['bookmarks.save']['response'] {
    const videoId = payload.videoId.trim()
    const startMs = Math.max(0, Math.round(payload.startMs))
    const endMs = Math.max(0, Math.round(payload.endMs))
    if (!videoId || endMs <= startMs || endMs - startMs < 100) {
      throw hybridError('INVALID_PAYLOAD', 'validation', false)
    }
    const partId = payload.partId?.trim() || null
    const rawLabel = (payload.label ?? '').trim()
    const label = rawLabel ? [...rawLabel].slice(0, 40).join('') : `片段 ${this.#formatBookmarkTime(startMs)}–${this.#formatBookmarkTime(endMs)}`
    const key = this.#bookmarkBucketKey(videoId, partId)
    const item: PracticeBookmarkDto = {
      id: `bm-${++this.#bookmarkSequence}`,
      videoId,
      partId,
      label,
      startMs,
      endMs,
      createdAt: Math.floor(Date.now() / 1000),
    }
    let list = [...(this.#bookmarks.get(key) ?? []), item]
    if (list.length > 50) {
      list.sort((a, b) => a.createdAt - b.createdAt)
      list = list.slice(list.length - 50)
    }
    list.sort((a, b) => a.startMs - b.startMs || a.endMs - b.endMs || a.createdAt - b.createdAt)
    this.#bookmarks.set(key, list)
    return { item, items: [...list] }
  }

  #bookmarksRemove(payload: NativeMethodMap['bookmarks.remove']['request']): NativeMethodMap['bookmarks.remove']['response'] {
    const id = payload.id.trim()
    if (!id) throw hybridError('INVALID_PAYLOAD', 'validation', false)
    let targetKey = payload.videoId ? this.#bookmarkBucketKey(payload.videoId, payload.partId) : ''
    if (!targetKey || !this.#bookmarks.has(targetKey)) {
      for (const [k, entries] of this.#bookmarks.entries()) {
        if (entries.some((entry) => entry.id === id)) {
          targetKey = k
          break
        }
      }
    }
    const list = (this.#bookmarks.get(targetKey) ?? []).filter((entry) => entry.id !== id)
    if (targetKey) this.#bookmarks.set(targetKey, list)
    return { removedId: id, items: [...list] }
  }

  #searchSuggest(payload: NativeMethodMap['search.suggest']['request']): NativeMethodMap['search.suggest']['response'] {
    const term = payload.term.trim()
    if (!term) return { term: '', items: [] }
    const candidates = [`${term} 现场版`, `${term} Live`, `${term} 翻唱`, `${term} 伴奏`]
    return { term, items: candidates }
  }

  #searchHistoryAdd(payload: NativeMethodMap['search.history.add']['request']): NativeMethodMap['search.history.add']['response'] {
    const keyword = payload.keyword.trim()
    if (keyword) {
      this.#searchHistory = [keyword, ...this.#searchHistory.filter((item) => item !== keyword)].slice(0, 20)
    }
    return { items: [...this.#searchHistory] }
  }

  #searchHistoryRemove(payload: NativeMethodMap['search.history.remove']['request']): NativeMethodMap['search.history.remove']['response'] {
    this.#searchHistory = this.#searchHistory.filter((item) => item !== payload.keyword)
    return { items: [...this.#searchHistory] }
  }

  #historyUpsert(payload: NativeMethodMap['history.upsert']['request']): NativeMethodMap['history.upsert']['response'] {
    const videoId = payload.videoId.trim()
    if (!videoId) throw hybridError('INVALID_PAYLOAD', 'validation', false)
    const fixture = this.#findVideo(videoId)
    const existing = this.#watchHistory.find((entry) => entry.videoId === videoId)
    const item: WatchHistoryItemDto = {
      videoId,
      partId: payload.partId !== undefined ? payload.partId : (existing?.partId ?? null),
      title: payload.title ?? existing?.title ?? fixture?.title ?? videoId,
      authorName: payload.authorName ?? existing?.authorName ?? fixture?.creator ?? '',
      authorId: payload.authorId !== undefined ? payload.authorId : (existing?.authorId ?? fixture?.authorId ?? null),
      coverResourceId: payload.coverResourceId ?? payload.coverUrl ?? existing?.coverResourceId ?? fixture?.coverResourceId ?? '',
      durationMs: payload.durationMs ?? existing?.durationMs ?? fixture?.durationMs ?? 0,
      positionMs: payload.positionMs ?? existing?.positionMs ?? 0,
      watchedAt: payload.watchedAt ?? Math.floor(Date.now() / 1000),
    }
    this.#watchHistory = [item, ...this.#watchHistory.filter((entry) => entry.videoId !== videoId)].slice(0, 100)
    return { item, items: [...this.#watchHistory] }
  }

  #historyRemove(payload: NativeMethodMap['history.remove']['request']): NativeMethodMap['history.remove']['response'] {
    this.#watchHistory = this.#watchHistory.filter((entry) => entry.videoId !== payload.videoId)
    return { items: [...this.#watchHistory] }
  }

  #createFolder(payload: NativeMethodMap['favorite.createFolder']['request']): NativeMethodMap['favorite.createFolder']['response'] {
    const parent = findNode(this.#snapshot.favorites, payload.parentId)
    if (!parent) throw hybridError('FOLDER_NOT_FOUND', 'storage', false)
    const name = payload.name.trim()
    if (!name) throw hybridError('FOLDER_NAME_REQUIRED', 'validation', false)
    const nodeId = `folder-created-${++this.#folderSequence}`
    parent.children.push({ id: nodeId, name, children: [], videoIds: [] })
    return { nodeId, revision: this.#bump('favorite.treeChanged', this.#snapshot.favorites) }
  }

  #toggleFavorite(payload: { folderId: string; videoId: string }, add: boolean): { revision: string } {
    const folder = findNode(this.#snapshot.favorites, payload.folderId)
    if (!folder) throw hybridError('FOLDER_NOT_FOUND', 'storage', false)
    folder.videoIds = add
      ? Array.from(new Set([...folder.videoIds, payload.videoId]))
      : folder.videoIds.filter((id) => id !== payload.videoId)
    if (add && !this.#snapshot.favoriteVideos.some((video) => video.id === payload.videoId)) {
      const source = VIDEO_FIXTURES.find((video) => video.id === payload.videoId || video.bvid === payload.videoId)
      if (source) this.#snapshot.favoriteVideos.push({ id: source.id, bvid: source.bvid, title: source.title, creator: source.creator, durationMs: source.durationMs, coverResourceId: source.coverResourceId })
    }
    return { revision: this.#bump('favorite.treeChanged', this.#snapshot.favorites) }
  }

  #renameFolder(payload: NativeMethodMap['favorite.renameNode']['request']): { revision: string } {
    const folder = findNode(this.#snapshot.favorites, payload.nodeId)
    if (!folder) throw hybridError('FOLDER_NOT_FOUND', 'storage', false)
    folder.name = payload.name.trim()
    return { revision: this.#bump('favorite.treeChanged', this.#snapshot.favorites) }
  }

  #deleteFolder(nodeId: string): { revision: string } {
    if (!removeNode(this.#snapshot.favorites, nodeId)) throw hybridError('FOLDER_NOT_FOUND', 'storage', false)
    return { revision: this.#bump('favorite.treeChanged', this.#snapshot.favorites) }
  }

  #queueSave(payload: NativeMethodMap['queue.save']['request']): NativeMethodMap['queue.save']['response'] {
    const valid = (payload.items ?? [])
      .filter((item) => typeof item?.videoId === 'string' && item.videoId.trim().length > 0)
      .slice(0, 100)
      .map((item) => ({
        videoId: item.videoId.trim(),
        partId: typeof item.partId === 'string' ? item.partId : '',
        title: typeof item.title === 'string' ? item.title : item.videoId.trim(),
        authorName: typeof item.authorName === 'string' ? item.authorName : '',
        authorId: item.authorId ?? null,
        coverId: item.coverId ?? null,
        durationMs: typeof item.durationMs === 'number' && Number.isFinite(item.durationMs) ? Math.max(0, Math.round(item.durationMs)) : 0,
      }))
    const clampedIndex = valid.length === 0
      ? -1
      : Math.max(-1, Math.min(valid.length - 1, Math.trunc(payload.currentIndex ?? -1)))
    const playMode = payload.playMode === 'single' || payload.playMode === 'loop' || payload.playMode === 'shuffle'
      ? payload.playMode
      : 'order'
    this.#savedQueue = { items: valid, currentIndex: clampedIndex, playMode }
    return { savedCount: valid.length }
  }

  #localLyricsScopeKey(videoId: string, partId?: string): string {
    const cleanVideo = videoId.trim()
    const cleanPart = partId?.trim() ?? ''
    return cleanPart ? `${cleanVideo}::${cleanPart}` : cleanVideo
  }

  #subtitlesLocalGet(payload: NativeMethodMap['subtitles.local.get']['request']): NativeMethodMap['subtitles.local.get']['response'] {
    const key = this.#localLyricsScopeKey(payload.videoId, payload.partId)
    const found = this.#localLyrics.get(key)
    return { item: found ? clone(found) : null }
  }

  #subtitlesLocalSave(payload: NativeMethodMap['subtitles.local.save']['request']): NativeMethodMap['subtitles.local.save']['response'] {
    const videoId = payload.videoId.trim()
    if (!videoId || !Array.isArray(payload.cues) || payload.cues.length === 0 || payload.cues.length > 5_000) {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    const partId = payload.partId?.trim() || null
    const scopeKey = this.#localLyricsScopeKey(videoId, partId ?? undefined)
    const label = (payload.label || '本地歌词').trim().slice(0, 80)
    const entry: StoredLocalLyricsDto = {
      scopeKey,
      videoId,
      partId,
      label,
      format: payload.format === 'srt' ? 'srt' : 'lrc',
      cues: payload.cues.slice(0, 5_000).map((c, index) => ({
        index,
        fromMs: Math.max(0, Math.round(c.fromMs)),
        toMs: Math.max(Math.round(c.fromMs), Math.round(c.toMs)),
        text: String(c.text ?? '').slice(0, 500),
      })),
      ...(payload.secondaryCues && payload.secondaryCues.length > 0
        ? {
            secondaryCues: payload.secondaryCues.slice(0, 5_000).map((c, index) => ({
              index,
              fromMs: Math.max(0, Math.round(c.fromMs)),
              toMs: Math.max(Math.round(c.fromMs), Math.round(c.toMs)),
              text: String(c.text ?? '').slice(0, 500),
            })),
          }
        : {}),
      updatedAt: Date.now(),
    }
    this.#localLyrics.set(scopeKey, entry)
    // Deterministic 50-scope LRU eviction
    if (this.#localLyrics.size > 50) {
      const sorted = [...this.#localLyrics.entries()].sort((a, b) => a[1].updatedAt - b[1].updatedAt)
      while (this.#localLyrics.size > 50 && sorted.length > 0) {
        const [evictKey] = sorted.shift()!
        this.#localLyrics.delete(evictKey)
      }
    }
    return { item: clone(entry) }
  }

  #subtitlesLocalRemove(payload: NativeMethodMap['subtitles.local.remove']['request']): NativeMethodMap['subtitles.local.remove']['response'] {
    const key = this.#localLyricsScopeKey(payload.videoId, payload.partId)
    return { removed: this.#localLyrics.delete(key) }
  }

  #sanitizeAudioSceneNode(raw: AudioSceneNodeDto): AudioSceneNodeDto {
    const pluginId = typeof raw.pluginId === 'string' ? raw.pluginId.trim() : ''
    const nodeId = typeof raw.nodeId === 'string' ? raw.nodeId.trim() : ''
    if (!pluginId || !nodeId || pluginId.length > 128 || nodeId.length > 128 || pluginId === '$host') {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    let parameters: Record<string, number> | undefined
    if (raw.parameters && typeof raw.parameters === 'object') {
      const entries = Object.entries(raw.parameters)
      if (entries.length > 64) throw hybridError('INVALID_REQUEST', 'validation', false)
      parameters = {}
      for (const [key, value] of entries) {
        if (!key || key.length > 64 || typeof value !== 'number' || !Number.isFinite(value)) {
          throw hybridError('INVALID_REQUEST', 'validation', false)
        }
        parameters[key] = value
      }
    }
    let configuration: Record<string, unknown> | undefined
    if (raw.configuration && typeof raw.configuration === 'object' && !Array.isArray(raw.configuration)) {
      const serialized = JSON.stringify(raw.configuration)
      if (serialized.length > 8192) throw hybridError('INVALID_REQUEST', 'validation', false)
      configuration = JSON.parse(serialized) as Record<string, unknown>
    }
    return {
      pluginId,
      nodeId,
      ...(parameters ? { parameters } : {}),
      ...(configuration ? { configuration } : {}),
    }
  }

  #audioScenesSave(payload: NativeMethodMap['audioScenes.save']['request']): NativeMethodMap['audioScenes.save']['response'] {
    const name = typeof payload.name === 'string' ? payload.name.replace(/[\u0000-\u001f\u007f]/g, '').trim() : ''
    if ([...name].length < 1 || [...name].length > 32) {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    if (!Array.isArray(payload.nodes) || payload.nodes.length < 1 || payload.nodes.length > 16) {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    const nodes = payload.nodes.map((node) => this.#sanitizeAudioSceneNode(node))
    const now = Date.now()
    const normalizedName = name.toLowerCase()
    const existingIndex = this.#audioScenes.findIndex(
      (scene) => (payload.id && scene.id === payload.id) || scene.name.trim().toLowerCase() === normalizedName,
    )

    let saved: AudioSceneDto
    if (existingIndex >= 0) {
      const prev = this.#audioScenes[existingIndex]!
      saved = {
        id: prev.id,
        name,
        createdAt: prev.createdAt,
        updatedAt: Math.max(now, prev.updatedAt + 1),
        nodes,
      }
      this.#audioScenes.splice(existingIndex, 1, saved)
    } else {
      if (this.#audioScenes.length >= 20) {
        throw hybridError('INVALID_REQUEST', 'validation', false)
      }
      saved = {
        id: `scene-${++this.#audioSceneSequence}`,
        name,
        createdAt: now,
        updatedAt: now,
        nodes,
      }
      this.#audioScenes.push(saved)
    }
    this.#audioScenes.sort((a, b) => b.updatedAt - a.updatedAt)
    return { item: clone(saved), items: clone(this.#audioScenes) }
  }

  #audioScenesRemove(payload: NativeMethodMap['audioScenes.remove']['request']): NativeMethodMap['audioScenes.remove']['response'] {
    const before = this.#audioScenes.length
    this.#audioScenes = this.#audioScenes.filter((scene) => scene.id !== payload.id)
    return { removed: this.#audioScenes.length < before, items: clone(this.#audioScenes) }
  }

  #diagnosticsSummary(): NativeMethodMap['diagnostics.summary']['response'] {
    const countFolders = (node: FavoriteNodeDto): number =>
      node.children.reduce((acc, child) => acc + 1 + countFolders(child), 0)
    const bookmarksCount = [...this.#bookmarks.values()].reduce((acc, list) => acc + list.length, 0)
    return {
      appName: 'MiaoMusic',
      appVersion: '1.0.0',
      platform: this.#snapshot.platform,
      storageBytes: this.#snapshot.storage.totalBytes,
      counts: {
        folders: countFolders(this.#snapshot.favorites),
        favoriteVideos: this.#snapshot.favoriteVideos.length,
        watchHistory: this.#watchHistory.length,
        bookmarks: bookmarksCount,
        audioScenes: this.#audioScenes.length,
        localLyrics: this.#localLyrics.size,
      },
      plugins: [],
    }
  }

  #libraryExportJson(): NativeMethodMap['library.exportJson']['response'] {
    const mapFolder = (node: FavoriteNodeDto): { name: string; videoIds: string[]; children: unknown[] } => ({
      name: node.name,
      videoIds: [...node.videoIds],
      children: node.children.map(mapFolder),
    })
    const countFolders = (node: FavoriteNodeDto): number =>
      node.children.reduce((acc, child) => acc + 1 + countFolders(child), 0)
    const allBookmarks = [...this.#bookmarks.values()].flat()
    const payload = {
      schemaVersion: 1,
      app: 'MiaoMusic',
      exportedAt: new Date().toISOString(),
      favorites: {
        rootName: this.#snapshot.favorites.name,
        videoIds: [...this.#snapshot.favorites.videoIds],
        children: this.#snapshot.favorites.children.map(mapFolder),
      },
      videos: this.#snapshot.favoriteVideos.map((video) => ({
        videoId: video.id,
        bvid: video.bvid,
        title: video.title,
        creator: video.creator,
        durationMs: video.durationMs,
        coverUrl: video.coverResourceId,
      })),
      bookmarks: allBookmarks.map((bm) => ({
        videoId: bm.videoId,
        partId: bm.partId,
        label: bm.label,
        startMs: bm.startMs,
        endMs: bm.endMs,
        createdAt: bm.createdAt,
      })),
      ...(this.#audioScenes.length > 0 ? { audioScenes: clone(this.#audioScenes) } : {}),
    }
    const content = JSON.stringify(payload, null, 2)
    return {
      filename: 'miaomusic-backup-mock.miaomusic.json',
      mimeType: 'application/json',
      content,
      stats: {
        folders: countFolders(this.#snapshot.favorites),
        videos: payload.videos.length,
        bookmarks: payload.bookmarks.length,
        audioScenes: this.#audioScenes.length,
      },
    }
  }

  #libraryExportM3u8(payload: NativeMethodMap['library.exportM3u8']['request']): NativeMethodMap['library.exportM3u8']['response'] {
    const folder = findNode(this.#snapshot.favorites, payload.nodeId)
    if (!folder) throw hybridError('FOLDER_NOT_FOUND', 'storage', false)
    const clean = (value: string) => value.replace(/[\r\n]+/g, ' ').trim()
    const lines = ['#EXTM3U', `#PLAYLIST:${clean(folder.name)}`]
    let count = 0
    for (const vid of folder.videoIds) {
      const meta = this.#snapshot.favoriteVideos.find((v) => v.id === vid || v.bvid === vid)
        ?? this.#findVideo(vid)
      const bvid = meta?.bvid || vid
      const durationSec = Math.max(0, Math.round((meta?.durationMs ?? 0) / 1000))
      const creator = clean(meta?.creator ?? '')
      const title = clean(meta?.title ?? bvid)
      const display = creator ? `${creator} - ${title}` : title
      lines.push(`#EXTINF:${durationSec},${display}`)
      lines.push(`https://www.bilibili.com/video/${bvid}`)
      count += 1
    }
    const safeName = clean(folder.name).replace(/[^\w一-龥-]+/g, '_') || 'playlist'
    return {
      filename: `${safeName}.m3u8`,
      mimeType: 'application/vnd.apple.mpegurl',
      content: `${lines.join('\n')}\n`,
      count,
    }
  }

  #libraryImportJson(payload: NativeMethodMap['library.importJson']['request']): NativeMethodMap['library.importJson']['response'] {
    const raw = payload.content
    if (typeof raw !== 'string' || raw.length === 0 || raw.length > 5 * 1024 * 1024) {
      throw hybridError('INVALID_BACKUP_FORMAT', 'validation', false)
    }
    let parsed: Record<string, unknown>
    try {
      const candidate = JSON.parse(raw)
      if (!candidate || typeof candidate !== 'object' || Array.isArray(candidate)) {
        throw new Error('not object')
      }
      parsed = candidate as Record<string, unknown>
    } catch {
      throw hybridError('INVALID_BACKUP_FORMAT', 'validation', false)
    }
    if (parsed.schemaVersion !== 1 || !parsed.favorites || typeof parsed.favorites !== 'object') {
      throw hybridError('INVALID_BACKUP_FORMAT', 'validation', false)
    }

    const favoritesObj = parsed.favorites as { rootName?: unknown; videoIds?: unknown; children?: unknown }
    const incomingVideos = Array.isArray(parsed.videos) ? parsed.videos : []
    const incomingBookmarks = Array.isArray(parsed.bookmarks) ? parsed.bookmarks : []

    let importedFolders = 0
    let importedVideos = 0
    let importedBookmarks = 0
    let skippedDuplicates = 0

    const mergeNode = (target: FavoriteNodeDto, srcVideoIds: unknown, srcChildren: unknown, depth: number) => {
      if (depth > 10) return
      if (Array.isArray(srcVideoIds)) {
        for (const vid of srcVideoIds) {
          if (typeof vid !== 'string' || !vid.trim()) continue
          const id = vid.trim()
          if (target.videoIds.includes(id)) {
            skippedDuplicates += 1
          } else {
            target.videoIds.push(id)
          }
        }
      }
      if (Array.isArray(srcChildren)) {
        for (const childRaw of srcChildren) {
          if (!childRaw || typeof childRaw !== 'object') continue
          const childObj = childRaw as { name?: unknown; videoIds?: unknown; children?: unknown }
          const name = typeof childObj.name === 'string' ? childObj.name.trim() : ''
          if (!name) continue
          let dest = target.children.find((existing) => existing.name.trim() === name)
          if (!dest) {
            dest = {
              id: `folder-imported-${++this.#folderSequence}`,
              name,
              children: [],
              videoIds: [],
            }
            target.children.push(dest)
            importedFolders += 1
          }
          mergeNode(dest, childObj.videoIds, childObj.children, depth + 1)
        }
      }
    }

    let mountRoot = this.#snapshot.favorites
    if (payload.mode === 'subfolder') {
      const stamp = new Date().toISOString().slice(0, 10)
      const wrapper: FavoriteNodeDto = {
        id: `folder-imported-${++this.#folderSequence}`,
        name: `导入的收藏 · ${stamp}`,
        children: [],
        videoIds: [],
      }
      this.#snapshot.favorites.children.push(wrapper)
      importedFolders += 1
      mountRoot = wrapper
    }
    mergeNode(mountRoot, favoritesObj.videoIds, favoritesObj.children, 0)

    for (const rawVideo of incomingVideos) {
      if (!rawVideo || typeof rawVideo !== 'object') continue
      const v = rawVideo as { videoId?: unknown; bvid?: unknown; title?: unknown; creator?: unknown; durationMs?: unknown; coverUrl?: unknown }
      const id = typeof v.videoId === 'string' && v.videoId.trim() ? v.videoId.trim() : ''
      if (!id) continue
      if (this.#snapshot.favoriteVideos.some((existing) => existing.id === id)) {
        skippedDuplicates += 1
        continue
      }
      this.#snapshot.favoriteVideos.push({
        id,
        bvid: typeof v.bvid === 'string' && v.bvid.trim() ? v.bvid.trim() : id,
        title: typeof v.title === 'string' ? v.title.trim() : id,
        creator: typeof v.creator === 'string' ? v.creator.trim() : '',
        durationMs: typeof v.durationMs === 'number' && Number.isFinite(v.durationMs) ? Math.max(0, Math.round(v.durationMs)) : 0,
        coverResourceId: typeof v.coverUrl === 'string' ? v.coverUrl : '',
      })
      importedVideos += 1
    }

    for (const rawBm of incomingBookmarks) {
      if (!rawBm || typeof rawBm !== 'object') continue
      const bm = rawBm as { videoId?: unknown; partId?: unknown; label?: unknown; startMs?: unknown; endMs?: unknown; createdAt?: unknown }
      const videoId = typeof bm.videoId === 'string' ? bm.videoId.trim() : ''
      const startMs = typeof bm.startMs === 'number' ? Math.max(0, Math.round(bm.startMs)) : -1
      const endMs = typeof bm.endMs === 'number' ? Math.max(0, Math.round(bm.endMs)) : -1
      if (!videoId || startMs < 0 || endMs - startMs < 100) continue
      const partId = typeof bm.partId === 'string' && bm.partId.trim() ? bm.partId.trim() : null
      const list = this.#bookmarks.get(videoId) ?? []
      const dup = list.some(
        (existing) => existing.partId === partId && existing.startMs === startMs && existing.endMs === endMs,
      )
      if (dup) {
        skippedDuplicates += 1
        continue
      }
      const next: PracticeBookmarkDto = {
        id: `bm-imported-${++this.#bookmarkSequence}`,
        videoId,
        partId,
        label: typeof bm.label === 'string' ? bm.label.trim().slice(0, 40) : '导入片段',
        startMs,
        endMs,
        createdAt: typeof bm.createdAt === 'number' ? Math.round(bm.createdAt) : Date.now(),
      }
      this.#bookmarks.set(videoId, [...list, next])
      importedBookmarks += 1
    }

    let importedAudioScenes = 0
    if (Array.isArray(parsed.audioScenes)) {
      const validatedScenes: AudioSceneDto[] = []
      for (const rawScene of parsed.audioScenes) {
        if (!rawScene || typeof rawScene !== 'object') {
          throw hybridError('INVALID_BACKUP_FORMAT', 'validation', false)
        }
        const candidate = rawScene as { id?: unknown; name?: unknown; nodes?: unknown; createdAt?: unknown; updatedAt?: unknown }
        const name = typeof candidate.name === 'string' ? candidate.name.replace(/[\u0000-\u001f\u007f]/g, '').trim() : ''
        if ([...name].length < 1 || [...name].length > 32 || !Array.isArray(candidate.nodes) || candidate.nodes.length < 1 || candidate.nodes.length > 16) {
          throw hybridError('INVALID_BACKUP_FORMAT', 'validation', false)
        }
        const nodes = (candidate.nodes as AudioSceneNodeDto[]).map((node) => this.#sanitizeAudioSceneNode(node))
        const now = Date.now()
        validatedScenes.push({
          id: typeof candidate.id === 'string' && candidate.id.trim() ? candidate.id.trim() : `scene-imported-${++this.#audioSceneSequence}`,
          name,
          createdAt: typeof candidate.createdAt === 'number' ? Math.round(candidate.createdAt) : now,
          updatedAt: typeof candidate.updatedAt === 'number' ? Math.round(candidate.updatedAt) : now,
          nodes,
        })
      }
      for (const incoming of validatedScenes) {
        const dup = this.#audioScenes.some((existing) => existing.name.trim().toLowerCase() === incoming.name.trim().toLowerCase())
        if (dup || this.#audioScenes.length >= 20) {
          skippedDuplicates += 1
          continue
        }
        this.#audioScenes.push(incoming)
        importedAudioScenes += 1
      }
      this.#audioScenes.sort((a, b) => b.updatedAt - a.updatedAt)
    }

    const revision = this.#bump('favorites.changed', this.#snapshot.favorites)
    return {
      importedFolders,
      importedVideos,
      importedBookmarks,
      importedAudioScenes,
      skippedDuplicates,
      revision,
    }
  }

  #systemSaveTextFile(payload: NativeMethodMap['system.saveTextFile']['request']): NativeMethodMap['system.saveTextFile']['response'] {
    this.#lastSavedFile = {
      filename: payload.suggestedName,
      content: payload.content,
    }
    return { saved: true, supported: true }
  }

  #systemOpenTextFile(payload: NativeMethodMap['system.openTextFile']['request']): NativeMethodMap['system.openTextFile']['response'] {
    const fallback = this.#lastSavedFile ?? {
      filename: 'miaomusic-backup-mock.miaomusic.json',
      content: this.#libraryExportJson().content,
    }
    if (typeof payload.maxBytes === 'number' && fallback.content.length > payload.maxBytes) {
      throw hybridError('BACKUP_TOO_LARGE', 'validation', false)
    }
    return {
      canceled: false,
      filename: fallback.filename,
      content: fallback.content,
      supported: true,
    }
  }

  #feedWeeklyIssues(): NativeMethodMap['feed.weeklyIssues']['response'] {
    const items: WeeklySeriesIssueDto[] = [
      { number: 371, subject: '春季现场好歌精选', name: '2026第371期 05.01 - 05.07', label: '2026第371期 05.01 - 05.07' },
      { number: 370, subject: '深夜不插电合辑', name: '2026第370期 04.24 - 04.30', label: '2026第370期 04.24 - 04.30' },
      { number: 369, subject: '乐队排练室特辑', name: '2026第369期 04.17 - 04.23', label: '2026第369期 04.17 - 04.23' },
    ]
    return { items }
  }

  #feedRanking(payload: NativeMethodMap['feed.ranking']['request']): NativeMethodMap['feed.ranking']['response'] {
    const board = payload.board || 'popular'
    const page = Math.max(1, payload.page ?? 1)
    const weeklyNumber = board === 'weekly' && typeof payload.weeklyNumber === 'number' && payload.weeklyNumber > 0
      ? payload.weeklyNumber
      : undefined
    if (weeklyNumber === 99_999) {
      throw hybridError('SOURCE_ERROR', 'source', true)
    }
    const meta = RANKING_BOARDS.find((b) => b.id === board) ?? RANKING_BOARDS[0]!
    const pool = [...VIDEO_FIXTURES, ...EXTRA_CLOUD_VIDEO_FIXTURES]
    const baseShift = Math.max(0, RANKING_BOARDS.findIndex((b) => b.id === board))
    const shift = weeklyNumber ? baseShift + (weeklyNumber % pool.length) : baseShift
    const rotated = pool.map((_, idx) => {
      const item = pool[(idx + shift) % pool.length]!
      if (board === 'precious') {
        return {
          ...item,
          editorialNote: `入站必刷编辑推荐：${item.title} 现场质感出众，百听不厌。`,
        }
      }
      return { ...item }
    })
    const pageSize = 12
    const start = (page - 1) * pageSize
    const items = rotated.slice(start, start + pageSize)
    const matchedIssue = weeklyNumber
      ? this.#feedWeeklyIssues().items.find((i) => i.number === weeklyNumber)
      : undefined
    const chartLabel = board === 'weekly'
      ? (matchedIssue?.label ?? (weeklyNumber ? `第 ${weeklyNumber} 期` : '第 371 期'))
      : meta.label
    return {
      category: meta.id,
      items,
      page,
      freshIdx: 1,
      hasMore: start + items.length < rotated.length,
      chartLabel,
    }
  }

  #buildLiveRoomFixtures(): LiveRoomSummaryDto[] {
    return [
      {
        roomId: 21452505,
        uid: '10001',
        title: '深夜录音室混音直播 · 提问必答',
        uname: '音乐现场',
        avatarUrl: 'mock-avatar-1',
        avatarResourceId: 'mock-avatar-1',
        coverUrl: 'mock-cover-1',
        coverResourceId: 'mock-cover-1',
        online: 18_420,
        areaName: '音乐现场',
        parentAreaName: '音乐',
        liveStatus: 1,
      },
      {
        roomId: 22637261,
        uid: '10002',
        title: '不插电木吉他弹唱专场 · 点歌环节',
        uname: '城市留声机',
        avatarUrl: 'mock-avatar-2',
        avatarResourceId: 'mock-avatar-2',
        coverUrl: 'mock-cover-2',
        coverResourceId: 'mock-cover-2',
        online: 9_650,
        areaName: '弹唱',
        parentAreaName: '音乐',
        liveStatus: 1,
      },
      {
        roomId: 23058112,
        uid: '10003',
        title: '黑胶唱片深夜电台 · 无损试听',
        uname: '深夜放映室',
        avatarUrl: 'mock-avatar-3',
        avatarResourceId: 'mock-avatar-3',
        coverUrl: 'mock-cover-3',
        coverResourceId: 'mock-cover-3',
        online: 5_280,
        areaName: '电台',
        parentAreaName: '电台',
        liveStatus: 1,
      },
      {
        roomId: 24001004,
        uid: '10006',
        title: '乐队排练室多机位直出',
        uname: '不插电乐队',
        avatarUrl: 'mock-avatar-3',
        avatarResourceId: 'mock-avatar-3',
        coverUrl: 'mock-cover-4',
        coverResourceId: 'mock-cover-4',
        online: 12_100,
        areaName: '乐队排练',
        parentAreaName: '音乐',
        liveStatus: 1,
      },
    ]
  }

  #liveAreas(): NativeMethodMap['live.areas']['response'] {
    const items: LiveParentAreaDto[] = [
      {
        id: 2,
        name: '网游',
        subAreas: [
          { id: 86, parentId: 2, name: '英雄联盟', hot: true },
          { id: 329, parentId: 2, name: '无畏契约', hot: true },
          { id: 87, parentId: 2, name: '守望先锋', hot: false },
        ],
      },
      {
        id: 3,
        name: '手游',
        subAreas: [
          { id: 35, parentId: 3, name: '王者荣耀', hot: true },
          { id: 321, parentId: 3, name: '原神', hot: true },
        ],
      },
      { id: 6, name: '单机游戏', subAreas: [] },
      {
        id: 1,
        name: '娱乐',
        subAreas: [
          { id: 145, parentId: 1, name: '颜值', hot: true },
          { id: 190, parentId: 1, name: '唱见电台', hot: false },
        ],
      },
      { id: 5, name: '电台', subAreas: [] },
      {
        id: 9,
        name: '虚拟主播',
        subAreas: [
          { id: 371, parentId: 9, name: '虚拟日常', hot: true },
          { id: 745, parentId: 9, name: '虚拟Singer', hot: true },
        ],
      },
      { id: 10, name: '生活', subAreas: [] },
      { id: 11, name: '知识', subAreas: [] },
      { id: 13, name: '赛事', subAreas: [] },
    ]
    return { items }
  }

  #searchLive(payload: NativeMethodMap['search.live']['request']): NativeMethodMap['search.live']['response'] {
    const page = Math.max(1, payload.page ?? 1)
    const needle = (payload.keyword ?? '').trim().toLowerCase()
    const baseRooms: SearchLiveRoomDto[] = [
      ...this.#buildLiveRoomFixtures().map((room) => ({
        roomId: room.roomId,
        uid: room.uid,
        title: room.title,
        uname: room.uname,
        avatarUrl: room.avatarUrl ?? room.avatarResourceId ?? '',
        avatarResourceId: room.avatarResourceId ?? room.avatarUrl ?? '',
        coverUrl: room.coverUrl ?? room.coverResourceId ?? '',
        coverResourceId: room.coverResourceId ?? room.coverUrl ?? '',
        online: room.online,
        cateName: room.areaName,
        liveStatus: room.liveStatus,
      })),
      {
        roomId: 25_009_001,
        uid: '10004',
        title: '虚拟歌姬深夜歌回 · 原创翻唱',
        uname: '原声吉他社',
        avatarUrl: 'mock-avatar-1',
        avatarResourceId: 'mock-avatar-1',
        coverUrl: 'mock-cover-5',
        coverResourceId: 'mock-cover-5',
        online: 24_300,
        cateName: '虚拟Singer',
        liveStatus: 1,
      },
      {
        roomId: 25_009_002,
        uid: '10005',
        title: '英雄联盟 S 赛复盘直播间',
        uname: '黑胶唱片馆',
        avatarUrl: 'mock-avatar-2',
        avatarResourceId: 'mock-avatar-2',
        coverUrl: 'mock-cover-6',
        coverResourceId: 'mock-cover-6',
        online: 0,
        cateName: '英雄联盟',
        liveStatus: 0,
      },
    ]
    const matched = needle
      ? baseRooms.filter(
          (room) =>
            room.title.toLowerCase().includes(needle)
            || room.uname.toLowerCase().includes(needle)
            || room.cateName.toLowerCase().includes(needle),
        )
      : baseRooms
    const pageSize = 20
    const start = (page - 1) * pageSize
    const items = matched.slice(start, start + pageSize)
    return {
      items,
      page,
      total: matched.length,
      hasMore: start + items.length < matched.length,
    }
  }

  #livePopular(payload: NativeMethodMap['live.popular']['request']): NativeMethodMap['live.popular']['response'] {
    const page = Math.max(1, payload.page ?? 1)
    const parentAreaId = Math.max(0, Number(payload.parentAreaId ?? 0) || 0)
    const areaId = parentAreaId === 0 ? 0 : Math.max(0, Number(payload.areaId ?? 0) || 0)
    const all = this.#buildLiveRoomFixtures()
    if (parentAreaId === 0) {
      return {
        items: page === 1 ? all : [],
        page,
        hasMore: false,
      }
    }
    const areaMeta = this.#liveAreas().items.find((a) => a.id === parentAreaId)
    if (!areaMeta) {
      return { items: [], page, hasMore: false }
    }
    if (areaId > 0) {
      const subMeta = (areaMeta.subAreas ?? []).find((s) => s.id === areaId)
      const subName = subMeta?.name ?? `${areaMeta.name}细分`
      const subRooms = all.slice(0, 2).map((room, idx) => ({
        ...room,
        roomId: room.roomId + parentAreaId * 1000 + areaId * 10 + idx,
        title: `${subName}热门直播 #${idx + 1}`,
        parentAreaName: areaMeta.name,
        areaName: subName,
      }))
      return {
        items: page === 1 ? subRooms : [],
        page,
        hasMore: false,
      }
    }
    if (parentAreaId === 5) {
      const radio = all.filter((room) => room.parentAreaName === '电台')
      return { items: page === 1 ? radio : [], page, hasMore: false }
    }
    if (parentAreaId === 9) {
      const virtualRooms: LiveRoomSummaryDto[] = [
        {
          roomId: 25_009_001,
          uid: '10004',
          title: '虚拟歌姬深夜歌回 · 原创翻唱',
          uname: '原声吉他社',
          avatarUrl: 'mock-avatar-1',
          avatarResourceId: 'mock-avatar-1',
          coverUrl: 'mock-cover-5',
          coverResourceId: 'mock-cover-5',
          online: 24_300,
          areaName: '虚拟Singer',
          parentAreaName: '虚拟主播',
          liveStatus: 1,
        },
      ]
      return { items: page === 1 ? virtualRooms : [], page, hasMore: false }
    }
    const scoped = all.slice(0, 2).map((room, idx) => ({
      ...room,
      roomId: room.roomId + parentAreaId * 100 + idx,
      parentAreaName: areaMeta.name,
      areaName: `${areaMeta.name}热播`,
    }))
    return {
      items: page === 1 ? scoped : [],
      page,
      hasMore: false,
    }
  }

  #liveFollowed(payload: NativeMethodMap['live.followed']['request']): NativeMethodMap['live.followed']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    const page = Math.max(1, payload.page ?? 1)
    const all = this.#buildLiveRoomFixtures().slice(0, 2)
    return {
      items: page === 1 ? all : [],
      page,
      hasMore: false,
    }
  }

  #liveRoomDetail(payload: NativeMethodMap['live.roomDetail']['request']): NativeMethodMap['live.roomDetail']['response'] {
    const rooms = this.#buildLiveRoomFixtures()
    const matched = rooms.find((r) => r.roomId === payload.roomId)
    const isOfflineRoom = payload.roomId === 999999
    const isAuthed = this.#snapshot.auth.status === 'authenticated'
    const nowSec = Math.floor(Date.now() / 1000)
    if (matched) {
      return {
        roomId: matched.roomId,
        shortId: 0,
        uid: matched.uid,
        title: matched.title,
        uname: matched.uname,
        avatarUrl: matched.avatarUrl,
        avatarResourceId: matched.avatarResourceId,
        coverUrl: matched.coverUrl,
        coverResourceId: matched.coverResourceId,
        keyframeUrl: matched.coverUrl,
        keyframeResourceId: matched.coverResourceId,
        areaName: matched.areaName,
        online: matched.online,
        liveStatus: matched.liveStatus,
        description: '欢迎来到极简直播间，专注高质量音视频直出。',
        liveStartTs: matched.liveStatus === 1 ? nowSec - 3_600 : null,
        following: isAuthed ? this.#followingMids.has(matched.uid) : null,
      }
    }
    return {
      roomId: payload.roomId,
      shortId: 0,
      uid: '10001',
      title: isOfflineRoom ? '暂未开播的测试房间' : `直播间 ${payload.roomId}`,
      uname: '音乐现场',
      avatarUrl: 'mock-avatar-1',
      avatarResourceId: 'mock-avatar-1',
      coverUrl: 'mock-cover-1',
      coverResourceId: 'mock-cover-1',
      keyframeUrl: null,
      keyframeResourceId: null,
      areaName: '音乐现场',
      online: isOfflineRoom ? 0 : 1_280,
      liveStatus: isOfflineRoom ? 0 : 1,
      description: 'Bilibili 直播间简介。',
      liveStartTs: isOfflineRoom ? null : nowSec - 3_600,
      following: isAuthed ? this.#followingMids.has('10001') : null,
    }
  }

  #livePlayInfo(payload: NativeMethodMap['live.playInfo']['request']): NativeMethodMap['live.playInfo']['response'] {
    const seq = ++this.#livePlaySequence
    const lineSpecs: Array<{ label: string; streamKind: 'hls-fmp4' | 'hls-ts'; codec: string }> =
      payload.roomId === 7_734_200
        ? [
            { label: '主线', streamKind: 'hls-fmp4', codec: 'avc' },
            { label: '线路 2', streamKind: 'hls-fmp4', codec: 'avc' },
            { label: '线路 3', streamKind: 'hls-fmp4', codec: 'avc' },
            { label: '线路 4', streamKind: 'hls-fmp4', codec: 'avc' },
            { label: '兼容线路 5', streamKind: 'hls-ts', codec: 'avc' },
            { label: '兼容线路 6', streamKind: 'hls-fmp4', codec: 'hevc' },
          ]
        : [
            { label: '主线', streamKind: 'hls-fmp4', codec: 'avc' },
            { label: '线路 2', streamKind: 'hls-fmp4', codec: 'avc' },
            { label: '兼容线路 3', streamKind: 'hls-ts', codec: 'avc' },
          ]
    const lines = lineSpecs.map((spec, index) => {
      const id = index === 0 ? `mock-live-${seq}` : `mock-live-${seq}-cdn${index + 1}`
      this.#livePlaySources.add(id)
      return {
        index,
        label: spec.label,
        sourceId: id,
        streamUrl: `http://127.0.0.1:0/live-hls/${id}/playlist.m3u8`,
        streamKind: spec.streamKind,
        codec: spec.codec,
      }
    })
    const primary = lines[0]!
    const qn = payload.qn ?? 10_000
    return {
      sourceId: primary.sourceId,
      roomId: payload.roomId,
      currentQn: qn,
      acceptQn: [
        { qn: 10_000, label: '原画' },
        { qn: 400, label: '蓝光' },
        { qn: 250, label: '超清' },
        { qn: 150, label: '高清' },
      ],
      streamKind: 'hls-fmp4',
      streamUrl: primary.streamUrl,
      lines,
    }
  }

  #liveReleasePlay(payload: NativeMethodMap['live.releasePlay']['request']): NativeMethodMap['live.releasePlay']['response'] {
    const ids = new Set<string>()
    if (payload.sourceId) ids.add(payload.sourceId)
    if (Array.isArray(payload.sourceIds)) {
      for (const id of payload.sourceIds) {
        if (id) ids.add(id)
      }
    }
    let releasedCount = 0
    for (const id of ids) {
      if (this.#livePlaySources.delete(id)) {
        releasedCount += 1
      }
    }
    return { released: releasedCount > 0 || ids.size > 0, releasedCount }
  }

  #liveDanmuInfo(payload: NativeMethodMap['live.danmuInfo']['request']): NativeMethodMap['live.danmuInfo']['response'] {
    return {
      roomId: payload.roomId,
      uid: this.#snapshot.auth.status === 'authenticated' ? 10001 : 0,
      token: 'mock-live-danmu-token',
      buvid: 'MOCK-BUVID3-0001',
      hosts: [
        { host: 'broadcastlv.chat.bilibili.com', port: 2243, wssPort: 443, wsPort: 2244 },
      ],
    }
  }

  #liveSendDanmaku(payload: NativeMethodMap['live.sendDanmaku']['request']): NativeMethodMap['live.sendDanmaku']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      throw hybridError('AUTH_REQUIRED', 'auth', false)
    }
    if (!payload.msg?.trim()) {
      throw hybridError('INVALID_REQUEST', 'validation', false)
    }
    return { sent: true }
  }

  #historyReportProgress(
    payload: NativeMethodMap['history.reportProgress']['request'],
  ): NativeMethodMap['history.reportProgress']['response'] {
    if (this.#snapshot.auth.status !== 'authenticated') {
      return { reported: false }
    }
    this.#lastReportedHeartbeat = {
      videoId: payload.videoId,
      cid: payload.cid,
      playedTimeSec: payload.playedTimeSec,
      ended: Boolean(payload.ended),
    }
    const parsedCid = typeof payload.cid === 'number' ? payload.cid : Number.parseInt(String(payload.cid ?? ''), 10)
    const cidVal = Number.isFinite(parsedCid) && parsedCid > 0 ? parsedCid : null
    if (payload.ended) {
      this.#cloudProgress.set(payload.videoId, { positionMs: 0, cid: cidVal, finished: true })
    } else if (payload.playedTimeSec > 0) {
      this.#cloudProgress.set(payload.videoId, { positionMs: Math.round(payload.playedTimeSec * 1000), cid: cidVal, finished: false })
    }
    return { reported: true }
  }

  #downloadsSnapshot(): OfflineDownloadsSnapshotDto {
    let totalBytes = 0
    for (const item of this.#downloads) {
      totalBytes += item.status === 'completed' ? Math.max(item.totalBytes, item.downloadedBytes) : item.downloadedBytes
    }
    return {
      items: clone(this.#downloads),
      totalBytes,
      quotaBytes: this.#downloadsQuotaBytes,
    }
  }

  #downloadsStart(payload: NativeMethodMap['downloads.start']['request']): OfflineDownloadRecordDto {
    const existing = this.#downloads.find(
      (item) => (item.videoId === payload.videoId || item.bvid === payload.videoId) && item.partId === payload.partId,
    )
    if (existing) {
      if (existing.status === 'paused' || existing.status === 'failed') {
        existing.status = 'downloading'
        existing.updatedAt = Date.now()
        this.#bump('downloads', this.#downloadsSnapshot())
      }
      return clone(existing)
    }
    const video = this.#findVideoByAidOrId({ videoId: payload.videoId }) ?? VIDEO_FIXTURES[0]!
    const now = Date.now()
    const isAudio = payload.mode === 'audio'
    const quality = isAudio ? 0 : (payload.quality ?? 80)
    const qualityLabel = isAudio
      ? '仅音频'
      : quality >= 116
        ? '1080P60'
        : quality >= 80
          ? '1080P'
          : quality >= 64
            ? '720P'
            : '480P'
    const totalBytes = isAudio ? 5_800_000 : 42_000_000
    const record: OfflineDownloadRecordDto = {
      id: `dl-${++this.#downloadSequence}`,
      videoId: payload.videoId,
      bvid: video.bvid || payload.videoId,
      aid: video.aid ?? null,
      partId: payload.partId || `${payload.videoId}-part-1`,
      partTitle: payload.partTitle ?? '完整现场版',
      title: payload.title ?? video.title,
      authorName: payload.authorName ?? video.creator,
      authorId: payload.authorId ?? video.authorId ?? null,
      coverUrl: payload.coverUrl ?? video.coverResourceId,
      coverResourceId: payload.coverUrl ?? video.coverResourceId,
      durationMs: payload.durationMs ?? video.durationMs,
      mode: payload.mode,
      quality,
      qualityLabel,
      audioQuality: payload.audioQuality ?? 30280,
      status: 'downloading',
      downloadedBytes: Math.round(totalBytes * 0.25),
      totalBytes,
      speedBytesPerSec: 1_800_000,
      error: null,
      createdAt: now,
      updatedAt: now,
      completedAt: null,
    }
    this.#downloads.unshift(record)
    this.#bump('downloads', this.#downloadsSnapshot())
    return clone(record)
  }

  #downloadsMutateStatus(id: string, status: 'paused' | 'downloading'): OfflineDownloadsSnapshotDto {
    const record = this.#downloads.find((item) => item.id === id)
    if (record && record.status !== 'completed') {
      record.status = status
      record.speedBytesPerSec = status === 'downloading' ? 1_600_000 : 0
      record.updatedAt = Date.now()
    }
    const snap = this.#downloadsSnapshot()
    this.#bump('downloads', snap)
    return snap
  }

  #downloadsRemove(id: string): OfflineDownloadsSnapshotDto {
    this.#downloads = this.#downloads.filter((item) => item.id !== id)
    const snap = this.#downloadsSnapshot()
    this.#bump('downloads', snap)
    return snap
  }

  #downloadsClearAll(): OfflineDownloadsSnapshotDto {
    this.#downloads = []
    const snap = this.#downloadsSnapshot()
    this.#bump('downloads', snap)
    return snap
  }

  #downloadsSetQuota(quotaBytes: number): OfflineDownloadsSnapshotDto {
    const clamped = Math.max(
      MIN_OFFLINE_QUOTA_BYTES,
      Math.min(MAX_OFFLINE_QUOTA_BYTES, Math.floor(Number.isFinite(quotaBytes) ? quotaBytes : DEFAULT_OFFLINE_QUOTA_BYTES)),
    )
    this.#downloadsQuotaBytes = clamped
    const snap = this.#downloadsSnapshot()
    this.#bump('downloads', snap)
    return snap
  }

  #systemSaveBinaryFile(
    payload: NativeMethodMap['system.saveBinaryFile']['request'],
  ): NativeMethodMap['system.saveBinaryFile']['response'] {
    const approxBytes = Math.floor((payload.base64?.length ?? 0) * 0.75)
    if (approxBytes > 25 * 1024 * 1024) {
      throw hybridError('FILE_TOO_LARGE', 'validation', false)
    }
    this.#lastSavedBinaryFile = {
      filename: payload.suggestedName,
      mimeType: payload.mimeType,
      bytes: approxBytes,
    }
    return { saved: true, supported: true }
  }

  #bump(topic: string, payload: unknown): string {
    this.#revision += 1
    this.#snapshot.revision = String(this.#revision)
    const event: HybridEventDto = {
      eventId: `mock-event-${this.#revision}`,
      sequence: String(++this.#sequence),
      topic,
      payloadJson: JSON.stringify(clone(payload)),
    }
    for (const listener of this.#listeners) listener(event)
    return this.#snapshot.revision
  }
}

export const mockVideoFixtures = VIDEO_FIXTURES
