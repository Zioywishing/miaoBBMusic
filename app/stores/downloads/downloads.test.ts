import { expect, test } from 'bun:test';
import type { UiIntent } from '../../native/uiIntents';
import { createTsOverlayStore } from '../overlay';
import {
  createDownloads,
  createDownloadsDomain,
  downloadsEvent as run,
  pickDownload,
  type DownloadItemProjection,
  type DownloadsProjection,
} from './index';

type Input = Parameters<typeof run>[0];
const huge = '18446744073709551615';
const source: Extract<Input, { op: 'source' }> = {
  op: 'source',
  video: '',
  part: '',
  ep: '',
  bvid: 'BV',
  videoId: 'unused',
  id: 'ignored',
  first: huge,
  parts: 1,
};
const row = { video: 'BV', part: huge, label: '', index: 0, raw: '', mode: '' };
const rows: Extract<Input, { op: 'rows' }> = {
  op: 'rows',
  video: 'BV',
  part: huge,
  episodes: false,
  rows: [row],
};
const drawer: Extract<Input, { op: 'drawer' }> = {
  op: 'drawer',
  available: 35,
  current: 4,
  selected: null,
  same: true,
  limitHit: false,
  pending: false,
  playingQuality: 0,
  quality: null,
  qualities: [],
  audio: false,
  singleStatus: '',
};

test('canonical playback identity preserves decimal IDs and rejects stale detail', () => {
  expect(run(source)).toEqual({ video: 'BV', part: huge, episodes: true });
  expect(run({ ...source, ep: huge, part: '1', parts: 2 })).toEqual({
    video: 'ep' + huge,
    part: '1',
    episodes: false,
  });
  expect(run({ ...source, video: 'other' })).toHaveProperty('error');
  expect(run({ ...source, bvid: '', videoId: '' })).toHaveProperty('video', 'ignored');
});
test('only PGC prefers the first matching multi-episode section', () => {
  const ep = { video: 'BV', pgc: true, ep: huge, section: 1, count: 2 };
  expect(
    run({
      op: 'episodes',
      video: 'ep' + huge,
      rows: [{ ...ep, section: 0, count: 1 }, ep, { ...ep, section: 2 }],
    }),
  ).toEqual({ ids: Array(3).fill('ep' + huge), section: 1 });
  expect(
    run({
      op: 'episodes',
      video: 'BV',
      rows: [
        { ...ep, pgc: false },
        { ...ep, video: 'BX', pgc: false },
      ],
    }),
  ).toEqual({ ids: ['BV', 'BX'], section: null });
  expect(run({ op: 'resolve', episodes: true, count: 1, current: 0 })).toEqual({ fallback: true });
  for (const current of [0, 2])
    expect(run({ op: 'resolve', episodes: false, count: 2, current })).toHaveProperty('error');
  expect(run({ op: 'resolve', episodes: true, count: 2, current: 1 })).toEqual({ fallback: false });
});
test('display and availability share the selected record identity', () => {
  const plan = run({
    ...rows,
    rows: [
      { ...row, label: '  开场  ' },
      { ...row, index: 1, part: '2', label: 'p2 终章', raw: 'failed', mode: 'video' },
    ],
  });
  if (!('items' in plan)) throw Error('候选被拒绝');
  expect(plan.items[0]).toMatchObject({
    isCurrent: true,
    key: 'BV::' + huge,
    displayTitle: 'P1 · 开场',
    options: { audio: { enabled: true }, video: { enabled: true } },
  });
  expect(plan.items[1]).toMatchObject({
    isCurrent: false,
    displayTitle: 'p2 终章',
    options: {
      audio: { enabled: false, label: '仅可重试视频' },
      video: { enabled: true, label: '失败，可重试' },
    },
  });
  expect(run({ ...rows, episodes: true, part: '', rows: [{ ...row, index: 64 }] })).toMatchObject({
    items: [{ isCurrent: true, displayTitle: '第 65 集' }],
  });
  for (const [raw, label] of [
    ['paused', '已暂停'],
    ['completed', '已缓存音频'],
    ['downloading', '下载中'],
    ['queued', '排队中'],
  ] as const) {
    expect(run({ ...rows, rows: [{ ...row, raw, mode: 'audio' }] })).toMatchObject({
      items: [{ options: { audio: { enabled: false, label }, video: { enabled: false, label } } }],
    });
  }
  for (const bad of [
    { part: '0' },
    { part: 'a:b' },
    { video: '' },
    { raw: 'failed' },
    { raw: 'unknown' },
  ])
    expect(run({ ...rows, rows: [{ ...row, ...bad }] })).toHaveProperty('error');
});
test('loading, failures, stale episodes and repeated opens', () => {
  const guard = { op: 'guard', valid: true, matches: true, error: false, loading: false } as const;
  expect(run(guard)).toEqual({});
  expect(run({ ...guard, error: true })).toEqual({ showError: true });
  expect(run({ ...guard, error: true, loading: true })).toHaveProperty(
    'error',
    '正在读取缓存状态…',
  );
  for (const bad of [{ valid: false }, { matches: false }])
    expect(run({ ...guard, ...bad })).toHaveProperty('error');
  for (const same of [false, true])
    for (const ready of [false, true])
      for (const inFlight of [false, true])
        expect(run({ op: 'open', same, ready, inFlight })).toEqual({
          load: !same || (!ready && !inFlight),
        });
  expect(run({ op: 'busy' })).toHaveProperty('error');
});
test('batch clicks use eligible IDs and a tray-scoped draft, including explicit empty', () => {
  const first = Array.from({ length: 32 }, (_, i) => 'BV1::' + (i + 1));
  const click = {
    kind: 'pickDownload' as const,
    source: 'BV1::2',
    mode: 'video' as const,
    key: null,
    currentEligible: true,
    available: 97,
    selected: [],
    first,
  };
  const all = pickDownload(undefined, click);
  expect(all.items).toEqual(first.slice(0, 30));
  const full = { ...click, selected: all.items };
  expect(pickDownload(all, { ...full, key: 'BV1::97' })).toEqual({ ...all, limit: true });
  const empty = pickDownload(all, full);
  expect(empty.items).toEqual([]);
  expect(pickDownload(empty, { ...click, key: 'BV1::97' }).items).toEqual(['BV1::97']);
  expect(pickDownload(all, { ...click, selected: ['BV1::3'], key: 'BV1::97' }).items).toEqual([
    'BV1::3',
    'BV1::97',
  ]);
  expect(pickDownload(all, { ...full, source: 'BV1::68', key: 'BV1::68' }).items).toEqual([]);
  expect(
    pickDownload(undefined, { ...click, currentEligible: false, key: 'BV1::97' }).items,
  ).toEqual(['BV1::97']);
});
test('drawer resets on part change, preserves explicit empty selection and enforces the cap', () => {
  expect(run(drawer)).toMatchObject({
    chosen: [4],
    all: 30,
    quality: 80,
    qualities: [80, 64, 32],
    mode: 'video',
    singleLabel: '选择清晰度',
  });
  expect(run({ ...drawer, selected: [], playingQuality: 120 })).toMatchObject({
    chosen: [],
    quality: 120,
  });
  expect(
    run({ ...drawer, selected: [1], same: false, audio: true, quality: 64, qualities: [64] }),
  ).toMatchObject({ chosen: [4], quality: 64, qualities: [64], mode: 'audio' });
  const selected = Array.from({ length: 35 }, (_, i) => i);
  expect(run({ ...drawer, selected, limitHit: true })).toMatchObject({
    chosen: selected.slice(0, 30),
    all: 0,
    toggle: '取消全选',
    canAdd: false,
    notice: '单批最多选择 30 集',
  });
  expect(run({ ...drawer, current: null, available: 0, singleStatus: '已暂停' })).toMatchObject({
    chosen: [],
    canSelect: false,
    singleLabel: '已暂停',
  });
  expect(run({ ...drawer, pending: true })).toMatchObject({
    canEdit: false,
    canSelect: false,
    submit: '正在加入队列…',
  });
});
test('both submit paths require eligibility; audio never forwards video quality', () => {
  const action = {
    op: 'action',
    mode: 'audio',
    ready: true,
    pending: false,
    quality: 80,
    count: 1,
  } as const;
  expect(run(action)).toStrictEqual({ send: true, mode: 'audio' });
  expect(run({ ...action, count: 30, mode: 'video' })).toEqual({
    send: true,
    mode: 'video',
    quality: 80,
  });
  for (const invalid of [
    { count: 0 },
    { count: 31 },
    { mode: 'other' },
    { ready: false },
    { pending: true },
  ])
    expect(run({ ...action, ...invalid })).toEqual({ send: false });
  const target = { video: 'BV', part: huge, mode: 'video' };
  expect(run({ op: 'select', rows: [target, { ...target, mode: 'audio' }] })).toEqual({
    keys: Array(2).fill('BV::' + huge),
  });
  for (const targets of [
    [],
    [{ ...target, mode: '' }],
    [target, { ...target, part: '0' }],
    [{ ...target, video: 'a:b' }],
  ])
    expect(run({ op: 'select', rows: targets })).toHaveProperty('error');
});
type Step = Extract<Input, { op: 'step' }>;
const saved = {
  kind: 'saved',
  matching: true,
  mode: true,
  raw: 'queued',
  retry: false,
  fresh: true,
} as const;
function step(
  state: Step['state'],
  remaining: number,
  receipt: Step['receipt'] = null,
  skipped = 0,
) {
  return run({ op: 'step', state, remaining, receipt, skipped });
}
function next(result: ReturnType<typeof step>) {
  if (!('state' in result) || !result.state) throw Error('意外中止');
  return result;
}
test('thirty attempts with 120 ms between starts, remaining targets count as skipped', () => {
  let plan = next(step(null, 32));
  expect(plan.delay).toBe(0);
  for (let i = 1; i < 30; i++) {
    plan = next(step(plan.state, 32 - i, saved));
    expect(plan.delay).toBe(120);
  }
  expect(step(plan.state, 2, saved)).toEqual({ message: '新增 30 项，跳过 2 项' });
});
test('ordinary failure continues, retry and stale records stay distinct', () => {
  const first = next(step(null, 6));
  const second = next(step(first.state, 4, { kind: 'failed', error: '读取失败' }, 1));
  expect(first.state.failed).toBe(0);
  const third = next(step(second.state, 3, { ...saved, retry: true, fresh: false }));
  const fourth = next(step(third.state, 2, { ...saved, fresh: false }));
  const fifth = next(step(fourth.state, 1, { ...saved, raw: 'completed' }));
  expect(step(fifth.state, 0, saved)).toEqual({
    message: '新增 1 项，重试 1 项，跳过 3 项，失败 1 项',
  });
  expect(step(first.state, 0, { kind: 'failed', error: '获取失败' })).toEqual({
    error: '失败 1 项。获取失败',
  });
  expect(step(first.state, 0, { kind: 'exhausted' }, 6)).toEqual({
    error: '跳过 6 项。已有缓存或下载任务，未覆盖原记录',
  });
});
test('quota or unverifiable receipts stop immediately with prior progress', () => {
  const state = next(step(next(step(null, 3)).state, 2, saved)).state;
  for (const error of ['Quota exceeded', '超出配额', '空间不足'])
    expect(step(state, 1, { kind: 'failed', error })).toEqual({
      error: '新增 1 项。存储空间不足，已停止加入缓存队列',
    });
  for (const invalid of [{ matching: false }, { mode: false }, { fresh: null }, { raw: 'other' }])
    expect(step(state, 1, { ...saved, ...invalid })).toEqual({
      error: '新增 1 项。无法确认缓存状态，请重试',
    });
  expect(step(state, 2, { kind: 'preflight', error: '读取失败' })).toEqual({
    error: '新增 1 项。无法确认缓存状态，请重试（读取失败）',
  });
  for (const raw of ['completed', 'downloading', 'paused'])
    expect(step(state, 0, { ...saved, raw })).toEqual({ message: '新增 1 项，跳过 1 项' });
});

function makeDomainItem(overrides: Partial<DownloadItemProjection> = {}): DownloadItemProjection {
  return {
    id: 'dl-1',
    videoId: 'BV1SHARED001',
    partId: '101',
    title: '共享测试视频',
    partTitle: 'P1',
    coverAsset: 'm:1',
    status: 'completed',
    mode: 'video',
    quality: 80,
    qualityLabel: '1080P',
    totalBytes: 120 * 1024 * 1024,
    downloadedBytes: 120 * 1024 * 1024,
    speedBytesPerSec: 0,
    errorCode: null,
    httpStatus: null,
    errorMessage: null,
    ...overrides,
  };
}

function makeDomainProjection(overrides: Partial<DownloadsProjection> = {}): DownloadsProjection {
  return {
    known: true,
    loading: false,
    tab: 'all',
    totalBytes: 120 * 1024 * 1024,
    quotaBytes: 2 * 1024 * 1024 * 1024,
    coarse: false,
    items: [makeDomainItem()],
    ...overrides,
  };
}

test('createDownloadsDomain shares tasksById/statusByKey with rpc rows backfill and respects host overrides', () => {
  const intents: UiIntent[] = [];
  const domain = createDownloadsDomain({
    emitIntent: (i) => intents.push(i),
    queueVisible: () => true,
  });

  domain.page.sync(
    makeDomainProjection({
      items: [
        makeDomainItem({
          id: 'dl-1',
          videoId: 'BV1SHARED001',
          partId: '101',
          status: 'completed',
          mode: 'audio',
        }),
        makeDomainItem({
          id: 'dl-2',
          videoId: 'BV1SHARED001',
          partId: '102',
          status: 'downloading',
          mode: 'video',
        }),
      ],
    }),
  );

  expect(domain.tasksById().size).toBe(2);
  expect(domain.statusByKey().get('BV1SHARED001::101')).toEqual({
    status: 'completed',
    mode: 'audio',
  });
  expect(domain.statusByKey().get('BV1SHARED001::102')).toEqual({
    status: 'downloading',
    mode: 'video',
  });

  // rpc('rows') backfills empty raw status from shared statusByKey, while respecting non-empty host preflight override
  const result = domain.rpc({
    op: 'rows',
    episodes: false,
    video: 'BV1SHARED001',
    part: '101',
    rows: [
      { video: 'BV1SHARED001', part: '101', label: '第一集', index: 0, raw: '', mode: '' },
      {
        video: 'BV1SHARED001',
        part: '102',
        label: '第二集',
        index: 1,
        raw: 'paused',
        mode: 'video',
      },
      { video: 'BV1SHARED001', part: '103', label: '第三集', index: 2, raw: '', mode: '' },
    ],
  }) as { items: Array<{ key: string; recordStatus: string; existingMode: string }> };

  expect(result.items).toHaveLength(3);
  expect(result.items[0]).toMatchObject({
    key: 'BV1SHARED001::101',
    recordStatus: 'completed',
    existingMode: 'audio',
  });
  // Host non-empty preflight ('paused') wins over cached 'downloading'
  expect(result.items[1]).toMatchObject({
    key: 'BV1SHARED001::102',
    recordStatus: 'paused',
    existingMode: 'video',
  });
  // Unknown key remains empty
  expect(result.items[2]).toMatchObject({
    key: 'BV1SHARED001::103',
    recordStatus: '',
    existingMode: '',
  });
});

test('createDownloadsDomain auto-invalidates drawer cache on page mutations, batch step saves, and atomic reset', () => {
  const intents: UiIntent[] = [];
  const overlay = createTsOverlayStore((i) => intents.push(i));
  const domain = createDownloadsDomain({
    emitIntent: (i) => intents.push(i),
    queueVisible: () => true,
    overlay,
  });

  domain.page.sync(
    makeDomainProjection({
      items: [
        makeDomainItem({ id: 'dl-1', status: 'completed' }),
        makeDomainItem({ id: 'dl-2', partId: '102', status: 'downloading' }),
      ],
    }),
  );

  const primeDrawerCache = () => {
    domain.rpc({ op: 'invalidate' });
    const req = domain.rpc({
      op: 'options',
      video: 'BV1SHARED001',
      part: '101',
      page: 1,
    }) as { load: boolean; id: number };
    expect(req.load).toBeTrue();
    expect(domain.rpc({ op: 'received', id: req.id, page: 1, ok: true })).toBeTrue();
    // Subsequent options call hits cache
    expect(domain.rpc({ op: 'options', video: 'BV1SHARED001', part: '101', page: 1 })).toEqual({
      load: false,
    });
  };

  // 1. Page pause invalidates drawer candidate cache
  primeDrawerCache();
  domain.page.pauseItem('dl-2');
  expect(
    (
      domain.rpc({ op: 'options', video: 'BV1SHARED001', part: '101', page: 1 }) as {
        load: boolean;
      }
    ).load,
  ).toBeTrue();

  // 2. Page remove with overlay confirm: cancelling keeps cache & emits nothing; confirming invalidates & emits
  primeDrawerCache();
  intents.length = 0;
  domain.page.removeItem('dl-1');
  expect(overlay.activeKind()).toBe('confirm');
  overlay.dismiss(true);
  expect(intents.filter((i) => i.kind === 'downloadAction')).toEqual([]);
  expect(domain.rpc({ op: 'options', video: 'BV1SHARED001', part: '101', page: 1 })).toEqual({
    load: false,
  });

  domain.page.removeItem('dl-1');
  expect(overlay.confirmActive()).toBeTrue();
  expect(intents.filter((i) => i.kind === 'downloadAction')).toEqual([
    { kind: 'downloadAction', op: 'remove', id: 'dl-1' },
  ]);
  expect(
    (
      domain.rpc({ op: 'options', video: 'BV1SHARED001', part: '101', page: 1 }) as {
        load: boolean;
      }
    ).load,
  ).toBeTrue();

  // 3. rpc('step') saving/completing batch auto-invalidates drawer cache
  primeDrawerCache();
  const started = domain.rpc({
    op: 'step',
    id: null,
    remaining: 1,
    skipped: 0,
    receipt: null,
  }) as { id: number; delay: number };
  expect(started.id).toBeGreaterThan(0);
  const finished = domain.rpc({
    op: 'step',
    id: started.id,
    remaining: 0,
    skipped: 0,
    receipt: saved,
  }) as { message: string };
  expect(finished.message).toBe('新增 1 项');
  expect(
    (
      domain.rpc({ op: 'options', video: 'BV1SHARED001', part: '101', page: 1 }) as {
        load: boolean;
      }
    ).load,
  ).toBeTrue();

  // 4. domain.reset() atomically clears drawer list/batch AND page tasks/statusByKey/UI state
  primeDrawerCache();
  domain.page.toggleQuotaExpanded();
  domain.page.enterBatchMode();
  domain.page.toggleSelect('dl-1');
  domain.page.sync(makeDomainProjection(), {
    phase: 'refresh',
    message: 'err',
    retryable: true,
  });

  domain.reset();
  expect(domain.tasksById().size).toBe(0);
  expect(domain.statusByKey().size).toBe(0);
  expect(domain.page.items()).toEqual([]);
  expect(domain.page.quotaExpanded()).toBeFalse();
  expect(domain.page.batchMode()).toBeFalse();
  expect(domain.page.selectedIds()).toEqual([]);
  expect(domain.page.loadFailure()).toBeNull();
  expect(
    (
      domain.rpc({ op: 'options', video: 'BV1SHARED001', part: '101', page: 1 }) as {
        load: boolean;
      }
    ).load,
  ).toBeTrue();

  // 5. Legacy createDownloads() wrapper remains 100% compatible
  const legacyRpc = createDownloads();
  expect(legacyRpc({ op: 'reset' })).toBeNull();
  expect(legacyRpc({ op: 'invalidate' })).toBeNull();
});

test('DownloadsPageStore classifies raw errorCode/httpStatus/errorMessage into user-facing metaText', () => {
  const domain = createDownloadsDomain({
    emitIntent: () => {},
    queueVisible: () => true,
  });

  domain.page.sync(
    makeDomainProjection({
      items: [
        makeDomainItem({ id: 'e-auth', status: 'failed', errorCode: -101 }),
        makeDomainItem({ id: 'e-rate', status: 'failed', httpStatus: 429 }),
        makeDomainItem({ id: 'e-404', status: 'failed', errorMessage: '啥都木有' }),
        makeDomainItem({ id: 'e-msg', status: 'failed', errorMessage: '磁盘空间不足' }),
        makeDomainItem({ id: 'e-raw', status: 'failed', errorMessage: 'connection reset' }),
      ],
    }),
  );

  expect(domain.page.items().map((item) => [item.id, item.metaText])).toEqual([
    ['e-auth', '请先登录 B 站账号'],
    ['e-rate', '请求过于频繁或触发安全校验，请稍后再试'],
    ['e-404', '内容已不存在或已被删除'],
    ['e-msg', '磁盘空间不足'],
    ['e-raw', '下载中断'],
  ]);
});
