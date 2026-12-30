import { For } from '@lim/signals-runtime';
import {
  scroll,
  template,
  type WidgetTree,
  type PageInput,
  type Row,
  type Snapshot,
} from '../../contracts/sections';
import { preferenceRows, shortcuts } from './definitions';
import { appearance, controlRows, hub } from './controls';

function SettingsTree(tree: WidgetTree) {
  return For({
    each: tree.items,
    key: (item) => item.key,
    children: (_, item) => {
      const row = item().row;
      const card = tree.widget(item().key);
      if (row.kind !== 'settingControls') return card;
      return tree.group(
        card,
        For({
          each: () => {
            const row = item().row;
            return row.kind === 'settingControls' ? row.keys : [];
          },
          key: (key) => key,
          children: (_, key) => tree.outlet('preference.' + key()),
        }),
      );
    },
  });
}

export function Settings(p: PageInput, s: Snapshot) {
  const group = preferenceRows(p.params);
  const values = p.preferenceValues ?? p.settings ?? {};
  const settings = p.forceDark ? { ...values, themeMode: 'dark' } : values;
  const rows: Row[] = [{ kind: 'gap', height: p.w <= 600 ? 4 : 12 }];
  const source = s.account ?? { status: 'anonymous', rules: null, uid: '0', name: '', cache: null };
  switch (group.type) {
    case 'hub': {
      const { groups, ...account } = hub({ ...source, type: 'hub', loading: p.loading, settings });
      const identity = { kind: 'settingsAccount', account } as const;
      rows.push(identity);
      for (const items of groups) {
        const links = { kind: 'settingsLinks', items } as const;
        rows.push({ kind: 'gap', height: p.w >= 1280 ? 32 : 24 }, links);
      }
      break;
    }
    case 'controls': {
      const keys = group.keys;
      const card = {
        kind: 'settingControls',
        keys,
        controls: controlRows(keys, settings, source.cache, p.loading),
      } as const;
      rows.push(card);
      break;
    }
    case 'appearance': {
      const chooser = { kind: 'appearanceChooser', choices: appearance(settings) } as const;
      rows.push(chooser);
      break;
    }
    case 'shortcuts': {
      const help = { kind: 'keyboardHelp', shortcuts } as const;
      rows.push(help);
      break;
    }
    case 'diagnostics':
    case 'blocklist':
      rows.push({ kind: group.type });
      break;
  }
  rows.push({ kind: 'gap', height: 24 });
  return { ...scroll(...rows), [template]: SettingsTree };
}

export { settingsModel as model } from './blocklist';
