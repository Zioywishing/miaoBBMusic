// Empty means absent. A redacted invalid ID (null) must stop fallback to a
// different subject even when that subject has a valid numeric ID.
type SubjectId = string | null;
type Subject = {
  route: string;
  oid: SubjectId;
  replyType: number;
  commentId: SubjectId;
  commentType: number;
  articleId: SubjectId;
  articleOid: SubjectId;
  articleType: number;
  dynamicId: SubjectId;
  canonical: string;
  canonicalType: number;
  video: string;
  aid: string;
  detail: boolean;
  focus: string;
  focusRoot: string;
};
type Target = { oidStr: string; replyType: number } | { video: true };
type Query = Subject & {
  standalone: boolean;
  thread: string;
  first: boolean;
  sort: string;
  routeSort: string;
  previous: string;
  loaded: boolean;
  cursor: boolean;
  show: boolean;
  interact: boolean;
};
export type DiscussionEvent =
  | ({ type: 'query' } & Query)
  | ({ type: 'focus'; dismissed: boolean; auto: boolean; current: string } & Subject)
  | {
      type: 'focused';
      root: string;
      target: string;
      replies: string[];
      hasRoot: boolean;
      missing: boolean;
      failed: boolean;
      auto: boolean;
      fired: boolean;
      signedIn: boolean;
      editing: boolean;
    }
  | { type: 'replies'; append: boolean; loading: boolean; more: boolean; page: number }
  | {
      type: 'replyPage';
      append: boolean;
      page: number;
      previous: number;
      existing: string[];
      incoming: string[];
    }
  | {
      type: 'page';
      route: string;
      thread: boolean;
      pending: boolean;
      failed: boolean;
      more: boolean;
      host: boolean;
      sorted: boolean;
      cursor: boolean;
    }
  | { type: 'comments'; thread: boolean; end: boolean; changed: boolean; loggedIn: boolean }
  | {
      type: 'draft';
      oid: string;
      kind: number;
      aid: string;
      video: string;
      root: string;
      parent: string;
      save: boolean;
      text: boolean;
    }
  | { type: 'send'; pending: boolean; busy: boolean; text: boolean; root: string; parent: string }
  | {
      type: 'posted';
      root: string;
      id: string;
      standalone: boolean;
      main: boolean;
      exists: boolean;
      focus: string;
      inFocus: boolean;
      thread: string;
      loaded: boolean;
      inThread: boolean;
      preview: boolean;
    }
  | { type: 'emotes'; pending: boolean; loaded: boolean }
  | { type: 'recent'; match: number; size: number };

function subject(e: Subject, canonical: boolean): Target | null {
  if (canonical && e.canonical) return { oidStr: e.canonical, replyType: e.canonicalType || 1 };
  if (e.route === 'dynamic' || e.route === 'article') {
    // Album notifications can resolve to an article whose fallback type is 17.
    if (e.oid && e.replyType === 11) return { oidStr: e.oid, replyType: 11 };
    const oidStr = [e.articleOid, e.oid, e.commentId, e.articleId, e.dynamicId].find(
      (value) => value !== '' && value !== undefined,
    );
    return oidStr
      ? { oidStr, replyType: e.articleType || Math.max(e.replyType, e.commentType) || 17 }
      : null;
  }
  if (e.route === 'comments' && e.oid) return { oidStr: e.oid, replyType: e.replyType || 1 };
  if (e.detail || e.video || e.aid) return { video: true };
  return null;
}
const read = { timeoutMs: 10000, retryMs: 300 };
const missing = '原评论已被删除或不可见';
export function discussionEvent(e: DiscussionEvent) {
  switch (e.type) {
    case 'query': {
      const sort = e.standalone
        ? e.routeSort || e.sort || 'hot'
        : e.sort === 'time'
          ? 'time'
          : 'hot';
      const changed = !e.standalone && (e.loaded || !!e.previous) && (e.previous || 'hot') !== sort;
      const cursor = !changed && e.cursor;
      const append = cursor && e.loaded;
      const root = e.focusRoot || e.focus;
      const seek = e.standalone ? !e.thread && e.first : !append && !changed;
      const target = subject(e, false);
      return {
        sort,
        changed,
        cursor,
        append,
        target,
        seek: seek ? root : '',
        thread: !!e.thread,
        enabled:
          e.standalone || (e.route === 'dynamic' ? !!target : e.interact && (e.show || !!root)),
        read,
      };
    }
    case 'comments':
      return {
        sort: !e.thread,
        compose: e.loggedIn,
        pager: e.thread,
        next: !e.thread && !e.end && e.changed,
        title: e.thread ? '回复' : '评论',
        label: e.thread ? '回复楼主' : '写评论',
      };
    case 'focus': {
      const root = e.focusRoot || e.focus;
      const target = subject(e, true);
      if (e.dismissed || !root || !target) return null;
      // A detail's initial aid/bvid and its canonical comments DTO are the same
      // discussion. Supplement completion must not reopen a dismissed editor.
      const identity = e.detail
        ? e.video || e.aid
        : 'oidStr' in target
          ? target.oidStr
          : e.video || e.aid;
      const kind = e.detail ? 1 : 'oidStr' in target ? target.replyType : 1;
      const key = [e.route, identity, kind, root, e.focus].join(':');
      if (key === e.current) return null;
      return { key, target, root, focus: e.focus, auto: e.auto, page: 1, pageSize: 20, read };
    }
    case 'focused': {
      if (e.failed) return { error: e.missing ? missing : null, thread: false, compose: false };
      if (!e.hasRoot && !e.replies.length) return { error: missing, thread: false, compose: false };
      const thread = !!e.target && e.root !== e.target;
      const compose = e.auto && !e.fired && e.signedIn && !e.editing;
      return {
        thread,
        compose,
        parent: e.target || e.root,
        index: thread ? e.replies.indexOf(e.target) : -1,
      };
    }
    case 'replies':
      return e.append && (e.loading || !e.more)
        ? null
        : { page: e.append ? (e.page || 1) + 1 : 1, pageSize: 20, read };
    case 'replyPage': {
      if (e.append && e.page <= e.previous) return { error: '未取得下一页回复', indices: [] };
      const seen = new Set(e.existing);
      return {
        indices: e.incoming.flatMap((id, i) => {
          if (!e.append) return [i];
          if (seen.has(id)) return [];
          seen.add(id);
          return [i];
        }),
      };
    }
    case 'page':
      if (e.pending || e.failed || !e.more) return 'none';
      if (e.thread) return 'replies';
      if (e.route === 'comments') return 'append';
      return e.host && e.sorted && e.cursor ? 'panel' : 'none';
    case 'draft':
      return {
        key: [e.oid || e.video || e.aid, e.kind || 1, e.root, e.parent].join(':'),
        keep: e.save && e.text,
      };
    case 'send':
      return { submit: !e.pending && !e.busy && e.text, prefix: !!e.root && e.parent !== e.root };
    case 'posted': {
      const reply = !!e.root;
      const refresh = !e.id || (!reply && !e.main);
      const focus = reply && e.focus === e.root;
      const thread = reply && e.thread === e.root;
      const counted = e.preview || (focus && e.inFocus) || (thread && e.inThread);
      return {
        reload: refresh && e.standalone,
        refresh: refresh && !e.standalone,
        retry: refresh ? !e.standalone && !!e.thread : thread && !e.loaded,
        main: !refresh && !reply && !e.exists,
        parent: !refresh && reply && !counted,
        focus: !refresh && focus && !e.inFocus,
        thread: !refresh && thread && e.loaded && !e.inThread,
        previewLimit: 2,
      };
    }
    case 'emotes':
      return !e.pending && !e.loaded;
    case 'recent':
      return Array.from({ length: e.size }, (_, i) => i)
        .filter((i) => i !== e.match)
        .slice(0, 9);
  }
}
