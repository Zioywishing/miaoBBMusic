import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
const root = new URL('../src/', import.meta.url)
function files(dir) { return readdirSync(dir, { withFileTypes: true }).flatMap(entry => entry.isDirectory() ? files(join(dir, entry.name)) : [join(dir, entry.name)]) }
const sources = files(root.pathname).filter(path => path.endsWith('.vue'))
for (const path of sources) {
  const source = readFileSync(path, 'utf8')
  if (/font-size:\s*1vw/.test(source)) throw new Error(`${path}: use readable rem typography, not viewport-scaled body text`)
  const template = source.split('<template>')[1]?.split('</template>')[0] ?? ''
  for (const term of ['Native 已连接', 'Native Bridge', 'Bridge Mock', 'Native Core']) {
    if (template.includes(term)) throw new Error(`${path}: implementation detail in product UI: ${term}`)
  }
}
console.log(`V2 UI checks passed for ${sources.length} components`)
