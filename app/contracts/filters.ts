type Choice = readonly [string, string];
export type Filter = {
  rail: `search.${string}`;
  wire?: 'uint';
  alias?: string;
  // UI-only choices can combine already supported request capabilities.
  request?: (token: string) => Readonly<
    Partial<{
      order: string;
      duration: number;
      tid: number;
      pubtimeRange: string;
      userType: number;
    }>
  >;
  key: string;
  label: string;
  options: readonly [Choice, ...Choice[]];
  selectedOnly?: string;
};

// Each declaration belongs to this build. The native adapter never retains
// a VM-supplied string as a lane identifier.
export function validate(rows: readonly Filter[]) {
  const ids = new Set<string>();
  const kinds = new Map<string, string>();
  for (const row of rows) {
    if (
      !/^search\.[a-zA-Z][a-zA-Z0-9_]{0,39}$/.test(row.rail) ||
      ids.has(row.rail) ||
      ids.size >= 24
    )
      throw Error('invalid or duplicate search rail');
    ids.add(row.rail);
    if (
      !/^[a-zA-Z][a-zA-Z0-9]{0,39}$/.test(row.key) ||
      (row.alias && !/^[a-z][a-z0-9_]{0,39}$/.test(row.alias))
    )
      throw Error('invalid search field');
    const kind = row.wire ?? 'token';
    if (kinds.has(row.key) && kinds.get(row.key) !== kind) throw Error('conflicting scalar type');
    kinds.set(row.key, kind);
    if (
      !row.options.length ||
      row.options.length > 64 ||
      row.options.some(([id]) => !/^[A-Za-z0-9_]{1,40}$/.test(id))
    )
      throw Error('invalid filter option');
  }
}
