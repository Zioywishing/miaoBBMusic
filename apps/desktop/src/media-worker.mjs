import { spawn } from 'node:child_process'
import { createInterface } from 'node:readline'

export class MediaWorker {
  #process
  #binary
  #pending = new Map()
  #sequence = 0
  #error
  #closed = false
  #starting
  #exited
  #last = { epoch: 0, state: 'idle', desired: 'paused', positionMs: 0, durationMs: 0, volume: 1, rate: 1, renderedFrames: 0, droppedFrames: 0, audioFramesSubmitted: 0, backend: 'native' }
  onRestart
  constructor(binaryPath) { this.#binary = binaryPath; this.#start() }
  #start() {
    this.#error = undefined
    const child = spawn(this.#binary, [], { stdio: ['pipe', 'pipe', 'pipe'] })
    this.#process = child
    this.#exited = new Promise(resolve => child.once('close', resolve))
    createInterface({ input: child.stdout }).on('line', text => {
      if (child !== this.#process) return
      let response
      try { response = JSON.parse(text) } catch { return }
      const pending = this.#pending.get(response.requestId)
      if (!pending) return
      this.#pending.delete(response.requestId)
      if (response.error) pending.reject(new Error(response.error))
      else { if (response.result?.state) this.#last = response.result; pending.resolve(response.result) }
    })
    const failed = error => {
      if (child !== this.#process) return
      this.#error = error
      this.#last = { ...this.#last, state: 'error', error: error.message }
      for (const request of this.#pending.values()) request.reject(error)
      this.#pending.clear()
      if (child.exitCode === null && !child.killed) child.kill()
    }
    child.stderr.on('data', bytes => process.stderr.write(`[media] ${bytes}`))
    child.once('error', failed)
    child.stdin.on('error', failed)
    child.once('exit', code => failed(new Error(`MEDIA_WORKER_EXITED:${code}`)))
  }
  async request(method, payload = {}) {
    if (this.#closed) throw new Error('MEDIA_WORKER_CLOSED')
    if (this.#error) {
      if (method === 'nativePlayer.snapshot') return this.#last
      if (method === 'nativePlayer.stop') return { ...this.#last, state: 'idle', desired: 'paused' }
      if (method !== 'nativePlayer.open' && method !== 'nativePlayer.runtimeBridge') throw this.#error
      await this.#exited
      this.#start()
      this.#starting = Promise.resolve().then(() => this.onRestart?.())
      try { await this.#starting } finally { this.#starting = undefined }
    } else if (this.#starting && method === 'nativePlayer.open') await this.#starting
    const requestId = ++this.#sequence
    return new Promise((resolve, reject) => {
      this.#pending.set(requestId, { resolve, reject })
      try { this.#process.stdin.write(`${JSON.stringify({ requestId, method, payload })}\n`) }
      catch (error) { this.#pending.delete(requestId); reject(error) }
    })
  }
  async restart() {
    if (this.#closed) throw new Error('MEDIA_WORKER_CLOSED')
    if (this.#process.exitCode === null && !this.#process.killed) this.#process.kill('SIGTERM')
    await this.#exited
    this.#start()
    await this.onRestart?.()
  }
  close() { this.#closed = true; if (this.#process.exitCode === null) this.#process.kill('SIGTERM') }
}
