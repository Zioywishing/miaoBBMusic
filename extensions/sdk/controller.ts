/**
 * MBX controller API v3. Export a synchronous default function taking
 * PluginContext from main.ts. The MBX packer bundles the function into main.js.
 *
 * The controller lives for the enabled package revision, independently of
 * the panel. Do not retain a playback epoch across media changes. The host
 * rechecks it when a command reaches the player. No DOM, shared LIM runtime,
 * raw paths, fetch, timers or audio samples are exposed. File selection uses
 * the system picker. Enabling a trusted plugin authorizes its network requests.
 */
export type Json = string | number | boolean | null | readonly Json[] | { readonly [key: string]: Json };
export type Fields = Readonly<Record<string, Json>>;
export type Unsubscribe = () => void;

export interface QueueEntry {
  readonly videoId: string;
  readonly partId: string;
  readonly title: string;
  readonly author: string;
  readonly authorId: string;
  readonly durationMs: number;
}

export interface QueueSnapshot {
  /** Opaque decimal string. Keep it with the displayed rows, never convert to Number. */
  readonly revision: string;
  readonly items: readonly QueueEntry[];
  /** -1 when no item is selected. */
  readonly currentIndex: number;
  readonly playMode: 'order' | 'loop' | 'single' | 'shuffle';
  readonly canNext: boolean;
  readonly canPrevious: boolean;
}

export interface Chapter {
  readonly title: string;
  readonly fromMs: number;
  readonly toMs: number;
}

export interface CurrentMedia extends QueueEntry {
  readonly kind: 'video' | 'live';
  /** Nonzero only for live rooms. */
  readonly roomId: number;
  /** Opaque local identifier, never a stream URL or gateway token. */
  readonly coverRef: string | null;
  /** Chapters available for the current part, when loaded by the host. */
  readonly chapters: readonly Chapter[];
}

export interface PlayerSnapshot {
  readonly epoch: number;
  readonly playing: boolean;
  readonly paused: boolean;
  readonly ended: boolean;
  readonly loading: boolean;
  readonly live: boolean;
  readonly canSeek: boolean;
  readonly positionMs: number;
  readonly durationMs: number;
  readonly speed: number;
  /** Normalized output volume, from 0 to 1. */
  readonly volume: number;
  readonly quality: number;
  readonly qualities: readonly number[];
  readonly audioQuality: number;
  readonly audioQualities: readonly number[];
  readonly offline: boolean;
  readonly audioOnly: boolean;
  readonly media: CurrentMedia | null;
  readonly queue: QueueSnapshot;
  readonly tracks: TrackSnapshot;
}

/** Read-only capabilities reported by the host on its last device update. */
export interface DeviceSnapshot {
  readonly platform: string;
  readonly hostApi: 3;
  readonly features: readonly string[];
  readonly frameProcessing: boolean;
  readonly abis: readonly string[];
  readonly sdk: number;
  readonly lowRam: boolean;
  readonly memoryClassMiB: number;
  readonly availableMiB: number;
  readonly pressure: boolean;
  readonly glesVersion: string;
  readonly hardwareBuffer: boolean;
  readonly pcm16: boolean;
  readonly windowF32: boolean;
  readonly videoMatrix: boolean;
  /** Available interfaces. Check the plugin's own runtime probe before using a backend. */
  readonly providers: readonly string[];
}

export interface TrackSnapshot {
  /** Currently displayed subtitles or lyrics, including the selected translation. */
  readonly subtitle: string;
  readonly danmaku: readonly { readonly text: string; readonly x: number; readonly y: number; readonly color: number }[];
}

export interface TimedText {
  readonly kind: 'subtitle' | 'lyrics' | 'label' | 'danmaku';
  readonly text: string;
  /** Half-open media interval [fromMs, toMs). */
  readonly fromMs: number;
  readonly toMs: number;
  /** Normalized center within the video. */
  readonly x?: number;
  readonly y?: number;
  /** Unsigned ARGB color. */
  readonly color?: number;
}

export interface TaskStep {
  readonly progress: number;
  readonly message?: string;
}
export interface TaskOutput {
  readonly result?: Fields;
  /** UTF-8, up to 32 KiB. The user chooses where to save the artifact. */
  readonly artifact?: { readonly name: string; readonly text: string };
}

export interface TaskSnapshot {
  /** IDs declared by this controller's own package. */
  readonly ids: readonly string[];
  readonly running: boolean;
  readonly result: Fields;
  readonly failed: boolean;
  readonly id?: string;
  readonly progress?: number;
  readonly message?: string;
  readonly cancelled?: boolean;
  readonly artifact?: { readonly name: string; readonly bytes: number } | null;
}

export interface FileEvent {
  readonly status: 'opened' | 'saved' | 'cancelled' | 'error';
  readonly text: string | null;
}
export interface NetworkEvent {
  readonly type: 'http' | 'open' | 'message' | 'close' | 'error';
  readonly status?: number;
  readonly text?: string;
}

export interface CommandResult {
  readonly command: 'play' | 'pause' | 'seek' | 'speed' | 'volume' | 'next' | 'previous' |
    'quality' | 'audioQuality' | 'select' | 'set' | 'setMany' | 'resetParameters' | 'run' | 'cancel' | 'open' | 'save' |
    'overlay' | 'get' | 'connect' | 'send' | 'close';
  /** accepted means handed to the host, not that a background task has finished. */
  readonly status: 'accepted' | 'stale' | 'unavailable' | 'invalid' | 'busy';
}

/** Counters belong only to this revision. Unused counters are zero. */
export interface RuntimeStats {
  readonly connected: boolean;
  readonly ready: boolean;
  readonly frames: number;
  readonly changed: number;
  readonly errors: number;
  readonly windowsReady: number;
  readonly processedFrames: number;
  readonly changedFrames: number;
  readonly submitted: number;
  readonly completed: number;
  readonly bypassed: number;
  readonly late: number;
  readonly inserted: number;
  /** Host EGL submissions, not physical display scans. */
  readonly presented: number;
  readonly lastUs: number;
  readonly width: number;
  readonly height: number;
  /** Request from the plugin, and the display-limited scheduling target. */
  readonly targetFps: number;
  readonly effectiveFps: number;
  readonly coalesced: number;
  readonly epoch: number;
}

export interface ServiceDescriptor {
  readonly provider: string;
  readonly name: string;
  readonly version: number;
}
export type ServiceReply =
  | { readonly ok: true; readonly value: Json }
  | { readonly ok: false; readonly error: string };
export interface ControllerEvents {
  services: readonly ServiceDescriptor[];
  broadcast: { readonly sender: string; readonly topic: string; readonly value: Json };
  readonly stats: RuntimeStats;
  /** Changed snapshots are sampled at up to four times a second. */
  readonly player: PlayerSnapshot;
  readonly position: number;
  readonly media: CurrentMedia | null;
  readonly queue: QueueSnapshot;
  readonly parameters: Readonly<Record<string, number>>;
  readonly task: TaskSnapshot;
  readonly tracks: TrackSnapshot;
  readonly device: DeviceSnapshot;
  readonly file: FileEvent;
  readonly network: NetworkEvent;
  /** JSON sent by this plugin's own LIM panel. */
  readonly message: Json;
  /** Asynchronous host disposition for each enqueued command. */
  readonly result: CommandResult;
}

export interface PlayerController {
  snapshot(): PlayerSnapshot;
  queue(): QueueSnapshot;
  /** Register menu actions. The returned function removes this action. */
  action(id: string, label: string, handler: () => void): Unsubscribe;
  /** Commands return false when rejected locally. Use the result event for host validation. */
  play(epoch: number): boolean;
  pause(epoch: number): boolean;
  seek(positionMs: number, epoch: number): boolean;
  /** Allowed range 0.25 to 4. Live playback has a fixed speed. */
  setSpeed(speed: number, epoch: number): boolean;
  setVolume(volume: number, epoch: number): boolean;
  /** Accept only IDs from snapshot().qualities for this media. */
  setQuality(id: number, epoch: number): boolean;
  /** Accept only IDs from snapshot().audioQualities for this on-demand video. */
  setAudioQuality(id: number, epoch: number): boolean;
  next(epoch: number): boolean;
  previous(epoch: number): boolean;
  /** Use the zero-based index, playback epoch and queue revision from the same snapshot.
   * A queue edit invalidates the selection even if the original order is restored. */
  select(index: number, epoch: number, revision: string): boolean;
}

export interface PluginContext {
  readonly services: {
    list(): readonly ServiceDescriptor[];
    provide(name: string, version: number,
      handle: (method: string, value: Json, caller: string) => Json): Unsubscribe;
    /** Replies arrive on a subsequent dispatch, never reentrantly. */
    call(provider: string, name: string, version: number, method: string,
      value: Json, done: (result: ServiceReply) => void, timeoutMs?: number): boolean;
    broadcast(topic: string, value: Json): boolean;
  };
  readonly host: {
    api(): 3;
    supports(feature: string): boolean;
    stats(): RuntimeStats;
  };
  readonly player: PlayerController;
  readonly media: { snapshot(): CurrentMedia | null };
  readonly device: { snapshot(): DeviceSnapshot };
  readonly tracks: { snapshot(): TrackSnapshot };
  readonly overlay: {
    /** Replace this plugin's local timed text for the current playback epoch. */
    set(cues: readonly TimedText[], epoch: number): boolean;
    clear(epoch: number): boolean;
  };
  /** These commands only work in a button or panel-message callback. */
  readonly file: {
    open(): boolean;
    save(name: string, text: string): boolean;
  };
  readonly network: {
    /** One active HTTPS or WSS connection per instance, independent of app credentials. */
    get(url: string): boolean;
    connect(url: string): boolean;
    send(text: string): boolean;
    close(): boolean;
  };
  readonly parameters: {
    snapshot(): Readonly<Record<string, number>>;
    get(id: string): number | undefined;
    /** Normalized parameter value from 0 to 1. */
    set(id: string, value: number): boolean;
    /** All-or-nothing partial patch by parameter ID. */
    setMany(values: Readonly<Record<string, number>>): boolean;
    reset(): boolean;
  };
  readonly task: {
    snapshot(): TaskSnapshot;
    /** One synchronous generator step per sample. Yield to enable cancellation. */
    define(id: string, run: (input: Json) => Generator<TaskStep, TaskOutput, void>): void;
    start(id: string, input?: Json): boolean;
    cancel(): boolean;
    saveArtifact(): boolean;
  };
  /** Up to 32 KiB of JSON per plugin ID. Survives disable and updates. */
  readonly store: {
    get(key: string): Json | undefined;
    set(key: string, value: Json): void;
    delete(key: string): void;
  };
  on<K extends keyof ControllerEvents>(
    event: K, handler: (value: ControllerEvents[K]) => void,
  ): Unsubscribe;
  /** Replaces the state exposed to this plugin's own panel. Limit 8 KiB. */
  publish(state: Fields): void;
}

