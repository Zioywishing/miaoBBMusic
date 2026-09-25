import { spawn } from 'node:child_process'
import { createInterface } from 'node:readline'
import { existsSync } from 'node:fs'

export class NativeSidecarHost {
  #child
  #pending = new Map()
  #sequence = 0
  #closed = false
  #timeout

  constructor({ binaryPath, dataDirectory, mediaExecutable, sourceMode = 'bilibili', requestTimeoutMs = 60_000 }) {
    if (!existsSync(binaryPath)) throw new Error(`Native sidecar not found: ${binaryPath}`)
    if (!Number.isFinite(requestTimeoutMs) || requestTimeoutMs <= 0) throw new Error('INVALID_REQUEST_TIMEOUT')
    this.#timeout = requestTimeoutMs
    const {
      MIAOBB_UVR_EXECUTABLE: _ignoredUvrExecutable,
      MIAOBB_UVR_MODEL: _ignoredUvrModel,
      MIAOBB_MEDIA_EXECUTABLE: _ignoredMediaExecutable,
      ...inheritedEnvironment
    } = process.env
    this.#child = spawn(binaryPath, [], {
      stdio: ['pipe', 'pipe', 'pipe', 'pipe'],
      env: {
        ...inheritedEnvironment,
        MIAOBB_PLATFORM: 'desktop',
        MIAOBB_PLATFORM_CONDITIONS_FD: '3',
        MIAOBB_DATA_DIR: dataDirectory,
        MIAOBB_SOURCE_MODE: sourceMode,
        ...(mediaExecutable ? { MIAOBB_MEDIA_EXECUTABLE: mediaExecutable } : {}),
      },
    })
    createInterface({ input: this.#child.stdout }).on('line', (line) => this.#resolve(line))
    this.#child.stderr.on('data', (chunk) => process.stderr.write(`[native] ${chunk}`))
    this.#child.once('error', error => this.#rejectAll(error))
    this.#child.stdio[3].on('error', () => {})
    this.#child.stdin.on('error', error => this.#rejectAll(error))
    this.#child.once('exit', code => this.#rejectAll(new Error(`Native sidecar exited with code ${code}`)))
  }

  // Private inherited descriptor; renderer RPC can never impersonate platform observations.
  setConditions(charging, unmetered, idle) {
    if (!this.#closed) this.#child.stdio[3].write(Buffer.from([Number(charging) | Number(unmetered) << 1 | Number(idle) << 2]))
  }

  request(method, payload, protocolVersion = 1) {
    if (![1,2].includes(protocolVersion)) return Promise.reject(new Error("UNSUPPORTED_PROTOCOL"))
    if (this.#closed) return Promise.reject(new Error('NATIVE_HOST_CLOSED'))
    const requestId = `desktop-${Date.now()}-${++this.#sequence}`
    let encoded
    try { encoded = JSON.stringify({ requestId, method, payloadJson: JSON.stringify(payload), protocolVersion }) }
    catch (error) { return Promise.reject(error) }
    const response = new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.#pending.delete(requestId)
        reject(new Error('NATIVE_REQUEST_TIMEOUT'))
      }, this.#timeout)
      this.#pending.set(requestId, { resolve, reject, protocolVersion, timer })
    })
    this.#child.stdin.write(`${encoded}\n`)
    return response
  }

  close() {
    this.#rejectAll(new Error('NATIVE_HOST_CLOSED'))
    this.#child.stdio[3].end()
    this.#child.stdin.end()
  }

  #rejectAll(error) {
    this.#closed = true
    for (const item of this.#pending.values()) { clearTimeout(item.timer); item.reject(error) }
    this.#pending.clear()
  }

  #resolve(line) {
    let envelope
    try {
      envelope = JSON.parse(line)
    } catch {
      return
    }
    if (!envelope || typeof envelope !== 'object') return
    const pending = this.#pending.get(envelope.requestId)
    if (!pending) return
    this.#pending.delete(envelope.requestId)
    clearTimeout(pending.timer)
    if (envelope.protocolVersion !== pending.protocolVersion) { pending.reject(new Error("PROTOCOL_MISMATCH")); return }
    if (envelope.error) pending.reject(Object.assign(new Error(envelope.error.code), envelope.error))
    else {
      try { pending.resolve(envelope.resultJson ? JSON.parse(envelope.resultJson) : undefined) }
      catch { pending.reject(new Error('INVALID_NATIVE_RESPONSE')) }
    }
  }
}
