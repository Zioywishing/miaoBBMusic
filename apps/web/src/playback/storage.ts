// Structured clone storage: raw cache buffers never pass through shell JSON RPC.
export function pluginStorage(id: string) {
  let opened: Promise<IDBDatabase> | undefined
  const db = () => opened ??= new Promise((resolve, reject) => {
    const request = indexedDB.open(`miaobb.plugin.${id}`, 1)
    request.onupgradeneeded = () => request.result.createObjectStore('files')
    request.onsuccess = () => resolve(request.result); request.onerror = () => reject(request.error)
  })
  async function operation<T>(mode: IDBTransactionMode, run: (store: IDBObjectStore) => IDBRequest<T>): Promise<T> {
    const database = await db()
    return new Promise((resolve, reject) => { const transaction = database.transaction('files', mode), request = run(transaction.objectStore('files')); transaction.oncomplete = () => resolve(request.result); transaction.onerror = () => reject(transaction.error); transaction.onabort = () => reject(transaction.error) })
  }
  return { close:async()=>{if(opened){const database=await opened;database.close();opened=undefined}},get: <T>(key: string) => operation<T | undefined>('readonly', store => store.get(key)), put: async (key: string, value: unknown) => { await operation('readwrite', store => store.put(value, key)) }, delete: async (key: string) => { await operation('readwrite', store => store.delete(key)) }, keys: async () => (await operation('readonly', store => store.getAllKeys())).map(String) }
}

export async function deletePluginStorage(id:string){return new Promise<void>((resolve,reject)=>{const request=indexedDB.deleteDatabase(`miaobb.plugin.${id}`);request.onsuccess=()=>resolve();request.onerror=()=>reject(request.error);request.onblocked=()=>reject(Error('PLUGIN_STORAGE_IN_USE'))})}
