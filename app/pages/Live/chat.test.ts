import { expect, test } from 'bun:test';
import { PageScopes } from '../../router/scopes';
import { chatPanel } from './chat';
import { chatAuthor, estimateChatMessageHeight } from './chatPanel';

test('直播消息窗口以消息类型起步，换行交给实测行高', () => {
  const msg = {
    id: 'a',
    uid: '1',
    kind: 'danmaku' as const,
    uname: 'u',
    text: 'a',
    color: '',
    price: 0,
    isSelf: false,
    timestampMs: 0,
  };
  const seed = estimateChatMessageHeight(msg, 260);
  expect(estimateChatMessageHeight({ ...msg, text: '👩‍💻中文'.repeat(100) }, 260)).toBe(seed);
  expect(estimateChatMessageHeight({ ...msg, kind: 'superchat' }, 260)).toBeGreaterThan(seed);
});

test('房间开合与回到底部只属于入栈的页面，离页和切账号后无法写入', () => {
  const scope = new PageScopes();
  const room = (roomId: string) => scope.enter({ name: 'live', params: { roomId } });
  const apply = (generation: number, kind: 'description' | 'chatBottom') =>
    scope.event({ op: 'intent', intent: { kind, open: true }, generation }, 2);
  room('11');
  expect(apply(1, 'description')).toBeNull();
  expect(apply(2, 'description')).toEqual({ page: {} });
  expect(apply(2, 'chatBottom')).toEqual({ page: {} });
  expect(scope.binding()?.project().room).toEqual({ expanded: true, bottom: true });
  scope.save(7);
  room('22');
  expect(scope.binding()?.project().room).toEqual({ expanded: false, bottom: false });
  scope.restore(7);
  expect(scope.binding()?.project().room).toEqual({ expanded: true, bottom: true });
  scope.suspend();
  expect(apply(2, 'chatBottom')).toBeNull();
  scope.clear();
  room('11');
  expect(scope.binding()?.project().room).toEqual({ expanded: false, bottom: false });
  scope.enter({ name: 'live', params: {} });
  expect(apply(2, 'description')).toBeNull();
});
test('直播连接提示和发送资格独立，未登录时仅提供登录', () => {
  const ready = { signed: true, pending: false, connection: 'connected' };
  expect(chatPanel(undefined, true, ready)).toMatchObject({
    indicator: 'connected',
    editor: { kind: 'send', prompt: '发送直播弹幕' },
  });
  expect(
    chatPanel(undefined, true, { ...ready, pending: true, connection: 'connecting' }),
  ).toMatchObject({ indicator: 'pulse', editor: { prompt: null } });
  expect(chatPanel(undefined, false, ready)).toMatchObject({
    indicator: 'quiet',
    status: '未开播',
    editor: { dim: true, prompt: null },
  });
  expect(chatPanel(undefined, true, { ...ready, signed: false })).toMatchObject({
    editor: { kind: 'login', dest: 'login' },
  });
});

test('直播缺名时区分本地回显与其他观众，已知昵称优先', () => {
  expect(chatAuthor({ uname: '', isSelf: true })).toBe('我');
  expect(chatAuthor({ uname: '', isSelf: false })).toBe('观众');
  expect(chatAuthor({ uname: '听众', isSelf: true })).toBe('听众');
});
