import type { LoginInput } from '../../contracts/sections';

export type LoginForm = {
  signed: boolean;
  poll: boolean;
  requesting: boolean;
  busy: boolean;
  label: string;
  later: string;
  dest: string;
  links: { dest: string; label: string; tab?: string }[];
};

export function login(e: LoginInput): LoginForm {
  const expired = e.status === 'expired';
  const poll = e.hasQr && !expired;
  const requesting = !poll && (e.pending || (e.loading && !e.authenticated));
  return {
    signed: e.status === 'authenticated' && !poll && !e.sessionExpired,
    poll,
    requesting,
    busy: requesting || e.pending,
    label: expired ? '重新获取二维码' : poll ? '刷新状态' : '获取二维码',
    later: '稍后登录',
    dest: 'search',
    links: [
      { dest: 'favorites', label: '我的收藏' },
      { dest: 'history', label: '云端历史', tab: 'cloud' },
      { dest: 'later', label: '稍后再看' },
      { dest: 'messages', label: '我的消息' },
    ],
  };
}
