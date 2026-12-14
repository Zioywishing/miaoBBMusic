import { computed, reactive, ref } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { useMediaStore } from '@/stores/media'
import type {
  PgcTimelineDay,
  PgcTimelineEpisode,
  PgcTimelineType,
} from '@/types/pgcFollow'
import { humanizeAppError } from '@/utils/errorMessage'

export type PgcTimelineStatus = 'idle' | 'loading' | 'ready' | 'error'

export interface PgcTimelineEpisodeView {
  seasonId: number
  epId: number
  title: string
  coverUrl: string
  pubTime: string
  pubTs: number
  pubIndex: string
  published: boolean
  delayed: boolean
  delayIndex: string
  delayReason: string
  follows: string
  statusLabel: string
  targetPath: string
}

export interface PgcTimelineDayView {
  date: string
  dateTs: number
  dayOfWeek: number
  weekLabel: string
  isToday: boolean
  episodes: PgcTimelineEpisodeView[]
}

export interface PgcTimelineViewModel {
  timelineType: PgcTimelineType
  status: PgcTimelineStatus
  refreshing: boolean
  days: PgcTimelineDayView[]
  selectedDate: string
  selectedDay: PgcTimelineDayView | null
  episodes: PgcTimelineEpisodeView[]
  errorMessage: string | null
}

interface TimelineBucket {
  status: PgcTimelineStatus
  refreshing: boolean
  days: PgcTimelineDayView[]
  selectedDate: string
  errorMessage: string | null
  loaded: boolean
}

const WEEK_LABELS: Record<number, string> = {
  1: '周一',
  2: '周二',
  3: '周三',
  4: '周四',
  5: '周五',
  6: '周六',
  7: '周日',
}

function createEmptyBucket(): TimelineBucket {
  return {
    status: 'idle',
    refreshing: false,
    days: [],
    selectedDate: '',
    errorMessage: null,
    loaded: false,
  }
}

export function resolveTimelineEpisodePath(ep: Pick<PgcTimelineEpisode, 'published' | 'delayed' | 'epId' | 'seasonId'>): string {
  if (ep.published && !ep.delayed && ep.epId > 0) {
    return `/video/ep${ep.epId}`
  }
  return `/video/ss${ep.seasonId}`
}

function formatEpisodeStatus(ep: PgcTimelineEpisode): string {
  if (ep.delayed) {
    return ep.delayReason.trim() || '本周停更'
  }
  const idx = ep.pubIndex.trim()
  if (ep.published) {
    return idx ? `更新至 ${idx}` : '已更新'
  }
  return idx ? `${idx} · 待开播` : '待开播'
}

function mapEpisode(ep: PgcTimelineEpisode): PgcTimelineEpisodeView {
  return {
    seasonId: ep.seasonId,
    epId: ep.epId,
    title: ep.title.trim() || '未命名番剧',
    coverUrl: ep.coverUrl,
    pubTime: ep.pubTime.trim() || '--:--',
    pubTs: ep.pubTs,
    pubIndex: ep.pubIndex.trim(),
    published: ep.published,
    delayed: ep.delayed,
    delayIndex: ep.delayIndex.trim(),
    delayReason: ep.delayReason.trim(),
    follows: ep.follows.trim(),
    statusLabel: formatEpisodeStatus(ep),
    targetPath: resolveTimelineEpisodePath(ep),
  }
}

function mapDay(day: PgcTimelineDay): PgcTimelineDayView {
  const sortedEpisodes = [...day.episodes].sort((a, b) => a.pubTs - b.pubTs)
  return {
    date: day.date,
    dateTs: day.dateTs,
    dayOfWeek: day.dayOfWeek,
    weekLabel: day.isToday ? '今天' : (WEEK_LABELS[day.dayOfWeek] ?? ''),
    isToday: day.isToday,
    episodes: sortedEpisodes.map(mapEpisode),
  }
}

function pickSevenDayWindow(days: PgcTimelineDayView[]): PgcTimelineDayView[] {
  if (days.length <= 7) return days
  const todayIdx = days.findIndex((day) => day.isToday)
  if (todayIdx < 0) return days.slice(0, 7)
  const start = Math.max(0, Math.min(days.length - 7, todayIdx - 3))
  return days.slice(start, start + 7)
}

export function usePgcTimeline(services: NativeServices, navigate: (path: string) => void) {
  const mediaStore = useMediaStore()
  const activeType = ref<PgcTimelineType>(1)
  const buckets = reactive<Record<PgcTimelineType, TimelineBucket>>({
    1: createEmptyBucket(),
    4: createEmptyBucket(),
  })
  const requestTokens: Record<PgcTimelineType, number> = { 1: 0, 4: 0 }

  async function load(timelineType: PgcTimelineType, forceRefresh = false) {
    if (typeof services.pgc?.timeline !== 'function') return
    const bucket = buckets[timelineType]
    if (!forceRefresh && bucket.loaded && bucket.status === 'ready') return
    if (!forceRefresh && bucket.status === 'loading') return

    const token = ++requestTokens[timelineType]
    bucket.errorMessage = null
    if (forceRefresh && bucket.days.length > 0) {
      bucket.refreshing = true
    } else {
      bucket.status = 'loading'
    }

    try {
      const result = await services.pgc.timeline({
        timelineType,
        before: 6,
        after: 6,
        ...(forceRefresh ? { forceRefresh: true } : {}),
      })
      if (token !== requestTokens[timelineType]) return

      const mapped = pickSevenDayWindow((result.days ?? []).map(mapDay))
      bucket.days = mapped
      bucket.loaded = true
      bucket.status = 'ready'

      const stillExists = bucket.selectedDate && mapped.some((d) => d.date === bucket.selectedDate)
      if (!stillExists) {
        const today = mapped.find((d) => d.isToday) ?? mapped[0]
        bucket.selectedDate = today?.date ?? ''
      }
    } catch (caught) {
      if (token !== requestTokens[timelineType]) return
      bucket.errorMessage = humanizeAppError(caught, '新番时间表加载失败，请重试')
      if (bucket.days.length === 0) {
        bucket.status = 'error'
      }
    } finally {
      if (token === requestTokens[timelineType]) {
        bucket.refreshing = false
      }
    }
  }

  const actions = {
    ensureLoaded() {
      return load(activeType.value, false)
    },
    refresh() {
      return load(activeType.value, true)
    },
    retry() {
      return load(activeType.value, true)
    },
    selectType(timelineType: PgcTimelineType) {
      if (timelineType !== 1 && timelineType !== 4) return
      activeType.value = timelineType
      return load(timelineType, false)
    },
    selectDate(date: string) {
      const bucket = buckets[activeType.value]
      if (!date || !bucket.days.some((d) => d.date === date)) return
      bucket.selectedDate = date
    },
    openEpisode(ep: PgcTimelineEpisodeView) {
      const isDirectEp = ep.published && !ep.delayed && ep.epId > 0
      const mediaKey = isDirectEp ? `ep${ep.epId}` : `ss${ep.seasonId}`
      mediaStore.remember({
        mediaKey,
        title: ep.title,
        authorName: activeType.value === 4 ? '国创' : '番剧',
        coverUrl: ep.coverUrl,
      })
      navigate(ep.targetPath)
    },
  }

  const vm = computed<PgcTimelineViewModel>(() => {
    const bucket = buckets[activeType.value]
    const selectedDay =
      bucket.days.find((d) => d.date === bucket.selectedDate)
      ?? bucket.days.find((d) => d.isToday)
      ?? bucket.days[0]
      ?? null
    return {
      timelineType: activeType.value,
      status: bucket.status,
      refreshing: bucket.refreshing,
      days: bucket.days,
      selectedDate: selectedDay?.date ?? '',
      selectedDay,
      episodes: selectedDay?.episodes ?? [],
      errorMessage: bucket.errorMessage,
    }
  })

  return { vm, actions }
}
