import { afterEach, describe, expect, it, vi } from 'vitest'
import {
  SCROLL_SURFACE_ATTR,
  canSurfaceScrollAxis,
  findClosestScrollSurface,
  getScrollSurfaceAxis,
  scrollElementIntoClosestSurface,
  scrollElementWithinContainer,
} from '@/utils/scrollSurface'

function makeRect(top: number, left: number, width: number, height: number): DOMRect {
  return {
    top,
    left,
    width,
    height,
    right: left + width,
    bottom: top + height,
    x: left,
    y: top,
    toJSON() {
      return this
    },
  } as DOMRect
}

function mockBoxMetrics(
  el: HTMLElement,
  metrics: {
    rect: DOMRect
    clientHeight?: number
    scrollHeight?: number
    clientWidth?: number
    scrollWidth?: number
    scrollTop?: number
    scrollLeft?: number
  },
) {
  vi.spyOn(el, 'getBoundingClientRect').mockReturnValue(metrics.rect)
  if (metrics.clientHeight !== undefined) {
    Object.defineProperty(el, 'clientHeight', { configurable: true, value: metrics.clientHeight })
  }
  if (metrics.scrollHeight !== undefined) {
    Object.defineProperty(el, 'scrollHeight', { configurable: true, value: metrics.scrollHeight })
  }
  if (metrics.clientWidth !== undefined) {
    Object.defineProperty(el, 'clientWidth', { configurable: true, value: metrics.clientWidth })
  }
  if (metrics.scrollWidth !== undefined) {
    Object.defineProperty(el, 'scrollWidth', { configurable: true, value: metrics.scrollWidth })
  }
  if (metrics.scrollTop !== undefined) {
    el.scrollTop = metrics.scrollTop
  }
  if (metrics.scrollLeft !== undefined) {
    el.scrollLeft = metrics.scrollLeft
  }
}

function mockReducedMotion(reduced: boolean) {
  Object.defineProperty(window, 'matchMedia', {
    configurable: true,
    writable: true,
    value: vi.fn().mockImplementation((query: string) => ({
      matches: query === '(prefers-reduced-motion: reduce)' ? reduced : false,
      media: query,
      onchange: null,
      addListener: vi.fn(),
      removeListener: vi.fn(),
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      dispatchEvent: vi.fn(),
    })),
  })
}

afterEach(() => {
  document.body.innerHTML = ''
  document.body.removeAttribute(SCROLL_SURFACE_ATTR)
  document.documentElement.removeAttribute(SCROLL_SURFACE_ATTR)
  vi.restoreAllMocks()
})

describe('scrollSurface metadata helpers', () => {
  it('parses data-scroll-surface axes strictly', () => {
    const el = document.createElement('div')
    expect(getScrollSurfaceAxis(null)).toBeNull()
    expect(getScrollSurfaceAxis(undefined)).toBeNull()
    expect(getScrollSurfaceAxis(el)).toBeNull()
    expect(canSurfaceScrollAxis(el, 'y')).toBe(false)
    expect(canSurfaceScrollAxis(el, 'x')).toBe(false)

    el.setAttribute(SCROLL_SURFACE_ATTR, 'y')
    expect(getScrollSurfaceAxis(el)).toBe('y')
    expect(canSurfaceScrollAxis(el, 'y')).toBe(true)
    expect(canSurfaceScrollAxis(el, 'x')).toBe(false)

    el.setAttribute(SCROLL_SURFACE_ATTR, ' X ')
    expect(getScrollSurfaceAxis(el)).toBe('x')
    expect(canSurfaceScrollAxis(el, 'x')).toBe(true)
    expect(canSurfaceScrollAxis(el, 'y')).toBe(false)

    el.setAttribute(SCROLL_SURFACE_ATTR, 'both')
    expect(getScrollSurfaceAxis(el)).toBe('both')
    expect(canSurfaceScrollAxis(el, 'x')).toBe(true)
    expect(canSurfaceScrollAxis(el, 'y')).toBe(true)

    el.setAttribute(SCROLL_SURFACE_ATTR, 'none')
    expect(getScrollSurfaceAxis(el)).toBeNull()
    expect(canSurfaceScrollAxis(el, 'y')).toBe(false)
    expect(canSurfaceScrollAxis(el, 'x')).toBe(false)
  })
})

describe('scrollElementWithinContainer', () => {
  it('computes vertical start, end, center, and nearest with padding and clamping', () => {
    const container = document.createElement('div')
    container.setAttribute(SCROLL_SURFACE_ATTR, 'y')
    container.style.overflowY = 'auto'
    const target = document.createElement('div')
    const rawSpy = vi.fn()
    target.scrollIntoView = rawSpy
    container.appendChild(target)
    document.body.appendChild(container)

    // Container viewport: top=100, height=200 (bottom=300), scrollHeight=1000 (maxTop=800)
    mockBoxMetrics(container, {
      rect: makeRect(100, 0, 300, 200),
      clientHeight: 200,
      scrollHeight: 1000,
      scrollTop: 150,
    })
    // Target currently at top=340, height=40 (bottom=380) — 40px below container bottom
    mockBoxMetrics(target, { rect: makeRect(340, 0, 300, 40) })

    // start with paddingTop=16 => 150 + (340 - 100) - 16 = 374
    expect(
      scrollElementWithinContainer(target, container, { block: 'start', paddingTop: 16 }),
    ).toBe(true)
    expect(container.scrollTop).toBe(374)

    // Reset scrollTop=150; end with paddingBottom=12 => 150 + (380 - 300) + 12 = 242
    container.scrollTop = 150
    expect(
      scrollElementWithinContainer(target, container, { block: 'end', paddingBottom: 12 }),
    ).toBe(true)
    expect(container.scrollTop).toBe(242)

    // Reset scrollTop=150; center => 150 + (340 - 100) - (200 - 40) / 2 = 310
    container.scrollTop = 150
    expect(scrollElementWithinContainer(target, container, { block: 'center' })).toBe(true)
    expect(container.scrollTop).toBe(310)

    // Reset scrollTop=150; nearest when below bottom with paddingBottom=10 => 150 + (380 - 300) + 10 = 240
    container.scrollTop = 150
    expect(
      scrollElementWithinContainer(target, container, {
        block: 'nearest',
        paddingTop: 10,
        paddingBottom: 10,
      }),
    ).toBe(true)
    expect(container.scrollTop).toBe(240)

    // Target above top (top=85, bottom=125) with paddingTop=10 => 150 + (85 - 100) - 10 = 125
    container.scrollTop = 150
    mockBoxMetrics(target, { rect: makeRect(85, 0, 300, 40) })
    expect(
      scrollElementWithinContainer(target, container, {
        block: 'nearest',
        paddingTop: 10,
        paddingBottom: 10,
      }),
    ).toBe(true)
    expect(container.scrollTop).toBe(125)

    // Target already comfortably inside [110, 290] => no movement
    container.scrollTop = 150
    mockBoxMetrics(target, { rect: makeRect(140, 0, 300, 40) })
    expect(
      scrollElementWithinContainer(target, container, {
        block: 'nearest',
        paddingTop: 10,
        paddingBottom: 10,
      }),
    ).toBe(true)
    expect(container.scrollTop).toBe(150)

    // Lower clamp at 0
    container.scrollTop = 20
    mockBoxMetrics(target, { rect: makeRect(50, 0, 300, 40) })
    expect(
      scrollElementWithinContainer(target, container, { block: 'start', paddingTop: 100 }),
    ).toBe(true)
    expect(container.scrollTop).toBe(0)

    // Upper clamp at scrollHeight - clientHeight = 800
    container.scrollTop = 750
    mockBoxMetrics(target, { rect: makeRect(500, 0, 300, 40) })
    expect(scrollElementWithinContainer(target, container, { block: 'end' })).toBe(true)
    expect(container.scrollTop).toBe(800)

    expect(rawSpy).not.toHaveBeenCalled()
  })

  it('computes horizontal center and nearest with paddingInline and clamping', () => {
    const rail = document.createElement('div')
    rail.setAttribute(SCROLL_SURFACE_ATTR, 'x')
    rail.style.overflowX = 'auto'
    const pill = document.createElement('button')
    rail.appendChild(pill)
    document.body.appendChild(rail)

    // Rail viewport: left=20, width=300 (right=320), scrollWidth=900 (maxLeft=600)
    mockBoxMetrics(rail, {
      rect: makeRect(0, 20, 300, 40),
      clientWidth: 300,
      scrollWidth: 900,
      scrollLeft: 100,
    })
    // Pill partially clipped on right: left=290, width=80 (right=370)
    mockBoxMetrics(pill, { rect: makeRect(0, 290, 80, 40) })

    // center => 100 + (290 - 20) - (300 - 80) / 2 = 260
    expect(scrollElementWithinContainer(pill, rail, { inline: 'center' })).toBe(true)
    expect(rail.scrollLeft).toBe(260)

    // nearest right overflow with paddingInline=24 => 100 + (370 - 320) + 24 = 174
    rail.scrollLeft = 100
    expect(
      scrollElementWithinContainer(pill, rail, { inline: 'nearest', paddingInline: 24 }),
    ).toBe(true)
    expect(rail.scrollLeft).toBe(174)

    // nearest left overflow (left=30 < 20 + 24) => 100 + (30 - 20) - 24 = 86
    rail.scrollLeft = 100
    mockBoxMetrics(pill, { rect: makeRect(0, 30, 80, 40) })
    expect(
      scrollElementWithinContainer(pill, rail, { inline: 'nearest', paddingInline: 24 }),
    ).toBe(true)
    expect(rail.scrollLeft).toBe(86)

    // already comfortably inside [44, 296] => no movement
    rail.scrollLeft = 100
    mockBoxMetrics(pill, { rect: makeRect(0, 120, 80, 40) })
    expect(
      scrollElementWithinContainer(pill, rail, { inline: 'nearest', paddingInline: 24 }),
    ).toBe(true)
    expect(rail.scrollLeft).toBe(100)

    // upper clamp at 600
    rail.scrollLeft = 580
    mockBoxMetrics(pill, { rect: makeRect(0, 450, 80, 40) })
    expect(
      scrollElementWithinContainer(pill, rail, { inline: 'end', paddingInline: 24 }),
    ).toBe(true)
    expect(rail.scrollLeft).toBe(600)
  })

  it('strictly enforces declared data-scroll-surface axis (never mutates forbidden axis)', () => {
    const yOnly = document.createElement('div')
    yOnly.setAttribute(SCROLL_SURFACE_ATTR, 'y')
    yOnly.style.overflow = 'auto'
    const childY = document.createElement('div')
    yOnly.appendChild(childY)
    mockBoxMetrics(yOnly, {
      rect: makeRect(0, 0, 200, 200),
      clientHeight: 200,
      scrollHeight: 800,
      clientWidth: 200,
      scrollWidth: 800,
      scrollTop: 10,
      scrollLeft: 25,
    })
    mockBoxMetrics(childY, { rect: makeRect(300, 300, 50, 50) })

    // Requesting inline-only on a Y-only container is refused completely
    expect(scrollElementWithinContainer(childY, yOnly, { inline: 'center' })).toBe(false)
    expect(yOnly.scrollLeft).toBe(25)
    expect(yOnly.scrollTop).toBe(10)

    // Requesting both block and inline on Y-only updates scrollTop ONLY, never scrollLeft
    expect(
      scrollElementWithinContainer(childY, yOnly, { block: 'start', inline: 'center' }),
    ).toBe(true)
    expect(yOnly.scrollTop).toBe(310)
    expect(yOnly.scrollLeft).toBe(25)

    const xOnly = document.createElement('div')
    xOnly.setAttribute(SCROLL_SURFACE_ATTR, 'x')
    xOnly.style.overflow = 'auto'
    const childX = document.createElement('div')
    xOnly.appendChild(childX)
    mockBoxMetrics(xOnly, {
      rect: makeRect(0, 0, 200, 200),
      clientHeight: 200,
      scrollHeight: 800,
      clientWidth: 200,
      scrollWidth: 800,
      scrollTop: 40,
      scrollLeft: 15,
    })
    mockBoxMetrics(childX, { rect: makeRect(300, 300, 50, 50) })

    // Requesting block-only on X-only container is refused completely
    expect(scrollElementWithinContainer(childX, xOnly, { block: 'start' })).toBe(false)
    expect(xOnly.scrollTop).toBe(40)
    expect(xOnly.scrollLeft).toBe(15)

    // Requesting both block and inline on X-only updates scrollLeft ONLY, never scrollTop
    expect(
      scrollElementWithinContainer(childX, xOnly, { block: 'start', inline: 'start' }),
    ).toBe(true)
    expect(xOnly.scrollTop).toBe(40)
    expect(xOnly.scrollLeft).toBe(315)
  })

  it('strictly refuses overflow: hidden and overflow: clip containers (e.g. .watch-side)', () => {
    const watchSide = document.createElement('aside')
    watchSide.className = 'watch-side'
    watchSide.style.overflow = 'hidden'
    const child = document.createElement('div')
    watchSide.appendChild(child)
    document.body.appendChild(watchSide)

    mockBoxMetrics(watchSide, {
      rect: makeRect(0, 0, 360, 600),
      clientHeight: 600,
      scrollHeight: 1400,
      clientWidth: 360,
      scrollWidth: 900,
      scrollTop: 0,
      scrollLeft: 0,
    })
    mockBoxMetrics(child, { rect: makeRect(800, 500, 320, 100) })

    expect(scrollElementWithinContainer(child, watchSide, { block: 'start' })).toBe(false)
    expect(watchSide.scrollTop).toBe(0)

    // Even if mistakenly tagged with data-scroll-surface, overflow: hidden / clip still refuses
    watchSide.setAttribute(SCROLL_SURFACE_ATTR, 'y')
    expect(scrollElementWithinContainer(child, watchSide, { block: 'start' })).toBe(false)
    expect(watchSide.scrollTop).toBe(0)

    watchSide.style.overflow = 'clip'
    expect(scrollElementWithinContainer(child, watchSide, { block: 'start' })).toBe(false)
    expect(watchSide.scrollTop).toBe(0)

    watchSide.style.overflow = ''
    watchSide.style.overflowY = 'clip'
    expect(scrollElementWithinContainer(child, watchSide, { block: 'start' })).toBe(false)
    expect(watchSide.scrollTop).toBe(0)

    // Mixed axis: overflow-x: clip + overflow-y: auto allows Y while blocking X
    watchSide.setAttribute(SCROLL_SURFACE_ATTR, 'both')
    watchSide.style.overflowX = 'clip'
    watchSide.style.overflowY = 'auto'
    expect(scrollElementWithinContainer(child, watchSide, { inline: 'start' })).toBe(false)
    expect(watchSide.scrollLeft).toBe(0)
    expect(scrollElementWithinContainer(child, watchSide, { block: 'start' })).toBe(true)
    expect(watchSide.scrollTop).toBe(800)

    // Null guards
    expect(scrollElementWithinContainer(null, watchSide, { block: 'start' })).toBe(false)
    expect(scrollElementWithinContainer(child, null, { block: 'start' })).toBe(false)
  })

  it('respects prefers-reduced-motion: reduce by downgrading smooth scroll to instant assignment', () => {
    const container = document.createElement('div')
    container.setAttribute(SCROLL_SURFACE_ATTR, 'y')
    container.style.overflowY = 'auto'
    const target = document.createElement('div')
    container.appendChild(target)
    document.body.appendChild(container)

    const scrollToSpy = vi.fn()
    container.scrollTo = scrollToSpy

    mockBoxMetrics(container, {
      rect: makeRect(0, 0, 300, 200),
      clientHeight: 200,
      scrollHeight: 1000,
      scrollTop: 0,
    })
    mockBoxMetrics(target, { rect: makeRect(400, 0, 300, 40) })

    // Motion allowed => smooth uses container.scrollTo({ top, behavior: 'smooth' })
    mockReducedMotion(false)
    expect(
      scrollElementWithinContainer(target, container, { block: 'start', behavior: 'smooth' }),
    ).toBe(true)
    expect(scrollToSpy).toHaveBeenCalledTimes(1)
    expect(scrollToSpy).toHaveBeenCalledWith({ top: 400, behavior: 'smooth' })
    expect(container.scrollTop).toBe(0)

    // Graceful fallback if scrollTo throws in synthetic environments
    container.scrollTo = vi.fn(() => {
      throw new Error('Not implemented')
    })
    expect(
      scrollElementWithinContainer(target, container, { block: 'start', behavior: 'smooth' }),
    ).toBe(true)
    expect(container.scrollTop).toBe(400)

    // Reduced motion enabled => bypasses scrollTo and sets scrollTop directly
    container.scrollTop = 0
    scrollToSpy.mockClear()
    container.scrollTo = scrollToSpy
    mockReducedMotion(true)
    expect(
      scrollElementWithinContainer(target, container, { block: 'start', behavior: 'smooth' }),
    ).toBe(true)
    expect(scrollToSpy).not.toHaveBeenCalled()
    expect(container.scrollTop).toBe(400)
  })
})

describe('findClosestScrollSurface & scrollElementIntoClosestSurface', () => {
  it('skips unannotated and overflow:hidden ancestors and stops at the closest annotated surface without touching outer surfaces', () => {
    const pageFrame = document.createElement('div')
    pageFrame.setAttribute(SCROLL_SURFACE_ATTR, 'y')
    pageFrame.style.overflowY = 'auto'

    const watchSide = document.createElement('aside')
    watchSide.style.overflow = 'hidden'

    const sideScroll = document.createElement('div')
    sideScroll.setAttribute(SCROLL_SURFACE_ATTR, 'y')
    sideScroll.style.overflowY = 'auto'

    const clippedInner = document.createElement('div')
    clippedInner.setAttribute(SCROLL_SURFACE_ATTR, 'y')
    clippedInner.style.overflow = 'clip'

    const unannotatedWrapper = document.createElement('div')
    const commentItem = document.createElement('article')

    unannotatedWrapper.appendChild(commentItem)
    clippedInner.appendChild(unannotatedWrapper)
    sideScroll.appendChild(clippedInner)
    watchSide.appendChild(sideScroll)
    pageFrame.appendChild(watchSide)
    document.body.appendChild(pageFrame)

    // Skips unannotatedWrapper and clippedInner, lands on sideScroll (NOT pageFrame or watchSide)
    expect(findClosestScrollSurface(commentItem, 'y')).toBe(sideScroll)

    mockBoxMetrics(pageFrame, {
      rect: makeRect(0, 0, 1200, 800),
      clientHeight: 800,
      scrollHeight: 3000,
      scrollTop: 50,
    })
    mockBoxMetrics(watchSide, {
      rect: makeRect(0, 800, 380, 600),
      clientHeight: 600,
      scrollHeight: 1200,
      scrollTop: 0,
    })
    mockBoxMetrics(sideScroll, {
      rect: makeRect(50, 800, 380, 500),
      clientHeight: 500,
      scrollHeight: 1800,
      scrollTop: 100,
    })
    mockBoxMetrics(commentItem, { rect: makeRect(620, 810, 340, 80) })

    expect(
      scrollElementIntoClosestSurface(commentItem, { block: 'start', paddingTop: 20 }),
    ).toBe(true)
    // Only sideScroll moved: 100 + (620 - 50) - 20 = 650
    expect(sideScroll.scrollTop).toBe(650)
    // Outer pageFrame & clipped watchSide are completely untouched
    expect(pageFrame.scrollTop).toBe(50)
    expect(watchSide.scrollTop).toBe(0)
  })

  it('scrolls horizontal rail via inline option without disturbing outer vertical page surface', () => {
    const pageFrame = document.createElement('div')
    pageFrame.setAttribute(SCROLL_SURFACE_ATTR, 'y')
    pageFrame.style.overflowY = 'auto'

    const tabRail = document.createElement('div')
    tabRail.setAttribute(SCROLL_SURFACE_ATTR, 'x')
    tabRail.style.overflowX = 'auto'

    const tabBtn = document.createElement('button')
    tabRail.appendChild(tabBtn)
    pageFrame.appendChild(tabRail)
    document.body.appendChild(pageFrame)

    mockBoxMetrics(pageFrame, {
      rect: makeRect(0, 0, 400, 700),
      clientHeight: 700,
      scrollHeight: 2000,
      scrollTop: 120,
    })
    mockBoxMetrics(tabRail, {
      rect: makeRect(80, 0, 320, 44),
      clientWidth: 320,
      scrollWidth: 960,
      scrollLeft: 0,
    })
    mockBoxMetrics(tabBtn, { rect: makeRect(80, 340, 80, 44) })

    expect(scrollElementIntoClosestSurface(tabBtn, { inline: 'center' })).toBe(true)
    // tabRail centered: 0 + (340 - 0) - (320 - 80) / 2 = 220
    expect(tabRail.scrollLeft).toBe(220)
    // pageFrame untouched
    expect(pageFrame.scrollTop).toBe(120)
  })

  it('routes simultaneous block and inline to distinct Y and X annotated surfaces independently', () => {
    const pageFrame = document.createElement('div')
    pageFrame.setAttribute(SCROLL_SURFACE_ATTR, 'y')
    pageFrame.style.overflowY = 'auto'

    const tabRail = document.createElement('div')
    tabRail.setAttribute(SCROLL_SURFACE_ATTR, 'x')
    tabRail.style.overflowX = 'auto'

    const tabBtn = document.createElement('button')
    tabRail.appendChild(tabBtn)
    pageFrame.appendChild(tabRail)
    document.body.appendChild(pageFrame)

    mockBoxMetrics(pageFrame, {
      rect: makeRect(0, 0, 400, 500),
      clientHeight: 500,
      scrollHeight: 2000,
      scrollTop: 100,
      scrollLeft: 0,
    })
    mockBoxMetrics(tabRail, {
      rect: makeRect(550, 0, 320, 44),
      clientWidth: 320,
      scrollWidth: 960,
      scrollTop: 0,
      scrollLeft: 0,
    })
    mockBoxMetrics(tabBtn, { rect: makeRect(550, 340, 80, 44) })

    expect(
      scrollElementIntoClosestSurface(tabBtn, { block: 'nearest', inline: 'center' }),
    ).toBe(true)
    // pageFrame scrolled vertically to bring 550..594 into 0..500 => 100 + (594 - 500) = 194
    expect(pageFrame.scrollTop).toBe(194)
    expect(pageFrame.scrollLeft).toBe(0)
    // tabRail scrolled horizontally to center 340..420 in 0..320 => 220
    expect(tabRail.scrollLeft).toBe(220)
    expect(tabRail.scrollTop).toBe(0)
  })

  it('defaults to block: nearest when called without options and stops before unannotated body/html', () => {
    const surface = document.createElement('div')
    surface.setAttribute(SCROLL_SURFACE_ATTR, 'y')
    surface.style.overflowY = 'auto'
    const row = document.createElement('div')
    surface.appendChild(row)
    document.body.appendChild(surface)

    mockBoxMetrics(surface, {
      rect: makeRect(0, 0, 300, 200),
      clientHeight: 200,
      scrollHeight: 1000,
      scrollTop: 0,
    })
    mockBoxMetrics(row, { rect: makeRect(250, 0, 300, 40) })

    expect(scrollElementIntoClosestSurface(row)).toBe(true)
    expect(surface.scrollTop).toBe(90)

    // Unannotated tree stops at document.body even if documentElement were somehow marked
    const orphan = document.createElement('div')
    document.body.appendChild(orphan)
    document.documentElement.setAttribute(SCROLL_SURFACE_ATTR, 'y')
    expect(findClosestScrollSurface(orphan, 'y')).toBeNull()
    expect(scrollElementIntoClosestSurface(orphan)).toBe(false)
  })

  it('returns null / false and scrolls nothing when no ancestor declares data-scroll-surface', () => {
    const wrapper = document.createElement('div')
    wrapper.style.overflowY = 'auto'
    const item = document.createElement('div')
    wrapper.appendChild(item)
    document.body.appendChild(wrapper)

    mockBoxMetrics(wrapper, {
      rect: makeRect(0, 0, 300, 200),
      clientHeight: 200,
      scrollHeight: 1000,
      scrollTop: 0,
    })
    mockBoxMetrics(item, { rect: makeRect(500, 0, 300, 40) })

    expect(findClosestScrollSurface(item, 'y')).toBeNull()
    expect(scrollElementIntoClosestSurface(item, { block: 'start' })).toBe(false)
    expect(wrapper.scrollTop).toBe(0)
  })

  it('coalesces simultaneous block and inline updates on a data-scroll-surface="both" container', () => {
    const canvas = document.createElement('div')
    canvas.setAttribute(SCROLL_SURFACE_ATTR, 'both')
    canvas.style.overflow = 'auto'
    const node = document.createElement('div')
    canvas.appendChild(node)
    document.body.appendChild(canvas)

    const scrollToSpy = vi.fn()
    canvas.scrollTo = scrollToSpy
    mockReducedMotion(false)

    mockBoxMetrics(canvas, {
      rect: makeRect(0, 0, 300, 200),
      clientHeight: 200,
      scrollHeight: 1000,
      clientWidth: 300,
      scrollWidth: 1000,
      scrollTop: 0,
      scrollLeft: 0,
    })
    mockBoxMetrics(node, { rect: makeRect(400, 500, 50, 40) })

    expect(
      scrollElementIntoClosestSurface(node, {
        block: 'start',
        inline: 'start',
        behavior: 'smooth',
      }),
    ).toBe(true)
    expect(scrollToSpy).toHaveBeenCalledTimes(1)
    expect(scrollToSpy).toHaveBeenCalledWith({ top: 400, left: 500, behavior: 'smooth' })
  })
})
