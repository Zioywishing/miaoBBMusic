import type { Router } from 'vue-router'

const handlers: (() => boolean)[] = []

export function registerBackHandler(handler: () => boolean): () => void {
  handlers.push(handler)
  return () => { const index = handlers.indexOf(handler); if (index >= 0) handlers.splice(index, 1) }
}

/** A page back button and Android Back use the same history, without adding a new entry. */
export function navigateBack(router: Router, fallback = '/search'): boolean {
  if (router.currentRoute.value.path === '/search') return false
  const previous = router.options.history.state.back
  if (typeof previous === 'string' && previous.startsWith('/') && !previous.startsWith('//') && previous !== router.currentRoute.value.fullPath) router.back()
  else void router.replace(fallback)
  return true
}

export function handleBack(router: Router, fallback?: string): boolean {
  const dialogs = document.querySelectorAll<HTMLDialogElement>('dialog[open]')
  const dialog = dialogs[dialogs.length - 1]
  if (dialog) {
    if (dialog.dispatchEvent(new Event('cancel', { cancelable: true }))) dialog.close()
    return true
  }
  for (const handler of [...handlers].reverse()) if (handler()) return true
  if (document.fullscreenElement) { void document.exitFullscreen().catch(() => undefined); return true }
  return navigateBack(router, fallback)
}
