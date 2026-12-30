import { For, Show, computed } from '@lim/signals-runtime';
import {
  scroll,
  template,
  type PageInput,
  type Row,
  type Snapshot,
  type WidgetTree,
} from '../../contracts/sections';
import { disclosures } from '../../features/community/disclosure';
import { spaceTab } from '../../features/community/catalog';

type Facts = NonNullable<NonNullable<Snapshot['community']>['profile']>;
type Tab = ReturnType<typeof spaceTab>;

function Profile(tree: WidgetTree) {
  const header = computed(() =>
    tree
      .items()
      .filter(
        ({ row }) =>
          row.kind === 'profileHeader' ||
          row.kind === 'profileTabs' ||
          (row.kind === 'profileNotice' && row.field === 'profile'),
      ),
  );
  const feed = computed(() => tree.items().filter((item) => !header().includes(item)));
  return Show({
    when: () => tree.items()[0]?.kind === 'relations',
    children: () => tree.named('relations'),
    fallback: () =>
      tree.group(
        For({
          each: header,
          key: (item) => item.key,
          children: (_, item) => tree.widget(item().key),
        }),
        tree.group(
          For({
            each: feed,
            key: (item) => item.key,
            children: (_, item) => tree.widget(item().key),
          }),
        ),
      ),
  });
}
function profileHeader(facts: Facts): Row {
  const kind = 'profileHeader';
  if (facts.owner || typeof facts.blocked !== 'boolean') return { kind };
  const moderation = facts.blocked
    ? {
        kind: 'unblock' as const,
        label: '取消屏蔽',
        message: '已屏蔽此 UP 主（推荐与搜索中将隐藏其内容）',
      }
    : { kind: 'block' as const, label: '屏蔽', confirm: '屏蔽此 UP 主的视频、动态与评论？' };
  return { kind, moderation };
}
function privacy(tab: Tab): Row {
  const hint = '受对方空间隐私设置保护';
  if (tab === 'favorites')
    return {
      kind: 'profilePrivacy',
      title: '该 UP 主未公开收藏夹',
      hint: '该用户已隐藏收藏夹，受隐私设置保护',
    };
  const title =
    tab === 'likes'
      ? '该用户已隐藏最近点赞的视频'
      : tab === 'coins'
        ? '该用户已隐藏最近投币的视频'
        : '该用户已隐藏粉丝列表';
  return { kind: 'profilePrivacy', title, hint };
}
function clipGrid(tab: Tab, facts: Facts, page: Snapshot): Row {
  const order = tab === 'videos';
  const count = facts.total || String(facts.videos);
  const owner = facts.owner;
  const empty =
    tab === 'coins'
      ? owner
        ? '你近期还没有投币记录'
        : '暂无公开的最近投币视频'
      : tab === 'likes'
        ? owner
          ? '你近期还没有点赞记录'
          : '暂无公开的最近点赞视频'
        : facts.keyword
          ? '没有找到匹配的投稿'
          : owner
            ? '暂无公开投稿'
            : '该 UP 主暂无公开投稿';
  const suffix = tab === 'coins' ? '个最近投币视频' : tab === 'likes' ? '个最近点赞视频' : '条投稿';
  return {
    kind: 'profileClips',
    order,
    placeholders: !facts.videos && page.pending ? (order ? 8 : 6) : 0,
    empty,
    footer: page.next || !facts.videos ? '' : '共 ' + count + ' ' + suffix,
    gap: order ? 18 : 8.5,
  };
}
function content(tab: Tab, facts: Facts, page: Snapshot): Row[] {
  if (facts.feedError)
    return [
      { kind: 'profileNotice', field: 'feed', title: '空间内容加载失败', retry: '重试' },
      ...(!page.authenticated ? [{ kind: 'profileLogin' } as const] : []),
    ];
  if (facts.denied) return [privacy(tab)];
  if (tab === 'dynamics')
    return [{ kind: 'profilePosts', empty: facts.owner ? '暂无公开动态' : '该 UP 主暂无公开动态' }];
  if (tab === 'collections' || tab === 'favorites') {
    const favorites = tab === 'favorites';
    return [
      {
        kind: 'profileFolders',
        favorites,
        pending: page.pending,
        empty:
          (facts.owner ? '' : '该 UP 主') + (favorites ? '暂无公开收藏夹' : '暂无合集或视频列表'),
        footer:
          page.next || !facts.folders
            ? ''
            : '共 ' + facts.folders + ' 个' + (favorites ? '公开收藏夹' : '合集'),
      },
    ];
  }
  return [clipGrid(tab, facts, page)];
}
export function Space({ params }: PageInput, page: Snapshot) {
  const tab = spaceTab(params?.tab);
  if (tab === 'followers' || tab === 'followings')
    return { ...scroll({ kind: 'relations' }), [template]: Profile };
  const facts = page.community?.profile ?? {
    owner: false,
    keyword: false,
    denied: false,
    profileError: false,
    feedError: false,
    videos: 0,
    folders: 0,
    total: '',
  };
  const rows: Row[] = [profileHeader(facts)];
  if (facts.profileError)
    rows.push({
      kind: 'profileNotice',
      field: 'profile',
      title: '个人资料加载失败',
      retry: '重试',
    });
  rows.push({ kind: 'profileTabs' });
  if (tab === 'videos')
    rows.push({
      kind: 'profileOrder',
      placeholder: facts.owner ? '搜索我的投稿' : '搜索 TA 的投稿',
      label: '搜索投稿',
    });
  return { ...scroll(...rows, ...content(tab, facts, page)), [template]: Profile };
}
export const model = () => disclosures('bio', 'expandPost');

export function relationsHeading(own: boolean) {
  return { title: own ? '我的关注与粉丝' : '$name的社交关系', placeholder: 'UP 主' };
}
