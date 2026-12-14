// Shared DOM controls. No application, transport, or framework dependencies.
let sequence = 0
const duration = element => { const raw = getComputedStyle(element).getPropertyValue('--motion-duration').trim(); return (parseFloat(raw) || 0) * (raw.endsWith('ms') ? 1 : 1000) }
const flag = (element, name) => element.hasAttribute(name) && element.getAttribute(name) !== 'false'
function inputLabel(host, control) { control.setAttribute('aria-label', host.getAttribute('aria-label') || host.getAttribute('label') || ''); }
function readSelectTopClearance(host) {
  if (typeof document === 'undefined' || typeof getComputedStyle !== 'function') return 8
  if (host.closest?.('dialog, .player-view.is-fullscreen')) return 8
  const topbar = document.querySelector('.shell:not(.immersive) > .topbar')
  if (!topbar) return 8
  const style = getComputedStyle(topbar)
  if (style.display === 'none' || style.visibility === 'hidden') return 8
  const rect = topbar.getBoundingClientRect()
  if (rect.height > 0 && rect.bottom > 0) return Math.max(56, Math.round(rect.bottom) + 8)
  return 8
}
function readSelectBottomClearance(host, vh) {
  if (typeof document === 'undefined' || typeof getComputedStyle !== 'function') return 0
  if (host.closest?.('dialog, .player-view.is-fullscreen')) return 0
  let clearance = 0
  for (const selector of ['[data-testid="mini-player-bar"]', '.mini-player-bar', '[data-testid="phone-bottom-nav"]:not(.is-hidden)']) {
    const el = document.querySelector(selector)
    if (!el) continue
    const style = getComputedStyle(el)
    if (style.display === 'none' || style.visibility === 'hidden' || style.opacity === '0') continue
    const rect = el.getBoundingClientRect()
    if (rect.height > 0 && rect.top < vh) clearance = Math.max(clearance, Math.max(0, vh - rect.top))
  }
  const chromeHost = document.querySelector('.shell') || document.documentElement
  const raw = getComputedStyle(chromeHost).getPropertyValue('--bottom-chrome-offset').trim()
  if (raw && raw !== '0' && raw !== '0px') {
    if (/^-?\d+(\.\d+)?px$/i.test(raw)) {
      const direct = Number.parseFloat(raw)
      if (Number.isFinite(direct) && direct > 0) clearance = Math.max(clearance, direct)
    } else if (document.body) {
      const probe = document.createElement('div')
      probe.style.cssText = 'position:fixed;visibility:hidden;pointer-events:none;height:var(--bottom-chrome-offset,0px);top:-9999px;'
      const mountHost = chromeHost === document.documentElement ? document.body : chromeHost
      mountHost.appendChild(probe)
      const px = Number.parseFloat(getComputedStyle(probe).height) || 0
      probe.remove()
      if (Number.isFinite(px) && px > 0) clearance = Math.max(clearance, px)
    }
  }
  return Math.min(clearance, Math.max(0, vh - 120))
}
class Toggle extends HTMLElement {
  static observedAttributes = ['checked', 'disabled', 'aria-label', 'label']
  connectedCallback() {
    if (this.control) return
    this.control = document.createElement('input'); this.control.type = 'checkbox'; this.control.className = 'ui-toggle'
    if (this.localName === 'm-switch') this.control.setAttribute('role', 'switch')
    this.control.addEventListener('change', () => { this.checked = this.control.checked })
    this.append(this.control); this.update()
  }
  attributeChangedCallback() { this.update() }
  update() { if (!this.control) return; this.control.checked = this.checked; this.control.disabled = this.disabled; inputLabel(this, this.control) }
  get checked() { return flag(this, 'checked') } set checked(value) { this.toggleAttribute('checked', Boolean(value)) }
  get disabled() { return flag(this, 'disabled') } set disabled(value) { this.toggleAttribute('disabled', Boolean(value)) }
  focus(options) { this.control?.focus(options) }
}
class Checkbox extends Toggle {}
class Slider extends HTMLElement {
  static observedAttributes = ['value', 'min', 'max', 'step', 'disabled', 'aria-label']
  connectedCallback() {
    if (this.control) return
    this.control = document.createElement('input'); this.control.type = 'range'; this.control.className = 'ui-range'
    this.control.addEventListener('input', () => { this.value = this.control.value })
    this.append(this.control); this.update()
  }
  attributeChangedCallback() { this.update() }
  update() {
    if (!this.control) return
    for (const [name, fallback] of [['min', '0'], ['max', '1'], ['step', '.01']]) this.control.setAttribute(name, this.getAttribute(name) ?? fallback)
    this.control.value = this.value; this.control.disabled = this.disabled; inputLabel(this, this.control)
    const min = Number(this.control.min), max = Number(this.control.max)
    this.control.style.setProperty('--ui-value', `${max > min ? Math.max(0, Math.min(100, (Number(this.control.value) - min) / (max - min) * 100)) : 0}%`)
  }
  get value() { return this.getAttribute('value') ?? '0' } set value(value) { this.setAttribute('value', String(value)) }
  get disabled() { return flag(this, 'disabled') } set disabled(value) { this.toggleAttribute('disabled', Boolean(value)) }
  focus(options) { this.control?.focus(options) }
}
class Select extends HTMLElement {
  static observedAttributes = ['value', 'disabled', 'aria-label', 'placeholder']
  _items = []; active = 0; opened = false; scrollBound = false; openedAt = 0
  connectedCallback() {
    if (!this.button) {
      this._items = this._items.length ? this._items : [...this.querySelectorAll('option')].map(option => ({ value: option.value, label: option.textContent, disabled: option.disabled }))
      this.replaceChildren()
      this.button = document.createElement('button'); this.button.type = 'button'; this.button.className = 'ui-select-trigger'; this.button.setAttribute('role', 'combobox'); this.button.setAttribute('aria-haspopup', 'listbox')
      this.label = document.createElement('span'); this.button.append(this.label)
      this.menu = document.createElement('div'); this.menu.className = 'ui-select-menu'; this.menu.id = `m-select-${++sequence}`; this.menu.setAttribute('role', 'listbox'); this.menu.setAttribute('data-scroll-surface', 'y'); this.menu.hidden = true
      this.button.setAttribute('aria-controls', this.menu.id)
      this.button.addEventListener('click', () => this.opened ? this.close() : this.open())
      this.button.addEventListener('keydown', event => this.keydown(event))
      this.append(this.button, this.menu)
      this.outside = event => { if (!this.contains(event.target)) this.close() }
      this.onScroll = event => {
        if (!this.opened) return
        if (event.target instanceof Node && this.menu?.contains(event.target)) return
        if (performance.now() - this.openedAt < 220) {
          this.position()
          return
        }
        this.close()
      }
      this.reposition = () => { if (this.opened) this.position() }
    }
    document.addEventListener('pointerdown', this.outside)
    window.addEventListener('resize', this.reposition)
    this.update()
  }
  disconnectedCallback() {
    document.removeEventListener('pointerdown', this.outside)
    window.removeEventListener('resize', this.reposition)
    this.unbindScroll()
    this.close()
  }
  bindScroll() {
    if (this.scrollBound) return
    this.scrollBound = true
    document.addEventListener('scroll', this.onScroll, { capture: true, passive: true })
  }
  unbindScroll() {
    if (!this.scrollBound) return
    this.scrollBound = false
    document.removeEventListener('scroll', this.onScroll, { capture: true })
  }
  attributeChangedCallback() { this.update() }
  get value() { return this.getAttribute('value') ?? '' } set value(value) { this.setAttribute('value', String(value)) }
  get disabled() { return flag(this, 'disabled') } set disabled(value) { this.toggleAttribute('disabled', Boolean(value)) }
  get items() { return this._items } set items(value) { this._items = value ?? []; this.update() }
  update() {
    if (!this.button) return
    this.button.disabled = this.disabled; inputLabel(this, this.button)
    this.label.textContent = this._items.find(item => String(item.value) === this.value)?.label ?? this.getAttribute('placeholder') ?? '请选择'
    this.menu.replaceChildren(...this._items.map((item, index) => {
      const option = document.createElement('button'); option.type = 'button'; option.className = 'ui-select-option'; option.id = `${this.menu.id}-${index}`; option.tabIndex = -1
      option.setAttribute('role', 'option'); option.setAttribute('aria-selected', String(String(item.value) === this.value)); option.textContent = item.label; option.disabled = Boolean(item.disabled)
      option.classList.toggle('is-active', index === this.active)
      option.addEventListener('click', () => this.choose(index)); option.addEventListener('pointermove', () => { if (this.active !== index) { this.active = index; this.highlight(false) } })
      return option
    }))
    this.button.setAttribute('aria-expanded', String(this.opened)); if (this.disabled) this.close()
  }
  position() {
    const box = this.button.getBoundingClientRect()
    const gap = 6
    const margin = 8
    const vw = window.innerWidth || 1024
    const vh = window.innerHeight || 768
    const topMin = readSelectTopClearance(this)
    const bottomClearance = readSelectBottomClearance(this, vh)
    const usableBottom = Math.max(topMin + 40, vh - bottomClearance - margin)
    const below = Math.max(0, usableBottom - box.bottom - gap)
    const above = Math.max(0, box.top - topMin - gap)
    const maxMenuHeight = 320
    const needed = Math.min(maxMenuHeight, this._items.length * 40 + 8)
    const upwards = below < needed && above > below
    const height = Math.max(32, Math.min(maxMenuHeight, upwards ? above : below))
    const width = Math.min(Math.max(0, vw - margin * 2), Math.max(box.width, 144))
    const left = Math.max(margin, Math.min(box.left, vw - width - margin))
    if (upwards) {
      const rawBottom = vh - box.top + gap
      const maxBottom = Math.max(bottomClearance + margin, vh - topMin - height)
      const bottom = Math.max(bottomClearance + margin, Math.min(rawBottom, maxBottom))
      Object.assign(this.menu.style, { left: `${left}px`, width: `${width}px`, maxHeight: `${height}px`, top: 'auto', bottom: `${bottom}px` })
    } else {
      const maxTop = Math.max(topMin, usableBottom - height)
      const top = Math.max(topMin, Math.min(box.bottom + gap, maxTop))
      Object.assign(this.menu.style, { left: `${left}px`, width: `${width}px`, maxHeight: `${height}px`, top: `${top}px`, bottom: 'auto' })
    }
  }
  highlight(shouldScroll = false) {
    [...this.menu.children].forEach((item, index) => item.classList.toggle('is-active', index === this.active))
    this.button.setAttribute('aria-activedescendant', `${this.menu.id}-${this.active}`)
    if (!shouldScroll) return
    const option = this.menu.children[this.active]
    if (option && this.menu.scrollHeight > this.menu.clientHeight) {
      const top = option.offsetTop
      const bottom = top + option.offsetHeight
      if (top < this.menu.scrollTop) this.menu.scrollTop = top
      else if (bottom > this.menu.scrollTop + this.menu.clientHeight) this.menu.scrollTop = bottom - this.menu.clientHeight
    }
  }
  open() {
    if (this.disabled || !this._items.some(item => !item.disabled)) return
    this.opened = true; this.openedAt = performance.now(); this.active = Math.max(0, this._items.findIndex(item => String(item.value) === this.value && !item.disabled)); if (this._items[this.active]?.disabled) this.active = this._items.findIndex(item => !item.disabled)
    clearTimeout(this.closeTimer); this.menu.inert = false; this.menu.hidden = false; this.position(); this.bindScroll(); this.button.setAttribute('aria-expanded', 'true')
    requestAnimationFrame(() => { if (this.opened) { this.menu.classList.add('is-open'); this.highlight(true) } })
  }
  close() {
    this.opened = false; this.unbindScroll(); if (!this.menu) return
    clearTimeout(this.closeTimer); this.menu.classList.remove('is-open'); this.menu.inert = true
    this.button.setAttribute('aria-expanded', 'false'); this.button.removeAttribute('aria-activedescendant')
    const time = this.isConnected ? duration(this) : 0
    if (time && !this.menu.hidden) this.closeTimer = setTimeout(() => { if (!this.opened) this.menu.hidden = true }, time)
    else this.menu.hidden = true
  }
  choose(index) { if (this._items[index]?.disabled) return; this.value = this._items[index].value; this.close(); this.button.focus({ preventScroll: true }); this.dispatchEvent(new Event('change', { bubbles: true })) }
  keydown(event) {
    if (event.key === 'Tab' && this.opened) { this.close(); return }
    if (event.key === 'Escape' && this.opened) { event.preventDefault(); event.stopPropagation(); this.close(); return }
    if (['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(event.key)) {
      event.preventDefault(); event.stopPropagation(); if (!this.opened) { this.open(); return }
      const direction = event.key === 'ArrowUp' || event.key === 'End' ? -1 : 1
      let next = event.key === 'Home' ? 0 : event.key === 'End' ? this._items.length - 1 : this.active + direction
      while (next >= 0 && next < this._items.length && this._items[next].disabled) next += direction
      if (next >= 0 && next < this._items.length) { this.active = next; this.highlight(true) }
    } else if ((event.key === 'Enter' || event.key === ' ') && this.opened) { event.preventDefault(); event.stopPropagation(); this.choose(this.active) }
  }
  focus(options) { this.button?.focus(options) }
}
class Segmented extends HTMLElement {
  static observedAttributes = ['value', 'disabled', 'aria-label']
  _items = []
  connectedCallback() { this.setAttribute('role', 'group'); this.update() }
  attributeChangedCallback() { this.update() }
  get items() { return this._items } set items(value) { this._items = value ?? []; this.update() }
  get value() { return this.getAttribute('value') ?? '' } set value(value) { this.setAttribute('value', String(value)) }
  get disabled() { return flag(this, 'disabled') } set disabled(value) { this.toggleAttribute('disabled', Boolean(value)) }
  update() {
    if (!this.isConnected) return
    const items = this._items
    const value = this.value
    const disabled = this.disabled
    while (this.children.length > items.length) this.lastElementChild?.remove()
    for (let index = 0; index < items.length; index++) {
      const item = items[index]
      let button = this.children[index]
      if (!button || button.tagName !== 'BUTTON') {
        button = document.createElement('button')
        button.type = 'button'
        button.className = 'ui-segment'
        if (this.children[index]) this.replaceChild(button, this.children[index])
        else this.append(button)
      }
      const label = String(item.label ?? '')
      if (button.textContent !== label) button.textContent = label
      const isDisabled = disabled || Boolean(item.disabled)
      if (button.disabled !== isDisabled) button.disabled = isDisabled
      const pressed = String(String(item.value) === value)
      if (button.getAttribute('aria-pressed') !== pressed) button.setAttribute('aria-pressed', pressed)
      button.onclick = () => { this.value = item.value; this.dispatchEvent(new Event('change', { bubbles: true })) }
    }
  }
}
class Accordion extends HTMLElement {
  static observedAttributes = ['open', 'label']
  connectedCallback() {
    if (this.button) return
    const children = [...this.childNodes]
    this.button = document.createElement('button'); this.button.type = 'button'; this.button.className = 'ui-accordion-trigger'
    this.content = document.createElement('div'); this.content.className = 'ui-accordion-content'; this.content.id = `m-accordion-${++sequence}`
    const inner = document.createElement('div'); inner.className = 'ui-accordion-inner'; inner.append(...children); this.content.append(inner)
    this.button.setAttribute('aria-controls', this.content.id); this.button.onclick = () => { this.open = !this.open; this.dispatchEvent(new Event('toggle')) }
    this.append(this.button, this.content); this.update(false)
  }
  get open() { return flag(this, 'open') } set open(value) { this.toggleAttribute('open', Boolean(value)) }
  attributeChangedCallback() { this.update(true) }
  update(animate) {
    if (!this.button) return
    this.button.textContent = this.getAttribute('label') ?? ''; this.button.setAttribute('aria-label', this.getAttribute('label') ?? ''); this.button.setAttribute('aria-expanded', String(this.open))
    const start = this.content.getBoundingClientRect().height; this.animation?.cancel(); this.content.hidden = false
    const end = this.open ? this.content.scrollHeight : 0, css = getComputedStyle(this), raw = css.getPropertyValue('--motion-duration').trim(), duration = parseFloat(raw) * (raw.endsWith('ms') ? 1 : 1000) || 0
    if (animate && duration && this.content.animate) { this.animation = this.content.animate([{ height: `${start}px`, opacity: this.open ? 0 : 1 }, { height: `${end}px`, opacity: this.open ? 1 : 0 }], { duration, easing: css.getPropertyValue('--motion-easing').trim() || 'ease' }); this.animation.onfinish = () => { this.content.hidden = !this.open } }
    else this.content.hidden = !this.open
  }
  disconnectedCallback() { this.animation?.cancel() }
}
export function registerUI(registry = customElements) {
  for (const [name, control] of Object.entries({ 'm-switch': Toggle, 'm-checkbox': Checkbox, 'm-slider': Slider, 'm-select': Select, 'm-segmented': Segmented, 'm-accordion': Accordion })) if (!registry.get(name)) registry.define(name, control)
}
registerUI()
