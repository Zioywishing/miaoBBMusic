import { spawn } from 'node:child_process'
import { copyFile } from 'node:fs/promises'
import { fileURLToPath } from 'node:url'
import { join } from 'node:path'
const root = fileURLToPath(new URL('../', import.meta.url))
const profile = process.env.MIAOBB_NATIVE_PROFILE ?? (process.argv.includes('--release') ? 'release' : 'debug')
const child = spawn('cargo', ['build', '-p', 'miaobb-native-host', '-p', 'miaobb-media-worker', '-p', 'miaobb-desktop-bridge', ...(profile === 'release' ? ['--release'] : [])], { cwd: root, stdio: 'inherit' })
const code = await new Promise(resolve => { child.once('exit', resolve); child.once('error', () => resolve(1)) })
if (code !== 0) process.exit(code ?? 1)
await copyFile(join(root, 'target', profile, 'libmiaobb_desktop_bridge.so'), join(root, 'target', profile, 'miaobb-desktop-bridge.node'))
