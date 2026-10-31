const { contextBridge, ipcRenderer, sharedTexture } = require('electron')

let videoListener
sharedTexture.setSharedTextureReceiver(async ({ importedSharedTexture }, metadata) => {
  try { if (videoListener) await videoListener(importedSharedTexture, metadata) }
  finally { importedSharedTexture.release() }
})

contextBridge.exposeInMainWorld('miaoNative', Object.freeze({
  platform: 'desktop',
  videoReady: () => ipcRenderer.invoke('miao-video-ready'),
  subscribeVideo: listener => {
    videoListener = listener
    return () => { if (videoListener === listener) videoListener = undefined }
  },
  request: (method, payload) => ipcRenderer.invoke('miao-native-request', method, payload),
  subscribe: (listener) => {
    const handler = (_event, payload) => listener(payload)
    ipcRenderer.on('miao-native-event', handler)
    return () => ipcRenderer.removeListener('miao-native-event', handler)
  },
}))
