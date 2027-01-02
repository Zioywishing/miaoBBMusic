const videoLabels: Record<number, string> = {
  0: '默认',
  6: '240P',
  16: '360P',
  32: '480P',
  64: '720P',
  74: '720P 60帧',
  80: '1080P',
  112: '1080P 高码率',
  116: '1080P 60帧',
  120: '4K',
  125: 'HDR',
  126: '杜比视界',
  127: '8K',
};
// The settings page offers a preference, including Auto and 4K. During
// playback zero means source quality, and the host may supply a custom label.
const liveChoices = [
  [80, '流畅'],
  [150, '高清'],
  [250, '超清'],
  [400, '蓝光'],
  [10000, '原画'],
] as const;
export const livePreferences = [[0, '自动'], ...liveChoices, [20000, '4K']] as const;
const liveLabels: Record<number, string> = { 0: '原画', ...Object.fromEntries(liveChoices) };
const audioLabels: Record<number, string> = {
  0: '默认',
  30216: '标准 · 64K AAC',
  30232: '清晰 · 132K AAC',
  30280: '高品质 · 192K AAC',
  30251: 'Hi-Res 无损 · FLAC',
};
export function quality(q: number, live: boolean) {
  return live ? (liveLabels[q] ?? '默认') : (videoLabels[q] ?? `画质 ${q}`);
}
export function audio(q: number) {
  return audioLabels[q] ?? `音轨 ${q}`;
}
