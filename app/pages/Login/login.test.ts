import { describe, expect, test } from 'bun:test';
import { loginEvent as dispatch, type LoginRead } from './login';
import { login as projectLogin } from './controls';
import type { LoginInput } from '../../contracts/sections';

const waiting: LoginRead = {
  op: 'login',
  command: 'load',
  ticket: 'waiting',
  now: '1000',
  next: '3000',
  expires: '181000',
  status: 'waiting',
  rejected: false,
  stale: false,
};

describe('登录决策', () => {
  test('等待期不重复请求，到期时优先取消旧票据', () => {
    expect(dispatch({ ...waiting, ticket: 'idle', status: 'anonymous' })).toEqual({
      effect: 'start',
      refresh: 2000,
    });
    expect(dispatch(waiting)).toMatchObject({ view: 'waiting', refresh: 2000 });
    expect(dispatch({ ...waiting, now: '2999' })).toMatchObject({ view: 'waiting' });
    expect(dispatch({ ...waiting, now: '3000' })).toEqual({ effect: 'poll' });
    expect(dispatch({ ...waiting, now: '181000' })).toMatchObject({
      view: 'expired',
      label: '重新获取二维码',
    });
    expect(dispatch({ ...waiting, status: 'anonymous' })).toMatchObject({ view: 'expired' });
    expect(dispatch({ ...waiting, ticket: 'expired' })).toMatchObject({ view: 'expired' });
  });
  test('保留本地身份的续期仍允许轮询，成功只标记本次回执', () => {
    const old = { ...waiting, status: 'authenticated' };
    expect(dispatch(old)).toEqual({ view: 'signed' });
    expect(dispatch({ ...old, rejected: true })).toMatchObject({ view: 'waiting' });
    expect(dispatch({ ...old, rejected: true, next: '0' })).toEqual({ effect: 'poll' });
    expect(dispatch({ ...old, ticket: 'idle', rejected: true })).toMatchObject({ effect: 'start' });
    expect(
      dispatch({ op: 'loginResult', effect: 'poll', status: 'authenticated', failed: false }),
    ).toMatchObject({ view: 'signed', completed: true });
    expect(dispatch({ ...old, ticket: 'idle' })).toEqual({ view: 'signed' });
  });
  test('换码、手动刷新与过期后的旧操作', () => {
    expect(dispatch({ ...waiting, command: 'auth.startQrLogin' })).toMatchObject({
      effect: 'start',
    });
    expect(dispatch({ ...waiting, command: 'auth.pollQrLogin' })).toEqual({ effect: 'poll' });
    expect(dispatch({ ...waiting, ticket: 'idle', command: 'auth.pollQrLogin' })).toMatchObject({
      effect: 'reject',
    });
    for (const command of ['auth.logout', 'auth.startQrLogin', 'auth.pollQrLogin'] as const)
      expect(dispatch({ ...waiting, command, stale: true })).toMatchObject({ effect: 'reject' });
    expect(dispatch({ ...waiting, command: 'auth.logout' })).toEqual({ effect: 'logout' });
    expect(
      dispatch({ op: 'loginResult', effect: 'logout', failed: false, status: 'anonymous' }),
    ).toMatchObject({ view: 'idle' });
  });
  test('失败保留重试入口且不误报成功', () => {
    const failed = { op: 'loginResult', status: '', failed: true } as const;
    expect(dispatch({ ...failed, effect: 'start' })).toMatchObject({
      label: '获取二维码',
      view: 'anonymous',
      error: expect.any(String),
    });
    expect(dispatch({ ...failed, effect: 'poll' })).toMatchObject({
      refresh: 2000,
      view: 'waiting',
      error: expect.any(String),
    });
    expect(dispatch({ ...failed, effect: 'logout' })).toEqual({ error: expect.any(String) });
    expect(dispatch({ ...failed, effect: 'poll', failed: false, status: 'expired' })).toMatchObject(
      { view: 'expired' },
    );
    expect(
      dispatch({
        ...waiting,
        now: '9007199254740992',
        next: '9007199254740993',
        expires: '9007199254740994',
      }),
    ).toMatchObject({ view: 'waiting' });
  });
});

test('登录等待、二维码失效与账号续期', () => {
  const login = {
    type: 'login',
    status: 'authenticated',
    hasQr: false,
    sessionExpired: false,
    authenticated: true,
    pending: false,
    loading: false,
  } satisfies LoginInput;
  expect(projectLogin(login)).toMatchObject({ signed: true });
  expect(projectLogin({ ...login, sessionExpired: true })).toMatchObject({ signed: false });
  expect(projectLogin({ ...login, hasQr: true, status: 'waiting', pending: true })).toMatchObject({
    signed: false,
    poll: true,
    busy: true,
  });
  expect(projectLogin({ ...login, hasQr: true, status: 'expired' })).toMatchObject({
    signed: false,
    poll: false,
    label: '重新获取二维码',
  });
});

import { Login } from './index';
test('login contents replace expired QR, error and account links as a unit', () => {
  const view = (status: string, pending = false) => {
    const login = { status, pending, hasQr: true, error: true, sessionExpired: false };
    return Login(
      { route: 'login', w: 390, params: {}, loading: false } as Parameters<typeof Login>[0],
      { login, authenticated: false } as Parameters<typeof Login>[1],
    ).rows;
  };
  const expired = view('expired')[0]!;
  if (expired.kind !== 'qrCard') throw new Error('missing code');
  expect(expired.parts.map((p) => p.kind)).toEqual([
    'title',
    'hint',
    'code',
    'error',
    'refresh',
    'later',
  ]);
  expect(expired.parts[2]).toMatchObject({ image: 'placeholder' });
  expect(expired.parts[4]).toMatchObject({ action: 'request' });
  const waiting = view('waiting')[0]!;
  expect(waiting).toMatchObject({ kind: 'qrCard' });
  if (waiting.kind === 'qrCard') expect(waiting.parts[4]).toMatchObject({ action: 'poll' });
  const requesting = view('expired', true)[0]!;
  if (requesting.kind !== 'qrCard') throw new Error('missing loading state');
  expect(requesting.parts.map((p) => p.kind)).toEqual([
    'title',
    'hint',
    'code',
    'refresh',
    'later',
  ]);
  expect(requesting.parts[2]).toMatchObject({ image: 'loading' });
});
