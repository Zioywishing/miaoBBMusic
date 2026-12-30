import { appearance, controlRows } from './controls';
import { resolvePreferences } from '../../stores/settings/resolve';
import { content, playback, shortcuts, sections as titles } from './definitions';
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

// Native command lookup and the visible controls consume the same options and
// absolute patches. The library keeps the account generation and file prompts.
export function preferences(
  sections: string[],
  settings: Fields,
  status: string,
  missing: string[],
) {
  const resolved = resolvePreferences(sections, settings, status, missing);
  type Entry = {
    title: string;
    hint: string;
    control: ReturnType<typeof controlRows>[number]['control'];
  };
  const controls: Record<string, Entry[]> = {};
  const rows = (keys: string[]) => controlRows(keys, settings, null, false, resolved);
  for (const section of sections) {
    switch (section) {
      case 'general':
      case 'appearance': {
        const plan = appearance(settings, resolved);
        controls[section] = [
          {
            title: titles.appearance,
            hint: '',
            control: {
              kind: 'select',
              label: titles.appearance,
              items: plan.themes.map(({ label, active, patch }) => ({ label, active, patch })),
            },
          },
          ...(section === 'appearance' ? plan.rows : []),
        ];
        break;
      }
      case 'content':
        controls.content = [...appearance(settings, resolved).rows, ...rows(Object.keys(content))];
        break;
      case 'playback':
        controls.playback = rows(Object.keys(playback));
        break;
      case 'backup':
      case 'storage':
        controls[section] = rows(['backup']);
        break;
    }
  }
  const keys =
    sections.includes('general') || sections.includes('shortcuts')
      ? shortcuts.flatMap(([, items]) => items.map(([key, action]) => key + '    ' + action))
      : [];
  return { ...resolved, controls, shortcuts: keys };
}

export function sectionEvent(e: PreferencesEvent) {
  return e.op === 'preferenceReads'
    ? preferenceReads(e.section, e.tab)
    : preferences(e.sections, e.settings, e.status, e.missing);
}
