#!/usr/bin/env node
/**
 * Permanent All-Route Runtime UI Geometry & Scroll-Surface Invariant Gate.
 *
 * Verifies in real Chromium across all routes, viewports, themes, and
 * interactive torture flows:
 *   1. Explicit Scroll Surface Law (`data-scroll-surface="y"|"x"|"both"`).
 *   2. Back Button & Primary Navigation Icon Integrity + `elementFromPoint` unoccluded law.
 *   3. Zero unintended horizontal viewport overflow.
 *   4. Zero uncaught JS / Vue runtime errors.
 *   5. Watch / Live / Following / Space / CommandPalette / Multi-Page interactive contracts.
 *
 * Usage:
 *   node tool/ui-invariants-audit.mjs
 *   node tool/ui-invariants-audit.mjs --screenshots=/tmp/ui-invariants-audit
 *   node tool/ui-invariants-audit.mjs --verbose
 */

import { createReadStream, existsSync } from 'node:fs'
import { mkdir, stat } from 'node:fs/promises'
import { createRequire } from 'node:module'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = fileURLToPath(new URL('../', import.meta.url))
const webRoot = join(root, 'apps/web')

function resolvePlaywright() {
  for (const pkgPath of [
    join(root, 'apps/desktop/package.json'),
    join(root, 'apps/web/package.json'),
    join(root, 'package.json'),
  ]) {
    if (!existsSync(pkgPath)) continue
    try {
      const req = createRequire(pkgPath)
      return req('playwright')
    } catch {
      // Try next package location
    }
  }
  throw new Error('Could not resolve playwright from apps/desktop, apps/web, or repo root')
}

const { chromium } = resolvePlaywright()
const webRequire = createRequire(join(webRoot, 'package.json'))
const esbuild = webRequire('esbuild')
const { createServer: createViteServer } = webRequire('vite')

const rawArgs = process.argv.slice(2)
const args = {}
for (const raw of rawArgs) {
  if (!raw.startsWith('--')) continue
  const eq = raw.indexOf('=')
  if (eq === -1) {
    args[raw.slice(2)] = true
  } else {
    args[raw.slice(2, eq)] = raw.slice(eq + 1)
  }
}

const verbose = Boolean(args.verbose)
const concurrency = Math.max(1, Math.min(4, Number(args.concurrency ?? 3) || 3))
const screenshotsDir =
  args.screenshots === true
    ? '/tmp/ui-invariants-audit'
    : typeof args.screenshots === 'string' && args.screenshots.trim()
      ? resolve(args.screenshots.trim())
      : null

const MOCK_IDS = {
  ugcVideoId: 'video-1',
  pgcVideoId: 'ep216794',
  liveRoomId: '21452505',
  spaceMid: '10001',
  pluginId: 'mock-vocal-eq',
}

const CORE_ROUTES = [
  '/home',
  '/ranking',
  '/live',
  `/live/${MOCK_IDS.liveRoomId}`,
  '/following',
  '/search?q=test',
  '/history',
  '/favorites',
  '/messages',
  '/downloads',
  '/settings',
  `/space/${MOCK_IDS.spaceMid}`,
  `/video/${MOCK_IDS.ugcVideoId}`,
  `/video/${MOCK_IDS.pgcVideoId}`,
  '/plugins',
  `/plugins/${MOCK_IDS.pluginId}`,
]

const CORE_VIEWPORTS = [
  { name: 'desktop-1440', width: 1440, height: 900, theme: 'dark', platform: 'desktop' },
  { name: 'pad-landscape-1138', width: 1138, height: 710, theme: 'dark', platform: 'desktop' },
  { name: 'phone-390', width: 390, height: 844, theme: 'dark', platform: 'mobile' },
]

const EXTRA_CONTEXTS = [
  {
    name: 'pad-portrait-768',
    width: 768,
    height: 1024,
    theme: 'dark',
    platform: 'mobile',
    routes: [`/video/${MOCK_IDS.ugcVideoId}`, `/live/${MOCK_IDS.liveRoomId}`, `/space/${MOCK_IDS.spaceMid}`],
  },
  {
    name: 'desktop-1440-light',
    width: 1440,
    height: 900,
    theme: 'light',
    platform: 'desktop',
    routes: [`/video/${MOCK_IDS.ugcVideoId}`, `/live/${MOCK_IDS.liveRoomId}`, `/space/${MOCK_IDS.spaceMid}`],
  },
]

const IGNORED_CONSOLE_PATTERNS = [
  /Failed to load resource:.*(live-hls|fixture-media|127\.0\.0\.1:0)/i,
  /MediaError|NotSupportedError|MEDIA_ERR_SRC_NOT_SUPPORTED/i,
  /AudioContext was not allowed to start/i,
  /\[vite\]/i,
]

function isIgnoredConsoleError(text) {
  return IGNORED_CONSOLE_PATTERNS.some((re) => re.test(text))
}

async function runWithConcurrency(tasks, limit) {
  const results = new Array(tasks.length)
  let nextIdx = 0
  const workers = Array.from({ length: Math.min(limit, tasks.length) }, async () => {
    while (true) {
      const idx = nextIdx++
      if (idx >= tasks.length) break
      results[idx] = await tasks[idx]()
    }
  })
  await Promise.all(workers)
  return results
}

async function bundleMockTransport() {
  const aliasMap = [
    { prefix: '@contracts/', dir: join(root, 'packages/contracts/src') },
    { prefix: '@plugin-sdk', exact: join(root, 'packages/plugin-sdk/src/index.ts') },
    { prefix: '@plugin-dsp', exact: join(root, 'packages/plugin-sdk/src/resample.ts') },
    { prefix: '@ui/', dir: join(root, 'packages/ui/src') },
    { prefix: '@test/', dir: join(webRoot, 'test-support') },
    { prefix: '@/', dir: join(webRoot, 'src') },
  ]

  const resolveAliasPlugin = {
    name: 'miaobb-alias-resolve',
    setup(build) {
      build.onResolve({ filter: /^@(?:contracts|plugin-sdk|plugin-dsp|ui|test)?\// }, (info) => {
        for (const rule of aliasMap) {
          if (rule.dir && info.path.startsWith(rule.prefix)) {
            const rel = info.path.slice(rule.prefix.length)
            const base = join(rule.dir, rel)
            for (const cand of [base, `${base}.ts`, `${base}.js`, `${base}.mjs`, join(base, 'index.ts')]) {
              if (existsSync(cand)) return { path: cand }
            }
          }
        }
        return null
      })
      build.onResolve({ filter: /^@plugin-(?:sdk|dsp)$/ }, (info) => {
        const rule = aliasMap.find((r) => r.prefix === info.path)
        return rule?.exact ? { path: rule.exact } : null
      })
    },
  }

  const result = await esbuild.build({
    entryPoints: [join(webRoot, 'test-support/MockNativeTransport.ts')],
    bundle: true,
    write: false,
    format: 'iife',
    globalName: '__MiaoMockTransportModule',
    platform: 'browser',
    target: 'chrome121',
    plugins: [resolveAliasPlugin],
  })

  return result.outputFiles[0].text + '\nwindow.__MiaoMockTransportModule = __MiaoMockTransportModule;\n'
}

function createFixtureMediaPlugin() {
  const fixtureMedia = join(root, 'artifacts/ui-acceptance/2026-11-01/media/fixture-media.mp4')
  const hasFixtureMedia = existsSync(fixtureMedia)

  return {
    name: 'ui-invariants-fixture-middleware',
    configureServer(server) {
      server.middlewares.use(async (req, res, next) => {
        const pathname = decodeURIComponent(new URL(req.url ?? '/', 'http://127.0.0.1').pathname)
        if (pathname === '/__fixture__/fixture-media.mp4') {
          if (!hasFixtureMedia) {
            res.statusCode = 204
            res.end()
            return
          }
          try {
            const info = await stat(fixtureMedia)
            const range = req.headers.range
            res.setHeader('Accept-Ranges', 'bytes')
            res.setHeader('Content-Type', 'video/mp4')
            res.setHeader('Access-Control-Allow-Origin', '*')
            if (range) {
              const match = /bytes=(\d+)-(\d*)/.exec(range)
              const start = match ? Number(match[1]) : 0
              const end = match && match[2] ? Math.min(info.size - 1, Number(match[2])) : info.size - 1
              res.statusCode = 206
              res.setHeader('Content-Range', `bytes ${start}-${end}/${info.size}`)
              res.setHeader('Content-Length', String(end - start + 1))
              createReadStream(fixtureMedia, { start, end }).pipe(res)
              return
            }
            res.setHeader('Content-Length', String(info.size))
            createReadStream(fixtureMedia).pipe(res)
            return
          } catch {
            res.statusCode = 500
            res.end('Fixture error')
            return
          }
        }
        if (pathname === '/__fixture__/live.m3u8') {
          res.statusCode = 200
          res.setHeader('Content-Type', 'application/vnd.apple.mpegurl')
          res.setHeader('Access-Control-Allow-Origin', '*')
          res.end('#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:4\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-ENDLIST\n')
          return
        }
        next()
      })
    },
  }
}

function createBrowserShimFn() {
  return ({ origin, themeMode, platform, mockPluginId }) => {
    const mod = window.__MiaoMockTransportModule
    if (!mod?.MockNativeTransport) {
      throw new Error('MockNativeTransport bundle missing on window')
    }

    const svgCache = new Map()
    const makeSvgUri = (id) => {
      if (svgCache.has(id)) return svgCache.get(id)
      const isAvatar = id.includes('avatar')
      const num = id.replace(/\D+/g, '') || '1'
      const shades = ['#2c2c2c', '#363636', '#404040', '#262626', '#333333']
      const bg = shades[Number(num) % shades.length]
      const svg = isAvatar
        ? `<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96" viewBox="0 0 96 96"><rect width="96" height="96" fill="${bg}"/><text x="48" y="56" text-anchor="middle" fill="#e6e6e6" font-family="sans-serif" font-size="26" font-weight="600">U${num}</text></svg>`
        : `<svg xmlns="http://www.w3.org/2000/svg" width="640" height="360" viewBox="0 0 640 360"><rect width="640" height="360" fill="${bg}"/><rect x="18" y="18" width="604" height="324" fill="none" stroke="rgba(255,255,255,0.16)" stroke-width="2"/><text x="320" y="190" text-anchor="middle" fill="#dedede" font-family="sans-serif" font-size="24" font-weight="500">MiaoMusic #${num}</text></svg>`
      const uri = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`
      svgCache.set(id, uri)
      return uri
    }

    const rewriteResourceIds = (val) => {
      if (typeof val === 'string') {
        if (/^mock-(?:cover|avatar|photo|banner)-[a-z0-9_-]+$/i.test(val)) {
          return makeSvgUri(val)
        }
        return val
      }
      if (Array.isArray(val)) {
        for (let i = 0; i < val.length; i += 1) {
          val[i] = rewriteResourceIds(val[i])
        }
        return val
      }
      if (val && typeof val === 'object') {
        for (const key of Object.keys(val)) {
          val[key] = rewriteResourceIds(val[key])
        }
      }
      return val
    }

    const transport = new mod.MockNativeTransport({
      jobTickMs: 5,
      platform: platform === 'mobile' ? 'mobile' : 'desktop',
      includeCollectedCloudFolders: true,
    })

    const initialSettingsPatch = {
      themeMode,
      followSystem: false,
      showFollowingNav: true,
      showRankingNav: true,
      showLiveNav: true,
      showMessagesNav: true,
      showDownloadsNav: true,
      showComments: true,
      showRelated: true,
      showVideoChapters: true,
      showSubtitles: true,
      showHomeCategories: true,
      showSearchDiscovery: true,
      enableMiniPlayer: true,
      showResumePrompt: false,
    }
    void transport.request('settings.update', initialSettingsPatch)

    const mockPlugins = [
      {
        manifest: {
          manifestVersion: 1,
          id: mockPluginId,
          version: '1.2.0',
          name: '人声均衡器',
          description: '针对不插电现场与人声练习设计的 3 段极简声学均衡插件。',
          sdk: '1.0.0',
          author: 'MiaoAcoustic Lab',
          capabilities: ['audio-dsp'],
          entry: 'index.js',
          nodes: [
            {
              id: 'vocal-eq-node',
              name: '人声清晰度均衡',
              interface: 'miao.audio.dsp.v1',
              abi: 1,
            },
          ],
          ui: 'panel.html',
          files: {},
        },
        enabled: true,
        installedVersions: ['1.2.0'],
        pendingVersion: null,
        source: null,
      },
    ]

    const mockPluginPanelHtml = `
      <main style="padding: 12px 4px; display: grid; gap: 12px;">
        <div style="display:flex; justify-content:space-between; align-items:center;">
          <span style="font-size: 13px; color: var(--muted);">人声中频增益</span>
          <strong style="font-size: 13px;">+2.5 dB</strong>
        </div>
        <input type="range" min="-6" max="6" step="0.5" value="2.5" aria-label="人声中频增益" />
        <div style="display:flex; justify-content:space-between; align-items:center;">
          <span style="font-size: 13px; color: var(--muted);">低频高通滤波 (80Hz)</span>
          <input type="checkbox" checked aria-label="低频高通滤波" />
        </div>
      </main>
    `

    const richDescription = [
      '本次不插电现场录制于上海声学排练室，双电容立体声拾音保留木吉他箱体共鸣与乐队呼吸感。',
      '00:18 前奏分解和弦 · 01:04 主歌人声进入 · 02:08 副歌和声推高，支持 AB 循环跟唱练习。',
      '录音器材：Neumann KM184 / U87 Ai / Apollo x8p，主调 G 大调 84 BPM。',
    ].join('\n\n')

    const richAiOutline = [
      {
        title: '前奏与器乐声场铺陈',
        timestamp: 18,
        partOutline: [
          { timestamp: 18, content: '原声吉他清音分解和弦引入主旋律，左右声道定位清晰' },
          { timestamp: 42, content: '自然泛音过渡到第二段乐句，铺垫低频留白' },
          { timestamp: 64, content: '贝斯与轻打击乐切入建立 84 BPM 稳定节拍' },
        ],
      },
      {
        title: '主歌人声与乐队互动层次',
        timestamp: 92,
        partOutline: [
          { timestamp: 92, content: '主歌弱起气声处理与木吉他扫弦动态呼应' },
          { timestamp: 112, content: '预副歌留白两拍，准备情绪推进' },
        ],
      },
      {
        title: '副歌爆发与尾奏收束设计',
        timestamp: 128,
        partOutline: [
          { timestamp: 128, content: '全乐队合奏推向副歌高潮，双声部和声清晰分离' },
          { timestamp: 168, content: '桥段转调提升张力并逐步减弱打击乐密度' },
          { timestamp: 204, content: '尾奏回归单吉他分解和弦自然淡出' },
        ],
      },
    ]

    window.miaoNative = {
      platform: platform === 'mobile' ? 'mobile' : 'desktop',
      subscribe(listener) {
        return transport.subscribe(listener)
      },
      async request(method, payload = {}) {
        if (method === 'plugins.list') {
          return { items: structuredClone(mockPlugins) }
        }
        if (method === 'plugins.panel') {
          return { html: mockPluginPanelHtml }
        }
        if (method === 'plugins.assets') {
          return { manifest: structuredClone(mockPlugins[0].manifest), assets: {} }
        }
        if (method === 'plugins.requireEnabled') {
          return { enabled: true }
        }
        if (method === 'plugins.setEnabled') {
          const found = mockPlugins.find((p) => p.manifest.id === payload?.id)
          if (found) found.enabled = Boolean(payload?.enabled)
          return structuredClone(found ?? mockPlugins[0])
        }
        if (method === 'plugins.checkUpdate') {
          return { update: null }
        }
        if (method === 'plugins.call') {
          return { ok: true }
        }
        if (method === 'media.release') {
          return { released: true }
        }
        if (method === 'window.fullscreen') {
          return { fullscreen: Boolean(payload?.fullscreen) }
        }

        const response = await transport.request(method, payload)
        const out = rewriteResourceIds(response)

        if (method === 'app.getBootstrapSnapshot' || method === 'app.getCoreSnapshot') {
          if (out?.settings) {
            Object.assign(out.settings, initialSettingsPatch)
          }
        }
        if (method === 'media.resolve' && out && typeof out === 'object') {
          out.videoUrl = `${origin}/__fixture__/fixture-media.mp4`
          out.audioUrl = `${origin}/__fixture__/fixture-media.mp4`
        }
        if (method === 'live.roomDetail' && out && typeof out === 'object') {
          out.description =
            '欢迎来到极简直播间，专注高质量原声与不插电音视频直出。每晚 20:00 固定排练直播，支持高清线路切换、实时弹幕互动与主播空间回看。设备清单：Neumann U87 Ai / Apollo x8p / Martin D-28，欢迎在评论区点歌交流。\n\n本场歌单：1. 晴天不插电 2. 深夜木吉他即兴 3. 原声双人声和声排练 4. 听众互动点歌环节。'
        }
        if (method === 'live.playInfo' && out && typeof out === 'object') {
          out.streamUrl = `${origin}/__fixture__/live.m3u8`
          if (Array.isArray(out.lines)) {
            for (const line of out.lines) {
              line.streamUrl = `${origin}/__fixture__/live.m3u8`
            }
          }
        }
        if (method === 'video.getDetail' && out && (out.id === 'video-1' || payload?.videoId === 'video-1')) {
          out.description = richDescription
        }
        if (method === 'video.aiSummary' && out && out.status === 'available') {
          out.summary =
            '本视频系统展示了不插电室内乐现场的声学编配与录制层次：从前奏木吉他分解和弦定位，到主歌人声与贝斯律动切入，再到副歌双声部和声爆发与桥段转调收束，全段保留自然动态，适合练唱与声部拆解。'
          out.outline = richAiOutline
        }
        return out
      },
    }

    // Intercept Bilibili Live Danmaku WebSocket only, injecting realistic chat traffic
    // so LiveRoomView `.chat-list` has real scrollable chat items without external network.
    const NativeWebSocket = window.WebSocket
    const textEncoder = new TextEncoder()
    const encodeLivePacket = (op, body) => {
      const payload =
        typeof body === 'string'
          ? textEncoder.encode(body)
          : body instanceof Uint8Array
            ? body
            : new Uint8Array(0)
      const buf = new Uint8Array(16 + payload.byteLength)
      const view = new DataView(buf.buffer)
      view.setUint32(0, 16 + payload.byteLength, false)
      view.setUint16(4, 16, false)
      view.setUint16(6, op === 5 ? 0 : 1, false)
      view.setUint32(8, op, false)
      view.setUint32(12, 1, false)
      buf.set(payload, 16)
      return buf.buffer
    }

    class MockLiveDanmakuWebSocket extends EventTarget {
      static CONNECTING = 0
      static OPEN = 1
      static CLOSING = 2
      static CLOSED = 3
      constructor(url) {
        super()
        this.url = String(url)
        this.readyState = 0
        this.binaryType = 'arraybuffer'
        this.onopen = null
        this.onmessage = null
        this.onerror = null
        this.onclose = null
        this._closed = false
        setTimeout(() => {
          if (this._closed) return
          this.readyState = 1
          const ev = new Event('open')
          this.onopen?.(ev)
          this.dispatchEvent(ev)
        }, 10)
      }
      send() {
        if (this._closed || this._sentFixture) return
        this._sentFixture = true
        setTimeout(() => {
          if (this._closed) return
          this._emitPacket(encodeLivePacket(8, '{}'))
          const popBytes = new Uint8Array(4)
          new DataView(popBytes.buffer).setUint32(0, 18420, false)
          this._emitPacket(encodeLivePacket(3, popBytes))
          const messages = [
            '晚上好！今天音质太通透了',
            '原声吉他的泛音细节拉满',
            '这首副歌和声太好听了',
            '666666 鼓手节奏太稳了',
            '蹲一个下一首不插电翻唱',
            '贝斯声线一进来鸡皮疙瘩起来了',
            '深夜听现场太治愈了',
            '这个极简界面看着真舒服',
            '人声混响比例刚刚好',
            '前排打卡！耳机党狂喜',
          ]
          for (let i = 0; i < 28; i += 1) {
            const payload = JSON.stringify({
              cmd: 'DANMU_MSG',
              info: [
                [0, 1, 25, 16777215, Date.now() - (28 - i) * 4000],
                `${messages[i % messages.length]} (#${i + 1})`,
                [20000 + i, `听众${i + 1}`, 0],
              ],
            })
            this._emitPacket(encodeLivePacket(5, payload))
          }
        }, 15)
      }
      _emitPacket(data) {
        if (this._closed) return
        const ev = new MessageEvent('message', { data })
        this.onmessage?.(ev)
        this.dispatchEvent(ev)
      }
      close() {
        if (this._closed) return
        this._closed = true
        this.readyState = 3
        const ev = new CloseEvent('close', { code: 1000, wasClean: true })
        this.onclose?.(ev)
        this.dispatchEvent(ev)
      }
    }

    window.WebSocket = function PatchedWebSocket(url, protocols) {
      if (typeof url === 'string' && url.includes('broadcastlv.chat.bilibili.com')) {
        return new MockLiveDanmakuWebSocket(url)
      }
      return protocols === undefined ? new NativeWebSocket(url) : new NativeWebSocket(url, protocols)
    }
    window.WebSocket.CONNECTING = NativeWebSocket.CONNECTING
    window.WebSocket.OPEN = NativeWebSocket.OPEN
    window.WebSocket.CLOSING = NativeWebSocket.CLOSING
    window.WebSocket.CLOSED = NativeWebSocket.CLOSED
    window.WebSocket.prototype = NativeWebSocket.prototype
  }
}

/**
 * Universal DOM invariant audit executed on every route and after every interaction.
 */
async function auditPageInvariants(page, label, errorCollector) {
  const domResult = await page.evaluate(() => {
    const violations = []
    const vw = window.innerWidth
    const vh = window.innerHeight

    const describeEl = (el) => {
      if (!el || el.nodeType !== 1) return String(el)
      const tag = el.tagName.toLowerCase()
      const id = el.id ? `#${el.id}` : ''
      const cls =
        typeof el.className === 'string' && el.className.trim()
          ? '.' + el.className.trim().split(/\s+/).slice(0, 3).join('.')
          : ''
      const aria = el.getAttribute('aria-label') ? `[aria-label="${el.getAttribute('aria-label')}"]` : ''
      const testid = el.getAttribute('data-testid') ? `[data-testid="${el.getAttribute('data-testid')}"]` : ''
      return `${tag}${id}${cls}${testid || aria}`
    }

    const isHiddenAncestorChain = (el, stopAt = null) => {
      let cur = el
      while (cur && cur.nodeType === 1 && cur !== stopAt) {
        if (cur.hasAttribute('hidden') || cur.hasAttribute('inert')) return true
        const st = getComputedStyle(cur)
        if (st.display === 'none' || st.visibility === 'hidden' || parseFloat(st.opacity) === 0) {
          return true
        }
        cur = cur.parentElement
      }
      return false
    }

    // -----------------------------------------------------------------------
    // 1. Explicit Scroll Surface Law
    // -----------------------------------------------------------------------
    const SKIP_TAGS = new Set([
      'HTML',
      'BODY',
      'HEAD',
      'STYLE',
      'SCRIPT',
      'LINK',
      'META',
      'TITLE',
      'NOSCRIPT',
      'TEMPLATE',
      'SOURCE',
      'TRACK',
      'BR',
      'WBR',
      'INPUT',
      'TEXTAREA',
      'SELECT',
      'OPTION',
      'OPTGROUP',
    ])

    let auditedElementCount = 0
    let explicitSurfaceCount = 0
    const allElements = document.querySelectorAll('*')

    for (const el of allElements) {
      if (SKIP_TAGS.has(el.tagName)) continue
      if (el instanceof SVGElement || el.closest('svg')) continue
      if (el.closest('.media-transition')) continue

      const style = getComputedStyle(el)
      if (style.display === 'none' || style.visibility === 'hidden') continue
      const rect = el.getBoundingClientRect()
      if (rect.width <= 0 && rect.height <= 0) continue

      auditedElementCount += 1

      const hasAttr = el.hasAttribute('data-scroll-surface')
      const rawAttr = hasAttr ? (el.getAttribute('data-scroll-surface') ?? '').trim().toLowerCase() : ''
      const overflowX = style.overflowX
      const overflowY = style.overflowY
      const overflow = style.overflow
      const scrollableX = overflowX === 'auto' || overflowX === 'scroll'
      const scrollableY = overflowY === 'auto' || overflowY === 'scroll'
      const st = el.scrollTop
      const sl = el.scrollLeft

      if (!hasAttr) {
        if (Math.abs(st) > 1 || Math.abs(sl) > 1) {
          violations.push({
            rule: 'scroll-surface/unannotated-scroll-offset',
            element: describeEl(el),
            detail: `Unannotated element has non-zero scroll offset (scrollTop=${st}, scrollLeft=${sl}, overflow=${overflow})`,
          })
        }
        if (scrollableY || scrollableX) {
          violations.push({
            rule: 'scroll-surface/unannotated-scrollable-overflow',
            element: describeEl(el),
            detail: `Unannotated element has scrollable overflow (overflowX=${overflowX}, overflowY=${overflowY}) without data-scroll-surface`,
          })
        }
      } else {
        explicitSurfaceCount += 1
        if (rawAttr !== 'y' && rawAttr !== 'x' && rawAttr !== 'both') {
          violations.push({
            rule: 'scroll-surface/invalid-axis',
            element: describeEl(el),
            detail: `Invalid data-scroll-surface="${rawAttr}" (must be "y" | "x" | "both")`,
          })
        } else if (rawAttr === 'y') {
          if (Math.abs(sl) > 1) {
            violations.push({
              rule: 'scroll-surface/y-axis-scrolled-x',
              element: describeEl(el),
              detail: `data-scroll-surface="y" has horizontal scrollLeft=${sl}`,
            })
          }
          if (scrollableX) {
            violations.push({
              rule: 'scroll-surface/y-axis-allows-x',
              element: describeEl(el),
              detail: `data-scroll-surface="y" has overflowX="${overflowX}"`,
            })
          }
        } else if (rawAttr === 'x') {
          if (Math.abs(st) > 1) {
            violations.push({
              rule: 'scroll-surface/x-axis-scrolled-y',
              element: describeEl(el),
              detail: `data-scroll-surface="x" has vertical scrollTop=${st}`,
            })
          }
          if (scrollableY) {
            violations.push({
              rule: 'scroll-surface/x-axis-allows-y',
              element: describeEl(el),
              detail: `data-scroll-surface="x" has overflowY="${overflowY}"`,
            })
          }
        }
      }

      // Zero hidden-overflow scroll drift
      if (overflow === 'hidden' && (st !== 0 || sl !== 0)) {
        violations.push({
          rule: 'scroll-surface/hidden-overflow-drift',
          element: describeEl(el),
          detail: `overflow:hidden element drifted (scrollTop=${st}, scrollLeft=${sl})`,
        })
      } else {
        if ((overflowY === 'hidden' || overflowY === 'clip') && st !== 0) {
          violations.push({
            rule: 'scroll-surface/hidden-overflow-y-drift',
            element: describeEl(el),
            detail: `overflowY:${overflowY} element drifted vertically (scrollTop=${st})`,
          })
        }
        if ((overflowX === 'hidden' || overflowX === 'clip') && sl !== 0) {
          violations.push({
            rule: 'scroll-surface/hidden-overflow-x-drift',
            element: describeEl(el),
            detail: `overflowX:${overflowX} element drifted horizontally (scrollLeft=${sl})`,
          })
        }
      }
    }

    // -----------------------------------------------------------------------
    // 2. Back Button & Primary Nav Icon Integrity + elementFromPoint Unoccluded Law
    // -----------------------------------------------------------------------
    const openDialogs = [...document.querySelectorAll('dialog[open]')].filter((d) => {
      const st = getComputedStyle(d)
      const r = d.getBoundingClientRect()
      return st.display !== 'none' && st.visibility !== 'hidden' && r.width > 0 && r.height > 0
    })
    const topModal = openDialogs.length > 0 ? openDialogs[openDialogs.length - 1] : null

    const isVisibleInteractive = (el) => {
      if (el.matches('.unavailable, [aria-hidden="true"], [inert], [hidden]')) return false
      if (el.closest('.unavailable, [aria-hidden="true"], [inert], [hidden], .media-transition')) return false
      if (topModal && !topModal.contains(el)) return false
      if (isHiddenAncestorChain(el)) return false
      const rect = el.getBoundingClientRect()
      if (rect.width <= 0 || rect.height <= 0) return false
      return true
    }

    const backButtons = document.querySelectorAll(
      'button[aria-label*="返回"], a[aria-label*="返回"], .back, .room-back-btn, .space-back-btn',
    )
    let backButtonsChecked = 0
    for (const btn of backButtons) {
      if (!isVisibleInteractive(btn)) continue
      backButtonsChecked += 1
      const rect = btn.getBoundingClientRect()
      const isPageLevelBack = btn.matches('.back, .room-back-btn, .space-back-btn')
      const minSize = isPageLevelBack ? 28 : 24

      if (rect.width < minSize - 0.5 || rect.height < minSize - 0.5) {
        violations.push({
          rule: 'back-btn/min-size',
          element: describeEl(btn),
          detail: `Back button too small: ${rect.width.toFixed(1)}×${rect.height.toFixed(1)} (min ${minSize}×${minSize})`,
        })
      }

      if (rect.top < -1 || rect.left < -1 || rect.bottom > vh + 1 || rect.right > vw + 1) {
        violations.push({
          rule: 'back-btn/out-of-viewport',
          element: describeEl(btn),
          detail: `Back button clips outside viewport (${vw}×${vh}): top=${rect.top.toFixed(1)}, left=${rect.left.toFixed(1)}, bottom=${rect.bottom.toFixed(1)}, right=${rect.right.toFixed(1)}`,
        })
      }

      // `.mini-main` is the mini-player cover+title click target (`aria-label="返回视频播放"`),
      // which renders video cover artwork instead of a back-arrow SVG; still verify size, viewport & hit-test.
      const requiresSvg = !btn.matches('.mini-main')
      const svgs = [...btn.querySelectorAll('svg')]
      const validSvg = svgs.find((s) => {
        const sr = s.getBoundingClientRect()
        const ss = getComputedStyle(s)
        return (
          sr.width >= 11.5 &&
          sr.height >= 11.5 &&
          parseFloat(ss.opacity) > 0 &&
          ss.visibility !== 'hidden' &&
          ss.display !== 'none'
        )
      })
      if (requiresSvg && !validSvg) {
        const firstRect = svgs[0]?.getBoundingClientRect()
        violations.push({
          rule: 'back-btn/missing-or-collapsed-svg',
          element: describeEl(btn),
          detail: `Back button has no visible >=12×12 <svg> (count=${svgs.length}, first=${firstRect ? `${firstRect.width.toFixed(1)}×${firstRect.height.toFixed(1)}` : 'none'})`,
        })
      }

      const cx = rect.left + rect.width / 2
      const cy = rect.top + rect.height / 2
      if (cx >= 0 && cy >= 0 && cx <= vw && cy <= vh) {
        const hit = document.elementFromPoint(cx, cy)
        if (!hit || !(btn === hit || btn.contains(hit))) {
          violations.push({
            rule: 'back-btn/occluded',
            element: describeEl(btn),
            detail: `Back button center (${cx.toFixed(1)}, ${cy.toFixed(1)}) occluded by ${describeEl(hit)}`,
          })
        }
      }
    }

    const navTargets = document.querySelectorAll(
      'header nav a, header .utilities a:not(.unavailable), header .utilities button',
    )
    let navChecked = 0
    for (const el of navTargets) {
      if (!isVisibleInteractive(el)) continue
      const rect = el.getBoundingClientRect()
      const xScroller = el.closest('[data-scroll-surface="x"], [data-scroll-surface="both"]')
      let cx = rect.left + rect.width / 2
      const cy = rect.top + rect.height / 2

      if (xScroller) {
        const scRect = xScroller.getBoundingClientRect()
        const visLeft = Math.max(rect.left, scRect.left)
        const visRight = Math.min(rect.right, scRect.right)
        if (visRight - visLeft < 12) continue
        cx = (visLeft + visRight) / 2
      }

      navChecked += 1
      if (cx < 0 || cy < 0 || cx > vw || cy > vh) {
        violations.push({
          rule: 'nav/out-of-viewport',
          element: describeEl(el),
          detail: `Header nav/utility target center (${cx.toFixed(1)}, ${cy.toFixed(1)}) is outside viewport ${vw}×${vh}`,
        })
        continue
      }
      const hit = document.elementFromPoint(cx, cy)
      if (!hit || !(el === hit || el.contains(hit))) {
        violations.push({
          rule: 'nav/occluded',
          element: describeEl(el),
          detail: `Header nav/utility target center (${cx.toFixed(1)}, ${cy.toFixed(1)}) occluded by ${describeEl(hit)}`,
        })
      }
    }

    if (auditedElementCount < 10) {
      violations.push({
        rule: 'runtime/app-not-mounted',
        element: '#app',
        detail: `Only ${auditedElementCount} visible elements rendered (app likely failed to mount)`,
      })
    }

    // -----------------------------------------------------------------------
    // 3. Zero Unintended Horizontal Viewport Overflow
    // -----------------------------------------------------------------------
    const docScrollWidth = document.documentElement.scrollWidth
    if (docScrollWidth > vw + 1) {
      violations.push({
        rule: 'viewport/horizontal-overflow',
        element: 'html',
        detail: `documentElement.scrollWidth (${docScrollWidth}) > window.innerWidth (${vw})`,
      })
    }

    return {
      violations,
      stats: {
        auditedElementCount,
        explicitSurfaceCount,
        backButtonsChecked,
        navChecked,
        docScrollWidth,
        vw,
        vh,
      },
    }
  })

  const runtimeErrors = errorCollector.drain()
  for (const err of runtimeErrors) {
    domResult.violations.push({
      rule: 'runtime/console-or-page-error',
      element: 'window',
      detail: err,
    })
  }

  return {
    label,
    violations: domResult.violations,
    stats: domResult.stats,
  }
}

async function waitForPageSettled(page, routePath) {
  await page
    .waitForFunction(
      (expectedPath) => {
        if (document.querySelector('.media-transition')) return false
        const cleanExpected = expectedPath.split('?')[0]
        const frames = [...document.querySelectorAll('.page-frame')]
        const active = frames.find((f) => {
          const pathAttr = f.getAttribute('data-page-path') ?? ''
          if (pathAttr !== cleanExpected) return false
          const st = getComputedStyle(f)
          const r = f.getBoundingClientRect()
          return (
            st.display !== 'none' &&
            st.visibility !== 'hidden' &&
            parseFloat(st.opacity) > 0.9 &&
            r.width > 0 &&
            r.height > 0
          )
        })
        if (!active) return false
        return active.getAttribute('data-page-ready') === 'true'
      },
      routePath,
      { timeout: 10000 },
    )
    .catch(() => {})

  await page.waitForTimeout(150)
}

async function navigateHash(page, routePath) {
  await page.evaluate((path) => {
    window.location.hash = `#${path}`
  }, routePath)
  await waitForPageSettled(page, routePath)
}

async function createAuditedContext(browser, mockBundleCode, origin, { width, height, theme, platform }) {
  const context = await browser.newContext({
    viewport: { width, height },
    colorScheme: theme,
    deviceScaleFactor: 1,
  })

  await context.route('**/*', (route) => {
    const url = route.request().url()
    if (
      url.startsWith(origin) ||
      url.startsWith('data:') ||
      url.startsWith('blob:') ||
      url.startsWith('about:') ||
      url.startsWith('http://127.0.0.1') ||
      url.startsWith('http://localhost')
    ) {
      return route.continue()
    }
    return route.abort()
  })

  await context.addInitScript(mockBundleCode)
  await context.addInitScript(createBrowserShimFn(), {
    origin,
    themeMode: theme,
    platform,
    mockPluginId: MOCK_IDS.pluginId,
  })

  const page = await context.newPage()
  const errors = []

  page.on('pageerror', (err) => {
    const msg = `pageerror: ${err?.message ?? String(err)}`
    if (!isIgnoredConsoleError(msg)) errors.push(msg)
  })
  page.on('console', (msg) => {
    if (msg.type() !== 'error') return
    const text = msg.text()
    if (!isIgnoredConsoleError(text)) {
      errors.push(`console.error: ${text}`)
    }
  })

  const errorCollector = {
    drain() {
      const out = [...errors]
      errors.length = 0
      return out
    },
  }

  await page.goto(`${origin}/#/home`, { waitUntil: 'domcontentloaded' })
  await waitForPageSettled(page, '/home')
  return { context, page, errorCollector }
}

async function saveShot(page, name) {
  if (!screenshotsDir) return
  await mkdir(screenshotsDir, { recursive: true })
  const outPath = join(screenshotsDir, name)
  await page.screenshot({ path: outPath })
}

async function runAudit() {
  const startTime = Date.now()
  const allEvents = []

  const [mockBundleCode, viteServer] = await Promise.all([
    bundleMockTransport(),
    createViteServer({
      root: webRoot,
      configFile: join(webRoot, 'vite.config.ts'),
      server: {
        host: '127.0.0.1',
        port: 0,
        strictPort: false,
        hmr: false,
      },
      optimizeDeps: {
        include: ['vue', 'vue-router', 'pinia', '@lucide/vue', 'fflate', 'mediabunny'],
      },
      logLevel: 'silent',
      plugins: [createFixtureMediaPlugin()],
    }),
  ])

  await viteServer.listen()
  const addr = viteServer.httpServer.address()
  const port = typeof addr === 'object' && addr ? addr.port : 5173
  const origin = `http://127.0.0.1:${port}`

  const browser = await chromium.launch({
    headless: true,
    args: ['--no-sandbox', '--disable-dev-shm-usage', '--autoplay-policy=no-user-gesture-required'],
  })

  try {
    // =========================================================================
    // PHASE 1 + 2: Route × Viewport Matrix (54 route audits across 5 contexts)
    // =========================================================================
    const matrixSpecs = [
      ...CORE_VIEWPORTS.map((vp) => ({ ...vp, routes: CORE_ROUTES })),
      ...EXTRA_CONTEXTS,
    ]

    const matrixResults = await runWithConcurrency(
      matrixSpecs.map((spec) => async () => {
        const localEvents = []
        const { context, page, errorCollector } = await createAuditedContext(browser, mockBundleCode, origin, spec)
        try {
          for (const routePath of spec.routes) {
            await navigateHash(page, routePath)
            const res = await auditPageInvariants(page, `${spec.name} [${spec.theme}] ${routePath}`, errorCollector)
            localEvents.push({ kind: 'route', result: res })
          }
        } finally {
          await context.close()
        }
        return localEvents
      }),
      concurrency,
    )
    for (const chunk of matrixResults) allEvents.push(...chunk)

    // =========================================================================
    // PHASE 3: Deep Interactive Torture Flows (A through F)
    // =========================================================================
    const flowTasks = []

    const pushAssertion = (events, label, rule, detail) => {
      events.push({
        kind: 'flow',
        result: {
          label,
          violations: [{ rule, element: 'assertion', detail }],
          stats: {},
        },
      })
    }

    // -------------------------------------------------------------------------
    // Flow A: Watch Page across 5 viewports/themes
    // -------------------------------------------------------------------------
    const watchContexts = [
      {
        name: 'watch-desktop-1440-dark',
        width: 1440,
        height: 900,
        theme: 'dark',
        platform: 'desktop',
        isDesktopLayout: true,
        initialShot: 'watch-1440-dark-initial.png',
      },
      {
        name: 'watch-desktop-1440-light',
        width: 1440,
        height: 900,
        theme: 'light',
        platform: 'desktop',
        isDesktopLayout: true,
        initialShot: 'watch-1440-light-initial.png',
      },
      {
        name: 'watch-pad-1138-dark',
        width: 1138,
        height: 710,
        theme: 'dark',
        platform: 'desktop',
        isDesktopLayout: true,
        scrolledAiShot: 'watch-1138-pad-scrolled-ai.png',
        replyEmoteShot: 'watch-1138-pad-reply-emote.png',
      },
      {
        name: 'watch-pad-portrait-768',
        width: 768,
        height: 1024,
        theme: 'dark',
        platform: 'mobile',
        isDesktopLayout: false,
        commentsShot: 'watch-768-portrait-comments.png',
      },
      {
        name: 'watch-phone-390',
        width: 390,
        height: 844,
        theme: 'dark',
        platform: 'mobile',
        isDesktopLayout: false,
        scrolledAiShot: 'watch-390-phone-info-scrolled.png',
        commentsShot: 'watch-390-phone-comments-scrolled.png',
      },
    ]

    for (const wc of watchContexts) {
      flowTasks.push(async () => {
        const events = []
        const { context, page, errorCollector } = await createAuditedContext(browser, mockBundleCode, origin, wc)
        try {
          await navigateHash(page, '/home')
          await navigateHash(page, `/video/${MOCK_IDS.ugcVideoId}`)
          await page.waitForSelector('.media-entry', { timeout: 8000 })
          await page.waitForTimeout(180)

          events.push({ kind: 'flow', result: await auditPageInvariants(page, `FlowA/${wc.name}/initial`, errorCollector) })
          if (wc.initialShot) await saveShot(page, wc.initialShot)

          const beforeVideoRect = await page.locator('.media-entry').first().boundingBox()
          if (!beforeVideoRect) {
            pushAssertion(events, `FlowA/${wc.name}/before-video`, 'watch/missing-media-entry', '.media-entry not found')
            return events
          }

          // Expand Description + AI Summary accordions
          const descToggle = page.locator('.description button').first()
          if ((await descToggle.count()) > 0 && (await descToggle.isVisible())) {
            await descToggle.click()
            await page.waitForTimeout(120)
          }
          const aiToggle = page.locator('[data-testid="ai-summary-accordion"] button').first()
          if ((await aiToggle.count()) > 0 && (await aiToggle.isVisible())) {
            await aiToggle.click()
            await page.waitForSelector('[data-testid="ai-summary-content"]', { timeout: 5000 }).catch(() => {})
            await page.waitForTimeout(140)
          }

          // Scroll main/info pane by 400px
          const paneSelector = wc.isDesktopLayout ? '.watch-main-scroll' : '.mobile-tab-panel'
          const scrollCheck = await page.evaluate((sel) => {
            const pane = document.querySelector(sel)
            const pageFrame = [...document.querySelectorAll(".page-frame")].find((f) => { const st = getComputedStyle(f); const r = f.getBoundingClientRect(); return st.display !== "none" && st.visibility !== "hidden" && r.width > 0 && r.height > 0 })
            const video = document.querySelector('.media-entry')
            if (!pane || !video) return { ok: false, reason: `Missing ${sel} or .media-entry` }
            const maxScroll = Math.max(0, pane.scrollHeight - pane.clientHeight)
            pane.scrollTop = Math.min(400, maxScroll)
            const paneRect = pane.getBoundingClientRect()
            const videoRect = video.getBoundingClientRect()
            return {
              ok: true,
              maxScroll,
              actualScrollTop: pane.scrollTop,
              paneTop: paneRect.top,
              videoTop: videoRect.top,
              videoBottom: videoRect.bottom,
              pageFrameScrollTop: pageFrame ? pageFrame.scrollTop : 0,
            }
          }, paneSelector)
          await page.waitForTimeout(100)

          if (!scrollCheck.ok) {
            pushAssertion(events, `FlowA/${wc.name}/scroll-main`, 'watch/scroll-failed', scrollCheck.reason)
          } else {
            if (scrollCheck.actualScrollTop < 100) {
              pushAssertion(
                events,
                `FlowA/${wc.name}/actual-scroll`,
                'watch/insufficient-scroll-range',
                `${paneSelector} only scrolled to ${scrollCheck.actualScrollTop}px (maxScroll=${scrollCheck.maxScroll}px, expected >= 100px)`,
              )
            }
            if (Math.abs(scrollCheck.videoTop - beforeVideoRect.y) > 2) {
              pushAssertion(
                events,
                `FlowA/${wc.name}/video-pin`,
                'watch/media-entry-drifted',
                `.media-entry top drifted from ${beforeVideoRect.y.toFixed(1)} to ${scrollCheck.videoTop.toFixed(1)}`,
              )
            }
            if (scrollCheck.paneTop < scrollCheck.videoBottom - 1) {
              pushAssertion(
                events,
                `FlowA/${wc.name}/pane-below-video`,
                'watch/pane-overlaps-video',
                `${paneSelector} top (${scrollCheck.paneTop.toFixed(1)}) < .media-entry bottom (${scrollCheck.videoBottom.toFixed(1)})`,
              )
            }
            if (scrollCheck.pageFrameScrollTop !== 0) {
              pushAssertion(
                events,
                `FlowA/${wc.name}/outer-page-frame`,
                'watch/page-frame-scrolled',
                `Outer .page-frame.scrollTop=${scrollCheck.pageFrameScrollTop} (expected 0)`,
              )
            }
          }

          events.push({ kind: 'flow', result: await auditPageInvariants(page, `FlowA/${wc.name}/scrolled-ai`, errorCollector) })
          if (wc.scrolledAiShot) await saveShot(page, wc.scrolledAiShot)

          // Reply + Emote picker torture
          if (!wc.isDesktopLayout) {
            const commentsTab = page.locator('.mobile-tab-bar button[role="tab"]', { hasText: '评论' }).first()
            if ((await commentsTab.count()) > 0) {
              await commentsTab.click()
              await page.waitForTimeout(180)
            }
          }

          await page.waitForSelector('.comment-item', { timeout: 6000 }).catch(() => {})
          const replyBtn = page.locator('.comment-item button.reply-btn').first()
          if ((await replyBtn.count()) > 0 && (await replyBtn.isVisible())) {
            await replyBtn.click()
            await page.waitForTimeout(150)
            const replyTextarea = page.locator('.comment-item textarea').first()
            if ((await replyTextarea.count()) > 0) {
              await replyTextarea.focus()
              await page.waitForTimeout(90)
            }
            const emoteTrigger = page.locator('[data-testid="reply-emoji-popover"] button').first()
            if ((await emoteTrigger.count()) > 0 && (await emoteTrigger.isVisible())) {
              await emoteTrigger.click()
              await page.waitForSelector('.emote-grid-scroll', { timeout: 5000 }).catch(() => {})
              await page.waitForTimeout(140)
            }

            const replyGeom = await page.evaluate((isDesktop) => {
              const pageFrame = [...document.querySelectorAll(".page-frame")].find((f) => { const st = getComputedStyle(f); const r = f.getBoundingClientRect(); return st.display !== "none" && st.visibility !== "hidden" && r.width > 0 && r.height > 0 })
              const side = isDesktop ? document.querySelector('.watch-side') : null
              const sideHeader = isDesktop ? document.querySelector('.watch-side-header') : null
              const sideRect = side?.getBoundingClientRect() ?? null
              const headerRect = sideHeader?.getBoundingClientRect() ?? null
              return {
                pageFrameScrollTop: pageFrame ? pageFrame.scrollTop : 0,
                sideScrollTop: side ? side.scrollTop : 0,
                sideScrollLeft: side ? side.scrollLeft : 0,
                sideTop: sideRect?.top ?? null,
                headerTop: headerRect?.top ?? null,
              }
            }, wc.isDesktopLayout)

            if (wc.isDesktopLayout) {
              if (replyGeom.sideScrollTop !== 0 || replyGeom.sideScrollLeft !== 0) {
                pushAssertion(
                  events,
                  `FlowA/${wc.name}/reply-side-scroll`,
                  'watch/side-container-drifted',
                  `.watch-side scrolled (scrollTop=${replyGeom.sideScrollTop}, scrollLeft=${replyGeom.sideScrollLeft})`,
                )
              }
              if (
                replyGeom.sideTop !== null &&
                replyGeom.headerTop !== null &&
                replyGeom.headerTop < replyGeom.sideTop - 1
              ) {
                pushAssertion(
                  events,
                  `FlowA/${wc.name}/reply-side-header`,
                  'watch/side-header-chopped',
                  `.watch-side-header top (${replyGeom.headerTop.toFixed(1)}) < .watch-side top (${replyGeom.sideTop.toFixed(1)})`,
                )
              }
            }
            if (replyGeom.pageFrameScrollTop !== 0) {
              pushAssertion(
                events,
                `FlowA/${wc.name}/reply-page-frame`,
                'watch/page-frame-scrolled',
                `Outer .page-frame.scrollTop=${replyGeom.pageFrameScrollTop} during reply+emote`,
              )
            }

            events.push({ kind: 'flow', result: await auditPageInvariants(page, `FlowA/${wc.name}/reply-emote`, errorCollector) })
            if (wc.replyEmoteShot) await saveShot(page, wc.replyEmoteShot)

            await page.keyboard.press('Escape')
            await page.waitForTimeout(100)
            const cancelReplyBtn = page.locator('.comment-item button', { hasText: '取消' }).first()
            if ((await cancelReplyBtn.count()) > 0 && (await cancelReplyBtn.isVisible())) {
              await cancelReplyBtn.click()
              await page.waitForTimeout(100)
            }
          } else {
            pushAssertion(events, `FlowA/${wc.name}/reply-btn`, 'watch/missing-reply-btn', 'Could not find visible .comment-item button.reply-btn')
          }

          // Tab switching + scrolling comments & related/queue/subtitles
          if (wc.isDesktopLayout) {
            await page.evaluate(() => {
              const commentScroller = document.querySelector('.watch-side [data-scroll-surface="y"]')
              if (commentScroller) commentScroller.scrollTop = Math.min(260, commentScroller.scrollHeight)
            })
            await page.waitForTimeout(90)
            events.push({ kind: 'flow', result: await auditPageInvariants(page, `FlowA/${wc.name}/comments-scrolled`, errorCollector) })

            const browseTab = page.locator('.side-tab-bar button[role="tab"]').nth(1)
            if ((await browseTab.count()) > 0 && (await browseTab.isVisible())) {
              await browseTab.click()
              await page.waitForTimeout(140)
              await page.evaluate(() => {
                const browseScroller = document.querySelector('.watch-side [data-scroll-surface="y"]')
                if (browseScroller) browseScroller.scrollTop = Math.min(240, browseScroller.scrollHeight)
              })
              await page.waitForTimeout(90)
              events.push({ kind: 'flow', result: await auditPageInvariants(page, `FlowA/${wc.name}/browse-tab-scrolled`, errorCollector) })
            }

            const subTab = page.locator('.side-tab-bar button[role="tab"]', { hasText: '字幕' }).first()
            if ((await subTab.count()) > 0 && (await subTab.isVisible())) {
              await subTab.click()
              await page.waitForTimeout(140)
              events.push({ kind: 'flow', result: await auditPageInvariants(page, `FlowA/${wc.name}/subtitles-tab`, errorCollector) })
            }
          } else {
            await page.evaluate(() => {
              const panel = document.querySelector('.mobile-tab-panel')
              if (panel) panel.scrollTop = Math.min(280, Math.max(0, panel.scrollHeight - panel.clientHeight))
            })
            await page.waitForTimeout(100)
            events.push({ kind: 'flow', result: await auditPageInvariants(page, `FlowA/${wc.name}/mobile-comments-scrolled`, errorCollector) })
            if (wc.commentsShot) await saveShot(page, wc.commentsShot)

            const queueTab = page.locator('.mobile-tab-bar button[role="tab"]').nth(2)
            if ((await queueTab.count()) > 0 && (await queueTab.isVisible())) {
              await queueTab.click()
              await page.waitForTimeout(140)
              events.push({ kind: 'flow', result: await auditPageInvariants(page, `FlowA/${wc.name}/mobile-queue-tab`, errorCollector) })
            }

            const infoTab = page.locator('.mobile-tab-bar button[role="tab"]').first()
            if ((await infoTab.count()) > 0) {
              await infoTab.click()
              await page.waitForTimeout(120)
            }
          }

          const afterTabsVideoRect = await page.locator('.media-entry').first().boundingBox()
          if (afterTabsVideoRect && Math.abs(afterTabsVideoRect.y - beforeVideoRect.y) > 2) {
            pushAssertion(
              events,
              `FlowA/${wc.name}/video-pin-after-tabs`,
              'watch/media-entry-drifted',
              `.media-entry top drifted from ${beforeVideoRect.y.toFixed(1)} to ${afterTabsVideoRect.y.toFixed(1)} after tab switching`,
            )
          }

          // Click `← 返回` and assert clean navigation back to /home
          const backBtn = page.locator('button.back[aria-label*="返回"]').first()
          await backBtn.click()
          await waitForPageSettled(page, '/home')
          const returnedHash = await page.evaluate(() => window.location.hash)
          if (!returnedHash.includes('/home')) {
            pushAssertion(
              events,
              `FlowA/${wc.name}/back-navigation`,
              'watch/back-nav-failed',
              `Expected navigation back to /home after clicking ← 返回, got hash="${returnedHash}"`,
            )
          }
          events.push({ kind: 'flow', result: await auditPageInvariants(page, `FlowA/${wc.name}/after-back-home`, errorCollector) })
        } finally {
          await context.close()
        }
        return events
      })
    }

    // -------------------------------------------------------------------------
    // Flow B: Live Room (/live/21452505 on 1138×710 & 390×844)
    // -------------------------------------------------------------------------
    for (const lv of [
      { name: 'live-pad-1138', width: 1138, height: 710, theme: 'dark', platform: 'desktop', isMobile: false },
      {
        name: 'live-phone-390',
        width: 390,
        height: 844,
        theme: 'dark',
        platform: 'mobile',
        isMobile: true,
        shot: 'live-390-phone-scrolled.png',
      },
    ]) {
      flowTasks.push(async () => {
        const events = []
        const { context, page, errorCollector } = await createAuditedContext(browser, mockBundleCode, origin, lv)
        try {
          await navigateHash(page, `/live/${MOCK_IDS.liveRoomId}`)
          await page.waitForSelector('.room-back-btn', { timeout: 8000 })
          await page
            .waitForFunction(() => document.querySelectorAll('.chat-list > *').length >= 10, null, { timeout: 5000 })
            .catch(() => {})
          await page.waitForTimeout(160)

          events.push({ kind: 'flow', result: await auditPageInvariants(page, `FlowB/${lv.name}/initial`, errorCollector) })

          if (lv.isMobile) {
            const expandDescBtn = page.locator('button', { hasText: '展开' }).first()
            if ((await expandDescBtn.count()) > 0 && (await expandDescBtn.isVisible())) {
              await expandDescBtn.click()
              await page.waitForTimeout(100)
            }
          }

          const liveGeom = await page.evaluate((isMobile) => {
            const chatList = document.querySelector('.chat-list')
            const chatCol = document.querySelector('.chat-col')
            const pageFrame = [...document.querySelectorAll(".page-frame")].find((f) => { const st = getComputedStyle(f); const r = f.getBoundingClientRect(); return st.display !== "none" && st.visibility !== "hidden" && r.width > 0 && r.height > 0 })
            let chatScrolled = false
            if (chatList && chatList.scrollHeight > chatList.clientHeight) {
              const targetTop =
                chatList.scrollTop > 120
                  ? chatList.scrollTop - 180
                  : Math.min(180, chatList.scrollHeight - chatList.clientHeight)
              chatList.scrollTop = targetTop
              chatScrolled = true
            }
            if (isMobile && pageFrame) {
              pageFrame.scrollTop = Math.min(300, Math.max(0, pageFrame.scrollHeight - pageFrame.clientHeight))
            }
            const topbarRect = document.querySelector(".room-topbar")?.getBoundingClientRect() ?? null
            const stageRect = document.querySelector(".stage-box")?.getBoundingClientRect() ?? null
            const frameRect = pageFrame?.getBoundingClientRect() ?? null
            return {
              chatColScrollTop: chatCol ? chatCol.scrollTop : 0,
              chatListScrollHeight: chatList ? chatList.scrollHeight : 0,
              chatListClientHeight: chatList ? chatList.clientHeight : 0,
              chatItemCount: chatList ? chatList.children.length : 0,
              chatScrolled,
              pageFrameScrollTop: pageFrame ? pageFrame.scrollTop : 0,
              pageFrameMaxScroll: pageFrame ? Math.max(0, pageFrame.scrollHeight - pageFrame.clientHeight) : 0,
              topbarGapPx: topbarRect && frameRect ? topbarRect.top - frameRect.top : 0,
              stageOverlapPx: topbarRect && stageRect ? topbarRect.bottom - stageRect.top : 0,
            }
          }, lv.isMobile)
          await page.waitForTimeout(120)

          if (liveGeom.chatColScrollTop !== 0) {
            pushAssertion(
              events,
              `FlowB/${lv.name}/chat-col-scroll`,
              'live/chat-col-drifted',
              `.chat-col.scrollTop=${liveGeom.chatColScrollTop} (expected 0)`,
            )
          }
          if (!liveGeom.chatScrolled || liveGeom.chatItemCount < 10) {
            pushAssertion(
              events,
              `FlowB/${lv.name}/chat-populated`,
              'live/chat-not-scrollable',
              `Expected >=10 live chat items and scrollable .chat-list, got items=${liveGeom.chatItemCount}, scrollH=${liveGeom.chatListScrollHeight}, clientH=${liveGeom.chatListClientHeight}`,
            )
          }
          if (lv.isMobile && liveGeom.pageFrameScrollTop < 100) {
            pushAssertion(
              events,
              `FlowB/${lv.name}/mobile-page-scroll`,
              'live/mobile-page-frame-not-scrolled',
              `Expected mobile .page-frame.scrollTop >= 100px, got ${liveGeom.pageFrameScrollTop}px (max=${liveGeom.pageFrameMaxScroll}px)`,
            )
          }
          if (lv.isMobile && liveGeom.topbarGapPx > 1.5) {
            pushAssertion(
              events,
              `FlowB/${lv.name}/mobile-sticky-topbar-gap`,
              'live/sticky-topbar-peeking-gap',
              `Sticky .room-topbar left a ${liveGeom.topbarGapPx.toFixed(1)}px gap below .page-frame top (scrolled content peeks above back bar)`,
            )
          }
          if (lv.isMobile && liveGeom.stageOverlapPx > 1.5) {
            pushAssertion(
              events,
              `FlowB/${lv.name}/mobile-stage-overlaps-topbar`,
              'live/stage-overlaps-topbar',
              `.stage-box overlapped .room-topbar by ${liveGeom.stageOverlapPx.toFixed(1)}px`,
            )
          }

          events.push({ kind: 'flow', result: await auditPageInvariants(page, `FlowB/${lv.name}/scrolled`, errorCollector) })
          if (lv.shot) await saveShot(page, lv.shot)

          const followedBtn = page.locator('button.room-followed-btn').first()
          if ((await followedBtn.count()) > 0 && (await followedBtn.isVisible())) {
            await followedBtn.click()
            await page.waitForSelector('dialog[open]', { timeout: 4000 }).catch(() => {})
            await page.waitForTimeout(140)
            events.push({ kind: 'flow', result: await auditPageInvariants(page, `FlowB/${lv.name}/followed-drawer`, errorCollector) })
            await page.keyboard.press('Escape')
            await page.waitForTimeout(120)
          }
        } finally {
          await context.close()
        }
        return events
      })
    }

    // -------------------------------------------------------------------------
    // Flow C: Following (/following on 1138×710 & 390×844)
    // -------------------------------------------------------------------------
    for (const fv of [
      { name: 'following-pad-1138', width: 1138, height: 710, theme: 'dark', platform: 'desktop' },
      { name: 'following-phone-390', width: 390, height: 844, theme: 'dark', platform: 'mobile' },
    ]) {
      flowTasks.push(async () => {
        const events = []
        const { context, page, errorCollector } = await createAuditedContext(browser, mockBundleCode, origin, fv)
        try {
          await navigateHash(page, '/following')
          await page.waitForTimeout(180)

          const allTab = page.locator('button[role="tab"]', { hasText: /全部|图文/ }).first()
          if ((await allTab.count()) > 0) {
            await allTab.click()
            await page.waitForTimeout(240)
          }

          const commentBtn = page
            .locator('article.dynamic-card:not([data-dynamic-kind="av"]) [data-testid="dynamic-comment-btn"]')
            .first()
          if ((await commentBtn.count()) > 0) {
            await commentBtn.scrollIntoViewIfNeeded()
            await page.waitForTimeout(100)
            const beforePageScrollTop = await page.evaluate(() => {
              const pf = [...document.querySelectorAll(".page-frame")].find((f) => { const st = getComputedStyle(f); const r = f.getBoundingClientRect(); return st.display !== "none" && st.visibility !== "hidden" && r.width > 0 && r.height > 0 })
              return pf ? pf.scrollTop : 0
            })

            await commentBtn.click()
            await page.waitForSelector('dialog[open][data-testid="dynamic-comments-drawer"]', { timeout: 6000 })
            await page.waitForSelector('dialog[open] .comment-item', { timeout: 6000 }).catch(() => {})
            await page.waitForTimeout(160)

            events.push({
              kind: 'flow',
              result: await auditPageInvariants(page, `FlowC/${fv.name}/comments-drawer-open`, errorCollector),
            })

            const drawerReplyBtn = page.locator('dialog[open] .comment-item button.reply-btn').first()
            if ((await drawerReplyBtn.count()) > 0 && (await drawerReplyBtn.isVisible())) {
              await drawerReplyBtn.click()
              await page.waitForTimeout(140)
              const drawerTextarea = page.locator('dialog[open] .comment-item textarea').first()
              if ((await drawerTextarea.count()) > 0) {
                await drawerTextarea.focus()
                await page.waitForTimeout(90)
              }
            }

            const drawerCheck = await page.evaluate(() => {
              const pf = [...document.querySelectorAll(".page-frame")].find((f) => { const st = getComputedStyle(f); const r = f.getBoundingClientRect(); return st.display !== "none" && st.visibility !== "hidden" && r.width > 0 && r.height > 0 })
              const dlg = document.querySelector('dialog[open][data-testid="dynamic-comments-drawer"]')
              const hdr = dlg?.querySelector('header')
              const dlgRect = dlg?.getBoundingClientRect()
              const hdrRect = hdr?.getBoundingClientRect()
              return {
                pageFrameScrollTop: pf ? pf.scrollTop : 0,
                dlgScrollTop: dlg ? dlg.scrollTop : 0,
                dlgTop: dlgRect?.top ?? null,
                hdrTop: hdrRect?.top ?? null,
              }
            })

            if (Math.abs(drawerCheck.pageFrameScrollTop - beforePageScrollTop) > 1) {
              pushAssertion(
                events,
                `FlowC/${fv.name}/page-scroll-preserved`,
                'following/outer-scroll-drifted',
                `Outer .page-frame.scrollTop drifted from ${beforePageScrollTop} to ${drawerCheck.pageFrameScrollTop}`,
              )
            }
            if (
              drawerCheck.dlgTop !== null &&
              drawerCheck.hdrTop !== null &&
              drawerCheck.hdrTop < drawerCheck.dlgTop - 1
            ) {
              pushAssertion(
                events,
                `FlowC/${fv.name}/drawer-header-intact`,
                'following/drawer-header-chopped',
                `Drawer header top (${drawerCheck.hdrTop.toFixed(1)}) < drawer top (${drawerCheck.dlgTop.toFixed(1)})`,
              )
            }

            events.push({
              kind: 'flow',
              result: await auditPageInvariants(page, `FlowC/${fv.name}/drawer-reply`, errorCollector),
            })
            await page.keyboard.press('Escape')
            await page.waitForTimeout(120)
          } else {
            pushAssertion(
              events,
              `FlowC/${fv.name}/open-drawer`,
              'following/missing-comment-btn',
              'Could not find non-av [data-testid="dynamic-comment-btn"] on /following',
            )
          }
        } finally {
          await context.close()
        }
        return events
      })
    }

    // -------------------------------------------------------------------------
    // Flow D: Space (/space/10001 on 1138×710 & 390×844)
    // -------------------------------------------------------------------------
    for (const sv of [
      {
        name: 'space-pad-1138',
        width: 1138,
        height: 710,
        theme: 'dark',
        platform: 'desktop',
        shot: 'space-1138-pad.png',
      },
      { name: 'space-phone-390', width: 390, height: 844, theme: 'dark', platform: 'mobile' },
    ]) {
      flowTasks.push(async () => {
        const events = []
        const { context, page, errorCollector } = await createAuditedContext(browser, mockBundleCode, origin, sv)
        try {
          await navigateHash(page, `/space/${MOCK_IDS.spaceMid}`)
          await page.waitForSelector('.space-back-btn', { timeout: 8000 })
          await page.waitForTimeout(180)

          events.push({ kind: 'flow', result: await auditPageInvariants(page, `FlowD/${sv.name}/initial`, errorCollector) })
          if (sv.shot) await saveShot(page, sv.shot)

          const relBtn = page.locator('button[aria-label*="查看关注列表"], button[aria-label*="查看粉丝列表"]').first()
          if ((await relBtn.count()) > 0 && (await relBtn.isVisible())) {
            await relBtn.click()
            await page.waitForSelector('dialog[open][data-testid="space-relations-drawer"]', { timeout: 6000 })
            await page.waitForTimeout(180)

            await page.evaluate(() => {
              const dlg = document.querySelector('dialog[open][data-testid="space-relations-drawer"]')
              const body = dlg?.querySelector('[data-scroll-surface="y"]')
              if (body) body.scrollTop = Math.min(200, Math.max(0, body.scrollHeight - body.clientHeight))
            })
            await page.waitForTimeout(100)

            events.push({
              kind: 'flow',
              result: await auditPageInvariants(page, `FlowD/${sv.name}/relations-drawer-scrolled`, errorCollector),
            })
            await page.keyboard.press('Escape')
            await page.waitForTimeout(120)
          } else {
            pushAssertion(events, `FlowD/${sv.name}/relations-btn`, 'space/missing-relations-btn', 'Could not find space followers/followings button')
          }

          // Switch Space sub-tabs (合集 / 收藏 / 动态 / 投币)
          for (const tabLabel of ['合集', '收藏', '动态', '投币']) {
            const tab = page.locator('button[role="tab"]', { hasText: tabLabel }).first()
            if ((await tab.count()) > 0 && (await tab.isVisible())) {
              await tab.click()
              await page.waitForTimeout(140)
            }
          }
          events.push({ kind: 'flow', result: await auditPageInvariants(page, `FlowD/${sv.name}/tabs-cycled`, errorCollector) })
        } finally {
          await context.close()
        }
        return events
      })
    }

    // -------------------------------------------------------------------------
    // Flow E: Command Palette (1440×900)
    // -------------------------------------------------------------------------
    flowTasks.push(async () => {
      const events = []
      const { context, page, errorCollector } = await createAuditedContext(browser, mockBundleCode, origin, {
        width: 1440,
        height: 900,
        theme: 'dark',
        platform: 'desktop',
      })
      try {
        await navigateHash(page, '/home')
        await page.waitForTimeout(160)

        const beforeScroll = await page.evaluate(() => {
          const pf = [...document.querySelectorAll(".page-frame")].find((f) => { const st = getComputedStyle(f); const r = f.getBoundingClientRect(); return st.display !== "none" && st.visibility !== "hidden" && r.width > 0 && r.height > 0 })
          if (!pf) return 0
          pf.scrollTop = Math.min(180, Math.max(0, pf.scrollHeight - pf.clientHeight))
          return pf.scrollTop
        })
        await page.waitForTimeout(80)

        await page.keyboard.press('Control+k')
        await page.waitForSelector('dialog.command-dialog[open]', { timeout: 5000 })
        await page.waitForTimeout(140)

        for (let i = 0; i < 5; i += 1) {
          await page.keyboard.press('ArrowDown')
          await page.waitForTimeout(40)
        }

        const cmdCheck = await page.evaluate(() => {
          const dlg = document.querySelector('dialog.command-dialog[open]')
          const list = dlg?.querySelector('.command-list')
          const pf = [...document.querySelectorAll(".page-frame")].find((f) => { const st = getComputedStyle(f); const r = f.getBoundingClientRect(); return st.display !== "none" && st.visibility !== "hidden" && r.width > 0 && r.height > 0 })
          return {
            dlgScrollTop: dlg ? dlg.scrollTop : -1,
            listExists: Boolean(list),
            listScrollSurface: list?.getAttribute('data-scroll-surface') ?? null,
            pageFrameScrollTop: pf ? pf.scrollTop : 0,
          }
        })

        if (cmdCheck.dlgScrollTop !== 0) {
          pushAssertion(
            events,
            'FlowE/command-palette/dialog-scroll',
            'command-palette/dialog-drifted',
            `.command-dialog.scrollTop=${cmdCheck.dlgScrollTop} (expected 0)`,
          )
        }
        if (Math.abs(cmdCheck.pageFrameScrollTop - beforeScroll) > 1) {
          pushAssertion(
            events,
            'FlowE/command-palette/page-scroll',
            'command-palette/outer-scroll-drifted',
            `Outer .page-frame.scrollTop drifted from ${beforeScroll} to ${cmdCheck.pageFrameScrollTop}`,
          )
        }

        events.push({ kind: 'flow', result: await auditPageInvariants(page, 'FlowE/command-palette/arrow-down-5', errorCollector) })
        await page.keyboard.press('Escape')
        await page.waitForTimeout(100)
      } finally {
        await context.close()
      }
      return events
    })

    // -------------------------------------------------------------------------
    // Flow F: Multi-page secondary interactive surfaces (PGC seasons, Search Users, Ranking Weekly, Favorites Timeline)
    // -------------------------------------------------------------------------
    flowTasks.push(async () => {
      const events = []
      const { context, page, errorCollector } = await createAuditedContext(browser, mockBundleCode, origin, {
        width: 1138,
        height: 710,
        theme: 'dark',
        platform: 'desktop',
      })
      try {
        // PGC Multi-season switcher on /video/ep216794
        await navigateHash(page, `/video/${MOCK_IDS.pgcVideoId}`)
        const pgcBrowseTab = page.locator('.side-tab-bar button[role="tab"]').nth(1)
        if ((await pgcBrowseTab.count()) > 0 && (await pgcBrowseTab.isVisible())) {
          await pgcBrowseTab.click()
          await page.waitForTimeout(180)
        }
        events.push({ kind: 'flow', result: await auditPageInvariants(page, 'FlowF/pgc-seasons-rail', errorCollector) })

        // Search Users tab sort/filter rails
        await navigateHash(page, '/search?q=test')
        const userTab = page.locator('button[role="tab"]', { hasText: '用户' }).first()
        if ((await userTab.count()) > 0 && (await userTab.isVisible())) {
          await userTab.click()
          await page.waitForTimeout(200)
        }
        events.push({ kind: 'flow', result: await auditPageInvariants(page, 'FlowF/search-users-rails', errorCollector) })

        // Ranking weekly board + dropdown
        await navigateHash(page, '/ranking')
        const weeklyTab = page.locator('button[role="tab"]', { hasText: /每周/ }).first()
        if ((await weeklyTab.count()) > 0 && (await weeklyTab.isVisible())) {
          await weeklyTab.click()
          await page.waitForTimeout(200)
        }
        events.push({ kind: 'flow', result: await auditPageInvariants(page, 'FlowF/ranking-weekly', errorCollector) })

        // Favorites PGC timeline rail
        await navigateHash(page, '/favorites')
        const timelineTab = page.locator('button[role="tab"]', { hasText: /时间表|追番/ }).first()
        if ((await timelineTab.count()) > 0 && (await timelineTab.isVisible())) {
          await timelineTab.click()
          await page.waitForTimeout(200)
        }
        events.push({ kind: 'flow', result: await auditPageInvariants(page, 'FlowF/favorites-pgc-tab', errorCollector) })
      } finally {
        await context.close()
      }
      return events
    })

    const flowResults = await runWithConcurrency(flowTasks, concurrency)
    for (const chunk of flowResults) allEvents.push(...chunk)
  } finally {
    await browser.close()
    await viteServer.close()
  }

  // Deterministic summary reporting
  const failures = []
  let totalRouteAudits = 0
  let totalFlowChecks = 0

  for (const ev of allEvents) {
    if (ev.kind === 'route') totalRouteAudits += 1
    else totalFlowChecks += 1

    const { result } = ev
    if (result.violations.length > 0) {
      failures.push(result)
      console.error(`\n[FAIL] ${result.label} (${result.violations.length} violation(s))`)
      for (const v of result.violations) {
        console.error(`  - [${v.rule}] ${v.element}: ${v.detail}`)
      }
    } else if (verbose) {
      console.log(
        `[PASS] ${result.label} (els=${result.stats.auditedElementCount}, surfaces=${result.stats.explicitSurfaceCount}, back=${result.stats.backButtonsChecked}, nav=${result.stats.navChecked})`,
      )
    }
  }

  const totalChecks = totalRouteAudits + totalFlowChecks
  const elapsedSec = ((Date.now() - startTime) / 1000).toFixed(1)
  const totalViolationCount = failures.reduce((acc, f) => acc + f.violations.length, 0)

  console.log('\n============================================================')
  console.log(`UI Invariants Audit Summary (${elapsedSec}s)`)
  console.log(`  Route × Viewport checks : ${totalRouteAudits}`)
  console.log(`  Interactive flow checks : ${totalFlowChecks}`)
  console.log(`  Total audit checks      : ${totalChecks}`)
  console.log(`  Failed checks           : ${failures.length}`)
  console.log(`  Total violations        : ${totalViolationCount}`)
  if (screenshotsDir) {
    console.log(`  Proof screenshots dir   : ${screenshotsDir}`)
  }
  console.log('============================================================')

  if (failures.length > 0) {
    process.exitCode = 1
  }
}

runAudit().catch((err) => {
  console.error('[FATAL] ui-invariants-audit crashed:', err)
  process.exitCode = 1
})
