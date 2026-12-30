import { expect, test } from 'bun:test';
import type { PageInput, Snapshot } from '../../contracts/sections';
import { groupSections } from '.';

const pending: Snapshot = {
  authenticated: true,
  userId: '42',
  pending: true,
  next: false,
  empty: true,
  hasGrid: false,
  community: {
    upStrip: false,
    known: true,
    prompt: false,
    hasRoom: false,
    online: false,
    controls: false,
    title: false,
    thread: false,
    closed: false,
    mid: false,
    tag: false,
  },
};
const page = { route: 'groups', w: 390, h: 844, params: {} } as PageInput;
function parts(facts: Partial<NonNullable<Snapshot['community']>>, extra: Partial<Snapshot> = {}) {
  return groupSections(page, {
    ...pending,
    ...extra,
    community: { ...pending.community!, ...facts },
  }).map((w) => w.part);
}
test('分组页只在成员列表可追加时挂载下一页动作', () => {
  expect(parts({})).toEqual(['create', 'tagsPlaceholder']);
  expect(parts({}, { pending: false })).toEqual(['create', 'empty']);
  expect(parts({ tag: true })).toEqual(['membersHeading', 'peoplePlaceholder']);
  expect(parts({ tag: true }, { pending: false, next: true })).toEqual(['membersHeading', 'empty']);
  expect(parts({ tag: true, members: true }, { pending: false, next: true })).toEqual([
    'membersHeading',
    'people',
    'append',
  ]);
});
test('分组编辑不能把另一个人的开关、创建与提交动作挂在当前地址', () => {
  const membership = { tags: ['0', '-10', '101'], stored: ['101'], mid: '42', tag: '' };
  expect(parts({ mid: true })).toEqual(['assignmentHeading', 'assignmentPlaceholder']);
  expect(parts({ mid: true, membership, matchingGroup: false })).toEqual(['assignmentHeading']);
  expect(parts({ mid: true, membership, matchingGroup: true })).toEqual([
    'assignmentHeading',
    'switches',
    'submit',
  ]);
});
