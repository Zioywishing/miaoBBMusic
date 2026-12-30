import { text, numberKey, type Params } from '../router/routes';
import type { Filter } from './filters';
export type Tab = 'video' | 'user' | 'ft' | 'bangumi' | 'live';
export function searchTab(params: Params | null): Tab {
  const tab = text(params?.tab).trim();
  if (tab === 'users') return 'user';
  return tab === 'user' || tab === 'ft' || tab === 'bangumi' || tab === 'live' ? tab : 'video';
}
export function searchIdentity(p: Params, keys: readonly Filter[]) {
  return [
    searchTab(p),
    ...keys.map((row) => (row.wire === 'uint' ? numberKey(p[row.key]) : text(p[row.key]))),
  ];
}
