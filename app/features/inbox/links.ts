// A link is a reference to a field on the retained native item. Text, media
// resources, ids and cursor values never make a round trip through this plan.
export interface MessageFacts {
  kind: string;
  target: string | null;
  hasActor: boolean;
  extra: string;
  video: boolean;
  dynamic: boolean;
  oid: boolean;
  oidText: boolean;
  longOid: boolean;
  aid: boolean;
  parent: boolean;
  root: boolean;
  type: string;
}

function links(f: MessageFacts) {
  const album = f.type === '11' || f.type === '17';
  const discussion = album || f.type === '1';
  const video = f.video && f.target !== 'other';
  const post = f.dynamic
    ? 'dynamicId'
    : f.oidText && (f.type === '17' || f.longOid)
      ? 'oidStr'
      : null;
  const actor = f.hasActor ? 'actor' : 'none';
  const jump =
    f.target === 'dynamic' ? (post ? 'dynamic' : album && f.oid ? 'comments' : 'notice') : 'notice';
  // Body, cover and inline reply intentionally have different targets.
  const body = f.target === null ? actor : video ? 'detail' : jump;
  const cover =
    f.target === 'dynamic'
      ? post
        ? 'dynamic'
        : f.oidText
          ? 'album'
          : 'none'
      : f.target === 'video' && f.video
        ? 'detail'
        : 'none';
  const showActions =
    (f.kind === 'reply' || f.kind === 'at') &&
    f.target !== 'other' &&
    f.parent &&
    discussion &&
    (f.oid || f.aid || f.video);
  const reply = video
    ? 'detail'
    : (f.target === 'dynamic' || album) && post
      ? 'dynamic'
      : album && f.oid
        ? 'comments'
        : f.oid || f.aid
          ? 'thread'
          : 'none';
  return {
    actor,
    body,
    cover,
    post,
    parent: f.parent,
    root: f.root,
    includeOid: f.oidText,
    includeType: f.type !== '0',
    controls: showActions
      ? [
          {
            action: 'like',
            label: '赞',
            icon: 'like',
            selectedLabel: '已赞',
            selectedIcon: 'liked',
          },
          { action: reply, label: '回复', icon: 'reply' },
        ]
      : [],
  };
}

export function messageBindings(items: MessageFacts[]) {
  if (items.length > 64) throw new RangeError('message projection overflow');
  return items.map((item) => {
    const label =
      item.kind === 'reply'
        ? '回复了你的评论'
        : item.kind === 'at'
          ? '@了你'
          : item.kind === 'like'
            ? '赞了你的内容'
            : '';
    return {
      system: item.kind === 'system',
      titleFallback: '系统通知',
      summary: item.extra !== '0' ? '等 ' + String(BigInt(item.extra) + 1n) + ' 人' + label : label,
      ...links(item),
    };
  });
}
