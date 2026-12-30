type Input =
  | {
      op: 'key';
      name: string;
      ch: string;
      command: boolean;
      alt: boolean;
      shift: boolean;
      editing: boolean;
      shortcuts: boolean;
    }
  | { op: 'rate'; speed: number; step: number }
  | { op: 'jump'; ms: string; tenth: number }
  | { op: 'refresh'; route: string; room: boolean; busy: boolean }
  | {
      op: 'boost';
      stage: boolean;
      live: boolean;
      paused: boolean;
      ended: boolean;
      error: boolean;
      audio: boolean;
      pip: boolean;
      editing: boolean;
      modal: boolean;
      pointer: boolean;
    };

const player: Record<string, string> = {
  k: 'player.toggle',
  m: 'player.volume',
  d: 'player.danmaku',
  c: 'player.subtitles',
  s: 'player.screenshot',
  a: 'queue.loopA',
  b: 'queue.loopB',
  x: 'queue.loopClear',
  n: 'player.next',
  p: 'player.prev',
};
const rates = [0.5, 0.6, 0.75, 0.8, 0.9, 1, 1.25, 1.5, 2];
const lists = [
  'home',
  'ranking',
  'following',
  'space',
  'favorites',
  'history',
  'later',
  'messages',
  'search',
  'downloads',
];
const named = [
  'Back',
  'Escape',
  'Enter',
  'Delete',
  'Left',
  'Right',
  'Up',
  'Down',
  'Home',
  'End',
  'PageUp',
  'PageDown',
  'Search',
  'Refresh',
  'Fullscreen',
];
function binding({
  ch,
  name,
  shift,
  command,
  alt,
  editing,
  shortcuts,
}: Extract<Input, { op: 'key' }>) {
  const letter = ch.toLowerCase();
  if (shortcuts && alt) {
    if (command || shift) return null;
    if (name === 'Left') return { Key: 'Back' };
    if (!editing && (name === 'Up' || name === 'Down'))
      return { MoveQueue: name === 'Up' ? -1 : 1 };
    return null;
  }
  if (command) {
    if (shortcuts && letter === 'k' && !shift) return 'Palette';
    if (shortcuts && letter === 'm' && shift && !editing) return 'Pip';
    if (letter === 'a' && editing) return { Key: 'SelectAll' };
    if (letter === 'f' || (letter === 'k' && editing)) return { Key: 'Search' };
    return letter === 'r' ? { Key: 'Refresh' } : null;
  }
  if (!editing && shortcuts) {
    if (Object.prototype.hasOwnProperty.call(player, letter)) return { Player: player[letter] };
    if (letter === 'j' || letter === 'l') return { Seek: letter === 'j' ? -10000 : 10000 };
    if (!shift && /^[0-9]$/.test(ch)) return { Jump: Number(ch) };
    if (ch === '[' || ch === '<') return { StepRate: -1 };
    if (ch === ']' || ch === '>') return { StepRate: 1 };
    if (letter === 'r' && !shift) return 'RefreshList';
    if (ch === '?') return 'Help';
  }
  if (name === 'Tab') return { Key: shift ? 'ShiftTab' : 'Tab' };
  if (name === 'Backspace') return { Key: editing ? 'Backspace' : 'Back' };
  if (name === 'Space' && !editing) return { Key: 'Space' };
  if (named.includes(name)) return { Key: name };
  if (!editing && ch === '/') return { Key: 'Search' };
  if (!editing && letter === 'f') return { Key: 'Fullscreen' };
  return null;
}
export function keyboardEvent(e: Input) {
  switch (e.op) {
    case 'key':
      return binding(e);
    case 'refresh':
      return !e.busy && (e.route === 'live' ? !e.room : lists.includes(e.route));
    case 'rate': {
      const i = rates.findIndex((r) => Math.abs(r - e.speed) < 0.01);
      return rates[Math.max(0, Math.min((i === -1 ? 5 : i) + e.step, rates.length - 1))];
    }
    case 'jump': {
      // Decimal long multiplication avoids losing milliseconds with u64 media clocks.
      let carry = 5,
        out = '';
      for (let i = e.ms.length - 1; i >= 0; i--) {
        const v = Number(e.ms[i]) * e.tenth + carry;
        carry = Math.floor(v / 10);
        out = String(v % 10) + out;
      }
      return (String(carry) + out.slice(0, -1)).replace(/^0+(?=\d)/, '');
    }
    case 'boost':
      return (
        e.stage &&
        !e.live &&
        !e.paused &&
        !e.ended &&
        !e.error &&
        !e.audio &&
        !e.pip &&
        !e.editing &&
        !e.modal &&
        !e.pointer
      );
  }
}
