import { resolvePreferences } from '../../stores/settings/resolve';
import { content, playback } from './definitions';
import { type Fields, text } from '../../utils/scalars';

export type PreferencesEvent =
  | { op: 'preferenceReads'; section: string | null; tab: string | null }
  | { op: 'preferences'; sections: string[]; settings: Fields; status: string; missing: string[] };

export function preferenceReads(section: string | null, tab: string | null) {
  const selected = text(section ?? tab);
  const sections = !selected
    ? ['general', 'content', 'blocklist', 'playback']
    : selected === 'about'
      ? ['diagnostics']
      : [selected];
  const queries: string[] = [];
  if (sections.includes('storage')) queries.push('usage', 'downloads');
  if (sections.includes('blocklist')) queries.push('blocklist');
  if (sections.includes('diagnostics')) queries.push('diagnostics');
  const fields = new Set<string>();
  if (sections.includes('general') || sections.includes('appearance')) {
    fields.add('themeMode');
    fields.add('followSystem');
  }
  if (sections.includes('appearance') || sections.includes('content')) fields.add('glassMode');
  if (sections.includes('content')) for (const key of Object.keys(content)) fields.add(key);
  if (sections.includes('playback')) {
    for (const key of [
      ...Object.keys(playback),
      'preferredVideoQuality',
      'autoNext',
      'subtitleEnabled',
    ])
      fields.add(key);
  }
  return { sections, queries, fields: [...fields] };
}

export { resolvePreferences as preferences };
export function sectionEvent(e: PreferencesEvent) {
  return e.op === 'preferenceReads'
    ? preferenceReads(e.section, e.tab)
    : resolvePreferences(e.sections, e.settings, e.status, e.missing);
}
