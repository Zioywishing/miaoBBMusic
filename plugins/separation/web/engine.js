let shared

async function start(context, forget) {
  const response = await fetch(context.assets['compute.worker.mjs'])
  if (!response.ok) throw Error('PLUGIN_WORKER_FETCH_FAILED')
  const url = URL.createObjectURL(new Blob([await response.text()], {type:'text/javascript'}))
  let worker
  try { worker = new Worker(url, {type:'module'}) }
  finally { URL.revokeObjectURL(url) }

  const pending = new Map()
  let sequence = 0, closed = false
  function close(error) {
    closed = true
    worker.terminate()
    for (const entry of pending.values()) {
      entry.cleanup()
      entry.reject(error)
    }
    pending.clear()
    forget()
  }
  function request(method, payload = {}, signal) {
    return new Promise((resolve, reject) => {
      if (closed) throw Error('PLUGIN_COMPUTE_WORKER_CLOSED')
      if (signal?.aborted) throw new DOMException('Cancelled','AbortError')
      const id = ++sequence
      const cancel = () => worker.postMessage({type:'cancel',id})
      const cleanup = () => signal?.removeEventListener('abort',cancel)
      const transfer = []
      if (payload.input) {
        const data = new Float32Array(payload.input.data)
        payload = {...payload,input:{...payload.input,data}}
        transfer.push(data.buffer)
      }
      worker.postMessage({id,method,payload},transfer)
      signal?.addEventListener('abort',cancel,{once:true})
      pending.set(id,{resolve,reject,cleanup})
    })
  }
  worker.onmessage = ({data}) => {
    if (data.type === 'cache-error') return context.publish('cache-error',data.error)
    const entry = pending.get(data.id)
    if (!entry) return
    pending.delete(data.id)
    entry.cleanup()
    if (data.error) entry.reject(data.aborted ? new DOMException('Cancelled','AbortError') : Error(data.error))
    else entry.resolve(data.value)
  }
  worker.onerror = worker.onmessageerror = () => close(Error('PLUGIN_COMPUTE_WORKER_FAILED'))
  try { await request('init',{id:context.id,assets:context.assets,assetHashes:context.assetHashes}) }
  catch (error) { close(error); throw error }
  return {request, async dispose() {
    try { await request('dispose') }
    finally { close(new DOMException('Cancelled','AbortError')) }
  }}
}

export function engine(context) {
  if (!shared) {
    const forget = () => { if (shared === attempt) shared = undefined }
    const attempt = start(context,forget)
    shared = attempt
    attempt.catch(forget)
  }
  return shared
}
export async function disposeEngine() { if (shared) await (await shared).dispose() }
