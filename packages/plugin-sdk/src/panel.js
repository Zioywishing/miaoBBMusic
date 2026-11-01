// This script is bundled into plugin-owned HTML. It has no application imports.
const pending = new Map()
let port
let sequence = 0
let connected
const ready = new Promise(resolve => { connected = resolve })
window.addEventListener('message', event => {
  if (event.source !== parent || event.data?.type !== 'miaobb:connect' || !event.ports[0]) return
  port?.close()
  port = event.ports[0]
  port.onmessage = ({ data }) => {
    const item = pending.get(data.id)
    if (!item) return
    pending.delete(data.id)
    if (data.error) item.reject(new Error(data.error))
    else item.resolve(data.value)
  }
  port.start()
  connected(event.data.context ?? { mode: 'settings' })
})
export async function request(method, payload = {}) {
  await ready
  const id = ++sequence
  return new Promise((resolve, reject) => {
    pending.set(id, { resolve, reject })
    port.postMessage({ id, method, payload })
  })
}

// Events are coalesced invalidations; reread the public API for current values.
// Abort stops the subscription after the pending long-poll returns.
export async function subscribe(topics, callback, { signal } = {}) {
  let after = 0
  while (!signal?.aborted) {
    const update = await request('plugin.events.wait', { topics, after, waitMs: 25000 })
    if (signal?.aborted) return
    after = update.cursor
    if (update.resnapshot || update.items.length) await callback(update)
  }
}

export async function panelContext() { return ready }
