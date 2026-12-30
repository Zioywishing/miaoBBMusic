import { daySelection, seasonFilters } from '../../features/library/policy';
import type { SeasonFacts, SubscriptionSection } from '../../contracts/subscriptions';

const marks = ['想看', '在看', '看过'];
const weekdays = ['', '周一', '周二', '周三', '周四', '周五', '周六', '周日'];
export function subscriptions(
  timeline: boolean,
  gate: boolean,
  pending: boolean,
  records: number,
  facts?: SeasonFacts,
): SubscriptionSection[] {
  const { followType, followStatus, timelineType } = seasonFilters(facts ?? {});
  const kind = Number(followType),
    status = Math.min(3, Number(followStatus));
  const total = facts?.total || String(records);
  const labels = ['全部', ...marks];
  const loading = pending && !records;
  const kinds: Extract<SubscriptionSection, { kind: 'subscriptionTabs' }>['kinds'] = [
    '追番',
    '追剧',
  ].map((label, i) => ({
    label,
    active: !timeline && kind === i + 1,
    target: {
      tab: 'pgc',
      followType: i + 1,
      ...(gate || timeline || (pending && !records) ? {} : { followStatus: status }),
    },
  }));
  kinds.push({ label: '时间表', active: timeline, target: { tab: 'timeline' } });
  const header: Extract<SubscriptionSection, { kind: 'subscriptionTabs' }> = {
    kind: 'subscriptionTabs',
    kinds,
    states: [],
  };
  if (timeline) {
    const dates = facts?.days ?? [];
    const { index, start, end } = daySelection(dates, facts?.date || undefined);
    const selected = dates[index];
    const calendarLoading = pending && !dates.length;
    const type = Number(timelineType);
    return [
      header,
      {
        kind: 'calendarTabs',
        loading: calendarLoading,
        types: (
          [
            ['番剧', 1],
            ['国创', 4],
          ] as const
        ).map(([label, value]) => ({
          label,
          active: type === value,
          target: { tab: 'timeline', timelineType: value },
        })),
        days: dates.slice(start, end).map((day) => {
          const week = day.isToday ? '今天' : weekdays[Math.min(day.dayOfWeek, 7)]!;
          return {
            label: day.date ? week + ' ' + day.date : week,
            active: day.date === selected?.date,
            target: { tab: 'timeline', timelineType: type, date: day.date },
          };
        }),
        ...(selected ? { count: '当日 ' + selected.count + ' 部' } : {}),
      },
      {
        kind: 'episodeGrid',
        loading: calendarLoading,
        empty: '当天暂无排期更新',
        time: '--:--',
        untitled: '未命名番剧',
      },
    ];
  }
  if (gate)
    return [
      header,
      {
        kind: 'subscriptionNotice',
        title: '未登录 B 站账号',
        hint: '登录后同步查看你的追番与追剧清单及续看进度，也可切至上方「时间表」免登录浏览本周新番排期',
        label: '去登录',
        target: 'login',
      },
    ];
  header.states = labels.map((label, i) => ({
    label,
    active: status === i,
    target: { tab: 'pgc', followType: kind, followStatus: i },
  }));
  if (!loading) header.count = '共 ' + total + ' 部';
  if (!loading && !records)
    return [
      header,
      status === 0
        ? {
            kind: 'subscriptionNotice',
            title: kind === 2 ? '还没有追剧记录' : '还没有追番记录',
            hint: '可在搜索页「番剧 / 影视」或播放页一键加入',
            label: '去搜索发现',
            target: 'search',
          }
        : {
            kind: 'subscriptionNotice',
            title: '暂无「' + labels[status] + '」的' + (kind === 2 ? '影视' : '番剧'),
            hint: '可在卡片更多菜单或播放页调整观影状态',
            label: '查看全部',
            target: { tab: 'pgc', followType: kind, followStatus: 0 },
          },
    ];
  return [
    header,
    {
      kind: 'seasonGrid',
      loading,
      withStatus: status === 0,
      unwatched: '尚未观看',
      menu: [
        ...marks.map((text, i) => ({
          label: '标记为' + text,
          text,
          status: i + 1,
          command: 'mark' as const,
        })),
        {
          label: kind === 2 ? '取消追剧' : '取消追番',
          command: 'unfollow',
          prompt: '不再追看“{title}”？',
        },
      ],
      footer: '已显示全部 ' + total + ' 部',
    },
  ];
}
