import { scroll, template } from '../../contracts/sections';

export { mountWatchLaterPage } from './view';

export function WatchLater() {
  return { ...scroll(), [template]: () => null };
}
