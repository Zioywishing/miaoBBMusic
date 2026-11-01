import { UrlSource } from 'mediabunny'

type Box = { at: number; end: number; body: number; type: string }
function boxes(bytes: Uint8Array, start = 0, end = bytes.length): Box[] {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength), result: Box[] = []
  for (let at = start; at + 8 <= end;) {
    const size = view.getUint32(at), type = String.fromCharCode(...bytes.subarray(at + 4, at + 8))
    if (size < 8 || at + size > end) break
    result.push({ at, end: at + size, body: at + 8, type }); at += size
  }
  return result
}
/** Translate a flat DASH segment index to an equivalent MP4 random access index.
 * The original media bytes and offsets remain unchanged; only a small virtual tail is added.
 */
export function randomAccessTail(prefix: Uint8Array): Uint8Array {
  const view = new DataView(prefix.buffer, prefix.byteOffset, prefix.byteLength), top = boxes(prefix)
  const movie = top.find(box => box.type === 'moov'), index = top.find(box => box.type === 'sidx')
  if (!movie || !index) return new Uint8Array()
  const read64 = (at: number) => Number(view.getBigUint64(at))
  const base = index.body, version = view.getUint8(base), trackId = view.getUint32(base + 4), scale = view.getUint32(base + 8)
  if (version > 1 || !scale || index.end - base < (version ? 32 : 24)) return new Uint8Array()
  let trackScale = 0
  for (const track of boxes(prefix, movie.body, movie.end).filter(box => box.type === 'trak')) {
    const children = boxes(prefix, track.body, track.end), header = children.find(box => box.type === 'tkhd'), media = children.find(box => box.type === 'mdia')
    if (!header || !media || view.getUint32(header.body + (view.getUint8(header.body) ? 20 : 12)) !== trackId) continue
    const clock = boxes(prefix, media.body, media.end).find(box => box.type === 'mdhd')
    if (clock) trackScale = view.getUint32(clock.body + (view.getUint8(clock.body) ? 20 : 12))
  }
  if (!trackScale) return new Uint8Array()
  let time = version ? read64(base + 12) : view.getUint32(base + 12)
  let offset = index.end + (version ? read64(base + 20) : view.getUint32(base + 16))
  const count = view.getUint16(base + (version ? 30 : 22)), entries = base + (version ? 32 : 24)
  if (entries + count * 12 > index.end) return new Uint8Array()
  const tail = new Uint8Array(8 + 24 + count * 19 + 16), out = new DataView(tail.buffer)
  const box = (at: number, size: number, type: string) => { out.setUint32(at, size); for (let i = 0; i < 4; i++) tail[at + 4 + i] = type.charCodeAt(i) }
  box(0, tail.length, 'mfra'); box(8, 24 + count * 19, 'tfra'); out.setUint32(16, 0x01000000); out.setUint32(20, trackId); out.setUint32(28, count)
  for (let i = 0; i < count; i++) {
    const entry = entries + i * 12, size = view.getUint32(entry)
    // Nested indexes need another lookup; let the demuxer handle those sources normally.
    if (size >>> 31 || !Number.isSafeInteger(offset) || !Number.isSafeInteger(time)) return new Uint8Array()
    const at = 32 + i * 19
    out.setBigUint64(at, BigInt(Math.round(time * trackScale / scale))); out.setBigUint64(at + 8, BigInt(offset)); tail.set([1, 1, 1], at + 16)
    offset += size; time += view.getUint32(entry + 4)
  }
  const end = tail.length - 16; box(end, 16, 'mfro'); out.setUint32(end + 12, tail.length)
  return tail
}

export function indexedSource(url: string) {
  let index: Promise<{ size: number; tail: Uint8Array } | undefined> | undefined
  const fetchIndexed: typeof fetch = async (resource, init) => {
    index ??= (async () => {
      const response = await fetch(url, { headers: { Range: 'bytes=0-65535' }, signal: init?.signal })
      if (!response.ok) throw Error(`MEDIA_HTTP_STATUS:${response.status}`)
      const total = Number(response.headers.get('Content-Range')?.match(/\/(\d+)$/)?.[1])
      if (response.status !== 206 || !total) { await response.body?.cancel(); return }
      const prefix = new Uint8Array(await response.arrayBuffer()), tail = randomAccessTail(prefix)
      return tail.length ? { size: total, tail } : undefined
    })()
    const data = await index
    if (!data) return fetch(resource, init)
    const start = Number(new Headers(init?.headers).get('Range')?.match(/bytes=(\d+)-/)?.[1] ?? 0), total = data.size + data.tail.length
    if (start >= data.size) return new Response(data.tail.slice(start - data.size), { status: 206, headers: { 'Content-Range': `bytes ${start}-${total - 1}/${total}`, 'Content-Length': String(total - start) } })
    const response = await fetch(resource, init)
    if (!response.ok || response.status !== 206) return response
    const reader = response.body!.getReader(), headers = new Headers(response.headers)
    headers.set('Content-Range', `bytes ${start}-${total - 1}/${total}`); headers.set('Content-Length', String(total - start))
    return new Response(new ReadableStream<Uint8Array>({
      async pull(controller) { const chunk = await reader.read(); if (chunk.done) { controller.enqueue(data.tail); controller.close() } else controller.enqueue(chunk.value) },
      cancel(reason) { return reader.cancel(reason) },
    }), { status: 206, headers })
  }
  return new UrlSource(url, { maxCacheSize: 8 * 1024 * 1024, fetchFn: fetchIndexed, getRetryDelay: () => null })
}
