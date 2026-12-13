import type { NativeServices } from '@/services/NativeServices'
import { AppError } from '@/types/app'
import type { SystemFileFilter } from '@/types/library'

export const MAX_TEXT_FILE_BYTES = 5 * 1024 * 1024

export interface SaveTextFileOptions {
  suggestedName: string
  content: string
  mimeType: string
  filters?: SystemFileFilter[]
}

export interface OpenTextFileOptions {
  accept?: string
  filters?: SystemFileFilter[]
  maxBytes?: number
  tooLargeCode?: string
  tooLargeMessage?: string
}

export async function saveTextFile(
  services: NativeServices,
  options: SaveTextFileOptions,
): Promise<{ saved: boolean; canceled?: boolean }> {
  const nativeResult = await services.system.saveTextFile({
    suggestedName: options.suggestedName,
    content: options.content,
    filters: options.filters,
  })
  if (nativeResult.supported !== false) {
    return {
      saved: nativeResult.saved,
      canceled: nativeResult.canceled,
    }
  }

  if (typeof document === 'undefined' || typeof Blob === 'undefined' || typeof URL === 'undefined') {
    throw new AppError('FILE_SAVE_UNSUPPORTED', false, '当前环境不支持文件导出')
  }

  const blob = new Blob([options.content], { type: options.mimeType || 'text/plain;charset=utf-8' })
  const url = URL.createObjectURL(blob)
  try {
    const anchor = document.createElement('a')
    anchor.href = url
    anchor.download = options.suggestedName
    anchor.style.display = 'none'
    document.body.appendChild(anchor)
    anchor.click()
    anchor.remove()
    return { saved: true }
  } finally {
    setTimeout(() => {
      URL.revokeObjectURL(url)
    }, 1_000)
  }
}

export async function openTextFile(
  services: NativeServices,
  options: OpenTextFileOptions = {},
): Promise<{ canceled: boolean; filename?: string; content?: string }> {
  const maxBytes = options.maxBytes ?? MAX_TEXT_FILE_BYTES
  const tooLargeCode = options.tooLargeCode ?? 'BACKUP_TOO_LARGE'
  const tooLargeMessage = options.tooLargeMessage ?? '备份文件不能超过 5 MB'
  let nativeResult
  try {
    nativeResult = await services.system.openTextFile({
      filters: options.filters,
      maxBytes,
    })
  } catch (error) {
    if (
      error instanceof AppError &&
      (error.code === 'BACKUP_TOO_LARGE' || error.code === 'FILE_TOO_LARGE') &&
      (options.tooLargeCode !== undefined || options.tooLargeMessage !== undefined)
    ) {
      throw new AppError(tooLargeCode, false, tooLargeMessage)
    }
    throw error
  }
  if (nativeResult.supported !== false) {
    if (nativeResult.canceled || nativeResult.content === undefined) {
      return { canceled: true }
    }
    const byteLength = new TextEncoder().encode(nativeResult.content).byteLength
    if (byteLength > maxBytes) {
      throw new AppError(tooLargeCode, false, tooLargeMessage)
    }
    return {
      canceled: false,
      filename: nativeResult.filename,
      content: nativeResult.content,
    }
  }

  if (typeof document === 'undefined') {
    throw new AppError('FILE_OPEN_UNSUPPORTED', false, '当前环境不支持文件选择')
  }

  return new Promise((resolve, reject) => {
    const input = document.createElement('input')
    input.type = 'file'
    input.accept = options.accept ?? '.json,.miaomusic.json,application/json'
    input.style.display = 'none'

    let settled = false
    const cleanup = () => {
      input.remove()
      window.removeEventListener('focus', onWindowFocus)
    }

    const onWindowFocus = () => {
      setTimeout(() => {
        if (!settled && (!input.files || input.files.length === 0)) {
          settled = true
          cleanup()
          resolve({ canceled: true })
        }
      }, 300)
    }

    input.addEventListener('cancel', () => {
      if (settled) return
      settled = true
      cleanup()
      resolve({ canceled: true })
    })

    input.addEventListener('change', () => {
      if (settled) return
      settled = true
      const file = input.files?.[0]
      cleanup()
      if (!file) {
        resolve({ canceled: true })
        return
      }
      if (file.size > maxBytes) {
        reject(new AppError(tooLargeCode, false, tooLargeMessage))
        return
      }
      void file.text()
        .then((content) => resolve({ canceled: false, filename: file.name, content }))
        .catch(() => reject(new AppError('FILE_READ_FAILED', false, '无法读取所选文件')))
    })

    document.body.appendChild(input)
    window.addEventListener('focus', onWindowFocus, { once: true })
    input.click()
  })
}
