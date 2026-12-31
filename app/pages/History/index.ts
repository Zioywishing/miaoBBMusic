import { scroll, template } from '../../contracts/sections';

export { mountHistoryPage } from './view';

export function History() {
  return { ...scroll(), [template]: () => null };
}
