import { expect, test } from 'bun:test';
import { taskControls } from './index';

test('download controls expose playback only for an enabled completed queue', () => {
  const plan = taskControls('completed', 7, 3, true);
  expect(plan.tabs.map((t) => t.label)).toEqual(['全部 7', '已完成 3', '下载中 4']);
  expect(plan.tabs.filter((t) => t.active).map((t) => t.id)).toEqual(['completed']);
  expect(plan.play).toBe('全部连播');
  expect(taskControls('active', 7, 3, true).play).toBeNull();
  expect(taskControls('all', 7, 3, false).play).toBeNull();
  expect(taskControls('completed', 7, 1, true).play).toBeNull();
  expect(taskControls(undefined, 0, 0, true).empty).toBe('暂无离线缓存');
});
