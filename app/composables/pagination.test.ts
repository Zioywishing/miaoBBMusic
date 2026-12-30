import { expect, test } from 'bun:test';
import { pagination } from './pagination';
test('pagination stops on stale cursor and preserves full-width page numbers', () => {
  const page = {
    p: { page: '9007199254740994' },
    kind: 'catalog',
    changed: true,
    more: false,
    cursor: true,
  };
  expect(pagination(page)).toBe('9007199254740995');
  expect(pagination({ ...page, changed: false, more: true })).toBeNull();
  expect(pagination({ ...page, cursor: false })).toBeNull();
  expect(pagination({ ...page, cursor: false, more: true, p: {} })).toBe('2');
  expect(pagination({ ...page, p: { page: '18446744073709551615' } })).toBeNull();
  expect(pagination({ ...page, kind: 'messages', more: true })).toBe('cursor');
  expect(pagination({ ...page, kind: 'messages', more: true, changed: false })).toBeNull();
});
