/**
 * Read-only projection contracts for the Messages / Inbox domain.
 *
 * Security & architecture invariants:
 * - Zero raw proxy URLs, filesystem paths, cookies, tokens, headers, or credentials.
 * - All avatars and thumbnails pass through `MediaImageStore` as opaque `"m:N"` keys.
 * - All 64-bit entity IDs are serialized as strings.
 */

export type MessageChannelId = 'reply' | 'at' | 'like' | 'system';

export type MessageBodyAction = 'open' | 'unsupported' | 'none';

export interface MessageUnreadCounts {
  readonly reply: number;
  readonly at: number;
  readonly like: number;
  readonly system: number;
}

export interface MessageControlProjection {
  readonly controlIndex: number;
  readonly kind: 'like' | 'reply';
  readonly active: boolean;
}

export interface MessageItemProjection {
  readonly index: number;
  readonly id: string;
  readonly system: boolean;
  readonly title: string;
  readonly summary: string;
  readonly avatarAsset: string;
  readonly avatarFallback: string;
  readonly thumbAsset: string;
  readonly timeMs: number;
  readonly content: string;
  readonly quote: string;
  readonly canOpenActor: boolean;
  readonly bodyAction: MessageBodyAction;
  readonly canOpenCover: boolean;
  readonly controls: readonly MessageControlProjection[];
}

export interface MessagesProjection {
  readonly authenticated: boolean;
  readonly tab: MessageChannelId;
  readonly counts: MessageUnreadCounts;
  readonly loading: boolean;
  readonly pending: boolean;
  readonly appending: boolean;
  readonly hasMore: boolean;
  readonly coarse: boolean;
  readonly items: readonly MessageItemProjection[];
}
