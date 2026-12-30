import type { ShellState } from '../layouts/Shell';
import { sections } from '../pages/Settings/definitions';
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
  if (
    route === 'favorites' &&
    (params?.pick === true || (typeof params?.pick === 'string' && params.pick))
  )
    return '收藏到';
  if (route === 'space' && params?.standalone === true) return '关注与粉丝';
  return labels[route] ?? '';
}
