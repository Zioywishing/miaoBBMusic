export type HistoryDateGroupKey = 'today' | 'yesterday' | 'this_week' | 'earlier'

export interface HistoryDateGroup<T> {
  key: HistoryDateGroupKey
  label: string
  items: T[]
}

export const HISTORY_DATE_GROUP_LABELS: Readonly<Record<HistoryDateGroupKey, string>> = Object.freeze({
  today: '今天',
  yesterday: '昨天',
  this_week: '本周',
  earlier: '更早',
})

const DAY_MS = 86_400_000
const ORDERED_KEYS: readonly HistoryDateGroupKey[] = ['today', 'yesterday', 'this_week', 'earlier']

export function normalizeHistoryTimestampMs(raw: number): number {
  if (!Number.isFinite(raw) || raw <= 0) return 0
  return raw < 1_000_000_000_000 ? Math.floor(raw * 1000) : Math.floor(raw)
}

export function getHistoryDateBoundaries(nowMs = Date.now()): {
  startOfToday: number
  startOfYesterday: number
  startOfThisWeek: number
} {
  const now = new Date(nowMs)
  const startOfToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime()
  return {
    startOfToday,
    startOfYesterday: startOfToday - DAY_MS,
    startOfThisWeek: startOfToday - 6 * DAY_MS,
  }
}

export function classifyHistoryDateGroup(rawTimestamp: number, nowMs = Date.now()): HistoryDateGroupKey {
  const ts = normalizeHistoryTimestampMs(rawTimestamp)
  if (ts <= 0) return 'earlier'
  const { startOfToday, startOfYesterday, startOfThisWeek } = getHistoryDateBoundaries(nowMs)
  if (ts >= startOfToday) return 'today'
  if (ts >= startOfYesterday) return 'yesterday'
  if (ts >= startOfThisWeek) return 'this_week'
  return 'earlier'
}

export function groupHistoryByDate<T>(
  items: readonly T[],
  getTimestamp: (item: T) => number,
  nowMs = Date.now(),
): HistoryDateGroup<T>[] {
  if (!items.length) return []
  const { startOfToday, startOfYesterday, startOfThisWeek } = getHistoryDateBoundaries(nowMs)
  const buckets: Record<HistoryDateGroupKey, T[]> = {
    today: [],
    yesterday: [],
    this_week: [],
    earlier: [],
  }

  for (const item of items) {
    const ts = normalizeHistoryTimestampMs(getTimestamp(item))
    const key: HistoryDateGroupKey =
      ts >= startOfToday
        ? 'today'
        : ts >= startOfYesterday
          ? 'yesterday'
          : ts >= startOfThisWeek
            ? 'this_week'
            : 'earlier'
    buckets[key].push(item)
  }

  const groups: HistoryDateGroup<T>[] = []
  for (const key of ORDERED_KEYS) {
    if (buckets[key].length > 0) {
      groups.push({
        key,
        label: HISTORY_DATE_GROUP_LABELS[key],
        items: buckets[key],
      })
    }
  }
  return groups
}
