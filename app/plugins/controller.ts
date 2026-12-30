// The native bridge has already authenticated the instance, gesture, epoch
// and declared capabilities. No script text, files, URLs or cue text cross here.
export type Receipt = 'accepted' | 'stale' | 'invalid' | 'busy' | 'unavailable';
type Intent =
  | 'toggle'
  | 'seek'
  | 'speed'
  | 'volume'
  | 'quality'
  | 'audioQuality'
  | 'previous'
  | 'next'
  | 'select'
  | 'overlay'
  | 'socket'
  | 'network'
  | 'document'
  | 'parameter'
  | 'task';
type Result = { status: Receipt; intent?: Intent };
type Selection = { revision: string; index: number; videoId: string; partId: string };
export type Command = {
  type: 'command';
  command: string;
  running?: boolean;
  gesture?: boolean;
  value?: number;
  player?: {
    active: boolean;
    dormant?: boolean;
    paused?: boolean;
    ended?: boolean;
    failed?: boolean;
    live?: boolean;
    offline?: boolean;
    loading?: boolean;
    current?: number;
    options?: number[];
    available?: boolean;
    selection?: Selection;
    row?: Selection | null;
  };
};

function accept(intent?: Intent): Result {
  return intent ? { status: 'accepted', intent } : { status: 'accepted' };
}
const unavailable: Result = { status: 'unavailable' };
const invalid: Result = { status: 'invalid' };

export function command(e: Command): Result {
  const { command: key, value: v, player: p } = e;
  switch (key) {
    case 'connect':
    case 'get':
      return accept('network');
    case 'send':
    case 'close':
      return accept('socket');
    case 'open':
    case 'save':
      return e.gesture ? accept('document') : invalid;
    case 'set':
    case 'setMany':
    case 'resetParameters':
      return accept('parameter');
    case 'run':
      return e.running ? { status: 'busy' } : accept('task');
    case 'cancel':
      return e.running ? accept('task') : unavailable;
  }
  if (!p) return unavailable;
  switch (key) {
    case 'play':
      if (!p.active && !p.dormant) return unavailable;
      return !p.active || p.paused || p.ended || p.failed ? accept('toggle') : accept();
    case 'previous':
    case 'next':
      return p.available ? accept(key) : unavailable;
    case 'select': {
      const { selection, row } = p;
      if (
        !selection ||
        !Number.isSafeInteger(selection.index) ||
        selection.index < 0 ||
        typeof selection.revision !== 'string' ||
        !/^(0|[1-9][0-9]*)$/.test(selection.revision) ||
        typeof selection.videoId !== 'string' ||
        !selection.videoId ||
        typeof selection.partId !== 'string'
      )
        return invalid;
      return row &&
        row.revision === selection.revision &&
        row.index === selection.index &&
        row.videoId === selection.videoId &&
        row.partId === selection.partId
        ? accept('select')
        : { status: 'stale' };
    }
  }
  if (!p.active) return unavailable;
  switch (key) {
    case 'pause':
      return p.paused || p.ended || p.failed ? accept() : accept('toggle');
    case 'overlay':
      return accept('overlay');
    case 'seek':
      if (p.live || p.failed) return unavailable;
      return v !== undefined && Number.isSafeInteger(v) && v >= 0 ? accept(key) : invalid;
    case 'speed':
      if (p.live) return unavailable;
      return v !== undefined && v >= 0.25 && v <= 4 ? accept(key) : invalid;
    case 'volume':
      return v !== undefined && v >= 0 && v <= 1 ? accept(key) : invalid;
    case 'quality':
    case 'audioQuality':
      if (p.offline || p.loading || (key === 'audioQuality' && p.live)) return unavailable;
      if (v === undefined || !Number.isInteger(v) || v < 0 || v > 0xffffffff) return invalid;
      if (!p.options?.includes(v)) return unavailable;
      return v === p.current ? accept() : accept(key);
    default:
      return unavailable;
  }
}
