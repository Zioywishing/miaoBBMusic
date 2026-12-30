import { counts, type Capabilities, type Counts, type ReadTask } from '../services/reads';

export type InboxEvent =
  | { type: 'reset' }
  | { type: 'poll' }
  | {
      type: 'loaded';
      page: number;
      epoch: number;
      owner: boolean;
      firstSystem: boolean;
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
  private pending = false;
  private values: Counts | null = null;
  private watch: number | null = null;
  private poll: ReadTask<Counts> | undefined;
  constructor(
    private readonly api: Capabilities,
    private readonly publish: (v: InboxView, error?: string) => void,
  ) {}
  private emit(error?: string) {
    this.publish(
      { epoch: this.epoch, counts: this.values, pending: this.pending, watch: this.watch },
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
        this.pending = false;
        this.epoch++;
      }
      if (values) this.values = values;
      this.emit(!values && receipt ? '未能同步未读数量' : undefined);
    };
    void request.result.then(
      (v) => finish(v),
      () => finish(null),
    );
  }
  input(event: InboxEvent) {
    switch (event.type) {
      case 'reset':
        this.poll?.cancel();
        this.poll = undefined;
        this.epoch++;
        this.pending = false;
        this.values = null;
        this.watch = null;
        this.emit();
        return;
      case 'poll':
        if (!this.pending) this.read(false);
        return;
      case 'loaded':
        if (!event.owner) return;
        if (!this.pending && event.epoch === this.epoch && counts(event.unread)) {
          this.poll?.cancel();
          this.poll = undefined;
          this.epoch++;
          this.values = event.unread;
        }
        this.watch =
          event.firstSystem && !this.pending && this.values?.system !== 0 ? event.page : null;
        this.emit();
        return;
      case 'visible': {
        if (event.page !== this.watch) return;
        this.watch = null;
        if (!event.owner || this.values?.system === 0) {
          this.emit();
          return;
        }
        if (!validCursor(event.cursor)) {
          this.emit(this.values?.system ? '系统通知未完整加载' : undefined);
          return;
        }
        if (!event.hasItems) {
          this.emit();
          return;
        }
        const epoch = ++this.epoch;
        this.poll?.cancel();
        this.poll = undefined;
        this.pending = true;
        this.emit();
        void this.api.readSystem(event.cursor, event.user).then(
          () => {
            if (this.epoch === epoch) this.read(true);
          },
          () => {
            if (this.epoch !== epoch) return;
            this.pending = false;
            this.epoch++;
            this.emit('系统通知已读同步失败');
          },
        );
      }
    }
  }
}
