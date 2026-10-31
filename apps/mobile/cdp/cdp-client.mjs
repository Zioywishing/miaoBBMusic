const delay = (milliseconds) => new Promise((resolve) => setTimeout(resolve, milliseconds))

async function discoverTarget(endpoint, timeout) {
  const startedAt = Date.now()
  let lastError
  while (Date.now() - startedAt < timeout) {
    try {
      const response = await fetch(`${endpoint}/json/list`)
      if (!response.ok) throw new Error(`HTTP ${response.status}`)
      const pages = (await response.json()).filter((candidate) => candidate.type === 'page')
      const target = pages.find((candidate) => candidate.url.startsWith('http://127.0.0.1:'))
        ?? pages.find((candidate) => candidate.url.includes('/flutter_assets/assets/web/index.html'))
        ?? pages[0]
      if (target?.webSocketDebuggerUrl) return target
    } catch (error) {
      lastError = error
    }
    await delay(500)
  }
  throw new Error(`No debuggable Flutter WebView target at ${endpoint}${lastError ? `: ${lastError.message}` : ''}`)
}

export async function connectPage(endpoint, timeout) {
  const target = await discoverTarget(endpoint, timeout)
  const socket = new WebSocket(target.webSocketDebuggerUrl)
  const pending = new Map()
  const errors = []
  let sequence = 0

  socket.addEventListener('message', (event) => {
    const message = JSON.parse(event.data)
    if (message.id) {
      const request = pending.get(message.id)
      if (!request) return
      pending.delete(message.id)
      if (message.error) request.reject(new Error(`${message.error.message}: ${JSON.stringify(message.error.data ?? {})}`))
      else request.resolve(message.result)
      return
    }
    if (message.method === 'Runtime.exceptionThrown') {
      errors.push(message.params.exceptionDetails?.exception?.description ?? message.params.exceptionDetails?.text ?? 'Runtime exception')
    }
    if (message.method === 'Runtime.consoleAPICalled' && message.params.type === 'error') {
      errors.push(message.params.args.map((argument) => argument.value ?? argument.description ?? '').join(' '))
    }
  })

  await new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error('CDP WebSocket connection timed out')), timeout)
    socket.addEventListener('open', () => { clearTimeout(timer); resolve() }, { once: true })
    socket.addEventListener('error', () => { clearTimeout(timer); reject(new Error('CDP WebSocket connection failed')) }, { once: true })
  })

  async function send(method, params = {}) {
    const id = ++sequence
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        pending.delete(id)
        reject(new Error(`${method} timed out`))
      }, timeout)
      pending.set(id, {
        resolve: (value) => { clearTimeout(timer); resolve(value) },
        reject: (error) => { clearTimeout(timer); reject(error) },
      })
      socket.send(JSON.stringify({ id, method, params }))
    })
  }

  async function evaluate(expression) {
    const result = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true, userGesture: true })
    if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description ?? result.exceptionDetails.text ?? 'Evaluation failed')
    return result.result?.value
  }

  async function flushVue() {
    await evaluate("(() => { const seen = new Set(); const visit = (vnode) => { if (!vnode) return; const component = vnode.component; if (component && !seen.has(component)) { seen.add(component); component.update?.(); visit(component.subTree) } if (Array.isArray(vnode.children)) vnode.children.forEach(visit); visit(vnode.suspense?.activeBranch) }; visit(document.querySelector('#app')?.__vue_app__?._container?._vnode); return true })()")
  }

  async function refreshComponent(componentName) {
    await evaluate(`(() => { let updated = false; const seen = new Set(); const visit = (vnode) => { if (!vnode || updated) return; const component = vnode.component; if (component && !seen.has(component)) { seen.add(component); const name = component.type?.__name ?? component.type?.name; if (name === ${JSON.stringify(componentName)}) { component.update?.(); updated = true; return } visit(component.subTree) } if (Array.isArray(vnode.children)) vnode.children.forEach(visit); visit(vnode.suspense?.activeBranch) }; visit(document.querySelector('#app')?.__vue_app__?._container?._vnode); return updated })()`)
  }

  async function waitFor(expression, label, { forceRender = true } = {}) {
    const startedAt = Date.now()
    let lastError
    while (Date.now() - startedAt < timeout) {
      try {
        if (await evaluate(`Boolean(${expression})`)) return
        if (forceRender) {
          await flushVue()
          if (await evaluate(`Boolean(${expression})`)) return
        }
      } catch (error) {
        lastError = error
      }
      await delay(500)
    }
    throw new Error(`${label} timed out${lastError ? `: ${lastError.message}` : ''}`)
  }

  async function installNativeHelper() {
    await waitFor(
      "window.__miaoNativeReady === true && typeof window.__miaoNativeResolve === 'function'",
      'Flutter Native channel',
      { forceRender: false },
    )
    await evaluate(`(() => {
      if (window.__miaoCdpNativeRequest) return true
      const requests = new Map()
      window.addEventListener('miao-native-response', (event) => {
        const { requestId, response } = event.detail
        const request = requests.get(requestId)
        if (!request) return
        requests.delete(requestId)
        if (response?.error) request.reject(new Error(JSON.stringify(response.error)))
        else request.resolve(response?.resultJson ? JSON.parse(response.resultJson) : undefined)
      })
      let sequence = 0
      window.__miaoCdpNativeRequest = (method, payload = {}, protocolVersion = 1) => new Promise((resolve, reject) => {
        if (!window.MiaoNative || window.__miaoNativeReady !== true) return reject(new Error('Flutter Native channel is not ready'))
        const requestId = 'mobile-cdp-' + Date.now() + '-' + (++sequence)
        requests.set(requestId, { resolve, reject })
        window.MiaoNative.postMessage(JSON.stringify({ protocolVersion, requestId, method, payloadJson: JSON.stringify(payload) }))
      })
      return true
    })()`)
  }

  await send('Runtime.enable')
  await send('Page.enable')
  await installNativeHelper()

  return {
    errors,
    target,
    evaluate,
    flushVue,
    refreshComponent,
    waitFor,
    nativeRequest(method, payload = {}) {
      return evaluate(`window.__miaoCdpNativeRequest(${JSON.stringify(method)}, ${JSON.stringify(payload)})`)
    },
    playbackRequest(method, payload = {}) {
      return evaluate(`window.__miaoCdpNativeRequest(${JSON.stringify(method)}, ${JSON.stringify(payload)}, 2)`)
    },
    async navigateHash(route) {
      await evaluate(`location.hash = ${JSON.stringify(`#${route}`)}`)
      await flushVue()
      await waitFor(`location.hash === ${JSON.stringify(`#${route}`)}`, `navigate ${route}`)
    },
    async reload() {
      await send('Page.reload', { ignoreCache: true })
      await waitFor("document.readyState !== 'loading'", 'reload')
      await installNativeHelper()
    },
    async clickSelector(selector, index = 0) {
      const clicked = await evaluate(`(() => { const element = document.querySelectorAll(${JSON.stringify(selector)})[${index}]; if (!element) return false; element.click(); return true })()`)
      if (!clicked) throw new Error(`Element not found: ${selector}[${index}]`)
      await flushVue()
    },
    async clickByAria(label) {
      const clicked = await evaluate(`(() => { const element = [...document.querySelectorAll('[aria-label]')].find((item) => item.getAttribute('aria-label') === ${JSON.stringify(label)}); if (!element) return false; element.click(); return true })()`)
      if (!clicked) throw new Error(`ARIA element not found: ${label}`)
      await flushVue()
    },
    async clickByText(text, selector = 'button', { forceRender = true } = {}) {
      const clicked = await evaluate(`(() => { const element = [...document.querySelectorAll(${JSON.stringify(selector)})].find((item) => item.textContent.trim() === ${JSON.stringify(text)}); if (!element) return false; element.click(); return true })()`)
      if (!clicked) throw new Error(`Text element not found: ${text}`)
      if (forceRender) await flushVue()
    },
    async fillByAria(label, value) {
      const filled = await evaluate(`(() => { const element = [...document.querySelectorAll('input[aria-label]')].find((item) => item.getAttribute('aria-label') === ${JSON.stringify(label)}); if (!element) return false; const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set; setter.call(element, ${JSON.stringify(value)}); element.dispatchEvent(new InputEvent('input', { bubbles: true, inputType: 'insertText', data: ${JSON.stringify(value)} })); element.dispatchEvent(new Event('change', { bubbles: true })); return true })()`)
      if (!filled) throw new Error(`Input not found: ${label}`)
      await flushVue()
    },
    close() { socket.close() },
  }
}
