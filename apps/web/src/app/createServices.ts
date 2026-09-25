import { FlutterChannelTransport } from '@/hybrid/FlutterChannelTransport'
import { WindowNativeTransport } from '@/hybrid/WindowNativeTransport'
import { NativeServices } from '@/services/NativeServices'

export function createServices(): NativeServices {
  if (window.miaoNative) return new NativeServices(new WindowNativeTransport())
  if (window.MiaoNative) return new NativeServices(new FlutterChannelTransport())
  throw new Error('MIAOBB_NATIVE_HOST_REQUIRED')
}
