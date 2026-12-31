/**
 * Read-only projection contracts for the Account / Login domain.
 *
 * Security & architecture invariants:
 * - Zero raw proxy URLs, filesystem paths, cookies, tokens, headers, or credentials.
 * - All avatars and QR images pass through `MediaImageStore` as opaque `"m:N"` keys.
 * - All 64-bit entity IDs are serialized as strings.
 */

export interface LoginUserProjection {
  readonly name: string;
  readonly uid: string;
  readonly mid: string;
  readonly avatarAsset: string;
}

export interface LoginProjection {
  readonly status: string;
  readonly sessionExpired: boolean;
  readonly pending: boolean;
  readonly loading: boolean;
  readonly authenticated: boolean;
  readonly hasQr: boolean;
  readonly qrAsset: string;
  readonly error: string;
  readonly user: LoginUserProjection;
}
