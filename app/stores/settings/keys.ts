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
