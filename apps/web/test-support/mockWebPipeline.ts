import type { NativeTransport } from '@/hybrid/NativeTransport'
import type { WebPipeline } from '@/playback/WebPipeline'
export function mockWebPipeline(transport: NativeTransport): WebPipeline {
 const request = transport.request.bind(transport) as (method:string,payload?:unknown)=>Promise<unknown>
 return {activate:async()=>{},request,pluginCall:(id:string,method:string,payload:unknown)=>request('plugins.call',{id,method,payload}),mutatePlugin:request,attach(){},detach(){}} as unknown as WebPipeline
}
