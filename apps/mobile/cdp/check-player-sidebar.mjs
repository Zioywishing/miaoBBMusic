import assert from 'node:assert/strict'
import { auditRenderedBoxModel } from '../../../tool/ui-acceptance/box-model.mjs'
import { readFile, mkdir } from 'node:fs/promises'
import { createRequire } from 'node:module'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { chromium } from 'playwright'

// Real Vue routes, plugin HTML, shared controls, and transitions; no user data.
const root = fileURLToPath(new URL('../../../', import.meta.url)), webRoot = join(root, 'apps/web')
const require = createRequire(join(webRoot, 'package.json'))
const { createServer } = await import(require.resolve('vite'))
const { buildPluginPanel } = await import(new URL('../../../tool/plugin-pipeline/build-panel.mjs', import.meta.url))
const panelHtml = await buildPluginPanel(join(root, 'plugins/separation/web/panel.js'), join(root, 'plugins/separation/panel.html'))
const globalStyles = (await readFile(join(webRoot, 'src/App.vue'), 'utf8')).match(/<style>([\s\S]*?)<\/style>/)[1]
const fixture = `<!doctype html><html><head><meta name="viewport" content="width=device-width,initial-scale=1"><title>MiaoMusic</title><style>${globalStyles}</style></head><body><div id="app"></div><script type="module">
import {createApp,h,reactive} from 'vue'
import {createRouter,createMemoryHistory,RouterView} from 'vue-router'
import PlayerView from '/src/pages/player/components/PlayerView.vue'
import PlayerPluginList from '/src/components/PlayerPluginList.vue'
import PluginDetail from '/src/pages/plugin-detail/index.vue'
import {SERVICES_KEY} from '/src/services/context.ts'
import {handleBack} from '/src/app/navigation/back.ts'
const html=${JSON.stringify(panelHtml).replaceAll('<', String.fromCharCode(92)+'u003c')}
const state=reactive({buffering:false,positionMs:6000}),lifecycle={attach:0,detach:0},calls=[]
const items=Array.from({length:30},(_,index)=>({enabled:true,manifest:{id:'org.miaobb.plugin'+index,name:'Plugin '+index,version:'1.0.0',nodes:[]}}))
let graph={source:{videoId:'video',partId:'part'},graphRevision:1,nodes:[{pluginId:'org.miaobb.separation',nodeId:'mix',instanceId:'mix',parameters:{0:1,1:0}}]}
const props={session:{sessionId:'sidebar-check',title:'MiaoMusic',durationMs:60000,positionMs:6000,positionLabel:'0:06',durationLabel:'1:00',quality:80,qualityLabel:'1080P'},epoch:1,desiredPlaying:true,volume:1,volumeLabel:'100%',playbackRateLabel:'1×',videoQualities:[{value:80,label:'1080P'},{value:32,label:'480P'}],audioQualities:[{value:30280,label:'高品质 · AAC'},{value:30216,label:'标准 · AAC'}],audioQuality:30280}
const Player={render(){return h(PlayerView,{...props,session:{...props.session,positionMs:state.positionMs,positionLabel:'0:'+String(Math.floor(state.positionMs/1000)).padStart(2,'0')},playbackBuffering:state.buffering,pluginDetail:Boolean(router.currentRoute.value.params.pluginId),onClosePlugin:()=>router.replace('/player'),onSeek:value=>{calls.push(['seek',value]);state.positionMs=value},onQuality:value=>calls.push(['quality',value]),onAudioQuality:value=>calls.push(['audio',value]),onRate:value=>calls.push(['rate',value])},{plugins:()=>h(PlayerPluginList,{nodes:graph.nodes,applyNodes:async()=>{}}),'plugin-detail':()=>h(RouterView)})}}
const router=createRouter({history:createMemoryHistory(),routes:[{path:'/player',component:Player,children:[{path:'plugins/:pluginId',component:PluginDetail,meta:{pluginMode:'playback'}}]},{path:'/plugins/:pluginId',component:PluginDetail,meta:{pluginMode:'settings'}}]})
const app=createApp({render:()=>h(RouterView)})
app.use(router)
app.provide(SERVICES_KEY,{webPipeline:{attach(){lifecycle.attach++},detach(){lifecycle.detach++}},player:{graph:async()=>graph},plugins:{list:async()=>{await new Promise(resolve=>setTimeout(resolve,60));return{items}},panel:async()=>({html}),call:async(id,method,payload)=>{calls.push([method,payload]);if(method==='player.getGraph')return graph;if(method==='player.setNodes'){graph={...graph,nodes:payload.nodes};return graph}if(method==='plugin.models.list')return{items:[{name:'UVR_MDXNET_KARA.onnx',label:'Karaoke',installed:true},{name:'Studio.onnx',label:'Studio',installed:true}]};if(method==='plugin.settings.get')return{model:'UVR_MDXNET_KARA.onnx'};if(['plugin.tasks.list','plugin.cache.list'].includes(method))return{items:[]};return{}}}})
await router.push('/player');await router.isReady();app.mount('#app')
window.__sidebarFixture={state,lifecycle,calls,router,back:()=>handleBack(router)}
</script></body></html>`
const server = await createServer({ root: webRoot, configFile: join(webRoot, 'vite.config.ts'), logLevel: 'error', optimizeDeps: { noDiscovery: true, include: ['vue', 'vue-router', '@lucide/vue'] }, server: { host: '127.0.0.1', port: 0 }, plugins: [{ name: 'player-sidebar-fixture', configureServer(server) { server.middlewares.use(async (request, response, next) => { if (request.url !== '/__sidebar-check.html') return next(); try { response.setHeader('Content-Type', 'text/html'); response.end(await server.transformIndexHtml(request.url, fixture)) } catch (error) { next(error) } }) } }] })
await server.listen()
let browser
try {
  browser = await chromium.launch({ headless: true, executablePath: process.env.MIAOBB_CHROME_PATH ?? '/usr/bin/google-chrome' })
  const checks = [], output = join(root, 'artifacts/ui-refresh'); await mkdir(output, { recursive: true })
  for (const width of [320, 390, 750, 1440]) {
    const page = await browser.newPage({ viewport: { width, height: 844 }, reducedMotion: 'no-preference' }), errors = []
    page.on('pageerror', error => errors.push(error.message))
    await page.goto(`http://127.0.0.1:${server.httpServer.address().port}/__sidebar-check.html`)
    await page.waitForFunction(() => Boolean(window.__sidebarFixture))
    const measure = () => page.evaluate(() => {
      const player = document.querySelector('.player-page'), box = document.querySelector('[data-player-media]').getBoundingClientRect()
      return { scrollLeft: player.scrollLeft, scrollTop: player.scrollTop, x: box.x, y: box.y, width: box.width, height: box.height, windowX: scrollX, windowY: scrollY }
    })
    const baseline = await measure()
    const timeline = page.getByRole('slider', { name: '播放进度', exact: true })
    await page.mouse.move(width / 2, 400)
    const range = await timeline.boundingBox()
    await page.evaluate(() => { window.__seekPoll = setInterval(() => { window.__sidebarFixture.state.positionMs += 100 }, 100) })
    try {
      const initial = Number(await timeline.inputValue()) / 60000
      await page.mouse.move(range.x + 6 + (range.width - 12) * initial, range.y + range.height / 2)
      await page.mouse.down()
      for (let step = 1; step <= 16; step++) {
        await page.mouse.move(range.x + 6 + (range.width - 12) * (initial + (.75 - initial) * step / 16), range.y + range.height / 2)
        await page.waitForTimeout(25)
      }
      await page.waitForTimeout(350)
      assert.equal(await timeline.inputValue(), '45000', 'playback polling overwrote the seek draft')
      assert.equal(await timeline.getAttribute('aria-valuetext'), '0:45 / 1:00')
      await page.mouse.up()
      await page.waitForFunction(() => window.__sidebarFixture.calls.some(([method, value]) => method === 'seek' && value === 45000))
      assert.equal(await page.evaluate(() => window.__sidebarFixture.calls.filter(([method]) => method === 'seek').length), 1, 'drag committed more than once')
    } finally {
      await page.mouse.up()
      await page.evaluate(() => clearInterval(window.__seekPoll))
    }
    await timeline.focus(); await timeline.press('End')
    await page.waitForFunction(() => window.__sidebarFixture.calls.some(([method, value]) => method === 'seek' && value === 60000))
    await page.evaluate(() => { window.__sidebarFixture.state.positionMs = 6000 })
    for (let attempt = 0; attempt < 2; attempt++) {
      await page.evaluate(() => {
        window.__sidebarFrames = []; window.__sidebarRecording = true
        const sample = () => { if (!window.__sidebarRecording) return; const player = document.querySelector('.player-page'), box = document.querySelector('[data-player-media]').getBoundingClientRect(); window.__sidebarFrames.push({ scrollLeft: player.scrollLeft, scrollTop: player.scrollTop, x: box.x, y: box.y, width: box.width, height: box.height, windowX: scrollX, windowY: scrollY }); requestAnimationFrame(sample) }
        requestAnimationFrame(sample)
      })
      await page.getByRole('button', { name: '插件列表', exact: true }).click()
      await page.getByRole('link', { name: 'Plugin 12', exact: true }).waitFor()
      await page.waitForTimeout(180)
      const entry = page.getByRole('link', { name: 'Plugin 12', exact: true })
      await entry.scrollIntoViewIfNeeded()
      const listScroll = await page.locator('.plugin-panel').evaluate(element => element.scrollTop)
      await entry.click()
      const plugin = page.frameLocator('iframe')
      await plugin.getByRole('switch', { name: '人声分离', exact: true }).waitFor()
      assert.equal(await plugin.getByRole('switch', { name: '人声分离', exact: true }).isChecked(), true)
      assert.equal(await page.locator('.plugin-panel').count(), 1)
      assert.equal(await plugin.locator('body').evaluate(element => getComputedStyle(element).backgroundColor), 'rgba(0, 0, 0, 0)')
      assert.equal(await plugin.locator('body').evaluate(element => getComputedStyle(element).color), 'rgb(245, 245, 245)')
      if (attempt === 0) {
        await plugin.getByRole('button', { name: '伴奏', exact: true }).click()
        await page.waitForFunction(() => window.__sidebarFixture.calls.some(([method,payload]) => method === 'player.setNodes' && payload.nodes[0].parameters[0] === 0 && payload.nodes[0].parameters[1] === 1))
        await plugin.getByRole('button', { name: '离线处理', exact: true }).click()
        const lastControl = plugin.getByRole('button', { name: '分离当前视频', exact: true })
        await lastControl.waitFor(); await lastControl.focus(); await lastControl.press('Tab')
        await page.waitForFunction(() => document.activeElement?.getAttribute('aria-label') === '关闭插件')
      }
      await auditRenderedBoxModel(page)
      if (width === 1440 && attempt === 0) await page.screenshot({ path: join(output, 'player-plugin.png') })
      await page.getByRole('button', { name: '返回插件列表', exact: true }).click()
      await entry.waitFor()
      assert.equal(await page.locator('.plugin-panel').evaluate(element => element.scrollTop), listScroll, 'returning from a plugin lost list scroll')
      assert.equal(await entry.evaluate(element => element === document.activeElement), true, 'return focus to the selected plugin')
      await page.keyboard.press('Escape')
      await page.getByRole('dialog').waitFor({ state: 'hidden' })
      const frames = await page.evaluate(() => { window.__sidebarRecording = false; return window.__sidebarFrames })
      assert.ok(frames.length > 2)
      for (const frame of frames) assert.deepEqual(frame, baseline, `sidebar navigation moved the video at ${width}px`)
      assert.deepEqual(await measure(), baseline)
    }
    for (const [label, choice, call] of [['分辨率', '480P', 'quality'], ['音轨质量', '标准 · AAC', 'audio'], ['播放速度', '1.5×', 'rate']]) {
      if (width === 320 && label === '播放速度') continue
      await page.getByRole('button', { name: label, exact: true }).click()
      await page.getByRole('option', { name: choice, exact: true }).click()
      assert.ok(await page.evaluate(call => window.__sidebarFixture.calls.some(([method]) => method === call), call))
      await page.keyboard.press('Escape'); await page.getByRole('dialog').waitFor({ state: 'hidden' })
    }
    await page.evaluate(() => { window.__sidebarFixture.state.buffering = true })
    await page.locator('.buffering').waitFor()
    const loader = await page.locator('.player-spinner').first().boundingBox()
    assert.ok(Math.abs(loader.x + loader.width / 2 - width / 2) < 1 && Math.abs(loader.y + loader.height / 2 - 422) < 1)
    assert.equal(await page.locator('.buffering').innerText(), '')
    assert.equal(await page.locator('.timeline-fill').evaluate(element => getComputedStyle(element).width), await page.locator('.timeline-track').evaluate(element => getComputedStyle(element).width))
    assert.equal(await page.locator('.timeline-fill').evaluate(element => getComputedStyle(element).clipPath), 'inset(0px 90% 0px 0px)')
    assert.deepEqual(await page.evaluate(() => window.__sidebarFixture.lifecycle), { attach: 1, detach: 0 })
    await page.evaluate(() => window.__sidebarFixture.router.push('/plugins/org.miaobb.plugin12'))
    const settings = page.frameLocator('iframe'), select = settings.getByRole('combobox', { name: '分离模型' })
    await select.waitFor(); await select.click(); await select.press('ArrowDown'); await select.press('Enter')
    await page.waitForFunction(() => window.__sidebarFixture.calls.some(([method,payload]) => method === 'plugin.settings.set' && payload.model === 'Studio.onnx'))
    await page.emulateMedia({ reducedMotion: 'reduce', colorScheme: 'dark' })
    await page.evaluate(() => { document.documentElement.dataset.appearance = 'system' })
    await page.waitForTimeout(80)
    assert.equal(await settings.locator('html').evaluate(element => getComputedStyle(element).getPropertyValue('--motion-duration').trim()), '0s')
    assert.equal(await settings.locator('body').evaluate(element => getComputedStyle(element).color), 'rgb(237, 237, 237)')
    if (width === 390) await page.screenshot({ path: join(output, 'plugin-settings-mobile.png') })
    await auditRenderedBoxModel(page)
    assert.deepEqual(errors, [])
    checks.push(`${width}px: seek drag survives polling, keyboard seek, stable video, plugin routes, controls, selections, loader, timeline, focus, theme and reduced motion`)
    await page.close()
  }
  console.log(JSON.stringify({ status: 'PASS', checks, output }, null, 2))
} finally { await browser?.close(); await server.close() }
