import { expect, test } from 'bun:test';
import { messageBindings, type MessageFacts } from './links';
const facts: MessageFacts = {
  kind: 'reply',
  target: 'video',
  hasActor: true,
  extra: '0',
  video: true,
  dynamic: false,
  oid: true,
  oidText: true,
  longOid: false,
  aid: true,
  parent: true,
  root: false,
  type: '1',
};
const row = (patch: Partial<MessageFacts>) => messageBindings([{ ...facts, ...patch }])[0]!;
test('message tap, cover, actor and reply are separate intents', () => {
  expect(row({})).toMatchObject({
    body: 'detail',
    cover: 'detail',
    actor: 'actor',
    root: false,
    controls: [{ action: 'like' }, { action: 'detail' }],
  });
  expect(row({ target: null, video: false, oid: false, aid: false })).toMatchObject({
    body: 'actor',
    controls: [],
  });
  expect(row({ target: 'other' })).toMatchObject({ body: 'notice', controls: [] });
  expect(row({ target: 'dynamic', video: false, type: '11' })).toMatchObject({
    body: 'comments',
    cover: 'album',
    controls: [{ action: 'like' }, { action: 'comments' }],
  });
  expect(row({ target: 'dynamic', video: false, type: '11', longOid: true })).toMatchObject({
    body: 'dynamic',
    post: 'oidStr',
  });
  expect(row({ target: 'dynamic', video: false, type: '17' })).toMatchObject({
    body: 'dynamic',
    post: 'oidStr',
  });
  expect(row({ target: 'dynamic', video: false, type: '17', dynamic: true })).toMatchObject({
    body: 'dynamic',
    post: 'dynamicId',
  });
  expect(row({ target: 'video', video: false, type: '1' })).toMatchObject({
    body: 'notice',
    controls: [{ action: 'like' }, { action: 'thread' }],
  });
  expect(row({ kind: 'like', extra: '3' })).toMatchObject({
    summary: '等 4 人赞了你的内容',
    controls: [],
  });
  expect(row({ kind: 'system' })).toMatchObject({ system: true, controls: [] });
  expect(row({ kind: 'system' })).not.toHaveProperty('titleFallback');
  expect(() => messageBindings(Array.from({ length: 65 }, () => facts))).toThrow();
});
