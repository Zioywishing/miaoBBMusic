// Decimal strings are lossless on a round trip through either JS engine.
// No comment body, user name or native request is part of the journal.
type Row = {
  key: string;
  liked: boolean | null;
  count: string | null;
  hasLiked: boolean;
  hasCount: boolean;
  counter: boolean;
  button: boolean;
};
export type Reaction = {
  op: 'reaction';
  phase: 'begin' | 'rollback' | 'confirmed';
  field: 'dynamic' | 'comment';
  id: number;
  entity: string;
  value: boolean;
  rows: Row[];
};
type Entry = { before: Row; applied: Row };
const max = (1n << 64n) - 1n;

function countAfter(n: string | null, like: boolean) {
  const raw = BigInt(n ?? 0) + (like ? 1n : -1n);
  return String(raw < 0n ? 0n : raw > max ? max : raw);
}

export class ReactionJournal {
  private readonly changes = new Map<string, Entry>();

  project(event: Reaction) {
    if (event.rows.length > 64) throw new Error('reaction projection overflow');
    return event.rows.map((row) => {
      const key = event.field + '/' + event.entity + '/' + row.key;
      const entry = this.changes.get(key);
      let result: Row | null = null;
      if (event.phase === 'rollback') {
        if (entry && row.liked === entry.applied.liked) {
          result = { ...entry.before };
          // A fresh count supplied by the server supersedes our local count.
          if (row.count !== entry.applied.count || row.hasCount !== entry.applied.hasCount) {
            result.count = row.count;
            result.hasCount = row.hasCount;
          }
        }
      } else if (row.liked !== event.value) {
        result = { ...row, liked: event.value, hasLiked: true };
        if (row.counter) {
          result.count = countAfter(row.count, event.value);
          result.hasCount = true;
        }
        if (event.phase === 'begin' && !entry) {
          this.changes.set(key, { before: row, applied: result });
        }
      }
      if (result && row.button) {
        const label = result.liked ? '已赞' : '点赞';
        return { ...result, label: result.count === null ? label : label + ' ' + result.count };
      }
      return result;
    });
  }
}
