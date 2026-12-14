export const SCROLL_SURFACE_ATTR = 'data-scroll-surface'

export type ScrollSurfaceAxis = 'y' | 'x' | 'both'

export interface ScrollWithinOptions {
  block?: 'start' | 'center' | 'nearest' | 'end'
  inline?: 'start' | 'center' | 'nearest' | 'end'
  paddingTop?: number
  paddingBottom?: number
  paddingInline?: number
  behavior?: ScrollBehavior
}

function clamp(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min
  return Math.min(max, Math.max(min, value))
}

function parseShorthandAxis(shorthand: string, axis: 'y' | 'x'): string {
  const trimmed = shorthand.trim().toLowerCase()
  if (!trimmed) return ''
  const parts = trimmed.split(/\s+/)
  if (parts.length >= 2) {
    return axis === 'x' ? parts[0]! : parts[1]!
  }
  return parts[0] ?? ''
}

function getEffectiveAxisOverflow(el: Element, axis: 'y' | 'x'): string {
  const win = el.ownerDocument?.defaultView ?? (typeof window !== 'undefined' ? window : null)
  if (!win || typeof win.getComputedStyle !== 'function') return ''
  const style = win.getComputedStyle(el)
  const specific = (axis === 'y' ? style.overflowY : style.overflowX)?.trim().toLowerCase() ?? ''
  const shorthandAxis = parseShorthandAxis(style.overflow ?? '', axis)
  // In real browsers specific overflowX/overflowY reflects shorthand values.
  // In jsdom, setting `overflow: hidden` leaves overflowX/overflowY at 'visible'
  // while keeping `overflow: 'hidden'`; conversely `overflow: hidden; overflow-y: auto`
  // sets overflowY to 'auto'. Prefer non-visible specific over shorthand.
  if (specific && specific !== 'visible') return specific
  if (shorthandAxis) return shorthandAxis
  return specific
}

function isAxisOverflowBlocked(el: Element, axis: 'y' | 'x'): boolean {
  const overflow = getEffectiveAxisOverflow(el, axis)
  return overflow === 'hidden' || overflow === 'clip'
}

function prefersReducedMotion(doc?: Document | null): boolean {
  const win = doc?.defaultView ?? (typeof window !== 'undefined' ? window : null)
  if (!win || typeof win.matchMedia !== 'function') return false
  try {
    return win.matchMedia('(prefers-reduced-motion: reduce)').matches
  } catch {
    return false
  }
}

export function getScrollSurfaceAxis(el: Element | null | undefined): ScrollSurfaceAxis | null {
  if (!el) return null
  const raw = el.getAttribute(SCROLL_SURFACE_ATTR)?.trim().toLowerCase()
  if (raw === 'y' || raw === 'x' || raw === 'both') return raw
  return null
}

export function canSurfaceScrollAxis(
  el: Element | null | undefined,
  axis: 'y' | 'x',
): boolean {
  const declared = getScrollSurfaceAxis(el)
  if (!declared) return false
  return declared === 'both' || declared === axis
}

function canContainerScrollAxis(container: HTMLElement, axis: 'y' | 'x'): boolean {
  if (isAxisOverflowBlocked(container, axis)) return false
  if (container.hasAttribute(SCROLL_SURFACE_ATTR)) {
    return canSurfaceScrollAxis(container, axis)
  }
  return true
}

export function findClosestScrollSurface(
  el: HTMLElement | null | undefined,
  axis: 'y' | 'x' = 'y',
): HTMLElement | null {
  if (!el) return null
  const doc = el.ownerDocument
  let current: HTMLElement | null = el.parentElement
  while (current) {
    const isBody = current === doc?.body
    const isRoot = current === doc?.documentElement
    if (canSurfaceScrollAxis(current, axis) && !isAxisOverflowBlocked(current, axis)) {
      return current
    }
    if (isBody || isRoot) break
    current = current.parentElement
  }
  return null
}

export function scrollElementWithinContainer(
  target: HTMLElement | null | undefined,
  container: HTMLElement | null | undefined,
  options?: ScrollWithinOptions,
): boolean {
  if (!target || !container) return false

  const block = options?.block ?? (options?.inline ? undefined : 'nearest')
  const inline = options?.inline

  const allowY = Boolean(block) && canContainerScrollAxis(container, 'y')
  const allowX = Boolean(inline) && canContainerScrollAxis(container, 'x')
  if (!allowY && !allowX) return false

  const targetRect = target.getBoundingClientRect()
  const containerRect = container.getBoundingClientRect()

  let nextTop = container.scrollTop
  let shouldApplyY = false
  if (allowY && block) {
    const paddingTop = options?.paddingTop ?? 0
    const paddingBottom = options?.paddingBottom ?? 0
    const maxTop = Math.max(0, container.scrollHeight - container.clientHeight)
    let rawTop = container.scrollTop

    if (block === 'start') {
      rawTop = container.scrollTop + (targetRect.top - containerRect.top) - paddingTop
    } else if (block === 'end') {
      rawTop = container.scrollTop + (targetRect.bottom - containerRect.bottom) + paddingBottom
    } else if (block === 'center') {
      rawTop =
        container.scrollTop +
        (targetRect.top - containerRect.top) -
        (containerRect.height - targetRect.height) / 2
    } else if (block === 'nearest') {
      if (targetRect.top < containerRect.top + paddingTop) {
        rawTop = container.scrollTop + (targetRect.top - containerRect.top) - paddingTop
      } else if (targetRect.bottom > containerRect.bottom - paddingBottom) {
        rawTop = container.scrollTop + (targetRect.bottom - containerRect.bottom) + paddingBottom
      }
    }

    nextTop = clamp(rawTop, 0, maxTop)
    shouldApplyY = nextTop !== container.scrollTop
  }

  let nextLeft = container.scrollLeft
  let shouldApplyX = false
  if (allowX && inline) {
    const paddingInline = options?.paddingInline ?? 0
    const maxLeft = Math.max(0, container.scrollWidth - container.clientWidth)
    let rawLeft = container.scrollLeft

    if (inline === 'start') {
      rawLeft = container.scrollLeft + (targetRect.left - containerRect.left) - paddingInline
    } else if (inline === 'end') {
      rawLeft = container.scrollLeft + (targetRect.right - containerRect.right) + paddingInline
    } else if (inline === 'center') {
      rawLeft =
        container.scrollLeft +
        (targetRect.left - containerRect.left) -
        (containerRect.width - targetRect.width) / 2
    } else if (inline === 'nearest') {
      if (targetRect.left < containerRect.left + paddingInline) {
        rawLeft = container.scrollLeft + (targetRect.left - containerRect.left) - paddingInline
      } else if (targetRect.right > containerRect.right - paddingInline) {
        rawLeft = container.scrollLeft + (targetRect.right - containerRect.right) + paddingInline
      }
    }

    nextLeft = clamp(rawLeft, 0, maxLeft)
    shouldApplyX = nextLeft !== container.scrollLeft
  }

  if (shouldApplyY || shouldApplyX) {
    const effectiveBehavior: ScrollBehavior =
      options?.behavior === 'smooth' && !prefersReducedMotion(container.ownerDocument)
        ? 'smooth'
        : 'auto'

    if (effectiveBehavior === 'smooth' && typeof container.scrollTo === 'function') {
      const scrollOptions: ScrollToOptions = { behavior: 'smooth' }
      if (shouldApplyY) scrollOptions.top = nextTop
      if (shouldApplyX) scrollOptions.left = nextLeft
      try {
        container.scrollTo(scrollOptions)
      } catch {
        if (shouldApplyY) container.scrollTop = nextTop
        if (shouldApplyX) container.scrollLeft = nextLeft
      }
    } else {
      if (shouldApplyY) container.scrollTop = nextTop
      if (shouldApplyX) container.scrollLeft = nextLeft
    }
  }

  return true
}

export function scrollElementIntoClosestSurface(
  target: HTMLElement | null | undefined,
  options?: ScrollWithinOptions,
): boolean {
  if (!target) return false

  const wantBlock = Boolean(options?.block) || !options?.inline
  const resolvedBlock = options?.block ?? (wantBlock ? 'nearest' : undefined)
  const resolvedInline = options?.inline

  const ySurface = wantBlock ? findClosestScrollSurface(target, 'y') : null
  const xSurface = resolvedInline ? findClosestScrollSurface(target, 'x') : null

  if (ySurface && xSurface && ySurface === xSurface) {
    return scrollElementWithinContainer(target, ySurface, {
      ...options,
      block: resolvedBlock,
      inline: resolvedInline,
    })
  }

  let handled = false
  if (ySurface && resolvedBlock) {
    handled =
      scrollElementWithinContainer(target, ySurface, {
        ...options,
        block: resolvedBlock,
        inline: undefined,
      }) || handled
  }
  if (xSurface && resolvedInline) {
    handled =
      scrollElementWithinContainer(target, xSurface, {
        ...options,
        block: undefined,
        inline: resolvedInline,
      }) || handled
  }
  return handled
}
