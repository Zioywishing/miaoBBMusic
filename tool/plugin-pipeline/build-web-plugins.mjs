import { createRequire } from 'node:module'
import { readFile, writeFile, mkdir, readdir } from 'node:fs/promises'
import { execFileSync } from 'node:child_process'
import { homedir } from 'node:os'
import { buildPluginPanel } from './build-panel.mjs'
import { compileMdxModel } from './compile-mdx-model.mjs'
import { createHash } from 'node:crypto'
import { join, resolve, basename } from 'node:path'

const root = resolve(new URL('../../', import.meta.url).pathname)
const require = createRequire(join(root, 'apps/web/package.json'))
const { build } = require('esbuild')
const { zipSync } = require('fflate')

const output = join(root, 'target/plugins/web')
const scratch = join(root, 'target/plugin-pipeline/web-build')
await mkdir(output, { recursive: true })
await mkdir(scratch, { recursive: true })

async function pack(manifest, files) {
  manifest.files = Object.fromEntries(
    Object.entries(files).map(([name, data]) => [name, createHash('sha256').update(data).digest('hex')]),
  )
  const archive = zipSync(
    { ...files, 'manifest.json': new TextEncoder().encode(JSON.stringify(manifest, null, 2)) },
    { level: 1 },
  )
  const path = join(output, `${manifest.id}-${manifest.version}-web.mbplugin`)
  await writeFile(path, archive)
  console.log(path)
  return path
}

async function buildStandalonePanel(entryPath, htmlPath) {
  const javascript = await build({
    entryPoints: [entryPath],
    bundle: true,
    write: false,
    format: 'esm',
    platform: 'browser',
    target: 'chrome121',
    minify: true,
    alias: {
      '@miaomusic/ui': join(root, 'packages/ui/src/elements.js'),
      '@miaobb/plugin-sdk/panel': join(root, 'packages/plugin-sdk/src/panel.js'),
    },
  })
  const [html, tokens, styles] = await Promise.all([
    readFile(htmlPath, 'utf8'),
    readFile(join(root, 'packages/ui/src/tokens.css'), 'utf8'),
    readFile(join(root, 'packages/ui/src/styles.css'), 'utf8'),
  ])
  return html
    .replace('__PLUGIN_UI_STYLES__', () => tokens + '\n' + styles)
    .replace('__PLUGIN_PANEL__', () => javascript.outputFiles[0].text)
}

async function buildEqualizer() {
  const equalizer = JSON.parse(await readFile(join(root, 'plugins/equalizer/plugin.json'), 'utf8'))
  const entryOut = join(scratch, 'equalizer-index.mjs')
  await build({
    entryPoints: [join(root, 'plugins/equalizer/web/index.js')],
    outfile: entryOut,
    bundle: true,
    format: 'esm',
    platform: 'browser',
    target: 'chrome121',
    minify: true,
    legalComments: 'eof',
  })
  const html = await buildStandalonePanel(
    join(root, 'plugins/equalizer/web/panel.js'),
    join(root, 'plugins/equalizer/panel.html'),
  )
  const files = {
    'index.mjs': new Uint8Array(await readFile(entryOut)),
    'panel.html': new TextEncoder().encode(html),
  }
  await pack(equalizer, files)
}

async function buildPitch() {
  const pitch = JSON.parse(await readFile(join(root, 'plugins/pitch/plugin.json'), 'utf8'))
  const entryOut = join(scratch, 'pitch-index.mjs')
  await build({
    entryPoints: [join(root, 'plugins/pitch/web/index.js')],
    outfile: entryOut,
    bundle: true,
    format: 'esm',
    platform: 'browser',
    target: 'chrome121',
    minify: true,
    legalComments: 'eof',
  })
  const html = await buildStandalonePanel(
    join(root, 'plugins/pitch/web/panel.js'),
    join(root, 'plugins/pitch/panel.html'),
  )
  const files = {
    'index.mjs': new Uint8Array(await readFile(entryOut)),
    'panel.html': new TextEncoder().encode(html),
  }
  await pack(pitch, files)
}

async function buildDynamics() {
  const dynamics = JSON.parse(await readFile(join(root, 'plugins/dynamics/plugin.json'), 'utf8'))
  const entryOut = join(scratch, 'dynamics-index.mjs')
  await build({
    entryPoints: [join(root, 'plugins/dynamics/web/index.js')],
    outfile: entryOut,
    bundle: true,
    format: 'esm',
    platform: 'browser',
    target: 'chrome121',
    minify: true,
    legalComments: 'eof',
  })
  const html = await buildStandalonePanel(
    join(root, 'plugins/dynamics/web/panel.js'),
    join(root, 'plugins/dynamics/panel.html'),
  )
  const files = {
    'index.mjs': new Uint8Array(await readFile(entryOut)),
    'panel.html': new TextEncoder().encode(html),
  }
  await pack(dynamics, files)
}

async function buildReverb() {
  const reverb = JSON.parse(await readFile(join(root, 'plugins/reverb/plugin.json'), 'utf8'))
  const entryOut = join(scratch, 'reverb-index.mjs')
  await build({
    entryPoints: [join(root, 'plugins/reverb/web/index.js')],
    outfile: entryOut,
    bundle: true,
    format: 'esm',
    platform: 'browser',
    target: 'chrome121',
    minify: true,
    legalComments: 'eof',
  })
  const html = await buildStandalonePanel(
    join(root, 'plugins/reverb/web/panel.js'),
    join(root, 'plugins/reverb/panel.html'),
  )
  const files = {
    'index.mjs': new Uint8Array(await readFile(entryOut)),
    'panel.html': new TextEncoder().encode(html),
  }
  await pack(reverb, files)
}

async function buildSeparationAndExamples() {
  const separation = JSON.parse(await readFile(join(root, 'plugins/separation/plugin.json'), 'utf8'))
  await build({
    entryPoints: [join(root, 'plugins/separation/web/index.js')],
    outfile: join(scratch, 'index.mjs'),
    bundle: true,
    format: 'esm',
    platform: 'browser',
    target: 'chrome121',
    minify: true,
    nodePaths: [join(root, 'apps/web/node_modules')],
    legalComments: 'eof',
  })
  await build({
    entryPoints: [join(root, 'plugins/separation/web/compute.worker.js')],
    outfile: join(scratch, 'compute.worker.mjs'),
    bundle: true,
    format: 'esm',
    platform: 'browser',
    target: 'chrome121',
    minify: true,
    legalComments: 'eof',
  })
  const html = await buildPluginPanel(
    join(root, 'plugins/separation/web/panel.js'),
    join(root, 'plugins/separation/panel.html'),
  )
  execFileSync(
    'cargo',
    [
      'build',
      '--manifest-path',
      join(root, 'plugins/separation/dsp/Cargo.toml'),
      '--target',
      'wasm32-unknown-unknown',
      '--release',
      '--target-dir',
      join(root, 'target/plugin-pipeline/dsp-build'),
    ],
    { stdio: 'inherit', env: { ...process.env, RUSTFLAGS: `${process.env.RUSTFLAGS ?? ''} -C target-feature=+simd128` } },
  )
  const files = {
    'index.mjs': new Uint8Array(await readFile(join(scratch, 'index.mjs'))),
    'compute.worker.mjs': new Uint8Array(await readFile(join(scratch, 'compute.worker.mjs'))),
    'panel.html': new TextEncoder().encode(html),
    'dsp.wasm': new Uint8Array(
      await readFile(
        join(root, 'target/plugin-pipeline/dsp-build/wasm32-unknown-unknown/release/miaobb_separation_dsp.wasm'),
      ),
    ),
  }
  // The upstream bundle wraps its Emscripten factory in an AudioWorklet adapter.
  // Our PCM graph already runs in a Worker and owns the playback clock.
  const stretchRequire = createRequire(join(root, 'plugins/separation/package.json'))
  const stretchSource = await readFile(stretchRequire.resolve('signalsmith-stretch'), 'utf8')
  const factoryStart = stretchSource.indexOf('var SignalsmithStretch =')
  const factoryEnd = stretchSource.indexOf("if (typeof exports === 'object'", factoryStart)
  if (factoryStart < 0 || factoryEnd < 0) throw Error('Unexpected Signalsmith Stretch bundle format')
  files['pitch-dsp.mjs'] = new TextEncoder().encode(
    stretchSource.slice(factoryStart, factoryEnd) + '\nexport default SignalsmithStretch;\n',
  )
  // The ONNX parser is build-time only. Its existing runtime license files remain packaged with the model.
  for (const name of ['LICENSE', 'ThirdPartyNotices.txt']) {
    files[`onnxruntime-${name}`] = new Uint8Array(
      await readFile(join(root, 'plugins/separation/licenses', `onnxruntime-1.31.1-${name}`)),
    )
  }
  files['DSP-NOTICES.txt'] = new TextEncoder().encode(
    'DSP uses RustFFT 6.4.1 (MIT OR Apache-2.0), num-complex/num-traits (MIT OR Apache-2.0), primal-check/strength_reduce (MIT OR Apache-2.0), transpose (MIT). Source and license copies are included in this plugin.\n',
  )
  for (const name of await readdir(join(root, 'plugins/separation/licenses'))) {
    files[`licenses/${name}`] = new Uint8Array(await readFile(join(root, 'plugins/separation/licenses', name)))
  }
  const registry = join(process.env.CARGO_HOME ?? join(homedir(), '.cargo'), 'registry/src')
  for (const mirror of await readdir(registry)) {
    for (const dependency of await readdir(join(registry, mirror))) {
      if (/^(rustfft|num-complex|num-integer|num-traits|primal-check|strength_reduce|transpose)-/.test(dependency)) {
        for (const name of await readdir(join(registry, mirror, dependency))) {
          if (/^(LICENSE|COPYING)/i.test(name)) {
            files[`licenses/rust/${dependency}/${name}`] = new Uint8Array(
              await readFile(join(registry, mirror, dependency, name)),
            )
          }
        }
      }
    }
  }
  const requested =
    process.argv.find((value) => value.startsWith('--models='))?.slice(9) ??
    join(process.env.HOME ?? '', '.config', 'miaobbmusic-desktop/models')
  for (const name of await readdir(requested)) {
    if (
      (process.argv.includes('--all-models') && (name.endsWith('.onnx') || name.endsWith('.LICENSE'))) ||
      ['UVR_MDXNET_KARA.onnx', 'UVR_MDXNET_KARA.LICENSE'].includes(name)
    ) {
      files[basename(name)] = new Uint8Array(await readFile(join(requested, name)))
    }
  }
  if (!files['UVR_MDXNET_KARA.onnx']) throw Error('Pass --models=/directory containing KARA model and its license')
  if (!files['UVR_MDXNET_KARA.LICENSE']) throw Error('The bundled model license is required')
  for (const [name, data] of Object.entries(files)) {
    if (name.endsWith('.onnx')) {
      files[`${name}.graph.json`] = new TextEncoder().encode(JSON.stringify(compileMdxModel(Buffer.from(data))))
    }
  }
  await pack(separation, files)

  for (const kind of ['gain', 'clip', 'delay', 'media-gain']) {
    const media = kind === 'media-gain'
    const ports = {
      inputs: [{ id: 'audio', kind: 'audio' }, ...(media ? [{ id: 'video', kind: 'video' }] : [])],
      outputs: [{ id: 'audio', kind: 'audio' }, ...(media ? [{ id: 'video', kind: 'video' }] : [])],
    }
    const source = `let canvas;export function createPlan(context,selection){return{nodes:[{id:'effect',nodeId:'${kind === 'media-gain' ? 'gain' : kind}'}],order:selection.configuration?.order??${kind === 'gain' ? '{stage:300}' : kind === 'clip' ? '{stage:100}' : '{}'},edges:[],inputs:[{kind:'audio',to:{node:'effect',port:0}}${media ? ",{kind:'video',to:{node:'effect',port:1}}" : ''}],outputs:[{kind:'audio',from:{node:'effect',port:0}}${media ? ",{kind:'video',from:{node:'effect',port:1}}" : ''}]}}export function createNode(){return{async process([input],parameters){${kind === 'delay' ? "if(parameters[1])throw Error('EXAMPLE_PLUGIN_FAILURE');if(parameters[0])await new Promise(r=>setTimeout(r,parameters[0]));return[input]" : `const gain=parameters[0]??1;if(input.kind==='audio'){const data=Float32Array.from(input.data,v=>${kind === 'clip' ? 'Math.max(-gain,Math.min(gain,v))' : 'v*gain'});return[{...input,data}]}canvas??=new OffscreenCanvas(input.frame.displayWidth,input.frame.displayHeight);if(canvas.width!==input.frame.displayWidth||canvas.height!==input.frame.displayHeight){canvas.width=input.frame.displayWidth;canvas.height=input.frame.displayHeight}const ctx=canvas.getContext('2d');ctx.fillStyle='#000';ctx.globalAlpha=1;ctx.fillRect(0,0,canvas.width,canvas.height);ctx.globalAlpha=Math.min(1,gain);ctx.drawImage(input.frame,0,0,canvas.width,canvas.height);return[{...input,frame:new VideoFrame(canvas,{timestamp:input.frame.timestamp,duration:input.frame.duration??undefined})}]`}}}}`
    await pack(
      {
        manifestVersion: 2,
        id: `org.miaobb.examples.${kind}`,
        version: separation.version,
        name: `Web ${kind}`,
        description: 'Universal Web pipeline example',
        sdk: '^1.0.0',
        entry: 'index.mjs',
        nodes: [{ id: kind === 'media-gain' ? 'gain' : kind, name: kind, interface: media ? 'web-media' : 'web-audio', abi: 1, ports }],
        files: {},
      },
      { 'index.mjs': new TextEncoder().encode(source) },
    )
  }
}

const onlyArg = process.argv.find((value) => value.startsWith('--only='))
const only = onlyArg?.slice(7)
if (only && !['equalizer', 'pitch', 'dynamics', 'reverb', 'separation'].includes(only)) {
  throw Error(`Unsupported --only=${only}. Expected "equalizer", "pitch", "dynamics", "reverb", or "separation".`)
}

if (!only || only === 'equalizer') {
  await buildEqualizer()
}
if (!only || only === 'pitch') {
  await buildPitch()
}
if (!only || only === 'dynamics') {
  await buildDynamics()
}
if (!only || only === 'reverb') {
  await buildReverb()
}
if (!only || only === 'separation') {
  await buildSeparationAndExamples()
}
