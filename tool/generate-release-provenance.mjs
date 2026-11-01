import { createHash } from 'node:crypto'
import { execFileSync } from 'node:child_process'
import { readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import { dirname, join, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const repositoryRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const outputPath = join(repositoryRoot, 'apps/web/public/build-provenance.json')
const excludedDirectories = new Set([
  '.dart_tool',
  '.git',
  '.gradle',
  '.idea',
  '.kotlin',
  'build',
  'coverage',
  'dist',
  'node_modules',
  'playwright-report',
  'release',
  'target',
  'test-results',
  '__tests__',
  'tests',
  'test',
  'test_support',
  'test-support',
])
// Host identity tracks its runtime/build inputs. Independently installed plugins bind their own manifest/file hashes.
const stableSourceRoots = [
  'apps/desktop/build',
  'apps/desktop/src',
  'apps/mobile/android/app/src',
  'apps/mobile/android/gradle',
  'apps/mobile/lib',
  'apps/mobile/tool',
  'apps/web/public',
  'apps/web/scripts',
  'apps/web/src',
  'native',
  'packages',
]
const excludedPrefixes = ['apps/mobile/android/app/src/main/jniLibs/']
const sourceFiles = [
  'Cargo.lock',
  'Cargo.toml',
  'package.json',
  'tool/build-desktop-runtime.mjs',
  'tool/generate-release-provenance.mjs',
  'apps/desktop/package-lock.json',
  'apps/desktop/package.json',
  'apps/mobile/analysis_options.yaml',
  'apps/mobile/android/app/build.gradle.kts',
  'apps/mobile/android/build.gradle.kts',
  'apps/mobile/android/gradle.properties',
  'apps/mobile/android/gradlew',
  'apps/mobile/android/gradlew.bat',
  'apps/mobile/android/settings.gradle.kts',
  'apps/mobile/package-lock.json',
  'apps/mobile/package.json',
  'apps/mobile/pubspec.lock',
  'apps/mobile/pubspec.yaml',
  'apps/web/index.html',
  'apps/web/package-lock.json',
  'apps/web/package.json',
  'apps/web/tsconfig.json',
  'apps/web/vite.config.ts',
  'apps/web/vitest.config.ts',
]

function collectFiles(path) {
  const result = []
  for (const entry of readdirSync(path, { withFileTypes: true })) {
    if (entry.isDirectory() && excludedDirectories.has(entry.name)) continue
    const absolute = join(path, entry.name)
    const repositoryRelative = `${relative(repositoryRoot, absolute).replaceAll('\\', '/')}${entry.isDirectory() ? '/' : ''}`
    if (excludedPrefixes.some((prefix) => repositoryRelative.startsWith(prefix))) continue
    if (entry.isDirectory()) result.push(...collectFiles(absolute))
    else if (entry.isFile() && !entry.name.endsWith('.md') && absolute !== outputPath) result.push(absolute)
  }
  return result
}

function command(commandName, args) {
  try {
    return execFileSync(commandName, args, { cwd: repositoryRoot, encoding: 'utf8' })
      .trim()
      .split('\n')[0]
  } catch {
    return 'unavailable'
  }
}

const files = [
  ...sourceFiles.map((path) => join(repositoryRoot, path)),
  ...stableSourceRoots.flatMap((path) => collectFiles(join(repositoryRoot, path))),
].filter((path) => statSync(path).isFile()).sort()
const sourceHash = createHash('sha256')
for (const path of files) {
  sourceHash.update(relative(repositoryRoot, path))
  sourceHash.update('\0')
  sourceHash.update(readFileSync(path))
  sourceHash.update('\0')
}
const digest = sourceHash.digest('hex')
const contractHash = createHash('sha256')
for (const path of collectFiles(join(repositoryRoot, 'packages/contracts/proto')).filter(path => path.endsWith('.proto')).sort()) {
  contractHash.update(relative(repositoryRoot, path)).update('\0').update(readFileSync(path)).update('\0')
}
const contractDigest = contractHash.digest('hex')
const webGitRevision = command('git', ['-C', 'apps/web', 'rev-parse', 'HEAD'])

const provenance = {
  schemaVersion: 1,
  product: 'miaoBBMusic',
  version: '0.1.0',
  sourceRevision: `workspace-sha256:${digest}`,
  webGitRevision,
  contractSchemaSha256: contractDigest,
  builtAt: new Date().toISOString(),
  toolchain: {
    node: process.version,
    rustc: command('rustc', ['--version']),
    flutter: command('flutter', ['--version']),
  },
}

if (process.argv[2] === '--verify') {
  const manifestPath = resolve(process.argv[3] ?? '')
  const manifest = JSON.parse(readFileSync(manifestPath, 'utf8'))
  const matches = manifest.product === provenance.product
    && manifest.version === provenance.version
    && manifest.sourceRevision === provenance.sourceRevision
    && manifest.contractSchemaSha256 === provenance.contractSchemaSha256
  if (!matches) {
    throw new Error(`build provenance mismatch: expected ${provenance.sourceRevision}, received ${manifest.sourceRevision}`)
  }
  process.stdout.write(`verified ${provenance.sourceRevision}\n`)
} else {
  writeFileSync(outputPath, `${JSON.stringify(provenance, null, 2)}\n`, 'utf8')
  process.stdout.write(`${provenance.sourceRevision}\n`)
}
