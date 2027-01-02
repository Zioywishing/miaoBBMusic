import { flushAll } from '@lim/signals-runtime';

type Deadlines = { arm: (id: number, delay: number) => void; cancel: (id: number) => void };
function deadlines() {
  return (globalThis as typeof globalThis & { __lim_deadline?: Deadlines }).__lim_deadline;
}
const callbacks = new Map<number, () => void>();
let sequence = 0;
export function armDeadline(delayMs: number, callback: () => void) {
  const id = ++sequence;
  const port = deadlines();
  if (port) {
    port.arm(id, Math.max(0, Math.ceil(delayMs)));
    callbacks.set(id, callback);
  }
  return {
    cancel() {
      if (callbacks.delete(id)) port?.cancel(id);
    },
  };
}
export function fireDeadline(id: number) {
  const callback = callbacks.get(id);
  if (!callback) return;
  callbacks.delete(id);
  callback();
  flushAll();
}
export function clearDeadlines() {
  for (const id of callbacks.keys()) deadlines()?.cancel(id);
  callbacks.clear();
}
