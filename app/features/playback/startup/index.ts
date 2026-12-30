// Decimal strings carry host u64s through JSON without rounding. Only array
// indices and bounded quality codes use JS numbers.
type Part = { id: string; durationMs: string };
type Episode = { epId: string; lastEpId: string; lastTimeMs: string; lastFinished: boolean };
type History = { partId: string; positionMs: string; watchedAt: string };
type Account = {
  authenticated: boolean;
  syncCloudHistory: boolean | null;
  resumePlayback: boolean | null;
};

export type DetailInput = Account & {
  kind: 'detail';
  tab?: string;
  bvid: string;
  partId: string;
  partNumber: string;
  startMs: string | null;
  offline: boolean;
  pgc: Episode | null;
  durationMs: string;
  parts: Part[];
  local: History | null;
  nowMs: string;
};

export type PlaybackInput = Account & {
  kind: 'playback';
  live: boolean;
  unmetered: boolean;
  episode: string | null;
  hasStart: boolean;
  hasQuality: boolean;
  hasAudioQuality: boolean;
  hasLiveQuality: boolean;
  preferredVideoQualityWifi: string;
  preferredVideoQualityCellular: string;
  preferredVideoQuality: string;
  preferredAudioQuality: string;
  preferredLiveQuality: number;
};

const minPosition = 5_000n;
const tail = 10_000n;
const lead = 10_000n;
const freshFor = 60_000n;

function detail(input: DetailInput) {
  const { parts, local, pgc } = input;
  const first = parts[0];
  if (!first) throw new Error('这个视频暂无可播放的分 P');
  const find = (id: string) => parts.findIndex((part) => part.id === id);
  const localIndex = Math.max(0, find(local?.partId ?? ''));
  const position = BigInt(local?.positionMs ?? '0');
  const stamp = BigInt(local?.watchedAt ?? '0');
  const watched = stamp < 1_000_000_000_000n ? stamp * 1_000n : stamp;
  const fresh = watched > 0n && BigInt(input.nowMs) < watched + freshFor;
  function end(part: Part) {
    const duration = BigInt(part.durationMs === '0' ? input.durationMs : part.durationMs);
    return duration === 0n ? null : duration > tail ? duration - tail : 0n;
  }
  function valid(part: Part, ms: bigint) {
    const limit = end(part);
    return ms >= minPosition && (limit === null || ms < limit);
  }

  const explicit = input.partId === '0' ? -1 : find(input.partId);
  const number = BigInt(input.partNumber);
  const autoResume =
    input.resumePlayback === true && explicit < 0 && number === 0n && input.startMs === null;
  const synced = input.authenticated && input.syncCloudHistory !== false;
  const localPart = parts[localIndex] ?? first;
  const resumeLocal = autoResume && valid(localPart, position);
  let selected =
    explicit >= 0
      ? explicit
      : number > 0n && number <= BigInt(parts.length)
        ? Number(number - 1n)
        : 0;
  let ms = BigInt(input.startMs ?? '0');
  if (resumeLocal) {
    selected = localIndex;
    ms = position;
  }
  if (
    autoResume &&
    synced &&
    pgc &&
    !pgc.lastFinished &&
    pgc.lastEpId !== '0' &&
    pgc.lastEpId === pgc.epId
  ) {
    const remote = BigInt(pgc.lastTimeMs);
    if (
      valid(first, remote) &&
      (position <= minPosition || (!fresh && (localIndex !== 0 || remote > position + lead)))
    ) {
      selected = 0;
      ms = remote;
    }
  }
  const part = parts[selected] ?? first;
  const duration = BigInt(part.durationMs);
  if (duration > 0n && ms >= duration) ms = 0n;
  const videoId = pgc && pgc.epId !== '0' ? 'ep' + pgc.epId : input.bvid;
  const startMs = String(ms);
  const progressChecked = resumeLocal && position > minPosition && fresh;
  const readCloud =
    synced &&
    !pgc &&
    !input.offline &&
    input.partId === '0' &&
    number === 0n &&
    input.startMs === null &&
    !progressChecked;

  // A missing CID falls back to the first part without qualifying as a
  // cross-part lead. A recent *invalid* local seek still suppresses a remote
  // lead until the freshness window expires, but does not skip the request.
  const sameMin = position <= minPosition ? minPosition : position + lead + 1n;
  const cloud =
    readCloud && autoResume
      ? {
          videoId,
          partId: part.id,
          startMs,
          queryPartId: first.id,
          requireUnfinished: true,
          notBeforeMs: String(fresh && position > minPosition ? watched + freshFor : 0n),
          unknownMinMs: String(sameMin),
          parts: parts.map((p, i) => ({
            id: p.id,
            minMs: String(i === localIndex ? sameMin : minPosition),
            endMs: end(p)?.toString() ?? null,
          })),
        }
      : null;
  return {
    videoId,
    selected,
    startMs,
    autoResume,
    progressChecked,
    cloud,
    ...(input.tab === 'summary' && !input.offline ? { summary: true } : {}),
    panelCloud: readCloud && !autoResume,
  };
}

const video = new Map([
  ['highest', 120],
  ['2160p', 120],
  ['1080p60', 116],
  ['1080p+', 112],
  ['1080p', 80],
  ['720p', 64],
  ['480p', 32],
]);
const audio = new Map([
  ['flac', 30251],
  ['high', 30280],
  ['standard', 30232],
]);

function playback(input: PlaybackInput) {
  const vod = !input.live;
  const quality = input.unmetered
    ? (video.get(input.preferredVideoQualityWifi) ?? video.get(input.preferredVideoQuality) ?? 120)
    : (video.get(input.preferredVideoQualityCellular) ?? 64);
  return {
    epId: vod && input.episode !== '0' ? input.episode : null,
    quality: vod && !input.hasQuality ? quality : null,
    audioQuality:
      vod && !input.hasAudioQuality ? (audio.get(input.preferredAudioQuality) ?? null) : null,
    qn:
      !vod && !input.hasLiveQuality && input.preferredLiveQuality > 0
        ? input.preferredLiveQuality
        : null,
    restore: vod && !input.hasStart && input.resumePlayback === true,
    checkpoints: vod ? { minAutomaticMs: 1001, intervalMs: 15_000 } : null,
    reportOnline: vod && input.authenticated && input.syncCloudHistory !== false,
  };
}

export function startupEvent(input: DetailInput): ReturnType<typeof detail>;
export function startupEvent(input: PlaybackInput): ReturnType<typeof playback>;
export function startupEvent(input: DetailInput | PlaybackInput) {
  switch (input.kind) {
    case 'detail':
      return detail(input);
    case 'playback':
      return playback(input);
    default:
      throw new Error('无法识别的播放请求');
  }
}
