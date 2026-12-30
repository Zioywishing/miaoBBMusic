import { uint } from '../../utils/scalars';

// No user object, URL, login key or credential is needed for this state machine.
// The host serializes each host's ticket and compares the action generation.
export type LoginRead = {
  op: 'login';
  command: 'load' | 'auth.startQrLogin' | 'auth.pollQrLogin' | 'auth.logout';
  ticket: 'idle' | 'waiting' | 'expired';
  now: string;
  expires: string;
  next: string;
  status: string;
  rejected: boolean;
  stale: boolean;
};
export type LoginResult = {
  op: 'loginResult';
  effect: 'start' | 'poll' | 'logout';
  status: string;
  failed: boolean;
};

const interval = 2000;
function waiting(error?: string) {
  return { view: 'waiting', refresh: interval, label: '刷新状态', message: '等待手机确认', error };
}
function expired() {
  return {
    view: 'expired',
    label: '重新获取二维码',
    error: '登录二维码已过期，请重新获取。',
    message: '二维码已过期',
  };
}
export function login(e: LoginRead) {
  if (e.stale) return { effect: 'reject', error: '登录状态已更新，请刷新后重试。' };
  switch (e.command) {
    case 'auth.logout':
      return { effect: 'logout' };
    case 'auth.startQrLogin':
      return { effect: 'start', refresh: interval };
    case 'auth.pollQrLogin':
      if (e.ticket !== 'waiting') return { effect: 'reject', error: '请重新获取登录二维码。' };
      break;
    case 'load':
      if (e.status === 'authenticated' && !e.rejected) return { view: 'signed' };
      if (e.ticket === 'idle') return { effect: 'start', refresh: interval };
      if (e.ticket === 'expired') return expired();
      if (e.status !== 'waiting' && !(e.status === 'authenticated' && e.rejected)) return expired();
      break;
  }
  if (uint(e.expires) <= uint(e.now)) return expired();
  if (e.command === 'load' && uint(e.now) < uint(e.next)) return waiting();
  return { effect: 'poll' };
}

export function loginResult(e: LoginResult) {
  switch (e.effect) {
    case 'logout':
      return e.failed
        ? { error: '退出登录失败，请重试。' }
        : { view: 'idle', message: '已退出登录' };
    case 'start':
      return e.failed
        ? {
            view: 'anonymous',
            label: '获取二维码',
            error: '登录二维码生成失败，请检查网络后重试。',
          }
        : { ...waiting(), message: '二维码已生成' };
    case 'poll':
      if (e.failed) return waiting('暂时无法刷新登录状态，请检查网络后重试。');
      if (e.status === 'authenticated')
        return { view: 'signed', completed: true, message: '登录成功' };
      if (e.status === 'expired') return expired();
      return waiting();
  }
}

export function loginEvent(e: LoginRead | LoginResult) {
  return e.op === 'login' ? login(e) : loginResult(e);
}
