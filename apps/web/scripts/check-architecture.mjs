import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs'
import { extname, join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'

const projectRoot = fileURLToPath(new URL('..', import.meta.url))
const sourceRoot = join(projectRoot, 'src')

function filesUnder(directory) {
  if (!existsSync(directory)) return []
  return readdirSync(directory).flatMap((name) => {
    const path = join(directory, name)
    return statSync(path).isDirectory() ? filesUnder(path) : [path]
  })
}

const checkedRoots = [sourceRoot, join(projectRoot, 'e2e')]
const files = checkedRoots.flatMap(filesUnder).filter((path) => ['.ts', '.vue', '.mjs'].includes(extname(path)))
const failures = []

for (const path of files) {
  const source = readFileSync(path, 'utf8')
  const name = relative(projectRoot, path)
  if (/\b(?:from\s*|import\s*\()\s*['"]\.\.?\//.test(source)) failures.push(`${name}: 禁止相对模块导入`)
  if (/\b(?:fetch|XMLHttpRequest|WebSocket|localStorage|sessionStorage|indexedDB|caches)\b/.test(source) && !name.includes('hybrid/') && !name.startsWith('src/playback/')) failures.push(`${name}: Web 业务代码禁止直接 I/O`)
  if (name.startsWith('src/playback/') && /@\/(?:pages|plugins|stores|services|hybrid)\//.test(source)) failures.push(`${name}: 播放内核不得依赖页面、插件或应用服务`)
  if (name.startsWith('src/plugins/') && /@\/pages\//.test(source)) failures.push(`${name}: 插件不得反向依赖页面`)
  if (name.includes('src/stores/') && /@\/(?:services|hybrid)\/|@contracts\//.test(source)) failures.push(`${name}: Store 不得导入 Service、Hybrid 或 DTO`)
}


if (failures.length) throw new Error(failures.join('\n'))
console.log(`Architecture rules passed for ${files.length} source files`)
