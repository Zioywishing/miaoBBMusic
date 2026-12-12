import { readdirSync, readFileSync } from 'node:fs'
import { join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'
import { auditBoxModel } from './ui-box-model.mjs'
const repository = fileURLToPath(new URL('../../../', import.meta.url))
function files(dir) { return readdirSync(dir, { withFileTypes: true }).flatMap(entry => ['node_modules', '__tests__', 'test', 'tests', 'dist', 'build', 'target'].includes(entry.name) ? [] : entry.isDirectory() ? files(join(dir, entry.name)) : [join(dir, entry.name)]) }
const sources = ['apps/web/src', 'packages/ui/src', 'packages/plugin-sdk/src', 'plugins'].flatMap(dir => files(join(repository, dir))).filter(path => /\.(?:vue|css|scss|less|html|js|ts|mjs)$/.test(path))
const failures = []
for (const path of sources) {
  const source = readFileSync(path, 'utf8'), name = relative(repository, path)
  for (const failure of auditBoxModel(source, { canonical: name === 'packages/ui/src/styles.css' })) failures.push(`${name}: ${failure}`)
  if (/font-size:\s*1vw/.test(source)) failures.push(`${name}: use readable rem typography, not viewport-scaled body text`)
  const template = source.split('<template>')[1]?.split('</template>')[0] ?? ''
  for (const term of ['Native 已连接', 'Native Bridge', 'Bridge Mock', 'Native Core']) if (template.includes(term)) failures.push(`${name}: implementation detail in product UI: ${term}`)
}
if (failures.length) throw new Error(failures.join('\n'))
console.log(`UI rules passed for ${sources.length} source files: shared border-box reset, no component or plugin overrides`)
