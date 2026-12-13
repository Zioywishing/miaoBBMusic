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

export const MAX_BINARY_FILE_BYTES = 25 * 1024 * 1024

export interface SaveBinaryFileOptions {
  suggestedName: string
  blob: Blob
  mimeType?: string
  filters?: SystemFileFilter[]
}

export interface SaveBinaryFileResult {
  saved: boolean
  canceled?: boolean
  unsupported?: boolean
}

function uint8ArrayToBase64(bytes: Uint8Array): string {
  const chunkSize = 0x8000
  const chunks: string[] = []
  for (let i = 0; i < bytes.length; i += chunkSize) {
    const slice = bytes.subarray(i, i + chunkSize)
    chunks.push(String.fromCharCode(...slice))
  }
  return btoa(chunks.join(''))
}

async function blobToBase64(blob: Blob): Promise<string> {
  const buffer = await blob.arrayBuffer()
  return uint8ArrayToBase64(new Uint8Array(buffer))
}

function isAndroidWebView(): boolean {
  if (typeof navigator === 'undefined') return false
  const ua = navigator.userAgent || ''
  return /Android/i.test(ua) && /\bwv\b|; wv\)/i.test(ua)
}

export async function saveBinaryFile(
  services: NativeServices,
  options: SaveBinaryFileOptions,
): Promise<SaveBinaryFileResult> {
  const blob = options.blob
  if (!blob || blob.size <= 0) {
    return { saved: false, canceled: true }
  }
  if (blob.size > MAX_BINARY_FILE_BYTES) {
    throw new AppError('FILE_TOO_LARGE', false, '导出文件不能超过 25 MB')
  }

  const mimeType = options.mimeType || blob.type || 'application/octet-stream'
  const base64 = await blobToBase64(blob)
  const nativeResult = await services.system.saveBinaryFile({
    suggestedName: options.suggestedName,
    base64,
    mimeType,
    filters: options.filters,
  })
  if (nativeResult.supported !== false) {
    return {
      saved: Boolean(nativeResult.saved),
      canceled: Boolean(nativeResult.canceled),
    }
  }

  // Raw Android WebView silently drops `<a download>` on blob: URLs; never show a fake saved toast (UXO #3).
  if (
    typeof document === 'undefined'
    || typeof URL === 'undefined'
    || typeof URL.createObjectURL !== 'function'
    || isAndroidWebView()
  ) {
    return { saved: false, canceled: false, unsupported: true }
  }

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
    setTimeout(() => URL.revokeObjectURL(url), 1_000)
  }
}
