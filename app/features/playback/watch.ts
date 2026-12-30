import { episodeFilters, filterFor } from '../episodes/filters';
import type { Settings } from '../../stores/settings';
import { discussionEvent, type DiscussionEvent } from '../discussion/requests';
import { resumePrompt, type Prompt } from './resume';
import { selection } from '../episodes/selection';

type Query = Extract<DiscussionEvent, { type: 'query' }>;
type Resume = Omit<Prompt, 'now' | 'signed' | 'episode'> & {
  episode: Prompt['episode'] | null;
};
type Queue = {
  parts: number;
  chapters: number;
  showChapters: boolean;
  episodes: number;
  declared: string;
  seasons: number;
  sections: number;
  preferred: number | null;
  current: number | null;
  items: number;
  index: string;
  selected: string;
  mode: string;
  enabled: boolean;
  editing: boolean;
  auto: boolean | null;
  defaultAuto: boolean;
};
export type WatchInput = {
  now: string;
  discussion: boolean;
  query: Query;
  signed: boolean;
  offline: boolean;
  hero: 'none' | 'card' | 'play' | 'live';
  loading: boolean;
  hasContent: boolean;
  playing: boolean;
  positioned: boolean;
  started: boolean;
  pending: boolean;
  selected: string;
  tab: string;
  downloadQuality?: string;
  expanded: boolean;
  description: boolean;
  summaryClosed: boolean;
  summary: boolean;
  summaryFailed: boolean;
  unsupported: boolean;
  tagsFailed: boolean;
  staff: number;
  preview: boolean;
  author: boolean;
  creator: boolean;
  own: boolean;
  pgc: boolean;
  season: boolean;
  seasonType: number;
  followStatus: number;
  following: boolean;
  optedIn: boolean;
  liked: boolean;
  coined: string;
  saved: boolean;
  episode: string;
  part: number | null;
  hasPart: boolean;
  resume: Resume | null;
  queue: Queue;
  badges: boolean;
  related: boolean;
  subtitles: boolean;
  supplemented: boolean;
  relatedEmpty: boolean;
  relatedFailed: boolean;
  closed: boolean;
  commentFailed: boolean;
  moreFailed: boolean;
  cursor: boolean;
  end: boolean;
  dismissed: boolean;
  thread: boolean;
  error: { classroom: boolean; region: boolean; vip: boolean };
};

type Click =
  | { kind: 'none' | 'login' | 'favorite' | 'later' | 'enqueue' | 'restart' | 'download' }
  | { kind: 'patch' | 'detail'; patch: Record<string, unknown> }
  | { kind: 'share' | 'progress'; url: string }
  | {
      kind: 'interact';
      action: 'like' | 'unlike' | 'coin' | 'triple';
      multiply: number;
      selectLike: boolean;
    }
  | { kind: 'follow' | 'series'; follow: boolean }
  | { kind: 'status'; status: number }
  | { kind: 'confirm'; text: string; click: Click }
  | { kind: 'menu'; buttons: Button[] };
type Button = { label: string; click: Click; active: boolean };
function button(label: string, click: Click, active = false): Button {
  return { label, click, active };
}
function confirm(text: string, click: Click): Click {
  return { kind: 'confirm', text, click };
}
function interact(
  action: 'like' | 'unlike' | 'coin' | 'triple',
  multiply = 1,
  selectLike = false,
): Click {
  return { kind: 'interact', action, multiply, selectLike };
}
const none: Click = { kind: 'none' };
function controls(e: WatchInput) {
  const auth = (click: Click): Click => (e.signed ? click : { kind: 'login' });
  const video = e.query.video;
  const online = !e.offline;
  const allowed = online && !!video && e.query.interact;
  const coined = BigInt(e.coined);
  const options: Button[] = [];
  if (allowed && coined < 2n) {
    const remaining = 2 - Number(coined);
    for (let amount = 1; amount <= remaining; amount++) {
      for (const like of e.liked ? [false] : [false, true]) {
        const label = amount + ' 枚硬币' + (like ? '，同时点赞' : '');
        options.push(
          button(
            label,
            confirm('确认投' + label + '？', interact('coin', amount, like)),
            amount === remaining && like !== e.liked,
          ),
        );
      }
    }
  }
  const actions = [
    {
      icon: 'like',
      ...button('赞', allowed ? auth(interact(e.liked ? 'unlike' : 'like')) : none, e.liked),
    },
    {
      icon: 'coins',
      ...button(
        '投币',
        options.length ? auth({ kind: 'menu', buttons: options }) : none,
        coined > 0n,
      ),
    },
    {
      icon: 'star',
      ...button(
        e.saved ? '已收藏' : '收藏',
        video && e.query.interact ? { kind: 'favorite' } : none,
        e.saved,
      ),
    },
  ];
  let follow: Button | null = null;
  if (online && e.pgc && e.season) {
    const verb = [1, 4].includes(e.seasonType) ? '追番' : '追剧';
    if (e.optedIn) {
      const choices = ['想看', '在看', '看过'].map((label, i) =>
        button(label, { kind: 'status', status: i + 1 }, e.followStatus === i + 1),
      );
      choices.push(
        button('取消' + verb, confirm('取消追看本季？', { kind: 'series', follow: false })),
      );
      follow = button(
        choices.find((b) => b.active)?.label ?? '已' + verb,
        auth({ kind: 'menu', buttons: choices }),
        true,
      );
    } else follow = button(verb, auth({ kind: 'series', follow: true }));
  } else if (online && !e.pgc && e.author && e.creator && !e.own) {
    const click: Click = { kind: 'follow', follow: !e.following };
    follow = button(
      e.following ? '已关注' : '关注',
      auth(e.following ? confirm('确定取消关注这位 UP 主？', click) : click),
      e.following,
    );
  }
  const more: Button[] = [];
  if (options.length)
    more.push(
      button(
        '一键三连',
        auth(confirm('点赞、收藏并投币，最多将使用 2 枚硬币。确认三连？', interact('triple'))),
      ),
    );
  if (e.queue.enabled) more.push(button('加入播放队列', { kind: 'enqueue' }));
  if (allowed) more.push(button('加入稍后再看', auth({ kind: 'later' })));
  if (e.episode || video) {
    const url =
      'https://www.bilibili.com/' +
      (e.episode
        ? 'bangumi/play/ep' + e.episode
        : 'video/' + video + (e.part ? '?p=' + (e.part + 1) : ''));
    more.push(button('复制视频链接', { kind: 'share', url }));
    if (e.playing && e.positioned)
      more.push(
        button('复制当前进度链接（{time}）', {
          kind: 'progress',
          url: url + (url.includes('?') ? '&' : '?') + 't=',
        }),
      );
  }
  if (e.started) more.push(button('从头播放', { kind: 'restart' }));
  if (online)
    more.push(
      button(
        '下载',
        e.playing ? { kind: 'download' } : { kind: 'detail', patch: { tab: 'download' } },
      ),
    );
  return { actions, follow, more, author: e.author, enabled: !e.pending };
}

function queuePlan(e: WatchInput) {
  const q = e.queue;
  const { active, tabs, count, playMode, label, section } = selection({
    ...q,
    surface: 'detail',
    pgc: e.pgc,
    chapters: q.showChapters ? q.chapters : 0,
    playing: q.current,
    playMode: q.mode,
  });
  const progress = (BigInt(q.index) + 1n).toString() + '/' + q.items;
  const editing = q.items > 1 && q.editing;
  const auto = q.auto ?? q.defaultAuto;
  return {
    tabs,
    active,
    count,
    progress,
    section,
    sections: q.sections > 1,
    seasons: q.seasons > 1,
    enqueue: q.enabled && q.episodes > 0,
    row:
      active === 'queue'
        ? 'play'
        : active === 'chapters'
          ? 'time'
          : active === 'season'
            ? 'episode'
            : 'part',
    partPatch: { partNumber: null, startMs: 0, summaryClosed: false },
    filter: filterFor(active),
    reveal: active !== 'chapters',
    editing,
    reorder: q.items > 1,
    clear: !editing,
    upFrom: 1,
    downUntil: Math.max(0, q.items - 1),
    mode: playMode,
    label,
    auto,
    toggle: e.pending
      ? null
      : q.auto !== null
        ? { queue: true, patch: { enabled: !auto } }
        : { queue: false, patch: { autoNext: !auto, autoPlayNext: !auto } },
    loop: e.playing,
    minLoop: 600,
    tolerance: 250,
  };
}

function prompt(e: WatchInput) {
  if (!e.resume) return null;
  const { episode, ...state } = e.resume;
  const result = resumePrompt({
    ...state,
    signed: e.signed,
    now: e.now,
    ...(episode ? { episode } : {}),
  });
  if (!result) return null;
  const [index, ms] = result;
  const different = index !== e.part;
  return {
    index,
    ms,
    seek: e.playing && !different,
    prefix: '上次看到 ' + (different && e.queue.parts > 1 ? 'P' + (index + 1) + ' ' : ''),
    label: '继续播放',
    dismiss: { kind: 'resumeDismissed', value: true },
  };
}

function errorPanel(e: WatchInput['error']) {
  if (e.classroom)
    return {
      title: 'B 站课堂内容暂不支持站内播放',
      hint: '请在官方客户端查看该课程内容。',
      retry: false,
    };
  if (e.region)
    return {
      title: '当前地区暂无播放版权',
      hint: '当前网络地区暂不支持播放该剧集，可返回浏览其他内容。',
      retry: false,
    };
  if (e.vip)
    return {
      title: '该剧集为大会员专享，暂无法播放',
      hint: '可在官方客户端查看，或返回浏览其他内容。',
      retry: false,
    };
  return { title: '视频信息加载失败', hint: '请检查网络连接后重试。', retry: true };
}

export type WatchFacts = Omit<
  WatchInput,
  'query' | 'queue' | 'related' | 'badges' | 'subtitles' | 'resume'
> & {
  query: Omit<Query, 'show'>;
  queue: Omit<Queue, 'enabled' | 'showChapters' | 'defaultAuto'> & { enabled?: boolean };
  resume: Omit<Resume, 'automatic' | 'show' | 'sync'> | null;
};

export function watchFromFacts(e: WatchFacts, prefs: ReturnType<Settings['reading']>) {
  return watchEvent({
    ...e,
    query: { ...e.query, show: prefs.comments },
    queue: {
      ...e.queue,
      enabled: e.queue.enabled ?? prefs.queue,
      showChapters: prefs.chapters,
      defaultAuto: prefs.auto,
    },
    related: prefs.related,
    badges: prefs.badges,
    subtitles: prefs.subtitles,
    resume: e.resume && { ...e.resume, ...prefs.prompt },
  });
}
export function watchEvent(e: WatchInput) {
  const q = e.query;
  const query = discussionEvent(q);
  const comments = discussionEvent({
    type: 'comments',
    thread: false,
    end: e.end,
    changed: e.cursor,
    loggedIn: e.signed,
  });
  if (
    !query ||
    typeof query !== 'object' ||
    !('enabled' in query) ||
    !comments ||
    typeof comments !== 'object' ||
    !('pager' in comments) ||
    typeof comments.title !== 'string'
  )
    throw new Error('无效的评论方案');
  const loading = e.discussion
    ? !q.loaded && !e.commentFailed && (e.loading || (q.route === 'dynamic' && !e.supplemented))
    : !q.detail && (e.loading || !e.hasContent);
  const queue = queuePlan(e);
  const tabs: { id: string; title: string }[] = [];
  // Restricted PGC still shows the explanation on the comments tab.
  if (!e.offline && (query.enabled || (!q.interact && (q.show || q.focus || q.focusRoot))))
    tabs.push({ id: 'comments', title: comments.title });
  if (queue.tabs.length) tabs.push({ id: 'queue', title: '选集' });
  if (!e.offline && e.related) tabs.push({ id: 'related', title: '推荐' });
  if (e.subtitles && e.selected === 'subtitles') tabs.push({ id: 'subtitles', title: '字幕' });
  const active = tabs.find((t) => t.id === e.selected)?.id ?? tabs[0]?.id ?? '';
  const switching = !!q.previous && query.changed;
  const summaryOpen = e.tab === 'summary' && !e.summaryClosed;
  const pending = e.loading && !e.summary;
  const watched = BigInt(e.resume?.watched ?? '0');
  const until = (watched > 1000000000000n ? watched : watched * 1000n) + 60000n;
  return {
    loading,
    tabs,
    active,
    queue,
    subtitleFilter: episodeFilters.subtitles,
    controls: controls(e),
    error: e.hero === 'none' && !loading ? errorPanel(e.error) : null,
    stage: !e.playing && (e.hero === 'play' || e.hero === 'live'),
    seek: e.playing,
    resume: prompt(e),
    expires: e.resume && e.signed && e.resume.sync && until > BigInt(e.now) ? String(until) : null,
    expanded: e.expanded,
    expand: loading ? null : { kind: 'expandedInfo', value: !e.expanded },
    staff: e.expanded && !e.pgc && e.staff > 1,
    preview: e.preview,
    description: e.description,
    toggleDescription: { kind: 'descriptionOpen', value: !e.description },
    tagsFailed: e.description && e.tagsFailed,
    tagLimit: 12,
    download: e.tab === 'download' && !e.offline ? downloadChoices(e.downloadQuality) : null,
    summary: {
      show: e.expanded && e.signed && !e.pgc && !!q.video && e.hasPart && !e.offline,
      open: summaryOpen,
      pending,
      retry: e.summaryFailed,
      empty: e.summaryFailed
        ? 'AI 视频总结加载失败，请稍后重试。'
        : e.unsupported
          ? '当前视频暂不支持 AI 总结'
          : '该视频暂未生成 AI 总结',
      toggle:
        e.tab === 'summary'
          ? { kind: 'patch', patch: { kind: 'summaryClosed', value: summaryOpen } }
          : { kind: 'detail', patch: { tab: 'summary', summaryClosed: false } },
    },
    related:
      loading || (!e.supplemented && e.relatedEmpty && !e.relatedFailed)
        ? 'loading'
        : e.relatedFailed
          ? 'retry'
          : e.relatedEmpty
            ? 'empty'
            : 'list',
    discussion: {
      badges: e.badges,
      signed: comments.compose,
      disabled: !q.interact,
      thread: active === 'comments' && e.thread,
      compose: active === 'comments' && q.interact && !e.closed,
      target: q.canonical ? { oidStr: q.canonical, replyType: q.canonicalType || 1 } : query.target,
      focus: e.dismissed ? '' : q.focusRoot || q.focus,
      switching,
      state: !q.interact
        ? 'disabled'
        : !switching && e.closed
          ? 'closed'
          : loading || (!q.loaded && (switching || (!e.commentFailed && !e.supplemented)))
            ? 'loading'
            : !switching && e.commentFailed
              ? 'retry'
              : 'list',
      more: comments.next ? (e.moreFailed ? 'retry' : 'loading') : 'end',
    },
  };
}

// A paused detail without an attached media session offers direct downloads.
// The native binding supplies the current part's address when a button fires.
export function downloadChoices(requested?: string) {
  const quality = requested || '80';
  return {
    quality,
    options: [
      ['80', '1080P'],
      ['64', '720P'],
      ['32', '480P'],
      ['16', '360P'],
    ].map(([value, label]) => ({ value, label, active: quality === value })),
    commands: [
      { label: '下载视频', mode: 'video' },
      { label: '仅下载音频', mode: 'audio' },
    ],
    list: '查看下载列表',
    close: button('收起', { kind: 'detail', patch: { tab: 'info' } }),
  };
}
