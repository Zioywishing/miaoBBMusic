import type { SleepTimerMode, SleepTimerPreset } from '@/stores/sleepTimer'
import type { ThemeMode } from '@/types/app'
import {
  buildVideoJumpRoute,
  parseBilibiliLiveInput,
  parseBilibiliShortLinkInput,
  parseBilibiliVideoInput,
} from '@/utils/bilibiliUrl'

export type CommandGroupId = 'jump' | 'search' | 'navigation' | 'playback' | 'appearance'

export type CommandIconKey =
  | 'search'
  | 'user'
  | 'home'
  | 'history'
  | 'heart'
  | 'settings'
  | 'puzzle'
  | 'sun'
  | 'moon'
  | 'monitor'
  | 'play'
  | 'pause'
  | 'next'
  | 'headphones'
  | 'message'
  | 'captions'
  | 'clock'
  | 'arrow-up-right'
  | 'flame'
  | 'keyboard'
  | 'sliders'
  | 'info'
  | 'bell'
  | 'tv'
  | 'download'
  | 'link'

export interface CommandItem {
  id: string
  group: CommandGroupId
  groupLabel: string
  title: string
  keywords: string[]
  icon: CommandIconKey
  hint?: string
  active?: boolean
  keepOpen?: boolean
  busy?: boolean
  run: () => void | Promise<void>
}

export interface CommandContext {
  query: string
  currentPath: string
  isLiveRoute?: boolean
  themeMode: ThemeMode
  hasSession: boolean
  playing: boolean
  canNext: boolean
  audioFocusMode: boolean
  showDanmaku?: boolean
  showSubtitles?: boolean
  danmakuEnabled: boolean
  subtitleEnabled: boolean
  sleepTimerMode: SleepTimerMode
  sleepTimerFormatted: string
  queueLength?: number
  navigate: (to: string | { path: string; query?: Record<string, string> }) => void
  setThemeMode: (mode: ThemeMode) => void
  togglePlayback: () => void
  playNext: () => void
  toggleAudioFocus: () => void
  toggleDanmaku: () => void
  toggleSubtitles: () => void
  selectSleepTimer: (preset: SleepTimerPreset) => void
  openPlugins: () => void
  openShortcuts?: () => void
  activeAudioNodeCount?: number
  bypassAudioChain?: () => void | Promise<void>
  shortLinkResolving?: boolean
  resolveShortLink?: (url: string) => void | Promise<void>
}

export interface CommandGroup {
  id: CommandGroupId
  label: string
  items: CommandItem[]
}

export function buildCommandItems(ctx: CommandContext): CommandItem[] {
  const items: CommandItem[] = []
  const trimmed = ctx.query.trim()
  const parsedVideo = trimmed ? parseBilibiliVideoInput(trimmed) : null
  const parsedLive = !parsedVideo && trimmed ? parseBilibiliLiveInput(trimmed) : null
  const parsedShortLink = !parsedVideo && !parsedLive && trimmed ? parseBilibiliShortLinkInput(trimmed) : null

  if (parsedVideo) {
    items.push({
      id: 'jump:bilibili-video',
      group: 'jump',
      groupLabel: '直达视频',
      title: parsedVideo.label,
      keywords: [parsedVideo.videoId, trimmed],
      icon: 'arrow-up-right',
      hint: 'Enter 直达',
      run: () => ctx.navigate(buildVideoJumpRoute(parsedVideo)),
    })
  } else if (parsedLive) {
    items.push({
      id: 'jump:bilibili-live',
      group: 'jump',
      groupLabel: '直达直播间',
      title: parsedLive.label,
      keywords: [String(parsedLive.roomId), 'live', '直播', trimmed],
      icon: 'tv',
      hint: 'Enter 直达',
      run: () => ctx.navigate(`/live/${parsedLive.roomId}`),
    })
  } else if (parsedShortLink) {
    items.push({
      id: 'jump:bilibili-short-link',
      group: 'jump',
      groupLabel: '直达短链',
      title: ctx.shortLinkResolving ? '正在解析 B 站短链…' : parsedShortLink.label,
      keywords: ['b23', 'b23.tv', 'bili2233', '短链', trimmed],
      icon: 'link',
      hint: ctx.shortLinkResolving ? '解析中' : 'Enter 直达',
      keepOpen: true,
      busy: Boolean(ctx.shortLinkResolving),
      run: () => ctx.resolveShortLink?.(parsedShortLink.url),
    })
  }

  items.push(
    {
      id: 'nav:home',
      group: 'navigation',
      groupLabel: '页面',
      title: '前往首页',
      keywords: ['home', 'shouye', 'discover', '发现', '推荐', '首页'],
      icon: 'home',
      hint: ctx.currentPath === '/home' ? '当前' : undefined,
      active: ctx.currentPath === '/home',
      run: () => ctx.navigate('/home'),
    },
    {
      id: 'nav:ranking',
      group: 'navigation',
      groupLabel: '页面',
      title: '打开全站排行榜',
      keywords: ['ranking', 'rank', 'chart', 'hot', 'precious', '排行榜', '全站榜', '分区榜', '入站必刷', '榜单'],
      icon: 'flame',
      hint: ctx.currentPath === '/ranking' ? '当前' : '14 榜',
      active: ctx.currentPath === '/ranking',
      run: () => ctx.navigate('/ranking'),
    },
    {
      id: 'nav:live',
      group: 'navigation',
      groupLabel: '页面',
      title: '打开直播广场',
      keywords: ['live', 'zhibo', 'stream', 'room', '直播', '直播广场', '直播间'],
      icon: 'tv',
      hint: ctx.currentPath === '/live' ? '当前' : undefined,
      active: ctx.currentPath === '/live',
      run: () => ctx.navigate('/live'),
    },
    {
      id: 'nav:following',
      group: 'navigation',
      groupLabel: '页面',
      title: '前往关注动态',
      keywords: ['following', 'dynamic', 'dongtai', '关注', '动态', '更新'],
      icon: 'user',
      hint: ctx.currentPath === '/following' ? '当前' : undefined,
      active: ctx.currentPath === '/following',
      run: () => ctx.navigate('/following'),
    },
    {
      id: 'nav:search',
      group: 'navigation',
      groupLabel: '页面',
      title: '前往搜索',
      keywords: ['search', 'sousuo', 'find', '搜索', '查找'],
      icon: 'search',
      hint: ctx.currentPath === '/search' ? '当前' : undefined,
      active: ctx.currentPath === '/search',
      run: () => ctx.navigate('/search'),
    },
    {
      id: 'nav:history',
      group: 'navigation',
      groupLabel: '页面',
      title: '前往观看历史',
      keywords: ['history', 'lishi', '历史', '观看记录'],
      icon: 'history',
      hint: ctx.currentPath === '/history' ? '当前' : undefined,
      active: ctx.currentPath === '/history',
      run: () => ctx.navigate('/history'),
    },
    {
      id: 'nav:cloud-history',
      group: 'navigation',
      groupLabel: '页面',
      title: '前往 B 站云端历史',
      keywords: ['cloud', 'history', '云端历史', '历史', '跨设备'],
      icon: 'history',
      run: () => ctx.navigate({ path: '/history', query: { tab: 'cloud' } }),
    },
    {
      id: 'nav:favorites',
      group: 'navigation',
      groupLabel: '页面',
      title: '前往我的收藏',
      keywords: ['favorites', 'shoucang', 'cloud', '收藏', '收藏夹', '云端'],
      icon: 'heart',
      hint: ctx.currentPath === '/favorites' ? '当前' : undefined,
      active: ctx.currentPath === '/favorites',
      run: () => ctx.navigate('/favorites'),
    },
    {
      id: 'nav:watch-later',
      group: 'navigation',
      groupLabel: '页面',
      title: '前往稍后再看',
      keywords: ['watch', 'later', 'toview', '稍后再看', '待看'],
      icon: 'clock',
      run: () => ctx.navigate({ path: '/favorites', query: { tab: 'watch-later' } }),
    },
    {
      id: 'nav:pgc-follow',
      group: 'navigation',
      groupLabel: '页面',
      title: '前往追番追剧',
      keywords: ['pgc', 'bangumi', 'anime', 'cinema', 'follow', '追番', '追剧', '番剧', '影视', '纪录片'],
      icon: 'tv',
      run: () => ctx.navigate({ path: '/favorites', query: { tab: 'pgc-follow' } }),
    },
    {
      id: 'nav:pgc-timeline',
      group: 'navigation',
      groupLabel: '页面',
      title: '每日新番时间表',
      keywords: ['timeline', 'schedule', 'bangumi', 'anime', 'guochuang', '时间表', '新番', '番剧', '国创', '排期', '放送'],
      icon: 'clock',
      run: () => ctx.navigate({ path: '/favorites', query: { tab: 'pgc-follow', view: 'timeline' } }),
    },
    {
      id: 'nav:messages',
      group: 'navigation',
      groupLabel: '页面',
      title: '打开消息中心',
      keywords: ['messages', 'inbox', 'xiaoxi', 'notify', '消息', '消息中心', '通知', '回复', '点赞'],
      icon: 'bell',
      hint: ctx.currentPath === '/messages' ? '当前' : undefined,
      active: ctx.currentPath === '/messages',
      run: () => ctx.navigate('/messages'),
    },
    {
      id: 'nav:downloads',
      group: 'navigation',
      groupLabel: '页面',
      title: '打开离线缓存',
      keywords: ['downloads', 'offline', 'cache', 'huancun', '离线', '缓存', '下载', '离线缓存'],
      icon: 'download',
      hint: ctx.currentPath === '/downloads' ? '当前' : undefined,
      active: ctx.currentPath === '/downloads',
      run: () => ctx.navigate('/downloads'),
    },
    {
      id: 'nav:plugins',
      group: 'navigation',
      groupLabel: '页面',
      title: '打开插件管理',
      keywords: ['plugins', 'chajian', 'extension', '插件', '扩展'],
      icon: 'puzzle',
      hint: ctx.currentPath === '/plugins' ? '当前' : undefined,
      active: ctx.currentPath === '/plugins',
      run: () => ctx.navigate('/plugins'),
    },
    {
      id: 'nav:settings',
      group: 'navigation',
      groupLabel: '页面',
      title: '前往设置',
      keywords: ['settings', 'shezhi', 'preferences', '设置'],
      icon: 'settings',
      hint: ctx.currentPath === '/settings' ? '当前' : undefined,
      active: ctx.currentPath === '/settings',
      run: () => ctx.navigate('/settings'),
    },
    {
      id: 'help:shortcuts',
      group: 'navigation',
      groupLabel: '页面',
      title: '查看快捷键说明',
      keywords: ['shortcut', 'shortcuts', 'hotkey', 'keyboard', 'help', '快捷键', '热键', '键盘', '?'],
      icon: 'keyboard',
      hint: '?',
      run: () => ctx.openShortcuts?.(),
    },
    {
      id: 'help:diagnostics',
      group: 'navigation',
      groupLabel: '页面',
      title: '关于与诊断',
      keywords: ['about', 'diagnostics', 'version', 'info', '关于', '诊断', '版本', '信息'],
      icon: 'info',
      run: () => ctx.navigate({ path: '/settings', query: { section: 'diagnostics' } }),
    },
  )

  const onLiveRoomRoute = Boolean(ctx.isLiveRoute || ctx.currentPath?.startsWith('/live/'))

  if (ctx.hasSession) {
    if (!onLiveRoomRoute) {
      items.push({
        id: 'playback:toggle',
        group: 'playback',
        groupLabel: '播放与工具',
        title: ctx.playing ? '暂停播放' : '继续播放',
        keywords: ['play', 'pause', 'toggle', '播放', '暂停'],
        icon: ctx.playing ? 'pause' : 'play',
        hint: 'Space',
        run: () => ctx.togglePlayback(),
      })

      if (ctx.canNext) {
        items.push({
          id: 'playback:next',
          group: 'playback',
          groupLabel: '播放与工具',
          title: '播放下一个',
          keywords: ['next', 'skip', '下一个', '下一条'],
          icon: 'next',
          run: () => ctx.playNext(),
        })
      }
    }

    items.push({
      id: 'playback:audio-focus',
      group: 'playback',
      groupLabel: '播放与工具',
      title: ctx.audioFocusMode ? '退出纯听模式' : '切换纯听模式',
      keywords: ['audio', 'focus', '纯听', '纯音频', '省电'],
      icon: 'headphones',
      hint: ctx.audioFocusMode ? '已开启' : undefined,
      active: ctx.audioFocusMode,
      run: () => ctx.toggleAudioFocus(),
    })

    if (ctx.showDanmaku !== false) {
      items.push({
        id: 'playback:danmaku',
        group: 'playback',
        groupLabel: '播放与工具',
        title: ctx.danmakuEnabled ? '关闭弹幕' : '开启弹幕',
        keywords: ['danmaku', 'dm', '弹幕'],
        icon: 'message',
        hint: ctx.danmakuEnabled ? '已开启' : '已关闭',
        run: () => ctx.toggleDanmaku(),
      })
    }

    if (ctx.showSubtitles !== false) {
      items.push({
        id: 'playback:subtitles',
        group: 'playback',
        groupLabel: '播放与工具',
        title: ctx.subtitleEnabled ? '关闭视频字幕' : '开启视频字幕',
        keywords: ['subtitle', 'captions', 'cc', '字幕'],
        icon: 'captions',
        hint: ctx.subtitleEnabled ? '已开启' : '已关闭',
        run: () => ctx.toggleSubtitles(),
      })
    }

    items.push(
      {
        id: 'playback:plugins',
        group: 'playback',
        groupLabel: '播放与工具',
        title: '打开音效插件',
        keywords: ['plugin', 'audio', 'effect', '音效', '插件', '声效'],
        icon: 'puzzle',
        run: () => ctx.openPlugins(),
      },
      {
        id: 'playback:sleep-15',
        group: 'playback',
        groupLabel: '播放与工具',
        title: '定时关闭：15 分钟',
        keywords: ['sleep', 'timer', '15', '定时', '睡眠'],
        icon: 'clock',
        run: () => ctx.selectSleepTimer(15),
      },
      {
        id: 'playback:sleep-30',
        group: 'playback',
        groupLabel: '播放与工具',
        title: '定时关闭：30 分钟',
        keywords: ['sleep', 'timer', '30', '定时', '睡眠'],
        icon: 'clock',
        run: () => ctx.selectSleepTimer(30),
      },
      {
        id: 'playback:sleep-60',
        group: 'playback',
        groupLabel: '播放与工具',
        title: '定时关闭：60 分钟',
        keywords: ['sleep', 'timer', '60', '定时', '睡眠'],
        icon: 'clock',
        run: () => ctx.selectSleepTimer(60),
      },
      {
        id: 'playback:sleep-eot',
        group: 'playback',
        groupLabel: '播放与工具',
        title: '定时关闭：播完当前视频停止',
        keywords: ['sleep', 'timer', 'end', '播完', '当前', '定时'],
        icon: 'clock',
        run: () => ctx.selectSleepTimer('end-of-track'),
      },
    )

    if ((ctx.queueLength ?? 0) > 1 || ctx.sleepTimerMode === 'end-of-queue') {
      items.push({
        id: 'playback:sleep-eoq',
        group: 'playback',
        groupLabel: '播放与工具',
        title: '定时关闭：播完当前队列停止',
        keywords: ['sleep', 'timer', 'queue', 'end', '播完', '队列', '定时'],
        icon: 'clock',
        run: () => ctx.selectSleepTimer('end-of-queue'),
      })
    }

    if (ctx.sleepTimerMode !== 'off') {
      items.push({
        id: 'playback:sleep-off',
        group: 'playback',
        groupLabel: '播放与工具',
        title: '取消定时关闭',
        keywords: ['sleep', 'timer', 'cancel', 'off', '取消', '关闭定时'],
        icon: 'clock',
        hint: ctx.sleepTimerFormatted || '已设定',
        active: true,
        run: () => ctx.selectSleepTimer(0),
      })
    }

    if ((ctx.activeAudioNodeCount ?? 0) > 0 && ctx.bypassAudioChain) {
      items.push({
        id: 'playback:scene-bypass',
        group: 'playback',
        groupLabel: '播放与工具',
        title: '全部停用（直通音频输出）',
        keywords: ['bypass', 'direct', 'plugin', '直通', '全部停用', '停用插件'],
        icon: 'sliders',
        run: () => ctx.bypassAudioChain?.(),
      })
    }
  }

  items.push(
    {
      id: 'theme:system',
      group: 'appearance',
      groupLabel: '外观',
      title: '外观：跟随系统',
      keywords: ['theme', 'appearance', 'system', '主题', '外观', '系统'],
      icon: 'monitor',
      hint: ctx.themeMode === 'system' ? '当前' : undefined,
      active: ctx.themeMode === 'system',
      run: () => ctx.setThemeMode('system'),
    },
    {
      id: 'theme:light',
      group: 'appearance',
      groupLabel: '外观',
      title: '外观：浅色（纯白）',
      keywords: ['theme', 'appearance', 'light', 'white', '主题', '外观', '浅色', '日间'],
      icon: 'sun',
      hint: ctx.themeMode === 'light' ? '当前' : undefined,
      active: ctx.themeMode === 'light',
      run: () => ctx.setThemeMode('light'),
    },
    {
      id: 'theme:dark',
      group: 'appearance',
      groupLabel: '外观',
      title: '外观：深色',
      keywords: ['theme', 'appearance', 'dark', 'night', '主题', '外观', '深色', '暗色', '夜间'],
      icon: 'moon',
      hint: ctx.themeMode === 'dark' ? '当前' : undefined,
      active: ctx.themeMode === 'dark',
      run: () => ctx.setThemeMode('dark'),
    },
  )

  if (trimmed) {
    items.push(
      {
        id: 'search:video',
        group: 'search',
        groupLabel: '搜索',
        title: `搜索视频：「${trimmed}」`,
        keywords: ['search', 'video', '视频', trimmed],
        icon: 'search',
        hint: '视频',
        run: () => ctx.navigate({ path: '/search', query: { q: trimmed, tab: 'video' } }),
      },
      {
        id: 'search:user',
        group: 'search',
        groupLabel: '搜索',
        title: `搜索 UP 主：「${trimmed}」`,
        keywords: ['search', 'up', 'user', '作者', '空间', trimmed],
        icon: 'user',
        hint: 'UP 主',
        run: () => ctx.navigate({ path: '/search', query: { q: trimmed, tab: 'user' } }),
      },
      {
        id: 'search:live',
        group: 'search',
        groupLabel: '搜索',
        title: `搜索直播：「${trimmed}」`,
        keywords: ['search', 'live', 'zhibo', '直播', '直播间', trimmed],
        icon: 'tv',
        hint: '直播',
        run: () => ctx.navigate({ path: '/search', query: { q: trimmed, tab: 'live' } }),
      },
    )
  }

  return items
}

export function filterCommands(items: ReadonlyArray<CommandItem>, rawQuery: string): CommandItem[] {
  const tokens = rawQuery
    .trim()
    .toLowerCase()
    .split(/\s+/)
    .filter(Boolean)

  if (!tokens.length) return [...items]

  return items.filter((item) => {
    if (item.group === 'jump' || item.group === 'search') return true
    const haystack = [item.title, item.groupLabel, item.hint ?? '', ...item.keywords]
      .join(' ')
      .toLowerCase()
    return tokens.every((token) => haystack.includes(token))
  })
}

export function groupCommands(items: ReadonlyArray<CommandItem>): CommandGroup[] {
  const groups: CommandGroup[] = []
  const byId = new Map<CommandGroupId, CommandGroup>()
  for (const item of items) {
    let group = byId.get(item.group)
    if (!group) {
      group = { id: item.group, label: item.groupLabel, items: [] }
      byId.set(item.group, group)
      groups.push(group)
    }
    group.items.push(item)
  }
  return groups
}
