import { expect, test } from 'bun:test';
import { PageScopes } from '../../router/scopes';
import { remoteFolder } from '../../features/library/folderControls';
test('收藏夹筛选按页面实例派生排序和筛选词，切换分支不接受旧动作', () => {
  const scope = new PageScopes();
  scope.enter({ name: 'favorites', params: { folderId: 'local' } });
  const intent = (kind: 'localSort' | 'localQuery', value: string) =>
    scope.event({ op: 'intent', generation: 5, intent: { kind, value } }, 5);
  const local = scope.binding()!;
  expect(local.project().folderFilter?.columns).toEqual([]);
  expect(intent('localQuery', ' Test ')).toBeTruthy();
  expect(intent('localSort', 'author')).toBeTruthy();
  expect(local.project().folderFilter).toMatchObject({
    query: ' Test ',
    term: 'test',
    columns: ['author', 'title'],
    sort: 'UP 主',
  });
  scope.enter({ name: 'favorites', params: { tab: 'pgc' } });
  expect(intent('localQuery', 'changed')).toBeNull();
  expect(local.project().folderFilter?.term).toBe('test');
  scope.enter({ name: 'favorites', params: { folderId: 'other' } });
  expect(scope.binding()!.project().folderFilter).toMatchObject({ query: '', columns: [] });
});
test('云端菜单使用操作 ID 限制默认、只读、整理和选择目标', () => {
  const created = { id: '9007199254740993', ownership: 'created', favState: true };
  const actions = (p: Record<string, unknown>, f = created as Record<string, unknown>) =>
    remoteFolder(p, f).actions.map((a) => a.id);
  expect(actions({})).toEqual(['rename', 'intro', 'visibility', 'delete']);
  expect(actions({}, { ...created, isDefault: true })).toEqual(['intro', 'visibility']);
  expect(actions({}, { ...created, ownership: 'collected' })).toEqual(['unsubscribe']);
  expect(actions({ pick: 'BV' })).toEqual(['detach']);
  expect(actions({ srcFolderId: created.id })).toEqual([]);
  expect(actions({ srcFolderId: '9007199254740992' })).toEqual(['copy', 'move']);
});
