import { inject, type InjectionKey } from 'vue'
import type { NativeServices } from '@/services/NativeServices'

export const SERVICES_KEY: InjectionKey<NativeServices> = Symbol('miao-services')

export function useServices(): NativeServices {
  const services = inject(SERVICES_KEY)
  if (!services) throw new Error('SERVICES_NOT_PROVIDED')
  return services
}
