import { bindControls } from '../../composables/useControls';
import type { Route } from '../../router/routes';
import { batch, computed, signal } from '@lim/signals-runtime';
import type { BlocklistIntent } from '../../contracts/controls';
export function createBlocklistForm() {
  const pattern = signal<string | null | undefined>(undefined);
  const regex = signal<boolean | undefined>(undefined);
  const error = signal<string | undefined>(undefined);
  const users = signal<boolean | undefined>(undefined);
  const keywords = signal<boolean | undefined>(undefined);
  const menu = signal<null | undefined>(undefined);
  function edit(e: BlocklistIntent) {
    batch(() => {
      switch (e.kind) {
        case 'pattern':
          pattern(e.text);
          error('');
          break;
        case 'regex':
          regex(e.value);
          error('');
          break;
        case 'keywordError':
          error(e.message);
          break;
        case 'allKeywords':
          keywords(e.value);
          break;
        case 'allUsers':
          users(e.value);
          break;
        case 'keywordSaved':
          pattern(null);
          error('');
          break;
        case 'settingsSaved':
          menu(null);
          break;
      }
    });
  }
  return {
    edit,
    view: computed(() => ({
      draftPattern: pattern(),
      draftIsRegex: regex(),
      keywordError: error(),
      showAllKeywords: keywords(),
      showAllUps: users(),
      qualityMenu: menu(),
    })),
  };
}
export function settingsModel({ params }: Route) {
  const model = createBlocklistForm();
  if ((params.section ?? params.tab) !== 'blocklist')
    return bindControls(['settingsSaved'], model.edit, model.view);
  return bindControls(
    [
      'pattern',
      'regex',
      'allKeywords',
      'allUsers',
      'keywordError',
      'keywordSaved',
      'settingsSaved',
    ],
    model.edit,
    model.view,
  );
}
