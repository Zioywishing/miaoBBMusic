import { scroll, template, type PageInput, type Plan } from '../../contracts/sections';

export {
  mountSearchPage,
  type MountedSearchPage,
  type SearchPageAddress,
  type SearchPageContext,
} from './view';
export { filterDisclosure as model } from './composables/filtersOpen';
export { keys as addressKeys } from './components/SearchFilters';

export function Search(_state: PageInput): Plan {
  return {
    ...scroll(),
    keyboard: true,
    [template]: () => null,
  };
}
