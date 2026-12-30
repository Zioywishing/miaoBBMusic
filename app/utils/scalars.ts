export type Fields = Readonly<Record<string, unknown>>;
export const text = (v: unknown) => (typeof v === 'string' ? v.trim() : '');
export const maxU64 = 18446744073709551615n;
export function uint(v: unknown) {
  const s = text(v);
  if (!/^\+?\d+$/.test(s)) return 0n;
  const n = BigInt(s);
  return n <= maxU64 ? n : 0n;
}
