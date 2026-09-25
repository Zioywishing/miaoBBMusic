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
  if (/\b(?:fetch|XMLHttpRequest|WebSocket|localStorage|sessionStorage|indexedDB|caches)\b/.test(source) && !name.includes('hybrid/')) failures.push(`${name}: Web 业务代码禁止直接 I/O`)
  if (name.endsWith('.vue') && name.includes('/components/') && /@\/(?:stores|services|hybrid)\/|@contracts\//.test(source)) failures.push(`${name}: UI 组件不得导入 Store、Service、Hybrid 或 DTO`)
  if (name.endsWith('.vue') && name.includes('/components/') && /\b(?:async\s+)?function\s+|\b(?:computed|ref|reactive|watch|watchEffect)\s*\(/.test(source)) failures.push(`${name}: UI 组件只能声明 props/emits 与渲染，不得承载逻辑或状态`)
  if (name.includes('src/stores/') && /@\/(?:services|hybrid)\/|@contracts\//.test(source)) failures.push(`${name}: Store 不得导入 Service、Hybrid 或 DTO`)
  if (/src\/pages\/[^/]+\/index\.vue$/.test(name) && /\b(?:async\s+)?function\s+/.test(source)) failures.push(`${name}: 页面入口只能绑定 Hook，不得定义业务函数`)
}

const cssFiles = filesUnder(sourceRoot).filter((path) => extname(path) === '.css')
if (cssFiles.length) failures.push(`样式必须内聚 Vue SFC，发现：${cssFiles.map((path) => relative(projectRoot, path)).join(', ')}`)

if (failures.length) throw new Error(failures.join('\n'))
console.log(`Architecture rules passed for ${files.length} source files`)
