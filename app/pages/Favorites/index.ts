import { scroll, template } from '../../contracts/sections';
import { folderFilter } from './model';

export { mountFavoritesPage } from './view';

export function Favorites() {
  return { ...scroll(), [template]: () => null };
}

export function model({ params }: import('../../router/routes').Route) {
  return !params.pick && (!params.tab || params.tab === 'local') ? folderFilter() : undefined;
}
