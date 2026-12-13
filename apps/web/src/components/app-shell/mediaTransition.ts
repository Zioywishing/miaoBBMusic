interface Artwork { url: string; width: number; height: number }
interface Anchor { element: HTMLElement; key: string; kind: string; rect: DOMRect; clip: { top: number; right: number; bottom: number; left: number }; radius: string; player: boolean; url?: string; artwork?: Artwork }

function anchors(page: HTMLElement): Anchor[] {
  const seen = new Set<string>()
  return [...page.querySelectorAll<HTMLElement>('[data-media-key]')].flatMap(element => {
    const key = element.dataset.mediaKey
    const kind = element.dataset.mediaKind ?? 'preview'
    const dedupeKey = `${key ?? ''}::${kind}`
    if (!key || seen.has(dedupeKey)) return []
    const rect = element.getBoundingClientRect()
    const viewport = page.getBoundingClientRect()
    // Cached lists can contain the matching item outside their restored viewport.
    if (!rect.width || !rect.height || rect.bottom <= Math.max(0, viewport.top) || rect.top >= Math.min(innerHeight, viewport.bottom) || rect.right <= 0 || rect.left >= innerWidth) return []
    seen.add(dedupeKey)
    const image = element.querySelector('img')
    return [{ element, key, kind, rect, radius: getComputedStyle(element).borderTopLeftRadius, player: kind === 'player',
      clip: { top: Math.max(0, rect.top, viewport.top), right: Math.min(innerWidth, rect.right, viewport.right), bottom: Math.min(innerHeight, rect.bottom, viewport.bottom), left: Math.max(0, rect.left, viewport.left) },
      url: image?.currentSrc || image?.src,
      artwork: image?.complete && image.naturalWidth ? { url: image.currentSrc || image.src, width: image.naturalWidth, height: image.naturalHeight } : undefined }]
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
    // Resource/proxy URLs may differ for the same media identity across providers.
    if (!artwork || (!source.player && !source.artwork)) return
    artworks.delete(source.key)
    artworks.set(source.key, artwork)
    if (artworks.size > 24) artworks.delete(artworks.keys().next().value!)

    const overlay = document.createElement('div'), image = document.createElement('img')
    overlay.className = 'media-transition'
    overlay.setAttribute('aria-hidden', 'true')
    overlay.inert = true
    Object.assign(overlay.style, { position: 'fixed', inset: '0', zIndex: '10000', pointerEvents: 'none', overflow: 'hidden', background: source.player || target.player ? '#000' : getComputedStyle(target.element).backgroundColor })
    image.src = artwork.url
    image.alt = ''
    Object.assign(image.style, { position: 'absolute', left: '0', top: '0', width: `${artwork.width}px`, height: `${artwork.height}px`, maxWidth: 'none', transformOrigin: '0 0' })
    overlay.append(image)
    document.body.append(overlay)
    const clip = ({ clip, radius }: Anchor) => `inset(${clip.top}px ${innerWidth - clip.right}px ${innerHeight - clip.bottom}px ${clip.left}px round ${radius})`
    const transform = ({ rect, player }: Anchor) => {
      const scale = (player ? Math.min : Math.max)(rect.width / artwork.width, rect.height / artwork.height)
      return `translate(${rect.x + (rect.width - artwork.width * scale) / 2}px, ${rect.y + (rect.height - artwork.height * scale) / 2}px) scale(${scale})`
    }
    const smoothTiming: KeyframeAnimationOptions = { ...timing, easing: 'cubic-bezier(0.22, 1, 0.36, 1)' }
    const animations = [
      overlay.animate([{ clipPath: clip(source) }, { clipPath: clip(target) }], smoothTiming),
      image.animate([{ transform: transform(source) }, { transform: transform(target) }], smoothTiming),
    ]
    if (source.player || target.player) animations.push(overlay.animate(target.player
      ? [{ opacity: 1, offset: 0 }, { opacity: 1, offset: .7 }, { opacity: 0, offset: 1 }]
      : [{ opacity: 0, offset: 0 }, { opacity: 1, offset: .3 }, { opacity: 1, offset: 1 }], smoothTiming))
    // A live video surface stays visible under the departing poster.
    const hidden = [source, target].filter(anchor => !anchor.player).map(anchor => ({ element: anchor.element, visibility: anchor.element.style.visibility }))
    for (const { element } of hidden) element.style.visibility = 'hidden'
    return { cancel() {
      for (const animation of animations) animation.cancel()
      for (const { element, visibility } of hidden) element.style.visibility = visibility
      overlay.remove()
    } }
  }
}
