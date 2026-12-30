import { expect, test } from 'bun:test';
import { PageScopes } from '../../router/scopes';
import type { Snapshot } from '../../contracts/sections';

test('group selection belongs to the addressed member, suspends on leave and drops stale tags', () => {
  const scope = new PageScopes();
  const a = '9223372036854775807',
    b = '9223372036854775806';
  const enter = (mid: string) => scope.enter({ name: 'groups', params: { mid } });
  const supply = (mid: string, stored = ['-10', '101']) =>
    scope.binding()!.receive!({
      community: { membership: { mid, tags: ['-10', '0', '101', a], stored, tag: '' } },
    } as Snapshot);
  const toggle = (id: string | null, generation = 1) =>
    scope.event({ op: 'intent', generation, intent: { kind: 'tagSelection', id } }, 1);
  const save = () => scope.binding()?.project().editor?.save;
  enter(a);
  supply(a);
  expect(toggle('404')).toBeNull();
  expect(toggle('101')).toEqual({ page: {} });
  expect(save()).toEqual(['-10']);
  expect(toggle(a, 2)).toBeNull();
  scope.suspend();
  expect(toggle('0')).toBeNull();
  scope.save(1);
  enter(b);
  supply(b);
  expect(save()).toBeNull();
  toggle(a);
  expect(save()).toEqual(['-10', '101', a]);
  scope.restore(1);
  enter(a);
  supply(a);
  expect(save()).toEqual(['-10']);
  toggle('0');
  expect(save()).toEqual(['0']);
  toggle(null);
  expect(save()).toBeNull();
  toggle('101');
  supply(a, ['101']);
  expect(save()).toBeNull();
  scope.clear();
  enter(a);
  supply(b);
  expect(toggle('101')).toBeNull();
  supply(a);
  expect(save()).toBeNull();
});
