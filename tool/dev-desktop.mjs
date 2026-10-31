import { spawn } from 'node:child_process'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = fileURLToPath(new URL('../', import.meta.url))
const windows = process.platform === 'win32'
const children = new Set()
function launch(command, args, options = {}) {
  const child = spawn(command, args, { cwd: root, stdio: 'inherit', ...options })
  children.add(child)
  child.on('exit', () => children.delete(child))
  child.on('error', error => { console.error(error.message); stop(1) })
  return child
}
let stopping = false
function stop(code = 0) {
  if (stopping) return
  stopping = true
  for (const child of children) child.kill()
  process.exitCode = code
}
process.on('SIGINT', () => stop())
process.on('SIGTERM', () => stop())
// Keep UI hot reload, but run DSP/inference with the same optimization as a
// shipped application. Opt into debug native code only when debugging Rust.
const nativeProfile = process.env.MIAOBB_NATIVE_PROFILE ?? 'release'
if (!['debug', 'release'].includes(nativeProfile)) throw Error('MIAOBB_NATIVE_PROFILE must be debug or release')
const build = launch(process.execPath, ['tool/build-desktop-runtime.mjs'], { env: { ...process.env, MIAOBB_NATIVE_PROFILE: nativeProfile } })
const built = await new Promise(resolve => { build.on('exit', code => resolve(code === 0)); build.on('error', () => resolve(false)) })
if (!built || stopping) process.exit(1)
// Bind a fixed local origin; refuse an occupied port rather than connecting to another application.
const web = launch(process.execPath, ['node_modules/vite/bin/vite.js', '--host', '127.0.0.1', '--port', '4173', '--strictPort'], { cwd: join(root, 'apps/web'), stdio: ['inherit', 'pipe', 'inherit'] })
web.on('exit', code => { if (!stopping) stop(code || 1) })
const ready = await new Promise(resolve => {
  let output = ''
  const timeout = setTimeout(() => finish(false), 15000)
  function finish(value) { clearTimeout(timeout); resolve(value) }
  web.stdout.on('data', chunk => {
    process.stdout.write(chunk)
    output = (output + chunk.toString()).slice(-4096)
    if (output.includes('http://127.0.0.1:4173')) finish(true)
  })
  web.once('exit', () => finish(false))
  web.once('error', () => finish(false))
})
if (!ready || stopping) { stop(1) }
else {
  const desktop = launch(process.execPath, ['apps/desktop/node_modules/electron/cli.js', 'apps/desktop'], {
    env: { ...process.env, MIAOBB_NATIVE_SIDECAR: process.env.MIAOBB_NATIVE_SIDECAR ?? join(root, 'target', nativeProfile, windows ? 'miaobb-native-host.exe' : 'miaobb-native-host'), MIAOBB_WEB_URL: 'http://127.0.0.1:4173/#/search' },
  })
  desktop.on('exit', code => stop(code ?? 0))
}
