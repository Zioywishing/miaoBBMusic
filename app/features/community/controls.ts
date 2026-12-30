import { catalogEvent } from './catalog';
import { liveEvent } from './live';

type Context = {
  signedIn: boolean;
  authKnown: boolean;
  owner: boolean;
  pending: boolean;
  collection: boolean;
  tab: string;
  order: string;
  mode: string;
};

type Subject = 'mid' | 'authorMid' | 'uid';
type Surface = 'profile' | 'relations' | 'members' | 'author' | 'room';

// A finite set of bindings shared by all rows. Only the native adapter holds
// the subject, so scrolling and optimistic updates don't need a JS round trip.
function buttons(ctx: Context, surface: Surface, target: Subject) {
  const assign =
    ctx.signedIn &&
    (surface === 'profile' || (surface === 'relations' && ctx.owner && ctx.tab === 'followings'));
  const button = (active: boolean, mutual = false) => ({
    active,
    label: !active ? '关注' : mutual && surface === 'relations' ? '互相关注' : '已关注',
    icon: active ? 'user-check' : 'user-plus',
    group: ctx.signedIn && surface === 'members' ? '设置分组' : active && assign ? '分组' : null,
    intent: !ctx.signedIn ? 'login' : ctx.pending ? 'disabled' : active ? 'unfollow' : 'follow',
    confirm: ctx.signedIn && !ctx.pending && active ? '确定取消关注这位 UP 主？' : null,
  });
  return {
    target,
    self: null,
    unknown: surface === 'author' ? null : button(false),
    inactive: button(false),
    active: button(true),
    mutual: button(true, true),
  };
}

export function socialControls(ctx: Context) {
  const feed = catalogEvent({ type: 'feed', mode: ctx.mode });
  const space = catalogEvent({
    type: 'space',
    tab: ctx.collection ? 'collections' : ctx.tab,
    mid: '',
    profile: '',
    skip: true,
    collection: false,
  });
  const live = liveEvent({
    type: 'liveList',
    room: false,
    tab: ctx.tab,
    cached: false,
    skip: false,
  });
  if (
    !feed ||
    typeof feed !== 'object' ||
    !('mode' in feed) ||
    !feed.tabs ||
    !space ||
    typeof space !== 'object' ||
    !('orders' in space) ||
    !space.orders ||
    !space.tabs ||
    !live ||
    typeof live !== 'object' ||
    !('tabs' in live) ||
    !live.tabs
  )
    throw new Error('社交标签配置无效');

  const mode = feed.tabs.some(([key]) => key === feed.mode) ? feed.mode : 'video';
  const tab = space.tab;
  const spaceLabel = (key: string) => {
    const entry = space.tabs?.find(([id]) => id === key);
    if (!entry) throw new Error('个人空间标签无效');
    return entry[1];
  };
  const relations = ['followings', 'followers'].map((key) => ({
    label: spaceLabel(key),
    active: tab === key,
    counter: key === 'followings' ? 'followingCount' : 'fans',
    params: { tab: key, keyword: null },
  }));
  const followed = live.source === 'followed';
  const like = (value: boolean) =>
    !ctx.signedIn ? 'login' : ctx.pending ? 'disabled' : value ? 'like' : 'unlike';
  return {
    login: { dest: 'login', label: '去登录' },
    feedGate: !ctx.signedIn && ctx.authKnown,
    gateOnPrompt: !ctx.signedIn,
    relationCopy: {
      profileError: '个人资料加载失败',
      feedError: '空间内容加载失败',
      retry: '重试',
      placeholder: '搜索已关注的 UP 主…',
      label: '搜索关注',
      hidden: tab === 'followings' ? '该用户已隐藏关注列表' : '该用户已隐藏粉丝列表',
      hint: '受对方空间隐私设置保护',
      empty: tab === 'followings' ? '暂无关注' : '暂无粉丝',
      emptyQuery: '未找到名称含“{keyword}”的已关注 UP 主',
      limited: '受 B 站隐私限制，仅可查看前 5 页',
      end: '已经到底了',
    },
    feedTitle: '登录后查看关注动态',
    feedHint: '登录后查看关注 UP 主的最新投稿',
    liveHint: '登录后查看关注的开播主播',
    chatHint: '登录后参与直播聊天',
    chatEnabled: ctx.signedIn,
    user: 'space',
    all: { label: '全部', params: { tab: 'followings', standalone: true } },
    group: 'groups',
    stats: [
      { label: '粉丝', key: 'fans', tab: 'followers' },
      { label: '关注', key: 'followingCount', tab: 'followings' },
      { label: '获赞', key: 'likeNum', tab: '' },
    ],
    manage: ctx.owner && ctx.signedIn && tab === 'followings' ? '管理分组' : null,
    profile: buttons(ctx, 'profile', 'mid'),
    members: buttons(ctx, 'members', 'mid'),
    relations: buttons(ctx, 'relations', 'mid'),
    author: buttons(ctx, 'author', 'authorMid'),
    room: buttons(ctx, 'room', 'uid'),
    post: {
      dest: 'dynamic',
      read: '阅读全文',
      expand: '展开全文',
      collapse: '收起',
      card: ['video', 'dynamic'],
      comments: ['videoComments', 'dynamic', 'typedComments', 'aidComments'],
      articleComments: ['videoComments', 'typedComments', 'aidComments'],
      defaultType: 17,
      like: like(true),
      unlike: like(false),
      label: '赞',
      comment: '评论',
      menu: ['copy', 'author', 'refresh'],
      copy: '复制动态链接',
      author: '前往 UP 主空间',
      refresh: '刷新',
    },
    stream: mode !== 'video',
    feedTabs: feed.tabs.map(([key, label]) => ({
      label,
      active: mode === key,
      params: { feedType: key },
    })),

    spaceTabs: ['videos', 'collections', 'favorites', 'dynamics', 'coins', 'likes'].map((key) => ({
      label: spaceLabel(key),
      active: tab === key,
      params: { tab: key },
    })),
    orders: space.orders.map(([order, label]) => ({
      label,
      active: (ctx.order || 'pubdate') === order,
      params: { order },
    })),
    relationTabs: relations,
    relationSearch: tab === 'followings',
    relationPage: relations.some((item) => item.active),
    followed,
    liveGate: followed && !ctx.signedIn,
    // The visual strip in beta puts followed rooms before popular rooms.
    liveTabs: [...live.tabs].reverse().map((item) => ({
      ...item,
      label: item.params.tab === 'followed' ? '关注主播' : item.label,
    })),
  };
}
