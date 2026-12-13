export type LibraryImportMode = 'merge' | 'subfolder'

export interface LibraryExportStats {
  folders: number
  videos: number
  bookmarks: number
  audioScenes?: number
}

export interface LibraryExportJsonResult {
  filename: string
  mimeType: string
  content: string
  stats: LibraryExportStats
}

export interface LibraryExportM3u8Result {
  filename: string
  mimeType: string
  content: string
  count: number
}

export interface LibraryImportJsonResult {
  importedFolders: number
  importedVideos: number
  importedBookmarks: number
  importedAudioScenes?: number
  skippedDuplicates: number
  revision: string
}

export interface SystemFileFilter {
  name: string
  extensions: string[]
}

export interface SystemSaveTextFileInput {
  suggestedName: string
  content: string
  filters?: SystemFileFilter[]
}

export interface SystemSaveTextFileResult {
  saved: boolean
  canceled?: boolean
  supported?: boolean
}

export interface SystemOpenTextFileInput {
  filters?: SystemFileFilter[]
  maxBytes?: number
}

export interface SystemOpenTextFileResult {
  canceled: boolean
  filename?: string
  content?: string
  supported?: boolean
}
