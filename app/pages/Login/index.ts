import { logoutPrompt } from '../../features/account/logout';
import { For } from '@lim/signals-runtime';
import { ActionList } from '../../components/ActionList';
import { login } from './controls';
import {
  scroll,
  template,
  type PageInput,
  type Snapshot,
  type QrPart,
  type WidgetTree,
} from '../../contracts/sections';

function LoginContents(tree: WidgetTree) {
  return For({
    each: tree.items,
    key: (row) => row.key,
    children: (scope, entry) => {
      const row = entry().row;
      if (row.kind === 'accountLinks') {
        return ActionList(scope, {
          entries: () => {
            const current = entry().row;
            return current.kind === 'accountLinks' ? current.links : [];
          },
          width: () => Math.min(row.width, tree.state().snapshot?.frame?.width ?? 1),
          dark: tree.dark,
          rowHeight: row.rowHeight,
          font: 15,
          weight: 450,
          leading: 1.5,
          labelY: 15.75,
          outlined: true,
          left: 48,
          right: 34,
          register: (handle) => tree.position(scope, 'accountLinks', handle),
          bind: (key) => tree.handle(key ? '@' + key : entry().key),
          decoration: (key) => tree.outlet(key + '.icons'),
        });
      }
      if (row.kind !== 'qrCard') return tree.widget(entry().key);
      return tree.group(
        tree.widget(entry().key),
        For({
          each: () => {
            const card = entry().row;
            return card.kind === 'qrCard' ? card.parts : [];
          },
          key: (part) => part.kind,
          children: (_, part) => tree.outlet('login.' + part().kind),
        }),
      );
    },
  });
}

export function Login(p: PageInput, s: Snapshot) {
  const data = s.login ?? { status: '', sessionExpired: false, pending: false, hasQr: false };
  const form = login({
    ...data,
    type: 'login',
    authenticated: s.authenticated,
    loading: p.loading,
  });
  const compact = p.w <= 600;
  const height = compact ? 44 : 40;
  if (form.signed) {
    const width = 448;
    return {
      ...scroll(
        { kind: 'gap', height: compact ? 12 : 24 },
        {
          kind: 'accountBadge',
          width,
          height: 84,
          fallback: '我的账号',
          caption: '已登录 B 站账号',
          dest: 'space',
        },
        { kind: 'gap', height: 16 },
        {
          kind: 'accountLinks',
          width,
          rowHeight: 56,
          links: form.links.map((link) => ({ ...link, id: 'login.' + link.dest })),
        },
        { kind: 'gap', height: compact ? 20 : 24 },
        {
          kind: 'accountLogout',
          prompt: logoutPrompt,
          width,
          height,
          label: '退出登录',
          disabled: data.pending,
        },
        { kind: 'gap', height: 24 },
      ),
      [template]: LoginContents,
    };
  }
  const parts: QrPart[] = [
    { kind: 'title', label: '登录', height: 30 },
    { kind: 'hint', label: '使用哔哩哔哩 App 扫码登录', before: 7.1875, height: 19.5 },
    {
      kind: 'code',
      before: 24,
      size: 194,
      after: 18.390625,
      image: form.requesting ? 'loading' : form.poll ? 'resource' : 'placeholder',
    },
  ];
  if (!form.requesting && data.error) parts.push({ kind: 'error', after: 12 });
  parts.push(
    {
      kind: 'refresh',
      before: 4,
      label: form.label,
      action: form.poll ? 'poll' : 'request',
      busy: form.busy,
      width: 152,
      height,
    },
    { kind: 'later', before: 24, label: form.later, dest: form.dest, width: 79.2, height },
  );
  return {
    ...scroll({
      kind: 'qrCard',
      width: 384,
      inset: compact ? 21 : 29,
      top: compact ? 29 : 33,
      bottom: compact ? 25 : 29,
      parts,
    }),
    [template]: LoginContents,
  };
}
