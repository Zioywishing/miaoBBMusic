import { type Fields, text } from '../../utils/scalars';
import { content, playbackSwitches } from './keys';

export function switchValue(value: unknown, legacy: unknown, fallback: boolean) {
  return typeof value === 'boolean' ? value : typeof legacy === 'boolean' ? legacy : fallback;
}

const enabledByDefault = new Set([
  'showSearchHistory',
  'showComments',
  'showRelated',
  'enableMiniPlayer',
  'enablePlayerGestures',
  'autoRotateFullscreen',
  'resumePlayback',
  'syncCloudHistory',
]);

function video(value: unknown, fallback: string) {
  const pref = text(value);
  if (!pref || pref === 'auto') return fallback;
  return pref === '2160p' ? 'highest' : pref;
}

export function resolvePreferences(
  sections: string[],
  settings: Fields,
  status: string,
  missing: string[],
) {
  const values: Record<string, string | boolean> = {};
  const disabled: string[] = [];
  const fields: string[] = [];
  if (sections.includes('general') || sections.includes('appearance'))
    values.themeMode =
      text(settings.themeMode) || (settings.followSystem === true ? 'system' : 'light');
  if (sections.includes('appearance') || sections.includes('content'))
    values.glassMode = text(settings.glassMode) || 'auto';
  if (sections.includes('content')) fields.push(...Object.keys(content));
  if (sections.includes('playback')) {
    fields.push(...Object.keys(playbackSwitches));
    values.preferredVideoQualityWifi = video(
      settings.preferredVideoQualityWifi,
      video(settings.preferredVideoQuality, 'highest'),
    );
    values.preferredVideoQualityCellular = video(settings.preferredVideoQualityCellular, '720p');
    values.preferredAudioQuality = text(settings.preferredAudioQuality) || 'auto';
  }
  const legacy: Fields = {
    autoPlayNext: settings.autoNext,
    showSubtitles: settings.subtitleEnabled,
    showSearchHistory: settings.showSearchDiscovery === false ? false : undefined,
  };
  for (const key of fields) {
    values[key] = switchValue(settings[key], legacy[key], enabledByDefault.has(key));
  }
  if (values.showComments === false) disabled.push('showCommentBadges');
  if (values.enablePlayQueue === false) {
    disabled.push('restoreQueueOnLaunch');
    values.restoreQueueOnLaunch = false;
  }
  return { sections, values, disabled, signed: status === 'authenticated', retry: missing };
}
