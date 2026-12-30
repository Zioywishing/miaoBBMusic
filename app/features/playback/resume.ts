type Clock = { index: number; ms: string; duration: string };
export type Prompt = {
  dismissed: boolean;
  explicitTime: boolean;
  explicitPart: boolean;
  automatic: boolean;
  show: boolean;
  signed: boolean;
  sync: boolean;
  now: string;
  watched: string;
  local: Clock;
  cloud: Clock & { finished: boolean };
  episode?: { ms: string; duration: string; same: boolean; finished: boolean };
};
function valid(clock: Clock) {
  const position = BigInt(clock.ms),
    duration = BigInt(clock.duration);
  return position >= 5000n && (duration === 0n || position + 10000n < duration);
}
// The manual prompt intentionally treats the first five seconds and a fresh
// local history differently from an automatic startup seek.
export function resumePrompt(event: Prompt) {
  const { dismissed, explicitTime, explicitPart, automatic, show, local, cloud, episode } = event;
  if (dismissed || explicitTime || explicitPart || (automatic && !show)) return null;
  if (event.signed && event.sync) {
    const remote = episode
      ? { ...episode, index: 0, finished: episode.finished || !episode.same }
      : cloud;
    const watched = BigInt(event.watched);
    const fresh =
      BigInt(event.now) < (watched > 1000000000000n ? watched : watched * 1000n) + 60000n;
    const ahead =
      (remote.index >= 0 && remote.index !== local.index) ||
      BigInt(remote.ms) > BigInt(local.ms) + 10000n;
    if (!remote.finished && valid(remote) && (BigInt(local.ms) <= 5000n || (!fresh && ahead))) {
      return [Math.max(0, remote.index), remote.ms] as const;
    }
  }
  return valid(local) ? ([local.index, local.ms] as const) : null;
}
