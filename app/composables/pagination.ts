import { uint, maxU64 } from '../utils/scalars';

type WindowInfo = {
  kind: string;
  p: { page?: unknown };
  more: boolean;
  changed: boolean;
  cursor?: boolean;
};

// A cursor is held by the data source. Repeating its last value terminates
// the window even when the source still reports more data.
export function pagination({ kind, p, more, changed, cursor }: WindowInfo) {
  if (kind === 'history' || kind === 'cursor' || kind === 'messages')
    return more && changed ? 'cursor' : null;
  if (cursor ? !changed : !more) return null;
  const page = uint(p.page) || 1n;
  return page === maxU64 ? null : String(page + 1n);
}
