import { signal, computed, batch } from '@lim/signals-runtime';
import { counts, type Capabilities, type Counts, type ReadTask } from '../services/reads';

export const channels = [
  { id: 'reply', label: '回复我的', empty: '暂无回复消息' },
  { id: 'at', label: '@我的', empty: '暂无 @ 我的消息' },
  { id: 'like', label: '收到的赞', empty: '暂无收到的赞' },
  { id: 'system', label: '系统通知', empty: '暂无系统通知' },
] as const;
export function channel(value: unknown) {
  return channels.find((c) => c.id === value) ?? channels[0];
}
export function mailbox(value: unknown) {
  return {
    active: channel(value).id,
    tabs: channels.map(({ id, label }) => ({ id, label: id === 'at' ? '@ 我的' : label })),
  };
}

export type InboxEvent =
  | { type: 'reset' }
  | { type: 'poll' }
  | {
      type: 'loaded';
      page: number;
      epoch: number;
      owner: boolean;
      channel: string | null;
      continued: boolean;
      cached: boolean;
      unread: unknown;
    }
  | {
      type: 'visible';
      page: number;
      owner: boolean;
      cursor: unknown;
      user: string;
      hasItems: boolean;
    };
export type InboxView = {
  epoch: number;
  counts: Counts | null;
  pending: boolean;
  watch: number | null;
};

function validCursor(value: unknown): value is string {
  if (typeof value !== 'string' || !/^\d+$/.test(value)) return false;
  const id = value.replace(/^0+/, '');
  return id.length > 0 && (id.length < 20 || (id.length === 20 && id <= '18446744073709551615'));
}

// Account, read receipt and query epochs are deliberately independent. A poll
// started while the page was loading cannot overwrite a newer first page.
export class Inbox {
  private epoch = 0;
  private readonly receiving = signal(false);
  private readonly unread = signal<Counts | null>(null);
  readonly counts = computed<Readonly<Counts> | null>(() => this.unread());
  private watch: number | null = null;
  private poll: ReadTask<Counts> | undefined;
  constructor(
    private readonly api: Capabilities,
    private readonly publish: (v: InboxView, error?: string) => void,
  ) {}
  private emit(error?: string) {
    this.publish(
      { epoch: this.epoch, counts: this.unread(), pending: this.receiving(), watch: this.watch },
      error,
    );
  }
  private read(receipt: boolean) {
    const epoch = this.epoch;
    this.poll?.cancel();
    const request = this.api.unread();
    this.poll = request;
    const finish = (values: Counts | null) => {
      if (this.poll !== request || this.epoch !== epoch) return;
      this.poll = undefined;
      if (receipt) {
        this.receiving(false);
        this.epoch++;
      }
      if (values) this.unread(values);
      this.emit(!values && receipt ? '未能同步未读数量' : undefined);
    };
    void request.result.then(
      (v) => finish(v),
      () => finish(null),
    );
  }
  input(event: InboxEvent) {
    batch(() => this.apply(event));
  }
  private apply(event: InboxEvent) {
    switch (event.type) {
      case 'reset':
        this.poll?.cancel();
        this.poll = undefined;
        this.epoch++;
        this.receiving(false);
        this.unread(null);
        this.watch = null;
        this.emit();
        return;
      case 'poll':
        if (!this.receiving()) this.read(false);
        return;
      case 'loaded':
        if (!event.owner) return;
        if (
          !event.cached &&
          !this.receiving() &&
          event.epoch === this.epoch &&
          counts(event.unread)
        ) {
          this.poll?.cancel();
          this.poll = undefined;
          this.epoch++;
          this.unread(event.unread);
        }
        this.watch =
          channel(event.channel).id === 'system' &&
          !event.continued &&
          (!event.cached || this.unread() !== null) &&
          !this.receiving() &&
          this.unread()?.system !== 0
            ? event.page
            : null;
        this.emit();
        return;
      case 'visible': {
        if (event.page !== this.watch) return;
        this.watch = null;
        if (!event.owner || this.unread()?.system === 0) {
          this.emit();
          return;
        }
        if (!validCursor(event.cursor)) {
          this.emit(this.unread()?.system ? '系统通知未完整加载' : undefined);
          return;
        }
        if (!event.hasItems) {
          this.emit();
          return;
        }
        const epoch = ++this.epoch;
        this.poll?.cancel();
        this.poll = undefined;
        this.receiving(true);
        this.emit();
        void this.api.readSystem(event.cursor, event.user).then(
          () => {
            if (this.epoch === epoch) this.read(true);
          },
          () => {
            if (this.epoch !== epoch) return;
            this.receiving(false);
            this.epoch++;
            this.emit('系统通知已读同步失败');
          },
        );
      }
    }
  }
}
