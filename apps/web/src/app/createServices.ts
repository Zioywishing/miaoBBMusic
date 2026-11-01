import { FlutterChannelTransport } from '@/hybrid/FlutterChannelTransport'
import { WindowNativeTransport } from '@/hybrid/WindowNativeTransport'
import { NativeServices } from '@/services/NativeServices'

export function createServices(): NativeServices {
  const transport=window.miaoNative ? new WindowNativeTransport() : window.MiaoNative ? new FlutterChannelTransport() : undefined
  if(transport){const services=new NativeServices(transport)
    window.miaoWeb={request:(method,payload={})=>method.startsWith('player.')?services.webPipeline.request(method,payload):method==='plugins.call'?services.webPipeline.pluginCall(String(payload.id),String(payload.method),payload.payload as Record<string,unknown>):['plugins.setEnabled','plugins.activatePending','plugins.uninstall'].includes(method)?services.webPipeline.mutatePlugin(method,payload):(transport.request as (method:string,payload:Record<string,unknown>)=>Promise<unknown>)(method,payload)}
    return services
  }
  throw new Error('MIAOBB_NATIVE_HOST_REQUIRED')
}

declare global { interface Window { miaoWeb?: { request(method: string, payload?: Record<string, unknown>): Promise<any> } } }
