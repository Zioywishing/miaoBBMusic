interface Artwork { url: string; width: number; height: number }
interface ViewportBounds { top: number; right: number; bottom: number; left: number }
interface Anchor {
  element: HTMLElement
  key: string
  kind: string
  rect: DOMRect
  viewport: ViewportBounds
  radius: string
  player: boolean
  live: boolean
  url?: string
  artwork?: Artwork
}

const EASE_X1 = 0.22
const EASE_X2 = 0.36
const PROGRESS_SAMPLES = 32
const TAIL_T_SAMPLES = [0.65, 0.78, 0.88, 0.95]

function cubicBezierAxis(u: number, p1: number, p2: number): number {
  const inv = 1 - u
  return 3 * inv * inv * u * p1 + 3 * inv * u * u * p2 + u * u * u
}

function solveBezierUForTime(t: number): number {
  let lo = 0
  let hi = 1
  for (let i = 0; i < 16; i++) {
    const mid = (lo + hi) * 0.5
    if (cubicBezierAxis(mid, EASE_X1, EASE_X2) < t) lo = mid
    else hi = mid
  }
  return (lo + hi) * 0.5
}

// Precompute exact (offset, progress) samples for cubic-bezier(0.22, 1, 0.36, 1).
// Because y1 = y2 = 1, B_y(u) = 1 - (1 - u)^3 has exact closed-form inverse u = 1 - cbrt(1 - p).
const EASING_SAMPLES: ReadonlyArray<{ offset: number; progress: number }> = (() => {
  const points: Array<{ offset: number; progress: number }> = []
  for (let i = 0; i <= PROGRESS_SAMPLES; i++) {
    const progress = i / PROGRESS_SAMPLES
    const u = i === PROGRESS_SAMPLES ? 1 : 1 - Math.cbrt(1 - progress)
    const offset = i === 0 ? 0 : i === PROGRESS_SAMPLES ? 1 : cubicBezierAxis(u, EASE_X1, EASE_X2)
    points.push({ offset, progress })
  }
  for (const t of TAIL_T_SAMPLES) {
    const u = solveBezierUForTime(t)
    const inv = 1 - u
    points.push({ offset: t, progress: 1 - inv * inv * inv })
  }
  points.sort((a, b) => a.offset - b.offset)
  const deduped: Array<{ offset: number; progress: number }> = []
  for (const pt of points) {
    const prev = deduped[deduped.length - 1]
    if (!prev || pt.offset - prev.offset > 1e-4 || pt.offset === 1) {
      deduped.push(pt)
    }
  }
  deduped[0] = { offset: 0, progress: 0 }
  deduped[deduped.length - 1] = { offset: 1, progress: 1 }
  return deduped
})()

function lerp(start: number, end: number, p: number): number {
  return start + (end - start) * p
}

function anchors(page: HTMLElement): Anchor[] {
  const seen = new Set<string>()
  return [...page.querySelectorAll<HTMLElement>('[data-media-key]')].flatMap(element => {
    const key = element.dataset.mediaKey
    const kind = element.dataset.mediaKind ?? 'preview'
    const dedupeKey = `${key ?? ''}::${kind}`
    if (!key || seen.has(dedupeKey)) return []
    const rect = element.getBoundingClientRect()
    const pageRect = page.getBoundingClientRect()
    // Cached lists can contain the matching item outside their restored viewport.
    if (!rect.width || !rect.height || rect.bottom <= Math.max(0, pageRect.top) || rect.top >= Math.min(innerHeight, pageRect.bottom) || rect.right <= 0 || rect.left >= innerWidth) return []
    seen.add(dedupeKey)
    const image = element.querySelector('img')
    return [{
      element,
      key,
      kind,
      rect,
      viewport: {
        top: Math.max(0, pageRect.top),
        right: Math.min(innerWidth, pageRect.right),
        bottom: Math.min(innerHeight, pageRect.bottom),
        left: Math.max(0, pageRect.left),
      },
      radius: getComputedStyle(element).borderTopLeftRadius,
      player: kind === 'player',
      live: element.dataset.mediaLive === 'true',
      url: image?.currentSrc || image?.src,
      artwork: image?.complete && image.naturalWidth ? { url: image.currentSrc || image.src, width: image.naturalWidth, height: image.naturalHeight } : undefined,
    }]
  })
}

/** Connect presentations by media identity, without knowing routes or providers. */
export function createMediaTransition() {
  const artworks = new Map<string, Artwork>()
  return (previous: HTMLElement, next: HTMLElement, timing: KeyframeAnimationOptions) => {
    const sources = anchors(previous), targets = anchors(next)
    const source = sources.find(candidate => targets.some(target => target.key === candidate.key && target.kind !== candidate.kind))
    const target = source && targets.find(candidate => candidate.key === source.key && candidate.kind !== source.kind)
    if (!source || !target) return
    const artwork = source.artwork ?? target.artwork ?? artworks.get(source.key)
    const sourceLive = source.player || source.live
    const targetLive = target.player || target.live
    // Resource/proxy URLs may differ for the same media identity across providers.
    if (!artwork || (!sourceLive && !source.artwork)) return
    artworks.delete(source.key)
    artworks.set(source.key, artwork)
    if (artworks.size > 24) artworks.delete(artworks.keys().next().value!)

    // Static outer viewport clip wrapper (never animated) clips partially scrolled cards cleanly.
    const vpTop = Math.max(0, Math.min(source.viewport.top, target.viewport.top))
    const vpLeft = Math.max(0, Math.min(source.viewport.left, target.viewport.left))
    const vpRight = Math.min(innerWidth, Math.max(source.viewport.right, target.viewport.right))
    const vpBottom = Math.min(innerHeight, Math.max(source.viewport.bottom, target.viewport.bottom))

    const baseW = Math.max(1, source.rect.width, target.rect.width)
    const baseH = Math.max(1, source.rect.height, target.rect.height)

    const overlay = document.createElement('div')
    const card = document.createElement('div')
    const image = document.createElement('img')

    overlay.className = 'media-transition'
    overlay.setAttribute('aria-hidden', 'true')
    overlay.inert = true
    Object.assign(overlay.style, {
      position: 'fixed',
      top: `${vpTop}px`,
      left: `${vpLeft}px`,
      width: `${Math.max(0, vpRight - vpLeft)}px`,
      height: `${Math.max(0, vpBottom - vpTop)}px`,
      zIndex: '10000',
      pointerEvents: 'none',
      overflow: 'hidden',
    })

    card.className = 'media-transition-card'
    Object.assign(card.style, {
      position: 'absolute',
      left: '0',
      top: '0',
      width: `${baseW}px`,
      height: `${baseH}px`,
      overflow: 'hidden',
      borderRadius: target.player ? '0px' : (target.radius || source.radius || '0px'),
      background: sourceLive || targetLive ? '#000' : getComputedStyle(target.element).backgroundColor,
      transformOrigin: '0 0',
      willChange: 'transform',
      opacity: sourceLive ? '0' : '1',
    })

    image.src = artwork.url
    image.alt = ''
    Object.assign(image.style, {
      position: 'absolute',
      left: '0',
      top: '0',
      width: `${artwork.width}px`,
      height: `${artwork.height}px`,
      maxWidth: 'none',
      transformOrigin: '0 0',
      willChange: 'transform',
    })

    card.append(image)
    overlay.append(card)
    document.body.append(overlay)

    const srcImgScale = (source.player ? Math.min : Math.max)(source.rect.width / artwork.width, source.rect.height / artwork.height)
    const dstImgScale = (target.player ? Math.min : Math.max)(target.rect.width / artwork.width, target.rect.height / artwork.height)

    const cardKeyframes: Keyframe[] = []
    const imageKeyframes: Keyframe[] = []

    // Both card and image animate ONLY transform on identical sampled offsets so both
    // execute in GPU compositor lockstep with zero clip/image detachment mid-flight.
    for (const { offset, progress } of EASING_SAMPLES) {
      const x = lerp(source.rect.left, target.rect.left, progress)
      const y = lerp(source.rect.top, target.rect.top, progress)
      const w = Math.max(1, lerp(source.rect.width, target.rect.width, progress))
      const h = Math.max(1, lerp(source.rect.height, target.rect.height, progress))
      const csx = w / baseW
      const csy = h / baseH
      const imgScale = lerp(srcImgScale, dstImgScale, progress)
      const localLeft = ((w - artwork.width * imgScale) * 0.5) / csx
      const localTop = ((h - artwork.height * imgScale) * 0.5) / csy
      const localScaleX = imgScale / csx
      const localScaleY = imgScale / csy

      cardKeyframes.push({
        offset,
        transform: `translate3d(${x - vpLeft}px, ${y - vpTop}px, 0) scale(${csx}, ${csy})`,
      })
      imageKeyframes.push({
        offset,
        transform: `translate3d(${localLeft}px, ${localTop}px, 0) scale(${localScaleX}, ${localScaleY})`,
      })
    }

    const linearTiming: KeyframeAnimationOptions = { ...timing, easing: 'linear' }
    const smoothTiming: KeyframeAnimationOptions = { ...timing, easing: 'cubic-bezier(0.22, 1, 0.36, 1)' }
    const animations = [
      card.animate(cardKeyframes, linearTiming),
      image.animate(imageKeyframes, linearTiming),
    ]
    if (sourceLive && targetLive) {
      animations.push(card.animate(
        [{ opacity: 0, offset: 0 }, { opacity: 1, offset: .3 }, { opacity: 1, offset: .7 }, { opacity: 0, offset: 1 }],
        smoothTiming,
      ))
    } else if (targetLive) {
      animations.push(card.animate(
        [{ opacity: 1, offset: 0 }, { opacity: 1, offset: .7 }, { opacity: 0, offset: 1 }],
        smoothTiming,
      ))
    } else if (sourceLive) {
      animations.push(card.animate(
        [{ opacity: 0, offset: 0 }, { opacity: 1, offset: .3 }, { opacity: 1, offset: 1 }],
        smoothTiming,
      ))
    }

    // A live video surface stays visible under the departing poster.
    const hidden = [source, target]
      .filter(anchor => !anchor.player && !anchor.live)
      .map(anchor => ({ element: anchor.element, visibility: anchor.element.style.visibility }))
    for (const { element } of hidden) element.style.visibility = 'hidden'

    return { cancel() {
      for (const animation of animations) animation.cancel()
      for (const { element, visibility } of hidden) element.style.visibility = visibility
      overlay.remove()
    } }
  }
}
