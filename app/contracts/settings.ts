/**
 * Read-only projection contracts for the Settings domain
 * (preference values live solely in `Settings.projected`).
 *
 * Security & architecture invariants:
 * - Zero raw proxy URLs, filesystem paths, cookies, tokens, headers, or credentials.
 * - Zero Rust-formatted Chinese UI copy, unit/time formatting, or duplicated preference maps.
 * - All avatars pass through `MediaImageStore` as opaque `"m:N"` keys.
 * - All 64-bit entity IDs are serialized as strings.
 */

export interface SettingsBlockKeyword {
  readonly id: string;
  readonly pattern: string;
  readonly isRegex: boolean;
}

export interface SettingsBlockUp {
  readonly mid: string;
  readonly name: string;
}

export interface SettingsBlocklistProjection {
  readonly ready: boolean;
  readonly keywords: readonly SettingsBlockKeyword[];
  readonly ups: readonly SettingsBlockUp[];
}

export interface SettingsDiagnosticsPlugin {
  readonly name: string;
  readonly version: string;
  readonly enabled: boolean;
}

export interface SettingsDiagnosticsProjection {
  readonly ready: boolean;
  readonly checking: boolean;
  readonly hasSummary: boolean;
  readonly appName: string;
  readonly fallbackName: string;
  readonly appVersion: string;
  readonly platform: string;
  readonly arch: string;
  readonly buildVersion: string;
  readonly buildCommit: string;
  readonly buildChannel: string;
  readonly isAndroid: boolean;
  readonly plugins: readonly SettingsDiagnosticsPlugin[];
  readonly pluginCount: number;
  readonly counts: readonly [number, number, number, number, number, number];
  readonly storageBytes: number;
}

export interface SettingsProjection {
  readonly section: string;
  readonly signed: boolean;
  readonly name: string;
  readonly uid: string;
  readonly avatarAsset: string;
  readonly pending: boolean;
  readonly coarse: boolean;
  readonly forceDark: boolean;
  readonly mediaCacheBytes: number | null;
  readonly rulesCount: number | null;
  readonly diagnostics: SettingsDiagnosticsProjection | null;
  readonly blocklist: SettingsBlocklistProjection | null;
}
