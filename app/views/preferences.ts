import type { ShellState } from '../shell';

export const sections = {
  appearance: '外观',
  content: '界面与内容',
  playback: '播放体验',
  storage: '存储空间',
  backup: '备份与迁移',
  diagnostics: '关于与诊断',
  shortcuts: '快捷键说明',
  blocklist: '屏蔽管理',
};
const labels: Record<string, string> = {
  favorites: '我的收藏',
  later: '稍后再看',
  history: '观看历史',
  downloads: '离线缓存',
  plugins: '插件管理',
  plugin: '插件详情',
  login: '账号与登录',
  space: '个人空间',
  collection: '合集详情',
  groups: '关注与分组',
  dynamic: '动态详情',
  comments: '评论',
  image: '图片',
  live: '直播',
  ranking: '排行榜',
};
export function title({ route, params }: ShellState) {
  if (route === 'settings') {
    const section = params?.section;
    return typeof section === 'string' && Object.prototype.hasOwnProperty.call(sections, section)
      ? sections[section as keyof typeof sections]
      : '设置';
  }
  if (route === 'favorites' && typeof params?.pick === 'string' && params.pick) return '收藏到';
  if (route === 'space' && params?.standalone === true) return '关注与粉丝';
  return labels[route] ?? '';
}
export const content = {
  showHomeCategories: ['首页分类栏', '在首页顶部显示分区切换'],
  showSearchHistory: ['搜索历史', '打开搜索时列出最近的搜索记录'],
  showSearchDiscovery: ['热门搜索', '在历史记录下方显示热门词'],
  showComments: ['显示评论区', '在播放页下方展示评论与回复'],
  showCommentBadges: ['评论等级与属地', '在评论中显示用户等级与 IP 属地'],
  showRelated: ['显示相关推荐', '在播放页展示相关视频推荐'],
  showVideoChapters: ['视频章节分段', '在带章节的长视频上显示进度条刻度与章节目录'],
} as const;
export const quality = {
  preferredVideoQualityWifi: [
    'Wi-Fi 默认画质',
    'Wi-Fi 或宽带下自动匹配不高于此档位的清晰度（最高画质封顶 4K）',
  ],
  preferredVideoQualityCellular: [
    '流量默认画质',
    '移动数据及按流量计费网络下自动匹配不高于此档位的清晰度',
  ],
  preferredAudioQuality: ['首选音质', '支持设备将优先匹配 Hi-Res 无损 FLAC 音轨'],
  preferredLiveQuality: ['默认直播画质', '进入直播间时自动匹配不高于此档位的清晰度'],
} as const;
export const playbackSwitches = {
  enablePlayQueue: [
    '本地播放队列',
    '启用会话内播放队列与加入队列入口；关闭后仅按当前视频的分 P、合集或推荐播放',
  ],
  restoreQueueOnLaunch: [
    '启动时恢复上次播放队列',
    '仅恢复列表与位置，不会自动播放声音；关闭后立即清除本地记录',
  ],
  showDanmaku: ['弹幕显示', '在视频画面上显示弹幕及快捷开关'],
  showSubtitles: ['视频字幕', '在视频画面上显示字幕浮层与字幕列表'],
  autoPlayNext: ['自动连播', '当前视频结束后自动播放下一个'],
  enableMiniPlayer: ['后台迷你播放条', '离开播放页时在底部保持迷你播放条'],
  enablePlayerGestures: [
    '播放器触控手势',
    '触屏观影时支持横滑调进度，全屏支持左滑亮度与右滑音量，不影响桌面鼠标与边缘返回',
  ],
  autoRotateFullscreen: ['旋转屏幕自动全屏', '横屏视频随手机旋转自动切换全屏，竖屏视频保持竖屏'],
  resumePlayback: ['断点续播', '打开已看视频时自动从上次播放位置继续'],
  showResumePrompt: ['显示续播提示', '自动续播后在播放器底部显示提示和从头播放按钮'],
  syncCloudHistory: ['同步 B 站云端播放进度', '已登录时定时向 B 站云端历史同步播放位置'],
} as const;
export const playback = { ...quality, ...playbackSwitches };
export type Group =
  | { type: 'controls'; keys: string[] }
  | { type: 'appearance' | 'shortcuts' | 'diagnostics' | 'blocklist' | 'hub' };
export function preferenceRows(params: ShellState['params']): Group {
  switch (typeof params?.section === 'string' ? params.section : params?.tab) {
    case 'content':
      return { type: 'controls', keys: Object.keys(content) };
    case 'playback':
      return { type: 'controls', keys: Object.keys(playback) };
    case 'storage':
      return { type: 'controls', keys: ['cache'] };
    case 'backup':
      return { type: 'controls', keys: ['backup'] };
    case 'diagnostics':
    case 'about':
      return { type: 'diagnostics' };
    case 'blocklist':
      return { type: 'blocklist' };
    case 'shortcuts':
      return { type: 'shortcuts' };
    case 'appearance':
      return { type: 'appearance' };
    default:
      return { type: 'hub' };
  }
}

export const shortcuts = [
  [
    '播放控制',
    [
      ['Space / K', '播放 / 暂停'],
      ['← / →', '快退 / 快进 5 秒'],
      ['J / L', '快退 / 快进 10 秒'],
      ['0–9', '跳转至 0%–90% 进度'],
      ['[ / ]', '降低 / 提高播放速度'],
      ['长按 →', '2.0× 倍速快进（松手恢复）'],
    ],
  ],
  [
    '声音与画面',
    [
      ['↑ / ↓', '增大 / 减小音量'],
      ['M', '静音 / 取消静音'],
      ['F', '切换全屏'],
      ['D', '开关弹幕（开启弹幕后可用）'],
      ['C', '开关字幕（开启字幕后可用）'],
      ['S', '截取当前画面（PNG）'],
      ['Esc', '关闭面板 / 退出全屏'],
    ],
  ],
  [
    '播放与队列',
    [
      ['A', '设定 A-B 循环起点'],
      ['B', '设定 A-B 循环终点'],
      ['X', '清除 A-B 循环'],
      ['N / P', '下一个 / 上一个'],
      ['Alt + ↑ / ↓', '调整队列顺序（聚焦队列时）'],
    ],
  ],
  [
    '导航与效率',
    [
      ['Ctrl / Cmd + K', '打开快捷命令'],
      ['Ctrl / Cmd + Shift + M', '桌面端小窗置顶'],
      ['R', '刷新当前列表'],
      ['?', '快捷键说明（播放页）'],
    ],
  ],
] as const;
