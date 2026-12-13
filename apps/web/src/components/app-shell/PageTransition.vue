<script setup lang="ts">
import { onBeforeUnmount, onMounted } from 'vue'
import { createMediaTransition } from '@/components/app-shell/mediaTransition'

const entries = new Map<HTMLElement, { cancel(): void; finish(): void }>()
const leaves = new Map<HTMLElement, () => void>()
const exitAnimations = new Map<HTMLElement, Animation>()
const startingOpacity = new WeakMap<HTMLElement, string>()
const mediaTransition = createMediaTransition()
const pageFocus = new Map<string, WeakRef<HTMLElement>>()
let paintedPath = ''
let interrupted = false
let lastLeaveAt = 0
function finishLeaves() {
  if (!leaves.size) return
  const pending = [...leaves]
  leaves.clear()
  for (const [element, finish] of pending) {
    exitAnimations.get(element)?.cancel()
    exitAnimations.delete(element)
    finish()
  }
}
function beforeEnter(element: Element) {
  const page = element as HTMLElement
  // KeepAlive can reactivate the very page whose departure is still pending.
  // Reuse its current paint instead of making the only opaque page disappear.
  const opacity = page.dataset.pagePath === paintedPath ? '1' : startingOpacity.get(page) ?? (leaves.has(page) ? getComputedStyle(page).opacity || page.style.opacity || '1' : '0')
  startingOpacity.set(page, opacity)
  leaves.delete(page)
  const savedTop = Number(page.dataset.savedScrollTop)
  if (Number.isFinite(savedTop) && savedTop >= 0) page.scrollTop = savedTop
  page.style.opacity = opacity
  page.style.zIndex = '2'
  page.inert = true
}
function enter(element: Element, done: () => void) {
  const page = element as HTMLElement
  let animation: Animation | undefined
  let cancelled = false
  let finished = false
  let media: { cancel(): void } | undefined
  const effects: Animation[] = []
  function clearEffects() { media?.cancel(); media = undefined; for (const effect of effects) effect.cancel(); effects.length = 0 }
  function complete() {
    if (cancelled || finished) return
    finished = true
    interrupted = false
    entries.delete(page)
    startingOpacity.delete(page)
    paintedPath = page.dataset.pagePath ?? ''
    finishLeaves()
    clearEffects()
    page.style.opacity = ''
    page.style.zIndex = ''
    page.inert = false
    const focus = pageFocus.get(page.dataset.pagePath ?? '')?.deref()
    if (focus?.isConnected && page.contains(focus)) focus.focus({ preventScroll: true })
    animation?.cancel()
    done()
  }
  function reveal() {
    if (cancelled || finished) return
    const style = getComputedStyle(page)
    const time = style.getPropertyValue('--motion-duration').trim()
    const duration = (parseFloat(time) || 0) * (time.endsWith('ms') ? 1 : 1000)
    const easing = style.getPropertyValue('--motion-easing').trim() || 'ease'
    if (!duration || typeof page.animate !== 'function') { complete(); return }
    page.inert = false
    const savedTop = Number(page.dataset.savedScrollTop)
    if (Number.isFinite(savedTop) && savedTop >= 0 && page.scrollTop !== savedTop) {
      page.scrollTop = savedTop
    }
    const returning = page.dataset.pagePath === paintedPath
    const previous = [...leaves.keys()].at(-1)
    const depth = Number(page.dataset.pageDepth ?? 0) - Number(previous?.dataset.pageDepth ?? 0)
    const isBack = depth < 0
    if (returning || isBack) page.style.zIndex = '1'
    if (previous && !returning) media = mediaTransition(previous, page, { duration: duration * 2, easing: 'cubic-bezier(0.22, 1, 0.36, 1)', fill: 'both' })
    const total = media ? duration * 2 : duration
    const direction = depth ? Math.sign(depth) : Math.sign(Number(page.dataset.pageOrder ?? 0) - Number(previous?.dataset.pageOrder ?? 0)) || 1
    const body = page.querySelector<HTMLElement>('.page-body')
    if (body && !returning && !page.classList.contains('is-immersive')) {
      if (media) {
        if (!isBack) {
          effects.push(body.animate([{ opacity: 0, transform: 'none' }, { opacity: 1, transform: 'none' }], { duration: total, easing, fill: 'both' }))
        }
      } else {
        effects.push(body.animate([
          { opacity: 0, transform: `translateX(${direction * 18}px)` },
          { opacity: 1, transform: 'none' },
        ], { duration: total, easing, fill: 'both' }))
      }
    }
    for (const outgoing of leaves.keys()) {
      if (returning || isBack) outgoing.style.zIndex = '2'
      if (returning || isBack || outgoing.classList.contains('is-immersive')) {
        exitAnimations.set(outgoing, outgoing.animate([{ opacity: getComputedStyle(outgoing).opacity }, { opacity: 0 }], { duration: media ? total : duration, easing, fill: 'forwards' }))
      }
      const previousBody = outgoing.querySelector<HTMLElement>('.page-body')
      if (previousBody && !outgoing.classList.contains('is-immersive')) {
        effects.push(previousBody.animate(
          media
            ? [{ opacity: 1, transform: 'none' }, { opacity: 0, transform: 'none' }]
            : [{ opacity: 1, transform: 'none' }, { opacity: 0, transform: `translateX(${-direction * 12}px)` }],
          { duration: total, easing, fill: 'both' },
        ))
      }
    }
    if (isBack) {
      page.style.opacity = '1'
      animation = page.animate([{ opacity: 1 }, { opacity: 1 }], { duration: total, easing, fill: 'forwards' })
    } else {
      animation = page.animate([{ opacity: startingOpacity.get(page) ?? '0' }, { opacity: 1, offset: media ? .65 : 1 }, { opacity: 1 }], { duration: total, easing, fill: 'forwards' })
    }
    startingOpacity.delete(page)
    animation.onfinish = complete
  }
  if (interrupted) {
    interrupted = false
    complete()
    return
  }
  entries.set(page, { finish: complete, cancel() {
    cancelled = true
    page.style.opacity = getComputedStyle(page).opacity
    animation?.cancel()
    clearEffects()
  } })
  reveal()
}
function cancelEnter(element: Element) {
  const page = element as HTMLElement
  const activeEnter = entries.get(page)
  if (!activeEnter) return
  interrupted = true
  activeEnter.cancel()
  entries.delete(page)
}
function leave(element: Element, done: () => void) {
  const now = performance.now()
  if (leaves.size > 0 || entries.size > 0 || (lastLeaveAt > 0 && now - lastLeaveAt < 240)) {
    interrupted = true
  }
  lastLeaveAt = now
  finishLeaves()
  const page = element as HTMLElement
  if (!paintedPath) paintedPath = page.dataset.pagePath ?? ''
  const active = document.activeElement
  if (active instanceof HTMLElement && page.contains(active)) {
    pageFocus.set(page.dataset.pagePath ?? '', new WeakRef(active))
    if (pageFocus.size > 10) pageFocus.delete(pageFocus.keys().next().value!)
  }
  page.inert = true
  page.style.zIndex = '1'
  // Keep at most one outgoing page in place until the prepared page covers it.
  leaves.set(page, done)
}
function cancelLeave(element: Element) {
  const page = element as HTMLElement
  if (page.isConnected) startingOpacity.set(page, getComputedStyle(page).opacity)
  exitAnimations.get(page)?.cancel()
  exitAnimations.delete(page)
  leaves.delete(page)
}
function finishEntries() { for (const entry of [...entries.values()]) entry.finish() }
const reducedMotion = window.matchMedia?.('(prefers-reduced-motion: reduce)')
onMounted(() => { window.addEventListener('resize', finishEntries); reducedMotion?.addEventListener('change', finishEntries) })
onBeforeUnmount(() => { window.removeEventListener('resize', finishEntries); reducedMotion?.removeEventListener('change', finishEntries); for (const entry of entries.values()) entry.cancel(); entries.clear(); finishLeaves() })
</script>
<template><Transition :css="false" @before-enter="beforeEnter" @enter="enter" @enter-cancelled="cancelEnter" @leave="leave" @leave-cancelled="cancelLeave"><slot /></Transition></template>
