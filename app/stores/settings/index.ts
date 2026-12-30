import { signal, computed, batch } from '@lim/signals-runtime';
import { mode, type Fields, type Mode } from '../../types/preferences';

export type Origin =
  | { kind: 'queue' | 'tracks' | 'feed' }
  | { kind: 'page'; generation: number; ticket: number };
type Intent = { id: number; origin: Origin; patch: Fields };
export type QueuePrefs = {
  enabled: boolean;
  mode: Mode;
  auto: boolean;
  restore: boolean;
  resume: boolean;
};
const queueKeys = [
  'enablePlayQueue',
  'restoreQueueOnLaunch',
  'resumePlayback',
  'resume_playback',
  'autoPlayNext',
  'autoNext',
  'playMode',
];

export function switchValue(value: unknown, legacy: unknown, fallback: boolean) {
  return typeof value === 'boolean' ? value : typeof legacy === 'boolean' ? legacy : fallback;
}
export function queueValues(v: Fields, base?: QueuePrefs): QueuePrefs {
  const enabled = switchValue(v.enablePlayQueue, null, base?.enabled ?? false);
  const selected = mode(v.playMode) ?? base?.mode ?? 'order';
  return {
    enabled,
    mode: enabled || selected === 'single' ? selected : 'order',
    auto: switchValue(v.autoPlayNext, v.autoNext, base?.auto ?? false),
    restore: enabled && switchValue(v.restoreQueueOnLaunch, null, base?.restore ?? false),
    resume: switchValue(v.resumePlayback, v.resume_playback, base?.resume ?? true),
  };
}

function apply(base: Fields, patch: Fields) {
  const next = { ...base };
  for (const [key, value] of Object.entries(patch)) {
    if (value === null) delete next[key];
    else if (key === 'danmaku' && typeof value === 'object' && !Array.isArray(value)) {
      next.danmaku = { ...(typeof base.danmaku === 'object' ? base.danmaku : {}), ...value };
    } else next[key] = value;
  }
  for (const [primary, alias] of [
    ['autoPlayNext', 'autoNext'],
    ['showSubtitles', 'subtitleEnabled'],
  ] as const) {
    const value = patch[primary] === undefined ? patch[alias] : patch[primary];
    if (typeof value === 'boolean') next[primary] = next[alias] = value;
    if (value === null && typeof patch[alias] !== 'boolean') {
      delete next[primary];
      delete next[alias];
    }
  }
  if (typeof patch.showDanmaku === 'boolean' && next.danmaku && typeof next.danmaku === 'object') {
    const enabled = (patch.danmaku as Fields | undefined)?.enabled;
    if (!patch.showDanmaku || typeof enabled !== 'boolean')
      next.danmaku = { ...next.danmaku, enabled: patch.showDanmaku };
  }
  if (patch.themeMode === 'system' || patch.themeMode === 'dark' || patch.themeMode === 'light')
    next.followSystem = patch.themeMode === 'system';
  if (patch.enablePlayQueue === false) next.restoreQueueOnLaunch = false;
  return next;
}

// Project just the fields consumed by already mounted native controls. Missing
// chapter/queue flags have a separate meaning for an existing track or list.
function presentation(v: Fields) {
  const dm = v.danmaku && typeof v.danmaku === 'object' ? (v.danmaku as Fields) : {};
  const language = typeof v.subtitlePreferredLan === 'string' ? v.subtitlePreferredLan.trim() : '';
  const comments = v.showDanmaku === true;
  const subtitles = switchValue(v.showSubtitles, v.subtitleEnabled, false);
  return Object.freeze({
    queue: v.enablePlayQueue === true,
    keepQueue: v.enablePlayQueue !== false,
    chapters: v.showVideoChapters === true,
    keepChapters: v.showVideoChapters !== false,
    mini: v.enableMiniPlayer !== false,
    history: v.showSearchHistory !== false,
    auto: switchValue(v.autoPlayNext, v.autoNext, false),
    aspect: typeof v.aspectRatio === 'string' ? v.aspectRatio : '',
    mirror: v.mirrorHorizontal === true,
    subtitles,
    comments,
    defaultComments: dm.enabled !== false,
    danmaku: comments && dm.enabled !== false,
    language: language || 'zh-CN',
    style: Object.freeze({
      opacity: dm.opacity,
      speed: dm.speed,
      area: dm.area,
      fontSize: dm.fontSize,
      blockScroll: dm.blockScroll,
      blockTop: dm.blockTop,
      blockBottom: dm.blockBottom,
      preventOverlap: dm.preventOverlap,
    }),
  });
}
export const emptyPresentation = presentation({});

// Device preferences have a single ordered write stream. A completion changes
// the confirmed values, then any newer intent is projected over those values.
export function canCommit(saving: boolean, pending: boolean) {
  return pending && !saving;
}
export class Settings {
  private serial = 0;
  private readonly persisted = signal<Fields>({});
  private readonly writes = signal<readonly Intent[]>([]);
  private get confirmed() {
    return this.persisted();
  }
  private get pending() {
    return this.writes();
  }
  private readonly projected = computed(() =>
    // The requested category is already in the address. Only offer a saved
    // category as a future home default after its transaction succeeds.
    this.pending.reduce<Fields>((v, r) => (r.origin.kind === 'feed' ? v : apply(v, r.patch)), {
      ...this.confirmed,
    }),
  );
  readonly display = computed(() => presentation(this.projected()));
  // The detail rail offers a manual prompt, distinct from restoring a queue.
  // Keep the original defaults for absent keys and the detail alias order.
  readonly reading = computed(() => {
    const v = this.projected();
    return Object.freeze({
      comments: v.showComments !== false,
      badges: v.showCommentBadges === true,
      related: v.showRelated !== false,
      subtitles: v.showSubtitles === true,
      chapters: this.display().chapters,
      queue: this.display().queue,
      auto: switchValue(v.autoNext, v.autoPlayNext, false),
      prompt: Object.freeze({
        automatic: v.resumePlayback === true,
        show: v.showResumePrompt === true,
        sync: v.syncCloudHistory !== false,
      }),
    });
  });
  readonly theme = computed(() => {
    const value = this.projected();
    return typeof value.themeMode === 'string'
      ? value.themeMode
      : value.followSystem
        ? 'system'
        : 'light';
  });
  private active: number | null = null;
  private rev = 0;
  get revision() {
    return this.rev;
  }
  get saving() {
    return this.pending.length > 0;
  }
  get savingQueue() {
    return this.pending.some(
      (r) =>
        r.origin.kind === 'queue' ||
        queueKeys.some((k) => Object.prototype.hasOwnProperty.call(r.patch, k)),
    );
  }
  get values() {
    return { ...this.projected() };
  }
  // Only acknowledge durable policy changes after the transaction. The
  // settings controls can already show pending edits at this point.
  get policy() {
    return {
      mini: this.confirmed.enableMiniPlayer !== false,
      restore: this.queue.restore,
    };
  }
  get queue() {
    return queueValues(this.confirmed);
  }
  projectQueue(base: QueuePrefs) {
    return this.pending.reduce((p, r) => queueValues(r.patch, p), base);
  }
  stage(origin: Origin, patch: Fields) {
    const id = ++this.serial;
    this.writes([...this.pending, { id, origin, patch }]);
    this.rev++;
    return id;
  }
  next() {
    const head = this.pending[0];
    if (!canCommit(this.active !== null, this.pending.length > 0) || !head) return null;
    this.active = head.id;
    return { id: head.id, patch: head.patch };
  }
  finish(id: number, values: Fields | null) {
    if (this.active !== id) return null;
    this.active = null;
    const first = this.pending[0];
    if (!first || first.id !== id) return null;
    batch(() => {
      this.rev++;
      this.writes(this.pending.slice(1));
      if (values) this.persisted({ ...values });
    });
    return first;
  }
  // Cancellation detaches the old receipt but keeps the native write barrier
  // until the active task actually returns.
  invalidate(values?: Fields | null) {
    batch(() => {
      this.rev++;
      if (values) this.persisted({ ...values });
      this.writes([]);
    });
  }
  replace(values: Fields, revision: number) {
    if (this.revision !== revision || this.saving) return false;
    this.persisted({ ...values });
    this.rev++;
    return true;
  }
  observeQueue(value: Fields, revision?: number) {
    if (revision !== undefined && revision !== this.rev) return;
    const next = { ...this.confirmed };
    for (const key of queueKeys) {
      if (value[key] == null) delete next[key];
      else next[key] = value[key];
    }
    this.persisted(next);
  }
}
