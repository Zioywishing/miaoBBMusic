export interface PluginPort { id: string; kind: 'audio' | 'video' | 'metadata'; dependencies?: number[] | null; latencyUs?: number | null }
export interface PluginManifest {
  manifestVersion: number
  id: string
  version: string
  name: string
  description: string
  sdk: string
  author?: string | null
  capabilities?: string[]
  data?: { version: number; minReadable: number; maxReadable: number } | null
  backgroundTasks?: { kind: string; triggers: string[] }[]
  entry: string
  nodes: { id: string; name: string; interface: string; abi: number; internal?: boolean; blockFrames?: number; latencyUs?: number; historyUs?: number; ports?: { inputs: PluginPort[]; outputs: PluginPort[] } | null }[]
  tasks?: { id: string; name: string; abi: number }[]
  ui?: string | null
  files: Record<string, string>
}
export interface PluginSubscription {
  owner: string
  repository: string
  includePrerelease: boolean
  pinnedVersion?: string | null
}
export interface InstalledPlugin {
  manifest: PluginManifest
  enabled: boolean
  installedVersions: string[]
  pendingVersion?: string | null
  source?: PluginSubscription | null
}
export interface PluginMethodMap {
  'plugins.assets': { request: { id: string }; response: { manifest: PluginManifest; assets: Record<string, string> } }
  'plugins.requireEnabled': { request: { id: string }; response: { enabled: boolean } }
  'plugins.call': { request: { id: string; method: string; payload: Record<string, unknown> }; response: unknown }
  'plugins.addRepository': { request: { source: PluginSubscription }; response: InstalledPlugin }
  'plugins.checkUpdate': { request: { id: string; force?: boolean }; response: { update: { version: string; name: string; url: string; size: number } | null } }
  'plugins.downloadUpdate': { request: { id: string }; response: InstalledPlugin }
  'plugins.list': { request: Record<string, never>; response: { items: InstalledPlugin[] } }
  'plugins.pickImport': { request: Record<string, never>; response: { path: string | null } }
  'plugins.import': { request: { path: string }; response: InstalledPlugin }
  'plugins.setEnabled': { request: { id: string; enabled: boolean }; response: InstalledPlugin }
  'plugins.activatePending': { request: { id: string }; response: InstalledPlugin }
  'plugins.subscribe': { request: { id: string; source: PluginSubscription }; response: InstalledPlugin }
  'plugins.panel': { request: { id: string }; response: { html: string | null } }
  'plugins.uninstall': { request: { id: string; deleteData: boolean }; response: { removed: boolean } }
  'accounts.getCredentials': { request: Record<string, never>; response: { provider: string; session: string | null } }
}
