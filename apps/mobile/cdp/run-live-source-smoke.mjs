import { connectPage } from '#cdp-client'

const endpoint = process.env.MIAOBB_CDP_ENDPOINT ?? 'http://127.0.0.1:9225'
const timeout = Number(process.env.MIAOBB_CDP_TIMEOUT_MS ?? 180_000)
const page = await connectPage(endpoint, timeout)

try {
  if (!page.target.url.startsWith('http://127.0.0.1:')) throw new Error(`release WebView 未加载 APK 内置 SPA: ${page.target.url}`)
  await page.waitFor("document.querySelector('[data-testid=app-ready]')", 'release 应用启动')
  const handshake = await page.nativeRequest('system.handshake')
  if (handshake.platform !== 'mobile') throw new Error(`Rust FFI platform 不是 mobile: ${JSON.stringify(handshake)}`)
  const bootstrap = await page.nativeRequest('app.getBootstrapSnapshot')
  if (bootstrap.auth?.user?.id === 'fixture-user') throw new Error('release 泄漏了 test fixture source')
  if (!bootstrap.inferenceRuntime?.provider || !['cpu', 'gpu'].includes(bootstrap.inferenceRuntime.deviceKind)) {
    throw new Error(`release 缺少 Native 推理设备: ${JSON.stringify(bootstrap.inferenceRuntime)}`)
  }

  const search = await page.nativeRequest('search.videos', { query: '音乐现场', cursor: '' })
  if (!Array.isArray(search.items) || search.items.length === 0) throw new Error('Bilibili 真实搜索返回空结果')
  if (search.items.some((item) => String(item.id).includes('FIXTURE') || String(item.id).includes('MOCK'))) throw new Error('release 搜索结果包含测试数据')
  const first = search.items[0]
  const detail = await page.nativeRequest('video.getDetail', { videoId: first.id })
  if (!detail.parts?.length) throw new Error('Bilibili 真实详情缺少分 P')
  const player = await page.nativeRequest('player.createSession', { videoId: first.id, partId: detail.parts[0].id })
  if (!player.mediaUrl?.startsWith('http://127.0.0.1:')) throw new Error(`真实播放未经过 Native Gateway: ${player.mediaUrl}`)
  const media = await page.evaluate(`fetch(${JSON.stringify(player.mediaUrl)}, { headers: { Range: 'bytes=0-1023' } }).then(async (response) => ({ status: response.status, bytes: [...new Uint8Array(await response.arrayBuffer())] }))`)
  if (media.status !== 206) throw new Error(`真实媒体 Range 请求失败: ${media.status}`)
  if (!Buffer.from(media.bytes).includes(Buffer.from('ftyp'))) throw new Error('真实媒体响应不是 MP4 容器')
  console.log(`mobile-live: Bilibili search/detail/player passed with ${first.id}`)

  await page.navigateHash('/search')
  await page.waitFor("document.querySelector('h1')?.textContent.trim() === '搜索视频'", '真实搜索页')
  await page.waitFor("document.querySelector('[data-testid=search-idle]')", '真实搜索空状态')
  await page.fillByAria('搜索关键词', '音乐现场')
  await page.clickByText('搜索')
  await page.waitFor("document.querySelectorAll('[data-testid=video-card]').length > 0", '真实搜索首屏')
  const firstPageCount = await page.evaluate("document.querySelectorAll('[data-testid=video-card]').length")
  await page.waitFor("document.querySelector('.load-more')", '自动加载触发器')
  await page.evaluate("document.querySelector('.load-more').scrollIntoView({ block: 'center' })")
  await page.waitFor(`document.querySelectorAll('[data-testid=video-card]').length > ${firstPageCount}`, '滚动自动加载更多')
  console.log(`mobile-live: UI infinite loading passed (${firstPageCount} -> more)`)

  await page.navigateHash('/login')
  await page.waitFor("document.querySelector('h2')?.textContent.trim() === '登录哔哩哔哩'", '登录页')
  await page.clickByText('获取登录二维码')
  await page.waitFor("document.querySelector('.qr img')?.src.startsWith('http://127.0.0.1:')", '真实 Bilibili 登录二维码')
  const qrUrl = await page.evaluate("document.querySelector('.qr img')?.src")
  const qrStatus = await page.evaluate(`fetch(${JSON.stringify(qrUrl)}).then((response) => response.status)`)
  if (qrStatus !== 200) throw new Error(`Native QR Resource Gateway 失败: ${qrStatus}`)

  const viewport = await page.evaluate("({ width: window.innerWidth, rootFontSize: getComputedStyle(document.documentElement).fontSize })")
  if (viewport.width > 750 || !viewport.rootFontSize.endsWith('px')) throw new Error(`移动端 rem 视口无效: ${JSON.stringify(viewport)}`)
  if (page.errors.length) throw new Error(`Flutter release WebView console errors:\n${page.errors.join('\n')}`)
  console.log('Flutter Android release live-source CDP passed: bundled SPA, Rust FFI, Bilibili and Native gateways')
} finally {
  page.close()
}
