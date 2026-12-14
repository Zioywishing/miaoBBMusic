import { computed, ref } from 'vue'
import { defineStore } from 'pinia'
import type { AuthStatus } from '@/types/app'
import type {
  EmoteBusiness,
  EmoteItem,
  EmotePackage,
  EmotePanelResult,
} from '@/types/comments'
import { humanizeAppError } from '@/utils/errorMessage'

export const QUICK_EMOJIS = [
  '[doge]',
  '[妙啊]',
  '[支持]',
  '[打call]',
  '[喜欢]',
  '[星星眼]',
  '[笑哭]',
  '[捂脸]',
  '[赞]',
  '[嗑瓜子]',
  '♪',
  '(ง •̀_•́)ง',
] as const

export const FALLBACK_EMOTES: readonly EmoteItem[] = QUICK_EMOJIS.map((text, idx) => ({
  id: -(idx + 1),
  text,
  url: null,
  size: 1,
  isText: true,
}))

export type EmoteLoadStatus = 'idle' | 'loading' | 'ready' | 'error'

const MAX_RECENT_EMOTES = 12

export function buildEmoteAuthSignature(
  status: AuthStatus,
  userId: string | null | undefined,
): string {
  if (status === 'authenticated' && userId) {
    return `auth:${String(userId)}`
  }
  return 'guest'
}

export const useEmotesStore = defineStore('emotes', () => {
  const status = ref<EmoteLoadStatus>('idle')
  const packages = ref<EmotePackage[]>([])
  const recent = ref<EmoteItem[]>([])
  const selectedPackageId = ref<number | null>(null)
  const loadedAuthSignature = ref<string | null>(null)
  const loadedBusiness = ref<EmoteBusiness | null>(null)
  const errorMessage = ref<string | null>(null)

  let inFlightPromise: Promise<void> | null = null
  let inFlightKey: string | null = null
  let inFlightSeq = 0
  let requestSeq = 0

  const activePackage = computed<EmotePackage | null>(() => {
    if (packages.value.length === 0) return null
    if (selectedPackageId.value !== null) {
      const matched = packages.value.find((pkg) => pkg.id === selectedPackageId.value)
      if (matched) return matched
    }
    return packages.value[0] ?? null
  })

  const isFirstPackageActive = computed<boolean>(() => {
    const first = packages.value[0]
    const active = activePackage.value
    return Boolean(first && active && first.id === active.id)
  })

  function selectPackage(packageId: number) {
    if (packages.value.some((pkg) => pkg.id === packageId)) {
      selectedPackageId.value = packageId
    }
  }

  function recordRecent(emote: EmoteItem) {
    const token = emote.text.trim()
    if (!token) return
    const next = [
      { ...emote, text: token },
      ...recent.value.filter((item) => item.text !== token),
    ].slice(0, MAX_RECENT_EMOTES)
    recent.value = next
  }

  function invalidateForAuth(nextAuthSignature: string) {
    const hasLoadedDifferentAuth =
      loadedAuthSignature.value !== null && loadedAuthSignature.value !== nextAuthSignature
    const hasInFlightDifferentAuth =
      inFlightKey !== null && !inFlightKey.endsWith(`:${nextAuthSignature}`)
    if (!hasLoadedDifferentAuth && !hasInFlightDifferentAuth) return

    requestSeq += 1
    inFlightPromise = null
    inFlightKey = null
    inFlightSeq = 0
    status.value = 'idle'
    packages.value = []
    selectedPackageId.value = null
    recent.value = []
    loadedAuthSignature.value = null
    loadedBusiness.value = null
    errorMessage.value = null
  }

  async function ensureLoaded(
    loader: (business: EmoteBusiness) => Promise<EmotePanelResult>,
    authSignature: string,
    options: { business?: EmoteBusiness; forceReload?: boolean } = {},
  ): Promise<void> {
    const business: EmoteBusiness = options.business === 'dynamic' ? 'dynamic' : 'reply'
    const forceReload = Boolean(options.forceReload)
    const cacheKey = `${business}:${authSignature}`
    const loadedKey =
      loadedBusiness.value && loadedAuthSignature.value
        ? `${loadedBusiness.value}:${loadedAuthSignature.value}`
        : null

    if (!forceReload && status.value === 'ready' && loadedKey === cacheKey && packages.value.length > 0) {
      return
    }
    if (!forceReload && inFlightPromise && inFlightKey === cacheKey) {
      return inFlightPromise
    }

    if (loadedAuthSignature.value !== null && loadedAuthSignature.value !== authSignature) {
      packages.value = []
      selectedPackageId.value = null
      recent.value = []
    }

    const seq = ++requestSeq
    status.value = 'loading'
    errorMessage.value = null
    inFlightKey = cacheKey
    inFlightSeq = seq

    const task = (async () => {
      try {
        const result = await loader(business)
        if (seq !== requestSeq) return
        const sanitizedPackages: EmotePackage[] = (result?.packages ?? [])
          .map((pkg) => ({
            ...pkg,
            name: (pkg.name ?? '').trim() || '表情',
            emotes: (pkg.emotes ?? []).filter(
              (item) => Boolean(item) && typeof item.text === 'string' && item.text.trim().length > 0,
            ),
          }))
          .filter((pkg) => pkg.emotes.length > 0)

        loadedAuthSignature.value = authSignature
        loadedBusiness.value = business

        if (sanitizedPackages.length === 0) {
          packages.value = []
          selectedPackageId.value = null
          status.value = 'error'
          errorMessage.value = '官方表情暂不可用'
          return
        }

        packages.value = sanitizedPackages
        if (!sanitizedPackages.some((pkg) => pkg.id === selectedPackageId.value)) {
          selectedPackageId.value = sanitizedPackages[0]!.id
        }
        status.value = 'ready'
        errorMessage.value = null
      } catch (error) {
        if (seq !== requestSeq) return
        loadedAuthSignature.value = authSignature
        loadedBusiness.value = business
        packages.value = []
        selectedPackageId.value = null
        status.value = 'error'
        errorMessage.value = humanizeAppError(error, '官方表情暂不可用')
      } finally {
        if (inFlightSeq === seq) {
          inFlightPromise = null
          inFlightKey = null
          inFlightSeq = 0
        }
      }
    })()

    inFlightPromise = task
    return task
  }

  function reset() {
    requestSeq += 1
    inFlightPromise = null
    inFlightKey = null
    inFlightSeq = 0
    status.value = 'idle'
    packages.value = []
    recent.value = []
    selectedPackageId.value = null
    loadedAuthSignature.value = null
    loadedBusiness.value = null
    errorMessage.value = null
  }

  return {
    status,
    packages,
    recent,
    selectedPackageId,
    loadedAuthSignature,
    loadedBusiness,
    errorMessage,
    activePackage,
    isFirstPackageActive,
    selectPackage,
    recordRecent,
    invalidateForAuth,
    ensureLoaded,
    reset,
  }
})
