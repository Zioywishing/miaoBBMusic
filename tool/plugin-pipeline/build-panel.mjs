import { createRequire } from 'node:module'
import { readFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'
const root = resolve(new URL('../../', import.meta.url).pathname)
const require = createRequire(join(root, 'apps/web/package.json'))
const { build } = require('esbuild')

// Bundle the same controls and styles into independently installable plugins.
// The host also injects them for unbundled panels and older plugin packages.
export async function buildPluginPanel(entryPath, htmlPath) {
  const javascript = await build({ entryPoints: [entryPath], bundle: true, write: false, format: 'esm', platform: 'browser', target: 'chrome121', minify: true, alias: { '@miaomusic/ui': join(root, 'packages/ui/src/elements.js') } })
  const [html, tokens, styles] = await Promise.all([
    readFile(htmlPath, 'utf8'),
    readFile(join(root, 'packages/ui/src/tokens.css'), 'utf8'),
    readFile(join(root, 'packages/ui/src/styles.css'), 'utf8'),
  ])
  return html.replace('__PLUGIN_UI_STYLES__', () => tokens + '\n' + styles).replace('__PLUGIN_PANEL__', () => javascript.outputFiles[0].text)
}
