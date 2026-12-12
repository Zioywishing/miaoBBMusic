import { app, BrowserWindow, dialog, ipcMain, protocol, net } from 'electron'
import { existsSync } from 'node:fs'
import { copyFile } from 'node:fs/promises'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { NativeSidecarHost } from '#native-sidecar'
protocol.registerSchemesAsPrivileged([{scheme:'miaobb',privileges:{standard:true,secure:true,supportFetchAPI:true,corsEnabled:true,stream:true}}])
const currentDirectory=dirname(fileURLToPath(import.meta.url))
// Keep the established data directory across the display-name change.
app.setPath('userData', process.env.MIAOBB_USER_DATA_DIR ?? ['miaobbmusic-desktop', 'miaoBBMusic'].map(name => join(app.getPath('appData'), name)).find(path => existsSync(path)) ?? join(app.getPath('appData'), 'miaobbmusic-desktop'))
app.setName('MiaoMusic')
const fullscreenOrigins = new WeakMap()
const developmentWebUrl=process.env.MIAOBB_WEB_URL??'http://127.0.0.1:4173/?host=desktop#/search'
const packagedWebPath=join(process.resourcesPath,'web/index.html')
const nativeHost=new NativeSidecarHost({binaryPath:app.isPackaged?join(process.resourcesPath,'native/miaobb-native-host'):process.env.MIAOBB_NATIVE_SIDECAR??join(currentDirectory,'../../../target/debug/miaobb-native-host'),dataDirectory:process.env.MIAOBB_DATA_DIR??app.getPath('userData'),sourceMode:app.isPackaged?'bilibili':process.env.MIAOBB_SOURCE_MODE??'bilibili'})
if(process.env.MIAOBB_CDP_PORT)app.commandLine.appendSwitch('remote-debugging-port',process.env.MIAOBB_CDP_PORT)
// Chromium's Linux WebGPU backend uses Vulkan. There is no native texture IPC.
if(process.platform==='linux'){app.commandLine.appendSwitch('enable-features','Vulkan');app.commandLine.appendSwitch('use-angle','vulkan')}
app.commandLine.appendSwitch('autoplay-policy','no-user-gesture-required')
function trusted(candidate){try{const url=new URL(candidate);return app.isPackaged?url.protocol==='miaobb:'&&url.host==='app':url.origin===new URL(developmentWebUrl).origin}catch{return false}}
function createWindow(){
 const window=new BrowserWindow({width:1440,height:940,minWidth:960,minHeight:680,show:process.env.MIAOBB_WINDOW_VISIBLE!=='false',title:'MiaoMusic',backgroundColor:'#ffffff',webPreferences:{preload:join(currentDirectory,'preload.cjs'),contextIsolation:true,sandbox:false,nodeIntegration:false}})
 window.webContents.setWindowOpenHandler(()=>({action:'deny'}));window.webContents.on('will-navigate',(event,url)=>{if(!trusted(url))event.preventDefault()})
 if(app.isPackaged)void window.loadURL('miaobb://app/index.html#/search');else void window.loadURL(developmentWebUrl)
}
ipcMain.handle('miao-native-request',async(event,method,payload={})=>{
 if(!trusted(event.senderFrame?.url??''))throw Error('UNTRUSTED_RENDERER')
 if(method==='window.fullscreen'){
  const window=BrowserWindow.fromWebContents(event.sender)
  if(!window)throw Error('WINDOW_NOT_FOUND')
  if(payload.fullscreen===true&&!fullscreenOrigins.has(window))fullscreenOrigins.set(window,window.isFullScreen())
  const enabled=payload.restore===true?(fullscreenOrigins.get(window)??window.isFullScreen()):payload.fullscreen===true
  if(payload.restore===true)fullscreenOrigins.delete(window)
  window.setFullScreen(enabled);return{fullscreen:enabled}
 }
 if(method==='plugins.pickImport'){const selected=await dialog.showOpenDialog({title:'导入 Web 插件',properties:['openFile'],filters:[{name:'MiaoMusic 插件',extensions:['mbplugin']}]});return{path:selected.canceled?null:selected.filePaths[0]??null}}
 if(method==='plugins.call'&&payload.method==='plugin.exportFile'){const source=await nativeHost.request('plugins.call',{id:payload.id,method:'plugin.storage.resolve',payload:payload.payload??{}}),selected=await dialog.showSaveDialog({title:'导出文件',defaultPath:payload.payload?.suggestedName??'export.dat'});if(selected.canceled||!selected.filePath)return{exported:false};await copyFile(source.path,selected.filePath);return{exported:true}}
 return nativeHost.request(method,payload)
})
app.whenReady().then(()=>{if(app.isPackaged){const root=dirname(packagedWebPath);protocol.handle('miaobb',request=>{const url=new URL(request.url),path=resolve(root,'.'+decodeURIComponent(url.pathname));if(url.host!=='app'||!path.startsWith(root+'/'))return new Response('Not found',{status:404});return net.fetch(pathToFileURL(path).href)})}createWindow();app.on('activate',()=>{if(BrowserWindow.getAllWindows().length===0)createWindow()})})
app.on('window-all-closed',()=>{if(process.platform!=='darwin')app.quit()})
app.on('before-quit',()=>nativeHost.close?.())
