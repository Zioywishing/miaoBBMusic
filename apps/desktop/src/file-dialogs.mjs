import { basename } from 'node:path'

export const DEFAULT_MAX_TEXT_FILE_BYTES = 5 * 1024 * 1024
export const HARD_MAX_TEXT_FILE_BYTES = 5 * 1024 * 1024
export const HARD_MAX_BINARY_FILE_BYTES = 25 * 1024 * 1024

function normalizeFilters(rawFilters) {
  if (!Array.isArray(rawFilters)) return undefined
  const normalized = []
  for (const entry of rawFilters) {
    if (!entry || typeof entry !== 'object') continue
    const name = typeof entry.name === 'string' && entry.name.trim() ? entry.name.trim() : '文件'
    if (!Array.isArray(entry.extensions)) continue
    const extensions = entry.extensions
      .filter((ext) => typeof ext === 'string')
      .map((ext) => ext.trim().replace(/^\.+/, ''))
      .filter((ext) => /^[a-zA-Z0-9._-]+$/.test(ext))
    if (extensions.length > 0) {
      normalized.push({ name, extensions })
    }
  }
  return normalized.length > 0 ? normalized : undefined
}

function resolveMaxBytes(rawMaxBytes) {
  const numeric = Number(rawMaxBytes)
  if (!Number.isFinite(numeric) || numeric <= 0) {
    return DEFAULT_MAX_TEXT_FILE_BYTES
  }
  return Math.min(Math.floor(numeric), HARD_MAX_TEXT_FILE_BYTES)
}

export function createTextFileDialogHandlers({ dialog, fsPromises }) {
  return {
    async saveTextFile(payload = {}) {
      if (typeof payload?.content !== 'string') {
        const err = new Error('INVALID_PAYLOAD')
        err.code = 'INVALID_PAYLOAD'
        throw err
      }
      const suggestedName =
        typeof payload?.suggestedName === 'string' && payload.suggestedName.trim()
          ? payload.suggestedName.trim()
          : 'export.txt'
      const filters = normalizeFilters(payload?.filters)
      const options = {
        title: '导出文件',
        defaultPath: suggestedName,
      }
      if (filters) {
        options.filters = filters
      }
      const selected = await dialog.showSaveDialog(options)
      if (!selected || selected.canceled || !selected.filePath) {
        return { saved: false, canceled: true, supported: true }
      }
      await fsPromises.writeFile(selected.filePath, payload.content, 'utf8')
      return { saved: true, canceled: false, supported: true }
    },

    async saveBinaryFile(payload = {}) {
      if (typeof payload?.base64 !== 'string' || !payload.base64.trim()) {
        const err = new Error('INVALID_PAYLOAD')
        err.code = 'INVALID_PAYLOAD'
        throw err
      }
      let raw = payload.base64.trim()
      const commaIdx = raw.indexOf(',')
      if (raw.startsWith('data:') && commaIdx >= 0) {
        raw = raw.slice(commaIdx + 1).trim()
      }
      const clean = raw.replace(/\s+/g, '')
      if (!clean || !/^[A-Za-z0-9+/]+={0,2}$/.test(clean) || clean.length % 4 === 1) {
        const err = new Error('INVALID_PAYLOAD')
        err.code = 'INVALID_PAYLOAD'
        throw err
      }
      // Fast pre-check before allocating Buffer
      const estimatedBytes = Math.floor((clean.length * 3) / 4) - (clean.endsWith('==') ? 2 : clean.endsWith('=') ? 1 : 0)
      if (estimatedBytes > HARD_MAX_BINARY_FILE_BYTES) {
        const err = new Error('FILE_TOO_LARGE')
        err.code = 'FILE_TOO_LARGE'
        throw err
      }
      const buffer = Buffer.from(clean, 'base64')
      if (buffer.length === 0) {
        const err = new Error('INVALID_PAYLOAD')
        err.code = 'INVALID_PAYLOAD'
        throw err
      }
      if (buffer.length > HARD_MAX_BINARY_FILE_BYTES) {
        const err = new Error('FILE_TOO_LARGE')
        err.code = 'FILE_TOO_LARGE'
        throw err
      }
      const suggestedName =
        typeof payload?.suggestedName === 'string' && payload.suggestedName.trim()
          ? payload.suggestedName.trim()
          : 'screenshot.png'
      const filters = normalizeFilters(payload?.filters)
      const options = {
        title: '保存文件',
        defaultPath: suggestedName,
      }
      if (filters) {
        options.filters = filters
      }
      const selected = await dialog.showSaveDialog(options)
      if (!selected || selected.canceled || !selected.filePath) {
        return { saved: false, canceled: true, supported: true }
      }
      await fsPromises.writeFile(selected.filePath, buffer)
      return { saved: true, canceled: false, supported: true }
    },

    async openTextFile(payload = {}) {
      const limit = resolveMaxBytes(payload?.maxBytes)
      const filters = normalizeFilters(payload?.filters)
      const options = {
        title: '选择文件',
        properties: ['openFile'],
      }
      if (filters) {
        options.filters = filters
      }
      const selected = await dialog.showOpenDialog(options)
      const filePath = selected?.filePaths?.[0]
      if (!selected || selected.canceled || !filePath) {
        return { canceled: true, supported: true }
      }
      const info = await fsPromises.stat(filePath)
      if (info.size > limit) {
        const err = new Error('FILE_TOO_LARGE')
        err.code = 'FILE_TOO_LARGE'
        throw err
      }
      const content = await fsPromises.readFile(filePath, 'utf8')
      if (Buffer.byteLength(content, 'utf8') > limit) {
        const err = new Error('FILE_TOO_LARGE')
        err.code = 'FILE_TOO_LARGE'
        throw err
      }
      return {
        canceled: false,
        filename: basename(filePath),
        content,
        supported: true,
      }
    },
  }
}
