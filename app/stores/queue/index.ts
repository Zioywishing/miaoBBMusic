import { computed, signal } from '@lim/signals-runtime';
import {
  Context,
  Invalid,
  List,
  cycle,
  item,
  limit,
  mode,
  resolve,
  same,
  uint,
  type Detail,
  type Fields,
  type Item,
  type Mode,
} from './list';
import { Practice, type Bookmark, type BookmarkOp, type BookmarkRequest } from './practice';

import { type Settings, queueValues } from '../settings';
type Progress = { videoId: string; partId: string; durationMs: number; positionMs: number };
type Lookup = { id: number; target: Item; queued: boolean; automatic: boolean };
type Chapter = { title: string; fromMs: number; toMs: number };
type Source = 'load' | 'refresh' | 'update';
type Input =
  | { type: 'init' }
  | { type: 'settings'; source: Exclude<Source, 'update'>; value: Fields | null; revision?: number }
  | { type: 'projectSettings'; patch?: Fields; failed?: boolean }
  | { type: 'restored'; items: Item[]; currentIndex: number; playMode: string }
  | { type: 'progress'; items: Progress[] }
  | { type: 'begin'; entry: Fields | null; position: number }
  | { type: 'replay' | 'rewind' }
  | { type: 'resolvedPart'; videoId: string; partId: string }
  | {
      type: 'context';
      videoId: string;
      partId: string | null;
      detail: Detail;
      related: Fields[];
      showRelated: boolean;
      chapters: Chapter[];
    }
  | { type: 'enqueue'; items: Fields[]; play: boolean }
  | { type: 'detail'; id: number; detail: Detail | null; timeout: boolean }
  | { type: 'action'; method: string; payload: Fields; position: number }
  | { type: 'bookmarks'; session: number; method: BookmarkOp; items: Bookmark[] | null }
  | { type: 'end'; position: number; pending: boolean; live: boolean }
  | { type: 'elapsed'; id: number }
  | { type: 'timer'; minutes: number; stopAt: string | null }
  | {
      type: 'expired';
      playing: boolean;
      paused: boolean;
      ended: boolean;
      failed: boolean;
      loading: boolean;
    }
  | { type: 'save'; id: number }
  | { type: 'flush'; position: number };

type Store =
  | { op: 'load' | 'refresh' | 'restore' | 'progress' | 'clear' }
  | { op: 'update'; patch: Fields }
  | { op: 'save'; state: { items: Item[]; currentIndex: number; playMode: Mode } }
  | { op: 'history'; entry: Item; position: number }
  | BookmarkRequest;
type Effects = {
  store: Store[];
  reset?: boolean;
  play?: { entry: Item; start: number };
  error?: { message: string; index?: number; entry?: Item; patch?: Fields };
  range?: { a: number | null; b: number | null; jump: boolean };
  bookmarks?: Bookmark[];
  timer?: { seconds: number | null; stopAt: string | null };
  stopped?: boolean;
  pause?: boolean;
  loop?: boolean;
};
function label(s: string) {
  return Array.from(s).slice(0, 160).join('');
}

// One instance per application VM. Only semantic inputs enter here. The native
// side samples the decoder clock and applies row deltas to its rendering cache.
export class QueueController {
  // Keep long lists and the progress ledger private. Detail and the drawer can
  // observe policy and cursor changes without copying or walking either list.
  private readonly summary = signal<
    | Readonly<{ enabled: boolean; mode: Mode; auto: boolean; items: number; index: string }>
    | undefined
  >(undefined);
  readonly presentation = computed(() => this.summary());

  private list = new List();
  private context: Context | null = null;
  private chapters: Chapter[] = [];
  private practice = new Practice();
  private playing: Item | null = null;
  private live = false;
  private insertedOnBegin = false;
  private session = 0;
  private finished: number | null = null;
  private lookup: Lookup | null = null;
  private countdown: { id: number; target: Item; seconds: number } | null = null;
  private stopAt: string | null = null;
  private history = new Map<string, Progress | null>();
  private ready = false;
  constructor(private readonly preferences: Settings) {}
  private projected = queueValues({});
  private presented = this.projected;
  private storedMode: Mode = 'order';
  private edited = false;
  private serial = 0;
  private saveId: number | null = null;
  private out: Effects = { store: [] };
  private revision = 0n;
  private previousQueue = '';

  private get prefs() {
    return this.preferences.projectQueue(this.projected);
  }
  private changed() {
    this.edited = true;
    this.saveId = ++this.serial;
  }
  private persist() {
    const { enabled, restore, mode } = this.projected;
    if (this.saveId !== null && enabled && restore) {
      const items = this.list.items.slice(0, limit);
      this.out.store.push(
        items.length
          ? {
              op: 'save',
              state: {
                items,
                currentIndex: Math.min(this.list.current ?? -1, items.length - 1),
                playMode: mode,
              },
            }
          : { op: 'clear' },
      );
    }
    this.saveId = null;
  }
  private cancel() {
    this.lookup = null;
    this.countdown = null;
    this.out.reset = true;
  }
  private cancelAuto() {
    this.countdown = null;
    if (this.lookup?.automatic) {
      if (this.lookup.queued) this.restorePlayingCursor();
      this.cancel();
    }
  }
  private restorePlayingCursor() {
    const current = this.playing;
    const i = current ? this.list.items.findIndex((v) => same(v, current)) : -1;
    this.list.current = i < 0 ? null : i;
    this.changed();
  }
  private checkpoint(position: number) {
    const entry = this.playing;
    if (!entry || !position || this.finished !== null) return;
    const old = this.history.get(entry.videoId);
    const durationMs = entry.durationMs || (old?.partId === entry.partId ? old.durationMs : 0);
    this.history.set(entry.videoId, {
      videoId: entry.videoId,
      partId: entry.partId,
      positionMs: position,
      durationMs,
    });
    this.out.store.push({ op: 'history', entry: { ...entry, durationMs }, position });
  }
  private begin(data: Fields | null, position: number) {
    this.checkpoint(position);
    this.cancel();
    this.session++;
    this.playing = null;
    this.insertedOnBegin = false;
    this.live = data === null;
    this.finished = null;
    this.practice = new Practice();
    this.out.range = { a: null, b: null, jump: false };
    this.out.bookmarks = [];
    this.chapters = [];
    const entry = data && item(data);
    if (!entry || entry.videoId !== this.context?.videoId) this.context = null;
    if (!entry) return;
    let index = null;
    if (this.prefs.enabled) {
      const length = this.list.items.length;
      index = this.list.upsert(entry);
      this.insertedOnBegin = this.list.items.length > length;
      this.list.current = index;
      this.changed();
    }
    const selected = index === null ? entry : this.list.items[index]!;
    if (!selected.partId) {
      this.select(selected, index);
      return;
    }
    this.playing = selected;
    this.out.store.push({ op: 'refresh' });
    this.editPractice('queue.bookmarks', {}, 0);
  }
  // A cloud resume can choose a different CID before the decoder opens.
  // Preserve existing explicit rows and never checkpoint the provisional CID.
  private resolvedPart(videoId: string, partId: string) {
    const old = this.playing;
    if (!old || old.videoId !== videoId || old.partId === partId || !partId) return;
    const target = { ...old, partId, durationMs: 0 };
    const index = this.list.current;
    const existing = this.list.items.findIndex((v) => same(v, target));
    if (index !== null && same(this.list.items[index]!, old)) {
      if (this.insertedOnBegin && existing < 0) this.list.put(index, target);
      else {
        if (this.insertedOnBegin) this.list.remove(index);
        this.list.current = this.list.upsert(target);
      }
      this.changed();
    }
    this.insertedOnBegin = false;
    this.playing = existing < 0 ? target : this.list.items.find((v) => same(v, target))!;
    this.finished = null;
    this.session++;
    this.cancel();
    this.chapters = [];
    this.practice = new Practice();
    this.out.range = { a: null, b: null, jump: false };
    this.out.bookmarks = [];
    this.editPractice('queue.bookmarks', {}, 0);
  }
  private progress(videoId: string) {
    const p = this.history.get(videoId);
    if (this.prefs.resume && p && p.positionMs > 0 && p.positionMs < p.durationMs) return p;
    return undefined;
  }
  private play(entry: Item) {
    const p = this.progress(entry.videoId);
    const start =
      p &&
      p.partId === entry.partId &&
      (!entry.durationMs || p.positionMs < entry.durationMs) &&
      !(this.playing && same(this.playing, entry))
        ? p.positionMs
        : 0;
    this.out.play = { entry, start };
  }
  private select(target: Item, index: number | null, automatic = false) {
    this.cancel();
    if (index !== null) {
      this.list.current = index;
      this.changed();
    }
    if (target.partId) this.play(target);
    else this.lookup = { id: ++this.serial, target, queued: index !== null, automatic };
  }
  private selectIndex(index: number, automatic = false) {
    this.select(this.list.items[index]!, index, automatic);
  }
  private supersede() {
    const i = this.list.current;
    if (i !== null && this.lookup?.queued && this.list.items[i]?.partId)
      this.selectIndex(i, this.lookup.automatic);
  }
  private enqueue(values: Fields[], play: boolean) {
    const valid = values.map(item).filter((v): v is Item => v !== null);
    if (!valid.length) return;
    if (!this.prefs.enabled) {
      if (play) this.select(valid[0]!, null);
      return;
    }
    if (play) this.list.replace();
    for (const entry of valid) this.list.upsert(entry);
    if (play) this.selectIndex(0);
    else {
      this.list.current ??= 0;
      this.supersede();
      this.changed();
    }
  }
  private detail(event: Extract<Input, { type: 'detail' }>) {
    const pending = this.lookup;
    if (!pending || pending.id !== event.id) return;
    this.lookup = null;
    const index = pending.queued ? this.list.current : null;
    const target = index === null ? pending.target : this.list.items[index]!;
    if (pending.queued && (index === null || !same(target, pending.target))) return;
    try {
      if (!event.detail) throw new Invalid(event.timeout ? '获取视频详情超时' : '未能获取视频详情');
      const entry = resolve(target, event.detail, this.progress(target.videoId)?.partId);
      this.context = Context.from(entry.videoId, event.detail);
      if (index !== null) {
        this.list.put(index, entry);
        this.changed();
      }
      this.play(entry);
    } catch (e) {
      if (!(e instanceof Invalid)) throw e;
      if (index !== null) {
        this.out.error = { message: e.message, index };
        this.restorePlayingCursor();
      } else this.out.error = { message: e.message, entry: target };
    }
  }
  private supplement(e: Extract<Input, { type: 'context' }>) {
    const current = this.playing;
    if (
      !current ||
      e.videoId !== current.videoId ||
      (e.partId !== null && e.partId !== current.partId)
    )
      return;
    this.context = Context.from(current.videoId, e.detail, e.showRelated ? e.related : []);
    this.chapters =
      e.partId === current.partId
        ? e.chapters.slice(0, 64).map((c) => ({ ...c, title: label(c.title) }))
        : [];
    if (!e.detail.parts.some((p) => p.id === current.partId)) return;
    const updated = resolve(current, e.detail, current.partId);
    if (!same(current, updated) || JSON.stringify(current) === JSON.stringify(updated)) return;
    this.playing = updated;
    const i = this.list.items.findIndex((v) => same(v, updated));
    if (i >= 0) {
      this.list.put(i, updated);
      this.changed();
    }
  }
  private step(forward: boolean, automatic = false) {
    if (this.live) return;
    const p = this.prefs;
    const index = p.enabled ? this.list.step(p.mode, forward) : null;
    const target =
      index === null ? this.context?.adjacent(this.playing, forward) : this.list.items[index];
    if (!target) return;
    if (automatic && this.playing && this.playing.videoId !== target.videoId) {
      this.countdown = { id: ++this.serial, target, seconds: 3 };
    } else if (!p.enabled) this.select(target, null, automatic);
    else if (index !== null) this.selectIndex(index, automatic);
    else {
      const i = this.list.upsert(target);
      if (!forward) this.list.move(i, 0);
      this.selectIndex(forward ? i : 0, automatic);
    }
  }
  private confirm() {
    if (!this.countdown) return;
    const { target } = this.countdown;
    if (this.prefs.enabled) {
      const i = this.list.items.findIndex((v) => same(v, target));
      this.selectIndex(i < 0 ? this.list.upsert(target) : i, true);
    } else this.select(target, null, true);
  }
  private end(e: Extract<Input, { type: 'end' }>) {
    if (e.live || this.live || this.finished !== null) return;
    const i = this.list.current;
    if (
      this.stopAt === 'end-of-track' ||
      (this.stopAt === 'end-of-queue' && (i === null || i + 1 >= this.list.items.length))
    ) {
      this.stopAt = null;
      this.finished = e.position || this.playing?.durationMs || 0;
      if (this.playing) this.history.set(this.playing.videoId, null);
      this.out.stopped = true;
      this.cancelAuto();
      return;
    }
    if (!this.playing || this.lookup || e.pending) return;
    if (this.practice.active) {
      this.out.loop = true;
      return;
    }
    this.finished = e.position || this.playing.durationMs;
    this.history.set(this.playing.videoId, null);
    if (this.prefs.mode === 'single') this.out.play = { entry: this.playing, start: 0 };
    else if (this.prefs.auto) this.step(true, true);
  }
  private update(patch: Fields) {
    const selected = mode(patch.playMode);
    if (selected) {
      this.cancelAuto();
      this.saveId = ++this.serial;
      patch = { playMode: selected };
    } else if (typeof patch.autoPlayNext === 'boolean') {
      if (!patch.autoPlayNext) this.cancelAuto();
      patch = { autoPlayNext: patch.autoPlayNext, autoNext: patch.autoPlayNext };
    } else if (typeof patch.restoreQueueOnLaunch === 'boolean') {
      patch = { restoreQueueOnLaunch: patch.restoreQueueOnLaunch };
    } else throw new Invalid('队列设置无效');
    this.preferences.stage({ kind: 'queue' }, patch);
    this.out.store.push({ op: 'update', patch });
  }
  private receive(source: Source, value: Fields | null, revision?: number) {
    if (value) this.preferences.observeQueue(value, revision);
    return this.project(source, undefined, !value);
  }
  private project(source: Source, patch?: Fields, failed = false) {
    const previous = this.presented;
    if (failed) {
      if (!this.prefs.auto || previous.mode !== this.prefs.mode) this.cancelAuto();
      this.out.error = patch
        ? { message: '播放设置保存失败', patch }
        : { message: '播放设置读取失败' };
      return;
    }
    const before = this.projected;
    const next = this.preferences.queue;
    const stored = next.mode;
    if (this.ready && next.enabled && stored === this.storedMode && !patch?.playMode)
      next.mode = before.mode;
    this.storedMode = stored;
    if (!next.enabled) {
      if (this.list.items.length || this.lookup?.queued) {
        this.cancel();
        this.list.replace();
      }
      this.saveId = null;
    }
    if (this.ready && before.mode !== next.mode && next.enabled && !patch?.playMode)
      this.saveId = ++this.serial;
    if (this.ready && !before.restore && next.restore && this.list.items.length) this.changed();
    this.ready = true;
    this.projected = next;
    if (!this.prefs.auto || previous.mode !== this.prefs.mode) this.cancelAuto();
    if (source === 'load') {
      if (this.projected.restore && !this.edited) this.out.store.push({ op: 'restore' });
      if (this.prefs.resume) this.out.store.push({ op: 'progress' });
    }
  }
  private editPractice(method: string, payload: Fields, position: number) {
    if (!this.playing) throw new Invalid('请先播放视频');
    const { request, range } = this.practice.edit(
      method,
      payload,
      position,
      this.playing,
      this.session,
    );
    if (range) this.out.range = range;
    if (request) this.out.store.push(request);
    if (this.practice.active) this.cancelAuto();
  }
  private action(method: string, p: Fields, position: number) {
    const pref = this.prefs;
    const list = this.list;
    switch (method) {
      case 'queue.mode': {
        const selected =
          'mode' in p
            ? mode(p.mode)
            : pref.enabled
              ? cycle[pref.mode]
              : pref.mode === 'single'
                ? 'order'
                : 'single';
        if (!selected) throw new Invalid('播放模式无效');
        return this.update({ playMode: selected });
      }
      case 'queue.autoNext':
        return this.update({
          autoPlayNext: typeof p.enabled === 'boolean' ? p.enabled : !pref.auto,
        });
      case 'queue.settings':
        return this.update(p);
      case 'queue.refresh':
        this.out.store.push({ op: 'refresh' });
        return;
      case 'queue.reload':
        this.out.store.push({ op: 'load' });
        return;
      case 'queue.save':
        return this.changed();
      case 'queue.close':
        this.stopAt = null;
        this.begin(null, position);
        this.live = false;
        return;
      case 'queue.next':
        return this.step(true);
      case 'queue.prev':
        return this.step(false);
      case 'queue.cancelAutoNext':
        return this.cancelAuto();
      case 'queue.confirmAutoNext':
        return this.confirm();
      case 'queue.clear':
        this.cancel();
        list.replace();
        // Even a clear before the initial settings reply invalidates late restores.
        this.changed();
        return;
    }
    if (
      [
        'queue.restore',
        'queue.current',
        'queue.play',
        'queue.insertNext',
        'queue.up',
        'queue.down',
        'queue.move',
        'queue.remove',
      ].includes(method) &&
      !pref.enabled
    )
      throw new Invalid('本地播放队列已关闭');
    switch (method) {
      case 'queue.restore':
        return this.update({
          restoreQueueOnLaunch: typeof p.enabled === 'boolean' ? p.enabled : !pref.restore,
        });
      case 'queue.current':
        if (!list.items.length) throw new Invalid('队列为空');
        return this.selectIndex(list.current ?? 0);
      case 'queue.play':
        // Native drawer clicks use local row bindings. A controller request
        // carries the revision it saw, including when rows went A → B → A.
        if ('revision' in p) {
          if (
            p.revision !== this.revision.toString() ||
            typeof p.videoId !== 'string' ||
            typeof p.partId !== 'string' ||
            !uint(p.index) ||
            p.index >= limit
          )
            throw new Invalid('队列已更新，请重新选择');
        }
        return this.selectIndex(list.row(p));
      case 'queue.insertNext': {
        if (Array.isArray(p.items)) {
          for (let i = p.items.length - 1; i >= 0; i--) {
            const entry = item(p.items[i] as Fields);
            if (entry) list.insertNext(entry);
          }
        } else {
          const entry = item(p);
          if (!entry) throw new Invalid('无效的视频');
          list.insertNext(entry);
        }
        this.supersede();
        break;
      }
      case 'queue.up':
      case 'queue.down':
      case 'queue.move': {
        const from = list.row(p);
        const to = method === 'queue.up' ? from - 1 : method === 'queue.down' ? from + 1 : p.to;
        if (!uint(to)) throw new Invalid('目标位置无效');
        list.move(from, to);
        break;
      }
      case 'queue.remove': {
        const index = list.row(p);
        if (index === list.current) this.cancel();
        list.remove(index);
        break;
      }
      default:
        return this.editPractice(method, p, position);
    }
    this.cancelAuto();
    this.changed();
  }
  private handle(e: Input) {
    switch (e.type) {
      case 'init':
        this.out.store.push({ op: 'load' });
        return;
      case 'settings':
        return this.receive(e.source, e.value, e.revision);
      case 'projectSettings':
        return this.project(e.patch ? 'update' : 'refresh', e.patch, e.failed);
      case 'restored':
        if (!this.edited && this.projected.restore && e.items.length) {
          this.projected = { ...this.projected, mode: mode(e.playMode) ?? 'order' };
          this.list.replace(e.items.slice(0, limit), e.currentIndex);
        }
        return;
      case 'progress':
        for (const p of e.items) if (!this.history.has(p.videoId)) this.history.set(p.videoId, p);
        return;
      case 'begin':
        return this.begin(e.entry, e.position);
      case 'resolvedPart':
        return this.resolvedPart(e.videoId, e.partId);
      case 'replay':
      case 'rewind':
        this.finished = null;
        if (e.type === 'replay') this.cancel();
        else this.cancelAuto();
        return;
      case 'context':
        return this.supplement(e);
      case 'enqueue':
        return this.enqueue(e.items, e.play);
      case 'detail':
        return this.detail(e);
      case 'action':
        return this.action(e.method, e.payload, e.position);
      case 'bookmarks':
        if (e.session === this.session && this.playing) {
          this.practice.complete(e.method, e.items, this.playing);
          this.out.bookmarks = this.practice.bookmarks;
        }
        return;
      case 'end':
        return this.end(e);
      case 'elapsed':
        if (this.countdown?.id === e.id) this.confirm();
        return;
      case 'timer':
        if (e.stopAt !== null && e.stopAt !== 'end-of-track' && e.stopAt !== 'end-of-queue')
          throw new Invalid('定时模式无效');
        if (!Number.isSafeInteger(Math.floor(e.minutes * 60))) throw new Invalid('定时时间无效');
        this.stopAt = e.stopAt;
        this.out.timer = {
          stopAt: e.stopAt,
          seconds: e.stopAt === null && e.minutes > 0 ? Math.floor(e.minutes * 60) : null,
        };
        return;
      case 'expired':
        this.out.pause = e.playing && !e.paused && !e.ended && !e.failed && !e.loading;
        this.cancelAuto();
        return;
      case 'save':
        if (this.saveId === e.id && this.ready && !this.preferences.savingQueue) this.persist();
        return;
      case 'flush':
        this.checkpoint(e.position);
        return this.persist();
    }
  }
  event(e: Input) {
    this.out = { store: [] };
    this.list.changes = [];
    try {
      this.handle(e);
    } catch (error) {
      if (!(error instanceof Invalid)) throw error;
      return { invalid: error.message };
    }
    this.presented = this.prefs;
    const { enabled, mode, auto, restore } = this.presented;
    const { items, current, changes } = this.list;
    const can = (forward: boolean) =>
      !this.live &&
      (this.list.canStep(mode, forward) || !!this.context?.adjacent(this.playing, forward));
    // Only the switch previews an in-flight change. The launch card and disk writes
    // follow the last acknowledged policy, even on a flush before the reply.
    const dormant =
      !this.live && !this.playing && this.projected.restore && items.length ? (current ?? 0) : null;
    const canNext = can(true),
      canPrev = can(false);
    const { lookup, context, practice } = this;
    const view = {
      enabled,
      mode,
      auto,
      restore,
      current,
      dormant,
      canNext,
      canPrev,
      ready: this.ready,
      saveReady: this.ready && !this.preferences.savingQueue,
      updating: !!this.preferences.savingQueue,
      live: this.live,
      playing: this.playing,
      session: this.session,
      finished: this.finished,
      loading: practice.loading,
      saving: practice.saving,
      historySize: this.history.size,
    };
    // Deltas cover the entire queue, including edits outside the 100 rows
    // shared with MBX. Cursor and policy changes can occur without a delta.
    const queue = { currentIndex: current ?? -1, playMode: mode, canNext, canPrevious: canPrev };
    const state = JSON.stringify([queue, enabled, auto, restore, dormant, this.live, lookup?.id]);
    if (changes.length || state !== this.previousQueue || this.out.play) {
      this.revision++;
      this.previousQueue = state;
      this.summary(
        Object.freeze({ enabled, mode, auto, items: items.length, index: String(current ?? -1) }),
      );
    }
    const controller = {
      queue: { ...queue, revision: this.revision.toString() },
      author: this.playing?.authorName ?? null,
      authorId: this.playing?.authorId ?? null,
      videoId: this.playing?.videoId ?? null,
      partId: this.playing?.partId ?? null,
      chapters: this.chapters,
      items:
        changes.length || e.type === 'init'
          ? items.slice(0, limit).map((v) => ({
              videoId: v.videoId,
              partId: v.partId,
              title: label(v.title),
              author: label(v.authorName),
              authorId: v.authorId ?? '',
              durationMs: v.durationMs,
            }))
          : undefined,
    };
    return {
      view,
      changes,
      controller,
      effects: this.out,
      keep: [context?.previous?.coverId, context?.next?.coverId, lookup?.target.coverId].filter(
        Boolean,
      ),
      lookup: lookup ? { id: lookup.id, videoId: lookup.target.videoId, timeoutMs: 15000 } : null,
      settingsRevision: this.preferences.revision,
      countdown: this.countdown,
      save: this.saveId !== null ? { id: this.saveId, delayMs: 500 } : null,
    };
  }
}
export function createQueueEvent(settings: Settings) {
  const queue = new QueueController(settings);
  return Object.assign((input: Input) => queue.event(input), { presentation: queue.presentation });
}
