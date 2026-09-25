import { connectPage } from '#cdp-client'

const endpoint = process.env.MIAOBB_CDP_ENDPOINT ?? 'http://127.0.0.1:9223'
const timeout = Number(process.env.MIAOBB_CDP_TIMEOUT_MS ?? 180_000)
const page = await connectPage(endpoint, timeout)
const folderName = `移动端验收-${Date.now()}`
const childName = `${folderName}-二级`
const renamedChildName = `${folderName}-练唱`

async function startAndObserveGatedSeparation(cancelWhenObserved) {
  const before = await page.nativeRequest('app.getBootstrapSnapshot')
  const existingTaskIds = new Set(before.tasks.map((task) => task.taskId))
  await page.clickByText('伴奏')
  await waitForPlayer("document.body.textContent.includes('正在生成伴奏…') && document.querySelector('[data-player-media]').paused && !document.querySelector('[data-player-audio]')", '推理完成前的视频 loading 与伴奏播放门禁')
  const snapshot = await page.nativeRequest('app.getBootstrapSnapshot')
  const task = snapshot.tasks.find((candidate) => candidate.kind === 'separation' && !existingTaskIds.has(candidate.taskId) && ['queued', 'running'].includes(candidate.status))
  if (!task || task.playable) throw new Error(`推理中的任务被错误标记为可播放: ${JSON.stringify(task)}`)
  if (cancelWhenObserved) await page.clickByText('取消处理')
  return task.taskId
}

async function waitForPlayer(expression, label) {
  const startedAt = Date.now()
  while (Date.now() - startedAt < timeout) {
    await page.refreshComponent('index')
    if (await page.evaluate(`Boolean(${expression})`)) return
    await new Promise((resolve) => setTimeout(resolve, 100))
  }
  throw new Error(`${label} timed out`)
}

try {
  if (!page.target.url.startsWith('http://127.0.0.1:')) throw new Error(`WebView 未加载 APK 内置 SPA: ${page.target.url}`)
  await page.waitFor("document.querySelector('[data-testid=app-ready]')", '应用启动')
  const handshake = await page.nativeRequest('system.handshake')
  if (handshake.platform !== 'mobile') throw new Error(`Native 平台错误: ${JSON.stringify(handshake)}`)
  for (const capability of ['auth', 'search', 'favorites', 'player', 'separation', 'models', 'settings']) {
    if (!handshake.capabilities.includes(capability)) throw new Error(`缺少 Native capability: ${capability}`)
  }
  const bootstrap = await page.nativeRequest('app.getBootstrapSnapshot')
  if (bootstrap.auth?.user?.id !== 'fixture-user') throw new Error('CDP fixture 构建未连接 test-only Rust Fixture Source')
  console.log('mobile-cdp: bundled SPA and Rust FFI handshake passed')

  await page.navigateHash('/settings')
  await page.waitFor("document.querySelector('h1')?.textContent.trim() === '设置'", '设置页登录状态')
  await page.clickByText('退出登录')
  await page.waitFor("location.hash === '#/login' && document.body.textContent.includes('获取登录二维码')", '退出登录')
  await page.clickByText('获取登录二维码')
  await page.waitFor("document.querySelector('.qr img')?.src.startsWith('http://127.0.0.1:')", 'fixture 登录二维码')
  await page.waitFor("location.hash === '#/search'", '二维码登录轮询完成')
  const authenticated = await page.nativeRequest('app.getBootstrapSnapshot')
  if (authenticated.auth?.user?.id !== 'fixture-user') throw new Error('二维码登录没有恢复 Native 会话')
  console.log('mobile-cdp: logout, QR resource and login polling passed')

  await page.navigateHash('/search')
  await page.waitFor("document.querySelector('h1')?.textContent.trim() === '搜索视频'", '搜索页')
  if (!await page.evaluate("document.querySelector('[data-testid=video-card]')")) {
    await page.waitFor("document.querySelector('[data-testid=search-idle]')", '搜索空状态')
    await page.fillByAria('搜索关键词', '移动验收')
    await page.clickByText('搜索')
  }
  await page.waitFor("document.querySelectorAll('[data-testid=video-card]').length >= 6", '首屏搜索结果')
  await page.waitFor("document.querySelectorAll('[data-testid=video-card]').length === 12", '滚动自动加载更多')
  console.log('mobile-cdp: empty state, fixture search and infinite loading passed')

  await page.clickSelector('[data-testid=video-card]')
  await page.waitFor("location.hash.startsWith('#/video/BV1FIXTURE')", '视频详情')
  await page.waitFor("document.querySelector('[aria-label=" + '"立即播放"' + "]')", '视频详情内容')
  await page.clickByText('收藏到…')
  await page.clickSelector('.folder-options input[type="radio"]')
  await page.clickByText('确认收藏')
  await page.clickByAria('立即播放')
  await page.waitFor("location.hash === '#/player' && document.querySelector('[data-player-media]')", '播放器')
  const mediaUrl = await page.evaluate("document.querySelector('[data-player-media]')?.src")
  if (!mediaUrl?.startsWith('http://127.0.0.1:')) throw new Error(`播放器未使用 Rust Media Gateway: ${mediaUrl}`)
  const mediaStatus = await page.evaluate(`fetch(${JSON.stringify(mediaUrl)}, { headers: { Range: 'bytes=0-43' } }).then((response) => response.status)`)
  if (mediaStatus !== 206) throw new Error(`Rust Media Gateway Range 失败: ${mediaStatus}`)
  await page.evaluate("(() => { const input = document.querySelector('input[aria-label=音量]'); const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set; setter.call(input, '0.4'); input.dispatchEvent(new InputEvent('input', { bubbles: true })); return true })()")
  await page.flushVue()
  const volume = await page.evaluate("document.querySelector('[data-player-media]').volume")
  if (Math.abs(volume - 0.4) > 0.01) throw new Error(`播放器音量未生效: ${volume}`)
  await page.clickByAria('切换播放速度')
  const playbackRate = await page.evaluate("document.querySelector('[data-player-media]').playbackRate")
  if (playbackRate !== 1.25) throw new Error(`播放器倍速未生效: ${playbackRate}`)
  await page.clickByAria('720P')
  await startAndObserveGatedSeparation(true)
  console.log('mobile-cdp: verified chunked inference remains non-playable until completion')
  await waitForPlayer("document.querySelector('.mode button.active')?.textContent.trim() === '原声' && !document.querySelector('[data-player-audio]') && document.body.textContent.includes('本地人声分离')", '取消后恢复原声并完成 UI 收尾')

  await startAndObserveGatedSeparation(false)
  await waitForPlayer("document.body.textContent.includes('伴奏已准备好')", '人声分离完成')
  const finalAudioUrl = await page.evaluate("document.querySelector('[data-player-audio]')?.src")
  if (!finalAudioUrl?.startsWith('http://127.0.0.1:')) throw new Error('分离完成后没有提供最终 Native WAV')
  await page.waitFor("(() => { const video = document.querySelector('[data-player-media]'); const audio = document.querySelector('[data-player-audio]'); return !video.paused && !audio.paused && audio.currentTime > 0.08 && Math.abs(audio.currentTime - video.currentTime) < 0.5 })()", '最终伴奏就绪后双轨同步播放', { forceRender: false })
  const finalAudio = await page.evaluate(`fetch(${JSON.stringify(finalAudioUrl)}, { headers: { Range: 'bytes=0-43' } }).then(async (response) => ({ status: response.status, riff: String.fromCharCode(...new Uint8Array(await response.arrayBuffer()).slice(0, 4)) }))`)
  if (finalAudio.status !== 206 || finalAudio.riff !== 'RIFF') throw new Error(`最终伴奏 Range 无效: ${JSON.stringify(finalAudio)}`)
  const initialDualRate = await page.evaluate("({ video: document.querySelector('[data-player-media]').playbackRate, audio: document.querySelector('[data-player-audio]').playbackRate })")
  if (initialDualRate.video !== 1.25 || initialDualRate.audio !== 1.25) throw new Error(`伴奏切入后倍速未保持: ${JSON.stringify(initialDualRate)}`)
  for (const rate of [1.5, 2, 1]) {
    await page.clickByAria('切换播放速度')
    const actual = await page.evaluate("({ video: document.querySelector('[data-player-media]').playbackRate, audio: document.querySelector('[data-player-audio]').playbackRate })")
    if (actual.video !== rate || actual.audio !== rate) throw new Error(`双轨倍速 ${rate}x 未同步: ${JSON.stringify(actual)}`)
  }
  await page.evaluate("(() => { const input = document.querySelector('input[aria-label=播放进度]'); const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set; setter.call(input, '3000'); input.dispatchEvent(new Event('change', { bubbles: true })); return true })()")
  await page.waitFor("(() => { const video = document.querySelector('[data-player-media]'); const audio = document.querySelector('[data-player-audio]'); return video.currentTime > 2.7 && audio.currentTime > 2.7 && Math.abs(video.currentTime - audio.currentTime) < 0.5 })()", '最终双轨拖动同步', { forceRender: false })
  const taskSnapshot = await page.nativeRequest('app.getBootstrapSnapshot')
  if (!taskSnapshot.tasks.some((task) => task.kind === 'separation' && task.status === 'completed' && task.progressPermille === 1000)) {
    throw new Error(`真实 Rust 任务状态未完成: ${JSON.stringify(taskSnapshot.tasks)}`)
  }
  if (!taskSnapshot.tasks.some((task) => task.kind === 'separation' && task.status === 'cancelled')) throw new Error('UI 分离取消状态没有进入 Native task')
  console.log('mobile-cdp: player controls, completion-gated playback, cancellation, final Range seek and dual-track synchronization passed')

  await page.navigateHash('/favorites')
  await page.waitFor("document.querySelector('h1')?.textContent.trim() === '本地收藏'", '收藏页')
  await page.clickByText('新建子收藏夹')
  await page.fillByAria('收藏夹名称', folderName)
  await page.clickByText('创建')
  await page.waitFor(`[...document.querySelectorAll('[aria-label]')].some((item) => item.getAttribute('aria-label') === ${JSON.stringify(`选择 ${folderName}`)})`, '一级收藏夹')
  await page.clickByAria(`选择 ${folderName}`)
  await page.clickByText('新建子收藏夹')
  await page.fillByAria('收藏夹名称', childName)
  await page.clickByText('创建')
  await page.waitFor(`[...document.querySelectorAll('[aria-label]')].some((item) => item.getAttribute('aria-label') === ${JSON.stringify(`选择 ${childName}`)})`, '二级收藏夹')
  await page.reload()
  await page.waitFor(`[...document.querySelectorAll('[aria-label]')].some((item) => item.getAttribute('aria-label') === ${JSON.stringify(`选择 ${childName}`)})`, 'SQLite 收藏夹持久化')
  await page.clickByAria(`选择 ${childName}`)
  await page.clickByAria('重命名收藏夹')
  await page.fillByAria('收藏夹名称', renamedChildName)
  await page.clickByText('保存')
  await page.waitFor(`[...document.querySelectorAll('[aria-label]')].some((item) => item.getAttribute('aria-label') === ${JSON.stringify(`选择 ${renamedChildName}`)})`, '收藏夹重命名')
  const favoriteState = await page.nativeRequest('app.getBootstrapSnapshot')
  const renamedNode = favoriteState.favorites.children
    .flatMap((node) => node.children)
    .find((node) => node.name === renamedChildName)
  if (!renamedNode) throw new Error('Native 收藏树缺少重命名后的二级节点')
  await page.nativeRequest('favorite.addVideo', { folderId: renamedNode.id, videoId: taskSnapshot.player.videoId })
  await page.reload()
  await page.waitFor(`[...document.querySelectorAll('[aria-label]')].some((item) => item.getAttribute('aria-label') === ${JSON.stringify(`选择 ${renamedChildName}`)})`, '收藏视频刷新后的收藏树')
  await page.clickByAria(`选择 ${renamedChildName}`)
  await page.waitFor("document.querySelector('.video-list article')", '收藏视频元数据')
  await page.clickSelector('.remove-video')
  await page.waitFor("document.body.textContent.includes('这个收藏夹还是空的')", '取消收藏')
  await page.clickByAria('删除收藏夹')
  await page.clickByText('确认删除')
  await page.clickByAria(`选择 ${folderName}`)
  await page.clickByAria('删除收藏夹')
  await page.clickByText('确认删除')
  console.log('mobile-cdp: multilevel favorites, persistence, rename, video remove and recursive delete passed')

  await page.navigateHash('/models')
  await page.waitFor("document.querySelector('h1')?.textContent.trim() === '模型管理'", '模型管理页')
  await page.waitFor("document.querySelectorAll('.model-grid article').length >= 1", '模型管理页')
  const modelSnapshot = await page.nativeRequest('app.getBootstrapSnapshot')
  if (modelSnapshot.models.length < 1 || modelSnapshot.models.some((model) => !model.id || !model.name || model.sizeBytes <= 0)) {
    throw new Error(`Native 模型目录无效: ${JSON.stringify(modelSnapshot.models)}`)
  }
  if (!modelSnapshot.models.some((model) => model.id === 'uvr-main' && model.status === 'installed' && model.active)) {
    throw new Error(`测试模型的真实文件状态无效: ${JSON.stringify(modelSnapshot.models)}`)
  }
  const expectedRuntimeLabel = `${modelSnapshot.inferenceRuntime.accelerated ? 'GPU' : 'CPU'} · ${modelSnapshot.inferenceRuntime.provider}`
  if (!await page.evaluate(`document.body.textContent.includes(${JSON.stringify(expectedRuntimeLabel)})`)) {
    throw new Error(`设备推理 UI 与 Native runtime 不一致: ${JSON.stringify(modelSnapshot.inferenceRuntime)}`)
  }
  await page.clickByAria('删除 UVR Custom Model')
  await page.waitFor("document.body.textContent.includes('下载并使用')", '删除测试模型')
  console.log(`mobile-cdp: Native model catalog, ${expectedRuntimeLabel}, installed state and deletion passed`)

  await page.navigateHash('/settings')
  await page.waitFor("document.querySelector('h1')?.textContent.trim() === '设置'", '设置页')
  await page.waitFor("document.body.textContent.includes('本机存储')", '设置与存储页')
  const beforeClear = await page.nativeRequest('app.getBootstrapSnapshot')
  if (!beforeClear.storage || typeof beforeClear.storage.totalBytes !== 'number') throw new Error('Native 存储统计缺失')
  await page.clickByText('清理音乐与伴奏缓存')
  await page.waitFor("document.body.textContent.includes('已清理')", '清理缓存结果')
  console.log('mobile-cdp: real Native storage and cache clear passed')

  const viewport = await page.evaluate("({ width: window.innerWidth, rootFontSize: getComputedStyle(document.documentElement).fontSize })")
  if (viewport.width > 750 || !viewport.rootFontSize.endsWith('px')) throw new Error(`移动端 rem 视口无效: ${JSON.stringify(viewport)}`)
  if (page.errors.length) throw new Error(`Flutter WebView console errors:\n${page.errors.join('\n')}`)
  console.log('Flutter mobile fixture CDP acceptance passed: all v0 pages and Native bridge flows')
} finally {
  page.close()
}
