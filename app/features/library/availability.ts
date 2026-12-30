// These are the small facts used by a card and by bulk playback. A cloud
// favorite must be a BV resource. A later entry may still have a playable
// non-BV id, except when the upstream service returned a tombstone title.
export interface ResourceFacts {
  invalid: boolean;
  hasBvid: boolean;
  hasVideo: boolean;
  shortTitle: string | null;
}
export function unavailable(source: 'cloud' | 'later', facts: ResourceFacts) {
  const removed = facts.shortTitle === '已失效视频';
  if (facts.invalid) return true;
  if (source === 'cloud') return !facts.hasBvid || removed;
  return !facts.hasVideo || (!facts.hasBvid && removed);
}

export function resourceControls(writable: boolean, item: ResourceFacts & { aid: boolean }) {
  const open = !unavailable('cloud', item);
  const remove = writable && item.aid;
  return { open, organize: open && remove, remove };
}
