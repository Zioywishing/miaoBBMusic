import type { PhotoControls } from '../../contracts/photo';
// Neither a public original nor the local image handle crosses the bridge.
// The widget binds only the capabilities available for the current slide.
export function photoControls(width: number, coarse: boolean) {
  const touch = width <= 600 || coarse;
  return {
    size: touch ? 44 : 40,
    arrows: !touch && width > 639,
    loading: '图片加载中…',
    missing: '图片不可用',
    retry: '原图加载失败 · 重试',
    links: [
      { target: 'original', label: '复制原图链接' },
      { target: 'post', label: '复制动态链接' },
    ],
    steps: [
      { direction: 'previous', label: '上一张图片', icon: 'chevron-left' },
      { direction: 'next', label: '下一张图片', icon: 'chevron' },
    ],
  } as const satisfies PhotoControls;
}
