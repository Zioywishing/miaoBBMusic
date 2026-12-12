#!/usr/bin/env node
import { createServer } from 'node:http'
import { createRequire } from 'node:module'
import { copyFile, mkdir, readFile, stat, writeFile } from 'node:fs/promises'
import { createReadStream } from 'node:fs'
import { extname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { auditRenderedBoxModel } from './ui-acceptance/box-model.mjs'

const root = fileURLToPath(new URL('../', import.meta.url))
const require = createRequire(join(root, 'apps/desktop/package.json'))
const { chromium, _electron } = require('playwright')

const args = Object.fromEntries(
  process.argv.slice(2).map((arg) => {
    const eq = arg.indexOf('=')
    if (eq === -1) return [arg.replace(/^--/, ''), 'true']
    return [arg.slice(2, eq), arg.slice(eq + 1)]
  }),
)

const mode = args.mode === 'electron' ? 'electron' : 'web'
const requestedPort = Number.isFinite(Number(args.port)) ? Number(args.port) : 0
const outputDir = resolve(args.output ?? join(root, 'artifacts/perf-audit'))
const maxColdMs = Number(args['max-cold-ms'] ?? 1500)
const maxRafP99Ms = Number(args['max-raf-p99'] ?? 20)
const maxHeapGrowth = Number(args['max-heap-growth'] ?? 0.15)
const skipStress = args['skip-stress'] === 'true'
const strictTouch = args['strict-touch'] !== 'false'

const VIEWPORTS = [
  { name: 'phone-320', width: 320, height: 640, isPhone: true },
  { name: 'phone-360', width: 360, height: 800, isPhone: true },
  { name: 'phone-390', width: 390, height: 844, isPhone: true },
  { name: 'pad-portrait', width: 710, height: 1138, isPhone: false },
  { name: 'pad-landscape', width: 1138, height: 710, isPhone: false },
  { name: 'desktop-1440', width: 1440, height: 900, isPhone: false },
]
const THEMES = ['light', 'dark']

const MIME_TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.woff2': 'font/woff2',
  '.mp4': 'video/mp4',
}

function percentile(values, p) {
  if (!values.length) return 0
  const sorted = [...values].sort((a, b) => a - b)
  const idx = Math.min(sorted.length - 1, Math.max(0, Math.ceil((p / 100) * sorted.length) - 1))
  return Number(sorted[idx].toFixed(2))
}

function startDistServer(port) {
  const distDir = join(root, 'apps/web/dist')
  const fixtureMedia = join(root, 'artifacts/ui-acceptance/2026-11-01/media/fixture-media.mp4')

  const server = createServer(async (req, res) => {
    try {
      const urlPath = decodeURIComponent(new URL(req.url ?? '/', 'http://127.0.0.1').pathname)
      if (urlPath === '/__fixture__/fixture-media.mp4') {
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
      }

      const rel = urlPath === '/' ? 'index.html' : urlPath.replace(/^\/+/, '')
      const full = join(distDir, rel)
      const data = await readFile(full)
      res.setHeader('Content-Type', MIME_TYPES[extname(full)] ?? 'application/octet-stream')
      res.end(data)
    } catch {
      res.statusCode = 404
      res.end('Not Found')
    }
  })

  return new Promise((resolvePromise, rejectPromise) => {
    server.once('error', rejectPromise)
    server.listen(port, '127.0.0.1', () => {
      const addr = server.address()
      resolvePromise({ server, port: typeof addr === 'object' && addr ? addr.port : port })
    })
  })
}

function buildFixtureShimScript(baseUrl, themeMode) {
  return ({ baseUrl: url, themeMode: theme }) => {
    const svgCover = (label, shade) =>
      `data:image/svg+xml;charset=utf-8,${encodeURIComponent(
        `<svg xmlns="http://www.w3.org/2000/svg" width="320" height="180"><rect width="320" height="180" fill="${shade}"/><text x="16" y="100" fill="#888" font-family="sans-serif" font-size="16">${label}</text></svg>`,
      )}`
    const avatarSvg = svgCover('UP', '#2b2b2b')
    const shades = ['#e8e8e8', '#dfdfdf', '#d6d6d6', '#ececec']
    const nowSec = Math.floor(Date.now() / 1000)

    const videos = Array.from({ length: 36 }, (_, idx) => {
      const n = idx + 1
      return {
        id: `video-${n}`,
        bvid: `BV1perf${String(n).padStart(5, '0')}`,
        aid: 200000 + n,
        title: `极简声学现场第 ${n} 期 · 人声与原声吉他室内乐排练`,
        creator: `深夜乐手 ${((n - 1) % 6) + 1}`,
        authorId: `up-${((n - 1) % 6) + 1}`,
        authorAvatar: avatarSvg,
        durationMs: 180000 + n * 4000,
        plays: 15000 + n * 3200,
        danmakuCount: 120 + n * 9,
        pubdate: nowSec - n * 86400,
        coverResourceId: svgCover(`V${n}`, shades[idx % shades.length]),
        tone: 'neutral',
      }
    })

    const settings = {
      resumePlayback: true,
      followSystem: false,
      themeMode: theme,
      autoNext: false,
      autoPlayNext: false,
      playMode: 'order',
      danmaku: {
        enabled: false,
        opacity: 0.85,
        fontScale: 1,
        speed: 1,
        areaPercent: 50,
        hideTop: false,
        hideBottom: false,
        hideScroll: false,
      },
      subtitleEnabled: false,
      showSubtitles: false,
      subtitlePreferredLan: 'zh-CN',
      showHomeCategories: false,
      showSearchDiscovery: false,
      showDanmaku: false,
      enableMiniPlayer: true,
      showComments: true,
      showRelated: true,
      showCommentBadges: false,
      showResumePrompt: false,
      showFollowingNav: true,
      lastFeedCategory: 'rcmd',
      mobileNavPosition: 'bottom',
    }

    const snapshot = {
      platform: 'desktop',
      auth: {
        status: 'authenticated',
        user: { id: 'user-1', name: '喵春', avatarResourceId: avatarSvg },
      },
      favorites: {
        id: 'root',
        name: '本地收藏',
        videoIds: [],
        children: [
          { id: 'folder-1', name: '练唱曲目', videoIds: videos.slice(0, 12).map((v) => v.id), children: [] },
        ],
      },
      favoriteVideos: videos.slice(0, 12).map((v) => ({
        id: v.id,
        bvid: v.bvid,
        title: v.title,
        creator: v.creator,
        durationMs: v.durationMs,
        coverResourceId: v.coverResourceId,
      })),
      settings,
      player: null,
      revision: '1',
      storage: { mediaCacheBytes: 12000000, totalBytes: 24000000 },
    }

    const makeComments = (aid) =>
      Array.from({ length: 18 }, (_, idx) => ({
        rpid: aid * 100 + idx + 1,
        aid,
        root: 0,
        parent: 0,
        memberMid: idx === 0 ? 'user-1' : `mem-${idx + 10}`,
        memberName: idx === 0 ? '喵春' : `乐迷 ${idx + 1}`,
        memberAvatar: avatarSvg,
        memberLevel: 5,
        isUp: idx === 1,
        isPinned: idx === 0,
        message: `第 ${idx + 1} 条现场听感记录，00:12 副歌和声非常干净。`,
        emotes: [],
        pictures: [],
        likeCount: 20 + idx * 3,
        liked: false,
        replyCount: 0,
        ctime: nowSec - (idx + 1) * 300,
        location: 'IP属地：上海',
        repliesPreview: [],
      }))

    const listeners = new Set()
    let miniMode = false
    window.miaoNative = {
      platform: 'desktop',
      subscribe(fn) {
        listeners.add(fn)
        return () => listeners.delete(fn)
      },
      async request(method, payload = {}) {
        switch (method) {
          case 'system.handshake':
            return {
              selectedProtocolVersion: 1,
              platform: 'desktop',
              capabilities: ['auth', 'search', 'favorites', 'native-media-pipeline', 'plugins', 'settings'],
            }
          case 'app.getBootstrapSnapshot':
          case 'app.getCoreSnapshot':
            return snapshot
          case 'storage.getUsage':
            return snapshot.storage
          case 'feed.recommended': {
            const page = Math.max(1, Number(payload.page ?? 1))
            const start = ((page - 1) * 18) % videos.length
            const slice = videos.slice(start, start + 18)
            return { items: slice, page, hasMore: page < 2 }
          }
          case 'following.portal':
            return {
              items: Array.from({ length: 6 }, (_, i) => ({
                mid: `up-${i + 1}`,
                name: `深夜乐手 ${i + 1}`,
                avatarResourceId: avatarSvg,
                hasUpdate: i < 2,
              })),
            }
          case 'following.feed':
            return {
              items: videos.slice(0, 18).map((v, i) => ({
                ...v,
                dynamicId: `dyn-${i + 1}`,
                pubTs: v.pubdate,
                pubLabel: '2小时前',
              })),
              offset: '',
              hasMore: false,
            }
          case 'search.videos':
            return { items: videos.slice(0, 18), nextCursor: '', total: 18 }
          case 'search.users':
            return { items: [], page: 1, total: 0, nextCursor: '', hasMore: false }
          case 'search.hot':
            return { items: [{ keyword: '吉他不插电', showName: '吉他不插电', iconType: 0 }] }
          case 'search.suggest':
            return { items: [] }
          case 'search.history':
            return { items: [] }
          case 'history.list':
            return {
              items: videos.slice(0, 16).map((v, i) => ({
                videoId: v.id,
                partId: `${v.id}-part-1`,
                title: v.title,
                authorName: v.creator,
                authorId: v.authorId,
                coverResourceId: v.coverResourceId,
                durationMs: v.durationMs,
                positionMs: 32000 + i * 2000,
                watchedAt: nowSec - i * 3600,
              })),
            }
          case 'history.cloudList':
            return {
              items: videos.slice(0, 16).map((v, i) => ({
                videoId: v.id,
                aid: v.aid,
                partId: `${v.id}-part-1`,
                title: v.title,
                authorName: v.creator,
                authorId: v.authorId,
                coverResourceId: v.coverResourceId,
                durationMs: v.durationMs,
                positionMs: 32000 + i * 2000,
                progressPercent: 25,
                finished: false,
                watchedAt: nowSec - i * 3600,
              })),
              max: 0,
              viewAt: 0,
              hasMore: false,
            }
          case 'cloudFavorites.folders':
            return {
              items: [
                {
                  id: 1001,
                  fid: 1001,
                  mid: 'user-1',
                  title: '默认收藏夹',
                  coverResourceId: videos[0].coverResourceId,
                  attr: 0,
                  mediaCount: 12,
                  isPrivate: false,
                  isDefault: true,
                },
              ],
            }
          case 'cloudFavorites.resources':
            return {
              folderId: 1001,
              items: videos.slice(0, 12).map((v) => ({ ...v, favTime: nowSec, invalid: false })),
              hasMore: false,
              page: 1,
            }
          case 'watchLater.list':
            return {
              total: 12,
              items: videos.slice(0, 12).map((v) => ({
                ...v,
                partId: `${v.id}-part-1`,
                progressMs: 0,
                progressPercent: 0,
                watched: false,
                addAt: nowSec,
                invalid: false,
              })),
            }
          case 'video.getDetail': {
            const found = videos.find((v) => v.id === payload.videoId || v.bvid === payload.videoId) ?? videos[0]
            return {
              ...found,
              description: '现场录制纯享，支持音轨分离与人声练唱。',
              parts: [
                { id: `${found.id}-part-1`, title: '完整现场版', durationMs: found.durationMs },
              ],
              stats: {
                view: found.plays,
                like: 3200,
                coin: 640,
                favorite: 1280,
                reply: 18,
                danmaku: found.danmakuCount,
                share: 210,
              },
              relation: { liked: false, coined: 0, favorited: false, following: false },
              season: null,
            }
          }
          case 'video.related':
            return { items: videos.slice(1, 9) }
          case 'comments.list': {
            const found = videos.find((v) => v.id === payload.videoId) ?? videos[0]
            const aid = Number(payload.aid ?? found.aid)
            return {
              aid,
              total: 18,
              next: 0,
              nextOffset: null,
              isEnd: true,
              pinned: null,
              items: makeComments(aid),
            }
          }
          case 'subtitles.list':
            return { cid: 1, needLogin: false, tracks: [] }
          case 'danmaku.list':
            return { items: [] }
          case 'plugins.list':
            return { items: [] }
          case 'bookmarks.list':
            return { items: [] }
          case 'settings.update':
            Object.assign(snapshot.settings, payload)
            return snapshot.settings
          case 'history.upsert':
            return { saved: true }
          case 'media.resolve':
            return {
              sourceId: `src-${payload.videoId ?? 'v1'}`,
              videoUrl: `${url}/__fixture__/fixture-media.mp4`,
              audioUrl: `${url}/__fixture__/fixture-media.mp4`,
              durationMs: 12000,
              contentIdentity: {
                videoId: payload.videoId ?? 'video-1',
                partId: payload.partId ?? 'video-1-part-1',
                quality: 80,
              },
              selection: { videoQuality: 80, audioQuality: 30280 },
            }
          case 'media.release':
            return { released: true }
          case 'window.miniMode':
            miniMode = Boolean(payload.enabled)
            return { enabled: miniMode, supported: true }
          case 'window.mediaKeysActive':
            return { active: Boolean(payload.active), registered: [] }
          case 'window.fullscreen':
            return { fullscreen: Boolean(payload.fullscreen) }
          default:
            return {}
        }
      },
    }
  }
}

async function navigate(page, path, settleMs = 280) {
  await page.evaluate((targetPath) => {
    const router = document.querySelector('#app')?.__vue_app__?.config?.globalProperties?.$router
    if (!router) throw new Error('VUE_ROUTER_UNAVAILABLE')
    return router.push(targetPath)
  }, path)
  await page.waitForTimeout(settleMs)
}

async function measureScrollSweep(page, steps = 20) {
  return page.evaluate(
    async ({ stepCount }) => {
      const frames = Array.from(document.querySelectorAll('.page-frame:not(.is-immersive)'))
      const scroller =
        frames.find((el) => el.offsetParent !== null && el.scrollHeight > el.clientHeight) ??
        frames.find((el) => el.offsetParent !== null) ??
        document.scrollingElement ??
        document.documentElement
      const maxScroll = Math.max(0, scroller.scrollHeight - scroller.clientHeight)
      const sweepLongTasks = []
      let po = null
      try {
        po = new PerformanceObserver((list) => {
          for (const entry of list.getEntries()) {
            if (entry.duration > 50) {
              sweepLongTasks.push({
                name: entry.name,
                duration: Number(entry.duration.toFixed(1)),
              })
            }
          }
        })
        po.observe({ type: 'longtask', buffered: false })
      } catch {
        // unsupported
      }
      // Wait 2 warm rAFs before measuring smooth scroll
      await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))
      const deltas = []
      let last = performance.now()
      let running = true
      const tick = (now) => {
        deltas.push(now - last)
        last = now
        if (running) requestAnimationFrame(tick)
      }
      const rafId = requestAnimationFrame(tick)
      const half = Math.max(1, Math.floor(stepCount / 2))
      for (let i = 1; i <= stepCount; i++) {
        const ratio = i <= half ? i / half : (stepCount - i) / Math.max(1, stepCount - half)
        scroller.scrollTop = Math.round(maxScroll * ratio)
        await new Promise((r) => requestAnimationFrame(r))
      }
      running = false
      cancelAnimationFrame(rafId)
      po?.disconnect()
      return {
        samples: deltas.slice(2),
        maxScroll,
        sweepLongTasks,
        scrollOverflowPx: Math.max(0, document.documentElement.scrollWidth - window.innerWidth),
      }
    },
    { stepCount: steps },
  )
}

async function checkLayoutAndTargets(page, isPhone) {
  return page.evaluate(
    async ({ checkPhoneTargets }) => {
      const overflowPx = Math.max(0, document.documentElement.scrollWidth - window.innerWidth)
      const frames = Array.from(document.querySelectorAll('.page-frame:not(.is-immersive)'))
      const scroller =
        frames.find((el) => el.offsetParent !== null && el.scrollHeight > el.clientHeight) ??
        frames.find((el) => el.offsetParent !== null) ??
        document.scrollingElement ??
        document.documentElement
      let prevScrollHeight = -1
      for (let settle = 0; settle < 8; settle += 1) {
        scroller.scrollTop = scroller.scrollHeight
        await new Promise((r) => requestAnimationFrame(r))
        if (scroller.scrollHeight === prevScrollHeight && Math.abs(scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight) <= 2) {
          break
        }
        prevScrollHeight = scroller.scrollHeight
      }
      scroller.scrollTop = scroller.scrollHeight

      const mini = document.querySelector('.mini-player-bar')
      const bottomNav = document.querySelector('.mobile-bottom-nav, .bottom-nav')
      const visibleMini = mini && mini.getBoundingClientRect().height > 0 ? mini : null
      const visibleBottomNav = bottomNav && bottomNav.getBoundingClientRect().height > 0 ? bottomNav : null
      const items = Array.from(scroller.querySelectorAll('[data-testid="video-card"]')).filter(
        (el) => el.getBoundingClientRect().height > 0,
      )
      let bottomClearanceOk = true
      let bottomGapPx = null
      if (items.length > 0 && (visibleMini || visibleBottomNav)) {
        const lastRect = items[items.length - 1].getBoundingClientRect()
        const obsTop = Math.min(
          visibleMini ? visibleMini.getBoundingClientRect().top : window.innerHeight,
          visibleBottomNav ? visibleBottomNav.getBoundingClientRect().top : window.innerHeight,
        )
        bottomGapPx = Math.round(obsTop - lastRect.bottom)
        if (lastRect.bottom > obsTop - 12 && scroller.scrollHeight > scroller.clientHeight) {
          bottomClearanceOk = false
        }
      }
      scroller.scrollTop = 0

      const touchViolations = []
      if (checkPhoneTargets) {
        const candidates = Array.from(
          document.querySelectorAll(
            'nav a, nav button, .topbar button, .mobile-bottom-nav a, .mobile-bottom-nav button, .bottom-nav a, .bottom-nav button',
          ),
        )
        for (const el of candidates) {
          const rect = el.getBoundingClientRect()
          if (rect.width === 0 || rect.height === 0) continue
          const style = getComputedStyle(el)
          if (style.visibility === 'hidden' || style.display === 'none') continue
          if (rect.width < 44 || rect.height < 44) {
            touchViolations.push({
              label: (el.getAttribute('aria-label') || el.textContent || el.localName).trim().slice(0, 32),
              width: Math.round(rect.width),
              height: Math.round(rect.height),
            })
          }
        }
      }

      return { overflowPx, bottomClearanceOk, bottomGapPx, touchViolations }
    },
    { checkPhoneTargets: isPhone },
  )
}

async function runWebAudit() {
  const { server, port } = await startDistServer(requestedPort)
  const baseUrl = `http://127.0.0.1:${port}`
  const browser = await chromium.launch({ headless: true, args: ['--no-sandbox'] })

  const results = []
  let stressResult = null
  const failures = []

  try {
    for (const vp of VIEWPORTS) {
      for (const theme of THEMES) {
        const context = await browser.newContext({
          viewport: { width: vp.width, height: vp.height },
          colorScheme: theme,
        })
        const page = await context.newPage()
        const errors = []
        page.on('console', (msg) => {
          if (msg.type() === 'error') errors.push(`console.error: ${msg.text()}`)
        })
        page.on('pageerror', (err) => errors.push(`pageerror: ${err.message}`))
        await page.addInitScript(buildFixtureShimScript(baseUrl, theme), { baseUrl, themeMode: theme })
        await page.addInitScript(() => {
          window.__perfAuditErrors = []
          window.addEventListener('unhandledrejection', (e) => {
            window.__perfAuditErrors.push(String(e.reason ?? 'unhandledrejection'))
          })
        })

        const navStart = Date.now()
        await page.goto(`${baseUrl}/index.html#/home`, { waitUntil: 'domcontentloaded' })
        await page.waitForSelector('[data-testid="app-ready"]', { timeout: 15000 })
        const coldStartMs = Date.now() - navStart

        await page.evaluate(() => {
          window.__perfLongTasks = []
          try {
            const po = new PerformanceObserver((list) => {
              for (const entry of list.getEntries()) {
                if (entry.duration > 50) {
                  window.__perfLongTasks.push({
                    name: entry.name,
                    duration: Number(entry.duration.toFixed(1)),
                  })
                }
              }
            })
            po.observe({ type: 'longtask', buffered: false })
            window.__perfLongTaskObserver = po
          } catch {
            // longtask observer unsupported in some builds
          }
        })

        const allRafDeltas = []
        const scrollLongTasks = []
        const routeStats = []
        let maxOverflowPx = 0
        let bottomClearanceOk = true
        const touchViolations = []

        const routesToSweep = ['/home', '/following', '/search', '/history', '/favorites', '/video/video-1']
        for (const routePath of routesToSweep) {
          await navigate(page, routePath, routePath === '/video/video-1' ? 450 : 280)
          const sweep = await measureScrollSweep(page, 20)
          allRafDeltas.push(...sweep.samples)
          scrollLongTasks.push(...sweep.sweepLongTasks)
          maxOverflowPx = Math.max(maxOverflowPx, sweep.scrollOverflowPx)
          routeStats.push({
            route: routePath,
            maxScroll: sweep.maxScroll,
            rafP99Ms: percentile(sweep.samples, 99),
            longTasks: sweep.sweepLongTasks.length,
          })
          if (routePath === '/home') {
            const check = await checkLayoutAndTargets(page, vp.isPhone)
            maxOverflowPx = Math.max(maxOverflowPx, check.overflowPx)
            if (!check.bottomClearanceOk) bottomClearanceOk = false
            touchViolations.push(...check.touchViolations)
          }
        }

        // Return to /home (with MiniPlayer active if video started) and re-check overflow + bottom clearance
        await navigate(page, '/home', 280)
        const miniCheck = await checkLayoutAndTargets(page, vp.isPhone)
        maxOverflowPx = Math.max(maxOverflowPx, miniCheck.overflowPx)
        if (!miniCheck.bottomClearanceOk) bottomClearanceOk = false

        const boxModel = await auditRenderedBoxModel(page)
        const pageExtras = await page.evaluate(() => ({
          totalLongTasks: window.__perfLongTasks ?? [],
          unhandled: window.__perfAuditErrors ?? [],
        }))
        errors.push(...pageExtras.unhandled.map((e) => `unhandledrejection: ${e}`))

        const rafP95 = percentile(allRafDeltas, 95)
        const rafP99 = percentile(allRafDeltas, 99)

        const passReasons = []
        if (coldStartMs > maxColdMs) passReasons.push(`coldStart ${coldStartMs}ms > ${maxColdMs}ms`)
        if (rafP99 > maxRafP99Ms) passReasons.push(`rAF p99 ${rafP99}ms > ${maxRafP99Ms}ms`)
        if (scrollLongTasks.length > 0) passReasons.push(`${scrollLongTasks.length} scroll longtask(s) > 50ms`)
        if (maxOverflowPx > 0) passReasons.push(`overflow ${maxOverflowPx}px > 0px`)
        if (!bottomClearanceOk) passReasons.push('bottom clearance < 12px')
        if (strictTouch && touchViolations.length > 0) passReasons.push(`${touchViolations.length} phone touch target(s) < 44px`)
        if (boxModel.failures > 0) passReasons.push(`${boxModel.failures} non-border-box elements`)
        if (errors.length > 0) passReasons.push(`${errors.length} runtime error(s)`)

        const pass = passReasons.length === 0
        if (!pass) failures.push(`${vp.name}/${theme}: ${passReasons.join('; ')}`)

        results.push({
          viewport: vp.name,
          width: vp.width,
          height: vp.height,
          theme,
          coldStartMs,
          rafP95Ms: rafP95,
          rafP99Ms: rafP99,
          longTasks: scrollLongTasks.length,
          routeInitLongTasks: pageExtras.totalLongTasks.length,
          overflowPx: maxOverflowPx,
          bottomClearanceOk,
          bottomGapPx: miniCheck.bottomGapPx,
          touchViolationsCount: touchViolations.length,
          touchViolations,
          routeStats,
          boxModelElements: boxModel.elements,
          boxModelFailures: boxModel.failures,
          errors,
          pass,
          reasons: passReasons,
        })

        await context.close()
      }
    }

    if (!skipStress) {
      const context = await browser.newContext({
        viewport: { width: 1440, height: 900 },
        colorScheme: 'light',
      })
      const page = await context.newPage()
      const cdp = await context.newCDPSession(page)
      const stressErrors = []
      page.on('console', (msg) => {
        if (msg.type() === 'error') stressErrors.push(msg.text())
      })
      page.on('pageerror', (err) => stressErrors.push(err.message))
      await page.addInitScript(buildFixtureShimScript(baseUrl, 'light'), { baseUrl, themeMode: 'light' })
      await page.goto(`${baseUrl}/index.html#/home`, { waitUntil: 'domcontentloaded' })
      await page.waitForSelector('[data-testid="app-ready"]', { timeout: 15000 })

      const measureHeap = async () => {
        await cdp.send('HeapProfiler.collectGarbage')
        const { usedSize } = await cdp.send('Runtime.getHeapUsage')
        return usedSize
      }

      const routePlan = []
      const browseRoutes = ['/home', '/following', '/search', '/history', '/favorites']
      for (let i = 1; i <= 30; i++) {
        routePlan.push(`/video/video-${i}`)
        if (i <= 20) routePlan.push(browseRoutes[(i - 1) % browseRoutes.length])
      }
      // Exactly 50 route navigations including 30 distinct videos
      let heapAt10 = 0
      let heapAt50 = 0
      for (let hop = 0; hop < routePlan.length; hop++) {
        await navigate(page, routePlan[hop], 140)
        if (hop === 9) heapAt10 = await measureHeap()
      }
      heapAt50 = await measureHeap()

      const leakCheck = await page.evaluate(() => {
        const pinia = document.querySelector('#app')?.__vue_app__?.config?.globalProperties?.$pinia
        const commentsStore = pinia?._s?.get?.('comments')
        const cachedCommentVideos = commentsStore ? Object.keys(commentsStore.byVideo ?? {}).length : 0
        const stuckVeils = document.querySelectorAll('.page-transition-veil').length
        const leakedMenus = document.querySelectorAll('[data-testid="tile-context-menu"]').length
        return { cachedCommentVideos, stuckVeils, leakedMenus }
      })

      const heapGrowthRatio = heapAt10 > 0 ? Number(((heapAt50 - heapAt10) / heapAt10).toFixed(4)) : 0
      const stressReasons = []
      if (leakCheck.cachedCommentVideos > 20) {
        stressReasons.push(`commentsStore.byVideo has ${leakCheck.cachedCommentVideos} videos (> 20 LRU cap)`)
      }
      if (heapGrowthRatio > maxHeapGrowth) {
        stressReasons.push(`heap growth ${(heapGrowthRatio * 100).toFixed(1)}% > ${(maxHeapGrowth * 100).toFixed(0)}%`)
      }
      if (leakCheck.stuckVeils > 0) stressReasons.push(`${leakCheck.stuckVeils} stuck transition veil(s)`)
      if (leakCheck.leakedMenus > 0) stressReasons.push(`${leakCheck.leakedMenus} leaked tile menu(s)`)
      if (stressErrors.length > 0) stressReasons.push(`${stressErrors.length} stress error(s)`)

      const stressPass = stressReasons.length === 0
      if (!stressPass) failures.push(`stress-50-nav: ${stressReasons.join('; ')}`)

      stressResult = {
        hops: routePlan.length,
        distinctVideos: 30,
        cachedCommentVideos: leakCheck.cachedCommentVideos,
        heapAt10Bytes: heapAt10,
        heapAt50Bytes: heapAt50,
        heapGrowthRatio,
        stuckVeils: leakCheck.stuckVeils,
        leakedMenus: leakCheck.leakedMenus,
        errors: stressErrors,
        pass: stressPass,
        reasons: stressReasons,
      }
      await context.close()
    }
  } finally {
    await browser.close()
    await new Promise((resolveClose) => server.close(resolveClose))
  }

  return { results, stressResult, failures }
}

async function runElectronAudit() {
  const { server, port } = await startDistServer(requestedPort)
  const dataDir = join(outputDir, 'electron-native-data')
  const userDataDir = join(outputDir, 'electron-user-data')
  await mkdir(dataDir, { recursive: true })
  await mkdir(userDataDir, { recursive: true })
  const fixtureSrc = join(root, 'artifacts/ui-acceptance/2026-11-01/media/fixture-media.mp4')
  try {
    await copyFile(fixtureSrc, join(dataDir, 'fixture-media.mp4'))
  } catch {
    // optional if fixture media absent
  }

  const app = await _electron.launch({
    executablePath: require('electron'),
    args: ['--no-sandbox', join(root, 'apps/desktop')],
    cwd: root,
    env: {
      ...process.env,
      MIAOBB_WEB_URL: `http://127.0.0.1:${port}/index.html#/home`,
      MIAOBB_NATIVE_SIDECAR: join(root, 'target/debug/miaobb-native-host'),
      MIAOBB_SOURCE_MODE: 'fixture',
      MIAOBB_DATA_DIR: dataDir,
      MIAOBB_USER_DATA_DIR: userDataDir,
    },
    timeout: 60000,
  })

  const failures = []
  const errors = []
  let electronResult = null

  try {
    const page = await app.firstWindow()
    page.on('console', (msg) => {
      if (msg.type() === 'error') errors.push(msg.text())
    })
    page.on('pageerror', (err) => errors.push(err.message))

    const start = Date.now()
    await page.waitForSelector('[data-testid="app-ready"]', { timeout: 20000 })
    const coldStartMs = Date.now() - start

    const sweep = await measureScrollSweep(page, 14)
    const rafP99Ms = percentile(sweep.samples, 99)
    const boxModel = await auditRenderedBoxModel(page)
    const miniToggle = await page.evaluate(async () => {
      const enter = await window.miaoWeb?.request?.('window.miniMode', { enabled: true })
      const exit = await window.miaoWeb?.request?.('window.miniMode', { enabled: false })
      return { enter, exit }
    })

    const reasons = []
    if (coldStartMs > maxColdMs * 2) reasons.push(`electron coldStart ${coldStartMs}ms`)
    if (rafP99Ms > maxRafP99Ms) reasons.push(`rAF p99 ${rafP99Ms}ms > ${maxRafP99Ms}ms`)
    if (sweep.scrollOverflowPx > 0) reasons.push(`overflow ${sweep.scrollOverflowPx}px`)
    if (boxModel.failures > 0) reasons.push(`${boxModel.failures} non-border-box`)
    if (errors.length > 0) reasons.push(`${errors.length} runtime error(s)`)
    if (reasons.length) failures.push(`electron: ${reasons.join('; ')}`)

    electronResult = {
      viewport: 'electron-desktop',
      coldStartMs,
      rafP99Ms,
      overflowPx: sweep.scrollOverflowPx,
      boxModelElements: boxModel.elements,
      boxModelFailures: boxModel.failures,
      miniToggle,
      errors,
      pass: reasons.length === 0,
      reasons,
    }
  } finally {
    await app.close()
    await new Promise((resolveClose) => server.close(resolveClose))
  }

  return { results: electronResult ? [electronResult] : [], stressResult: null, failures }
}

function formatMarkdown(summary) {
  const lines = [
    '# MiaoMusic Multi-Device Performance Audit',
    '',
    `- Timestamp: ${summary.timestamp}`,
    `- Mode: ${summary.mode}`,
    `- Overall Status: **${summary.status}**`,
    '',
    '| Viewport | Theme | Cold Start | rAF p95 | rAF p99 | LongTasks | Overflow | BoxModel | Errors | Status |',
    '| :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | :---: |',
  ]
  for (const row of summary.results) {
    lines.push(
      `| ${row.viewport} | ${row.theme ?? 'default'} | ${row.coldStartMs}ms | ${row.rafP95Ms ?? '-'}ms | ${row.rafP99Ms}ms | ${row.longTasks ?? 0} | ${row.overflowPx}px | ${row.boxModelFailures === 0 ? 'PASS' : 'FAIL'} | ${row.errors.length} | ${row.pass ? 'PASS' : 'FAIL'} |`,
    )
  }
  if (summary.stressResult) {
    const s = summary.stressResult
    lines.push(
      '',
      '## 50-Navigation Memory & LRU Stress Test',
      '',
      `- Hops: ${s.hops} (${s.distinctVideos} distinct videos)`,
      `- Cached comment videos (cap <= 20): **${s.cachedCommentVideos}**`,
      `- Heap growth (hop 10 -> hop 50): **${(s.heapGrowthRatio * 100).toFixed(2)}%** (limit <= ${(maxHeapGrowth * 100).toFixed(0)}%)`,
      `- Stuck transition veils: ${s.stuckVeils} | Leaked menus: ${s.leakedMenus}`,
      `- Status: **${s.pass ? 'PASS' : 'FAIL'}**`,
    )
  }
  if (summary.failures.length) {
    lines.push('', '## Failures', ...summary.failures.map((f) => `- ${f}`))
  }
  return lines.join('\n') + '\n'
}

async function main() {
  await mkdir(outputDir, { recursive: true })
  const run = mode === 'electron' ? await runElectronAudit() : await runWebAudit()
  const summary = {
    timestamp: new Date().toISOString(),
    mode,
    thresholds: { maxColdMs, maxRafP99Ms, maxHeapGrowth },
    status: run.failures.length === 0 ? 'PASS' : 'FAIL',
    results: run.results,
    stressResult: run.stressResult,
    failures: run.failures,
  }

  await writeFile(join(outputDir, 'latest.json'), JSON.stringify(summary, null, 2) + '\n', 'utf8')
  const md = formatMarkdown(summary)
  await writeFile(join(outputDir, 'latest.md'), md, 'utf8')
  console.log(md)

  if (run.failures.length > 0) {
    process.exitCode = 1
  }
}

main().catch((err) => {
  console.error('[perf-audit] fatal:', err)
  process.exit(1)
})
