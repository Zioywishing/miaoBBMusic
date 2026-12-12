// Shared DOM controls. No application, transport, or framework dependencies.
let sequence = 0
const duration = element => { const raw = getComputedStyle(element).getPropertyValue('--motion-duration').trim(); return (parseFloat(raw) || 0) * (raw.endsWith('ms') ? 1 : 1000) }
const flag = (element, name) => element.hasAttribute(name) && element.getAttribute(name) !== 'false'
function inputLabel(host, control) { control.setAttribute('aria-label', host.getAttribute('aria-label') || host.getAttribute('label') || ''); }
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
  _items = []; active = 0; opened = false
  connectedCallback() {
    if (!this.button) {
      this._items = this._items.length ? this._items : [...this.querySelectorAll('option')].map(option => ({ value: option.value, label: option.textContent, disabled: option.disabled }))
      this.replaceChildren()
      this.button = document.createElement('button'); this.button.type = 'button'; this.button.className = 'ui-select-trigger'; this.button.setAttribute('role', 'combobox'); this.button.setAttribute('aria-haspopup', 'listbox')
      this.label = document.createElement('span'); this.button.append(this.label)
      this.menu = document.createElement('div'); this.menu.className = 'ui-select-menu'; this.menu.id = `m-select-${++sequence}`; this.menu.setAttribute('role', 'listbox'); this.menu.hidden = true
      this.button.setAttribute('aria-controls', this.menu.id)
      this.button.addEventListener('click', () => this.opened ? this.close() : this.open())
      this.button.addEventListener('keydown', event => this.keydown(event))
      this.append(this.button, this.menu)
      this.outside = event => { if (!this.contains(event.target)) this.close() }
      this.reposition = () => { if (this.opened) this.position() }
    }
    document.addEventListener('pointerdown', this.outside)
    window.addEventListener('resize', this.reposition); document.addEventListener('scroll', this.reposition, true)
    this.update()
  }
  disconnectedCallback() { document.removeEventListener('pointerdown', this.outside); window.removeEventListener('resize', this.reposition); document.removeEventListener('scroll', this.reposition, true); this.close() }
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
      option.addEventListener('click', () => this.choose(index)); option.addEventListener('pointermove', () => { this.active = index; this.highlight() })
      return option
    }))
    this.button.setAttribute('aria-expanded', String(this.opened)); if (this.disabled) this.close()
  }
  position() {
    const box = this.button.getBoundingClientRect(), gap = 6, below = innerHeight - box.bottom - gap, above = box.top - gap
    const upwards = below < Math.min(240, this._items.length * 40 + 8) && above > below
    const height = Math.max(32, Math.min(240, upwards ? above : below))
    Object.assign(this.menu.style, { left: `${Math.max(4, Math.min(box.left, innerWidth - Math.max(box.width, 144) - 4))}px`, width: `${Math.min(innerWidth - 8, Math.max(box.width, 144))}px`, maxHeight: `${height}px`, top: upwards ? 'auto' : `${box.bottom + gap}px`, bottom: upwards ? `${innerHeight - box.top + gap}px` : 'auto' })
  }
  highlight() { [...this.menu.children].forEach((item, index) => item.classList.toggle('is-active', index === this.active)); this.button.setAttribute('aria-activedescendant', `${this.menu.id}-${this.active}`); this.menu.children[this.active]?.scrollIntoView?.({ block: 'nearest' }) }
  open() {
    if (this.disabled || !this._items.some(item => !item.disabled)) return
    this.opened = true; this.active = Math.max(0, this._items.findIndex(item => String(item.value) === this.value && !item.disabled)); if (this._items[this.active]?.disabled) this.active = this._items.findIndex(item => !item.disabled)
    clearTimeout(this.closeTimer); this.menu.inert = false; this.menu.hidden = false; this.position(); this.button.setAttribute('aria-expanded', 'true')
    requestAnimationFrame(() => { if (this.opened) { this.menu.classList.add('is-open'); this.highlight() } })
  }
  close() {
    this.opened = false; if (!this.menu) return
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
      if (next >= 0 && next < this._items.length) { this.active = next; this.highlight() }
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
