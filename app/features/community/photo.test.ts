import { expect, test } from 'bun:test';
import { photoControls } from './photo';

test('图片查看器沿用触控和窄屏菜单，只在宽屏精确指针上显示侧边按钮', () => {
  expect(photoControls(600, false)).toMatchObject({ arrows: false, size: 44 });
  expect(photoControls(639, false)).toMatchObject({ arrows: false, size: 40 });
  expect(photoControls(639.5, false)).toMatchObject({ arrows: true, size: 40 });
  const tablet = photoControls(1280, true);
  expect(tablet).toMatchObject({ arrows: false, size: 44 });
  expect(tablet.links.map((r) => r.target)).toEqual(['original', 'post']);
  expect(tablet.steps.map((r) => r.direction)).toEqual(['previous', 'next']);
});
