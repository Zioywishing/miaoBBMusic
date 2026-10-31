import { mkdtemp, mkdir, writeFile, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { spawn } from 'node:child_process'
import { createInterface } from 'node:readline'
import { once } from 'node:events'

// Controlled local comparison, never touches application data. Not an end-to-end startup benchmark.
const root = fileURLToPath(new URL('../', import.meta.url))
const dataDirectory = await mkdtemp(join(tmpdir(), 'miaobb-snapshot-bench-'))
const child = spawn(join(root, 'target/debug', process.platform === 'win32' ? 'miaobb-native-host.exe' : 'miaobb-native-host'), [], {
  stdio: ['pipe', 'pipe', 'inherit'],
  env: { ...process.env, MIAOBB_PLATFORM: 'desktop', MIAOBB_DATA_DIR: dataDirectory, MIAOBB_SOURCE_MODE: 'bilibili' },
})
const exited = once(child, 'exit')
const lines = createInterface({ input: child.stdout })
let sequence = 0
const host = { async request(method, payload) {
  const abort = new AbortController()
  const timeout = setTimeout(() => abort.abort(), 20000)
  const response = once(lines, 'line', { signal: abort.signal })
  child.stdin.write(JSON.stringify({ requestId: `bench-${++sequence}`, method, payloadJson: JSON.stringify(payload), protocolVersion: 1 }) + '\n')
  let line
  try { [line] = await Promise.race([response, exited.then(() => { throw new Error('Native host exited during benchmark') })]) }
  finally { clearTimeout(timeout); abort.abort() }
  const envelope = JSON.parse(line)
  if (envelope.error) throw new Error(envelope.error.code)
  return JSON.parse(envelope.resultJson)
} }

try {
  await host.request('system.handshake', { webBuildVersion: '0.2.0', protocolMinVersion: 1, protocolMaxVersion: 1 })
  const cache = join(dataDirectory, 'media-resources-v1')
  await mkdir(cache, { recursive: true })
  for (let batch = 0; batch < 20; batch++) {
    await Promise.all(Array.from({ length: 100 }, (_, i) => writeFile(join(cache, `${batch}-${i}.bin`), Buffer.alloc(128))))
  }
  const output = { files: 2000, samples: 30, unit: 'ms', methods: {} }
  for (const method of ['app.getBootstrapSnapshot', 'app.getCoreSnapshot', 'plugin.getSnapshot', 'storage.getUsage']) {
    await host.request(method, {})
    const times = []
    for (let i = 0; i < output.samples; i++) {
      const start = performance.now()
      await host.request(method, {})
      times.push(performance.now() - start)
    }
    times.sort((a, b) => a - b)
    output.methods[method] = { median: +times[15].toFixed(3), p95: +times[28].toFixed(3) }
  }
  console.log(JSON.stringify(output, null, 2))
} finally {
  child.stdin.end()
  // Wait for the child to close before removing its database and lock files.
  await exited.catch(() => undefined)
  await rm(dataDirectory, { recursive: true, force: true })
}
