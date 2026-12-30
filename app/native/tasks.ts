// Private to the application VM. Each operation has a dedicated host binding.
export interface Port {
  suggest(id: number, term: string): boolean;
  unread(id: number): boolean;
  readSystem(id: number, cursor: string, userId: string): boolean;
  cancel(id: number): boolean;
}

export type HostFailure = {
  code: string;
  category: string;
  message: string;
  retryable: boolean;
};
export type Completion = { id: number } & ({ Ok: unknown } | { Err: HostFailure });
export type Counts = { reply: number; at: number; like: number; system: number; total: number };
export type ReadTask<T> = { result: Promise<T>; cancel(): void };
const cancelled: HostFailure = {
  code: 'cancelled',
  category: 'cancelled',
  retryable: false,
  message: '已取消',
};
const invalid: HostFailure = {
  code: 'shape',
  category: 'invalid',
  retryable: false,
  message: '响应数据无效',
};

function object(v: unknown): v is Record<string, unknown> {
  return v !== null && typeof v === 'object' && !Array.isArray(v);
}
export function counts(v: unknown): v is Counts {
  return (
    object(v) &&
    ['reply', 'at', 'like', 'system', 'total'].every((k) => {
      const n = v[k];
      return typeof n === 'number' && Number.isSafeInteger(n) && n >= 0;
    })
  );
}

type Resolver = { finish: (response: Completion) => void; read: boolean };
export class Capabilities {
  private serial = 0;
  private readonly pending = new Map<number, Resolver>();
  private stopped = false;
  constructor(private readonly port: Port) {}

  get active() {
    return this.pending.size;
  }
  private start<T>(
    send: (id: number) => boolean,
    parse: (v: unknown) => T,
    read = true,
  ): ReadTask<T> {
    const id = ++this.serial;
    const result = new Promise<T>((resolve, reject) => {
      if (this.stopped || this.pending.size >= 32 || id > 0xffff_ffff || !send(id)) {
        reject({
          code: 'busy',
          category: 'busy',
          retryable: read,
          message: '请稍后重试',
        } satisfies HostFailure);
        return;
      }
      this.pending.set(id, {
        read,
        finish: (response) => {
          if ('Err' in response) {
            reject(response.Err);
            return;
          }
          try {
            resolve(parse(response.Ok));
          } catch {
            reject(invalid);
          }
        },
      });
    });
    return {
      result,
      cancel: () => {
        if (!read || !this.pending.has(id)) return;
        this.complete({ id, Err: cancelled });
        if (!this.port.cancel(id)) throw new Error('native cancellation queue full');
      },
    };
  }
  suggest(term: string) {
    return this.start(
      (id) => this.port.suggest(id, term),
      (value) => {
        if (
          !object(value) ||
          value.term !== term ||
          !Array.isArray(value.items) ||
          !value.items.every((v: unknown) => typeof v === 'string')
        )
          throw new Error('suggestion');
        return value.items as string[];
      },
    );
  }
  unread() {
    return this.start(
      (id) => this.port.unread(id),
      (value) => {
        if (!counts(value)) throw new Error('counts');
        return value;
      },
    );
  }
  readSystem(cursor: string, userId: string) {
    return this.start(
      (id) => this.port.readSystem(id, cursor, userId),
      (value) => {
        if (!object(value)) throw new Error('receipt');
      },
      false,
    ).result;
  }
  complete(response: Completion) {
    const task = this.pending.get(response.id);
    if (!task) return;
    this.pending.delete(response.id);
    task.finish(response);
  }
  dispose() {
    this.stopped = true;
    for (const [id, task] of this.pending) {
      if (task.read) this.port.cancel(id);
      this.complete({ id, Err: cancelled });
    }
  }
}

export function takePort() {
  const scope = globalThis as typeof globalThis & { __miaobili?: Port };
  const port = scope.__miaobili;
  if (!port) throw new Error('missing MiaoBili native capabilities');
  delete scope.__miaobili;
  return new Capabilities(Object.freeze(port));
}
