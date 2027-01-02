import { expect, test } from 'bun:test';
import { formatParameter, formatPluginSize, updateFraction, updateLabel } from './presentation';
import { createOverlays } from '../stores/notifications';
import { socialEvent } from '../features/community';

test('更新进度覆盖无长度、下载量超出原始长度与正常比例', () => {
  expect(updateLabel({ downloadedBytes: 0, totalBytes: 0 })).toBe('1 KB / 1 KB (0%)');
  expect(updateLabel({ downloadedBytes: 1024, totalBytes: 4096 })).toBe('1 KB / 4 KB (25%)');
  const over = { downloadedBytes: 1572864, totalBytes: 1048576 };
  expect(updateFraction(over)).toBe(1);
  expect(updateLabel(over)).toBe('1.5 MB / 1.5 MB (100%)');
});

test('插件包和参数从字节、物理值及归一化值生成标签', () => {
  expect([1023, 1024, 1572864].map(formatPluginSize)).toEqual(['1023 B', '1.0 KiB', '1.5 MiB']);
  expect(formatParameter({ physicalValue: -2.5, unit: ' dB', value: 0 })).toBe('-2.5 dB');
  expect(formatParameter({ physicalValue: 100, unit: 'Hz', value: 0 })).toBe('100Hz');
  expect(formatParameter({ physicalValue: null, unit: '', value: 0.376 })).toBe('38%');
});

test('只读提示不会抢占操作条，通知仍签发独立票号', () => {
  const dispatch = createOverlays();
  expect(dispatch({ op: 'offer', lifetime: 5000 })).toEqual({ ticket: 1, lifetime: 5000 });
  expect(dispatch({ op: 'eventText', event: { code: 'retryPrompt', detail: '断开' } })).toBe(
    '断开。重试？',
  );
  expect(dispatch({ op: 'activate', ticket: 1 })).toBe(true);
  expect(dispatch({ op: 'notify', event: { code: 'saveUncertain', detail: '超时' } })).toEqual({
    ticket: 2,
    lifetime: 3000,
    text: '保存结果待确认，超时',
  });
  expect(dispatch({ op: 'expire', ticket: 1 })).toBe(false);
  expect(dispatch({ op: 'expire', ticket: 2 })).toBe(true);
});

test('跳转标签保留大房间号、分 P 和时刻，省略默认分 P 和零时刻', () => {
  expect(socialEvent({ type: 'linkLabel', kind: 'live', roomId: '18446744073709551615' })).toBe(
    '进入直播间 18446744073709551615',
  );
  expect(
    socialEvent({ type: 'linkLabel', kind: 'video', id: 'ep42', part: 2, startMs: 3661000 }),
  ).toBe('打开 ep42  ·  P2  ·  1:01:01');
  expect(socialEvent({ type: 'linkLabel', kind: 'video', id: 'BV123', part: 1, startMs: 0 })).toBe(
    '打开 BV123',
  );
});

test('本地回显错误与发送失败分开呈现', () => {
  expect(socialEvent({ type: 'liveError', code: 'echo' })).toBe('弹幕已发送，本地显示失败');
  expect(socialEvent({ type: 'liveError', code: 'post' })).toBe('直播弹幕发送请求无效');
});
