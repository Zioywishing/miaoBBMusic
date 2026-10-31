<script setup lang="ts">
import { onBeforeUnmount } from 'vue'

const entries = new Map<HTMLElement, { cancel(): void }>()
const leaves = new Map<HTMLElement, () => void>()
const exitAnimations = new Map<HTMLElement, Animation>()
const startingOpacity = new WeakMap<HTMLElement, string>()
let paintedPath = ''
function finishLeaves() {
  for (const [element, finish] of leaves) {
    exitAnimations.get(element)?.cancel()
    exitAnimations.delete(element)
    finish()
  }
  leaves.clear()
}
function beforeEnter(element: Element) {
  const page = element as HTMLElement
  // KeepAlive can reactivate the very page whose departure is still pending.
  // Reuse its current paint instead of making the only opaque page disappear.
  const opacity = page.dataset.pagePath === paintedPath ? '1' : startingOpacity.get(page) ?? (leaves.has(page) ? getComputedStyle(page).opacity || page.style.opacity || '1' : '0')
  startingOpacity.set(page, opacity)
  leaves.delete(page)
  page.style.opacity = opacity
  page.style.zIndex = '2'
  page.inert = true
}
function enter(element: Element, done: () => void) {
  const page = element as HTMLElement
  let animation: Animation | undefined
  let observer: MutationObserver | undefined
  let cancelled = false
  function complete() {
    if (cancelled) return
    entries.delete(page)
    startingOpacity.delete(page)
    paintedPath = page.dataset.pagePath ?? ''
    finishLeaves()
    page.style.opacity = ''
    page.style.zIndex = ''
    page.inert = false
    animation?.cancel()
    done()
  }
  function reveal() {
    if (cancelled || page.dataset.pageReady === 'false') return
    observer?.disconnect()
    const style = getComputedStyle(page)
    const time = style.getPropertyValue('--motion-duration').trim()
    const duration = (parseFloat(time) || 0) * (time.endsWith('ms') ? 1 : 1000)
    const easing = style.getPropertyValue('--motion-easing').trim() || 'ease'
    if (!duration || typeof page.animate !== 'function') { complete(); return }
    page.inert = false
    const returning = page.dataset.pagePath === paintedPath
    if (returning) page.style.zIndex = '1'
    for (const previous of leaves.keys()) {
      if (returning) previous.style.zIndex = '2'
      if (returning || previous.classList.contains('is-immersive')) exitAnimations.set(previous, previous.animate([{ opacity: getComputedStyle(previous).opacity }, { opacity: 0 }], { duration, easing, fill: 'forwards' }))
    }
    animation = page.animate([{ opacity: startingOpacity.get(page) ?? '0' }, { opacity: 1 }], { duration, easing, fill: 'forwards' })
    startingOpacity.delete(page)
    animation.onfinish = complete
  }
  entries.set(page, { cancel() {
    cancelled = true
    observer?.disconnect()
    page.style.opacity = getComputedStyle(page).opacity
    animation?.cancel()
  } })
  observer = new MutationObserver(reveal)
  observer.observe(page, { attributes: true, attributeFilter: ['data-page-ready'] })
  reveal()
}
function cancelEnter(element: Element) { const page = element as HTMLElement; entries.get(page)?.cancel(); entries.delete(page) }
function leave(element: Element, done: () => void) {
  const page = element as HTMLElement
  if (!paintedPath) paintedPath = page.dataset.pagePath ?? ''
  page.inert = true
  page.style.zIndex = '1'
  // Keep the outgoing page in place until the prepared page covers it.
  leaves.set(page, done)
}
function cancelLeave(element: Element) {
  const page = element as HTMLElement
  if (page.isConnected) startingOpacity.set(page, getComputedStyle(page).opacity)
  exitAnimations.get(page)?.cancel()
  exitAnimations.delete(page)
  leaves.delete(page)
}
onBeforeUnmount(() => { for (const entry of entries.values()) entry.cancel(); entries.clear(); finishLeaves() })
</script>
<template><Transition :css="false" @before-enter="beforeEnter" @enter="enter" @enter-cancelled="cancelEnter" @leave="leave" @leave-cancelled="cancelLeave"><slot /></Transition></template>
