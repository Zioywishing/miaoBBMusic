import type { Group } from '../../contracts/sections';
import type { ShellState } from '../../layouts/Shell';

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
import { content, playback } from '../../stores/settings/keys';
export { content, playback } from '../../stores/settings/keys';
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
