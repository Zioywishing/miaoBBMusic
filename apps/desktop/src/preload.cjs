const { contextBridge, ipcRenderer } = require('electron')

contextBridge.exposeInMainWorld('miaoNative', Object.freeze({
  platform: 'desktop',
  request: (method, payload) => ipcRenderer.invoke('miao-native-request', method, payload),
  requestPlayback: async (method, payload) => {
    const result = await ipcRenderer.invoke('miao-playback-request', method, payload)
    if (!result.ok) throw Object.assign(new Error(result.error.code), result.error)
    return result.value
  },
  subscribe: (listener) => {
    const handler = (_event, payload) => listener(payload)
    ipcRenderer.on('miao-native-event', handler)
    return () => ipcRenderer.removeListener('miao-native-event', handler)
  },
}))
