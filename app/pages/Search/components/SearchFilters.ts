import type { Filter } from '../../../contracts/filters';
export const videos: Filter[] = [
  {
    rail: 'search.sort',
    key: 'order',
    label: '排序',
    options: [
      ['totalrank', '综合'],
      ['click', '最多播放'],
      ['pubdate', '最新发布'],
      ['dm', '最多弹幕'],
      ['stow', '最多收藏'],
    ],
  },
  {
    rail: 'search.duration',
    key: 'duration',
    wire: 'uint',
    label: '时长',
    options: [
      ['0', '全部'],
      ['1', '10分钟内'],
      ['2', '10-30分钟'],
      ['3', '30-60分钟'],
      ['4', '60分钟以上'],
    ],
  },
  {
    rail: 'search.pubtime',
    key: 'pubtimeRange',
    alias: 'pubtime_range',
    label: '时间',
    options: [
      ['all', '全部时间'],
      ['1d', '一天内'],
      ['7d', '一周内'],
      ['180d', '半年内'],
    ],
  },
  {
    rail: 'search.tid',
    key: 'tid',
    wire: 'uint',
    label: '分区',
    options: [
      ['0', '全部'],
      ['1', '动画'],
      ['4', '游戏'],
      ['36', '知识'],
      ['188', '科技'],
      ['3', '音乐'],
      ['160', '生活'],
      ['211', '美食'],
      ['181', '影视'],
      ['177', '纪录片'],
      ['119', '鬼畜'],
      ['129', '舞蹈'],
      ['234', '运动'],
      ['223', '汽车'],
    ],
  },
];
export const users: Filter[] = [
  {
    rail: 'search.userOrder',
    key: 'order',
    label: '排序',
    options: [
      ['default', '默认排序'],
      ['fans', '粉丝数最多'],
      ['level', '等级最高'],
    ],
  },
  {
    rail: 'search.userType',
    key: 'userType',
    wire: 'uint',
    alias: 'user_type',
    label: '身份',
    selectedOnly: '2',
    options: [
      ['0', '全部'],
      ['1', 'UP 主'],
      ['2', '普通用户'],
      ['3', '认证用户'],
    ],
  },
];

export const filters = [...videos, ...users];
export const keys = [...new Map(filters.map((row) => [row.key, row])).values()];
