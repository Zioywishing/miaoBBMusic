export type MeRecentTarget =
  | {
      readonly kind: 'detail';
      readonly videoId: string;
      readonly partId?: string | number | undefined;
      readonly startMs: number;
    }
  | { readonly kind: 'live'; readonly roomId: number }
  | { readonly kind: 'articleNotice' }
  | { readonly kind: 'none' };

export interface MeRecentItem {
  readonly id: string;
  readonly title: string;
  readonly coverAsset: string;
  readonly positionMs: number;
  readonly durationMs: number;
  readonly target: MeRecentTarget;
}

export interface MeProjection {
  readonly name: string;
  readonly avatarAsset: string;
  readonly recent: readonly MeRecentItem[];
}

export interface MeStoreInput {
  readonly authenticated: boolean;
  readonly userId: string;
  readonly empty: boolean;
  readonly pending: boolean;
  readonly me?: MeProjection | null | undefined;
}
