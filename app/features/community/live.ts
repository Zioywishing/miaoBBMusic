import type { AreaInput, AreaStrip } from '../../contracts/sections';

// Compute from the mounted address, including during a retained-header load.
// Names, room DTOs and inactive subtrees stay in the native list buffer.
export function areaStrip(input?: AreaInput | null): AreaStrip {
  const { parent, area, parents, children } = input ?? {
    parent: '',
    area: '',
    parents: [],
    children: [],
  };
  const selected = parent ? parents.indexOf(parent) : -1;
  return {
    label: '全部',
    parent: selected,
    allParents: !parent,
    children: selected >= 0 && children.length > 0,
    allChildren: !area,
    child: selected >= 0 && area ? children.indexOf(area) : -1,
  };
}

export type LiveEvent =
  | { type: 'liveList'; room: boolean; tab: string; cached: boolean; skip: boolean }
  | { type: 'liveRoom'; live: boolean; follow: boolean }
  | {
      type: 'liveRows';
      blocked: boolean[];
    }
  | {
      type: 'liveChat';
      requested: boolean;
      room: string;
      live: boolean;
      active: string;
      offline: boolean;
      refresh: boolean;
      fresh: boolean;
      finished: boolean;
      status: string;
    }
  | { type: 'livePost'; room: string; length: number }
  | { type: 'liveEcho'; room: string; active: string }
  | { type: 'liveToggle'; enabled: boolean }
  | { type: 'liveSelect'; quality: boolean; value: number; qualities: number[]; lines: number };

const retrySeconds = [1, 2, 4, 8, 15];
export function liveEvent(e: LiveEvent) {
  switch (e.type) {
    case 'liveList': {
      if (e.room) return { source: 'room', areas: 'skip', tabs: [] };
      const followed = e.tab === 'followed';
      return {
        source: followed ? 'followed' : 'popular',
        areas: followed ? 'skip' : e.cached ? 'reuse' : e.skip ? 'skip' : 'fetch',
        tabs: [
          { label: '热门直播', active: !followed, params: { tab: 'popular' } },
          {
            label: '我的关注',
            active: followed,
            params: { tab: 'followed', parentAreaId: null, areaId: null },
          },
        ],
      };
    }
    case 'liveRoom':
      return { play: e.live, follow: e.follow };
    case 'liveRows':
      return { visible: e.blocked.flatMap((blocked, i) => (blocked ? [] : [i])) };
    case 'liveChat': {
      if (!e.requested || !e.live || !e.room) return { action: 'stop' };
      const same = e.room === e.active;
      if (e.offline) return { action: same ? 'suspend' : 'stop' };
      if (!same || (e.fresh && e.finished)) return { action: 'start', retrySeconds };
      if (e.refresh || e.status === 'suspended') return { action: 'reconnect', retrySeconds };
      if (e.finished && e.status !== 'disconnected' && e.status !== 'error')
        return { action: 'error' };
      return { action: 'keep' };
    }
    case 'livePost':
      if (!e.room) return { error: '无效的直播间号' };
      if (e.length < 1 || e.length > 40) return { error: '请输入 1 至 40 个字的弹幕' };
      return {
        timeoutMs: 20000,
        success: '弹幕已发送',
        timeout: '发送超时，无法确认弹幕是否已发送',
        failure: '发送失败，请稍后重试',
      };
    case 'liveEcho':
      return !!e.room && e.room === e.active;
    case 'liveToggle':
      return !e.enabled;
    case 'liveSelect':
      if (!Number.isSafeInteger(e.value) || e.value < 0) return false;
      return e.quality ? e.qualities.includes(e.value) : e.value < e.lines;
  }
}
