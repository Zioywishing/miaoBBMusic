import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { defineComponent } from 'vue'
import { mount } from '@vue/test-utils'
import { useSleepTimerStore } from '@/stores/sleepTimer'
import { useSleepTimerController } from '@/pages/player/hooks/useSleepTimerController'
import SleepTimerPanel from '@/components/player/SleepTimerPanel.vue'

describe('sleepTimer end-of-queue mode (Sprint 8 UXO #3)', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('starts end-of-queue mode with concise formattedRemaining and resets cleanly on complete()', () => {
    const store = useSleepTimerStore()
    store.startEndOfQueue()

    expect(store.mode).toBe('end-of-queue')
    expect(store.preset).toBe('end-of-queue')
    expect(store.isActive).toBe(true)
    expect(store.formattedRemaining).toBe('队列后停')
    expect(store.endsAtMs).toBeNull()
    expect(store.remainingMs).toBe(0)

    store.complete()
    expect(store.mode).toBe('off')
    expect(store.preset).toBe(0)
    expect(store.isActive).toBe(false)
    expect(store.formattedRemaining).toBe('')
  })

  it('allows non-final tracks to advance and pauses deterministically at final queue track', async () => {
    const notify = vi.fn()
    const restoreVolume = vi.fn(async () => undefined)
    const pausePlayback = vi.fn(async () => undefined)
    const applyFadeVolume = vi.fn(async () => undefined)

    let api!: ReturnType<typeof useSleepTimerController>
    const Host = defineComponent({
      setup() {
        api = useSleepTimerController({
          isPlaying: () => true,
          getVolume: () => 0.8,
          applyFadeVolume,
          restoreVolume,
          pausePlayback,
          notify,
        })
        return () => null
      },
    })

    const wrapper = mount(Host, { global: { plugins: [createPinia()] } })
    const pinia = wrapper.vm.$pinia
    const store = useSleepTimerStore(pinia)

    // Simulate switching from a fading countdown into end-of-queue to verify volume restore
    store.startCountdown(15)
    store.beginFade(0.75)

    api.selectPreset('end-of-queue')
    expect(store.mode).toBe('end-of-queue')
    expect(restoreVolume).toHaveBeenCalledWith(0.75)
    expect(notify).toHaveBeenCalledWith('已设定：播完当前队列后暂停')

    // Track 1 of 3 ends -> must NOT stop yet
    expect(api.handleTrackEnded({ isLastInQueue: false })).toBe(false)
    expect(store.mode).toBe('end-of-queue')

    // Track 2 of 3 ends -> still advancing
    expect(api.handleTrackEnded({ isLastInQueue: false })).toBe(false)
    expect(store.mode).toBe('end-of-queue')

    // Final track 3 of 3 ends -> stops & resets mode to off
    expect(api.handleTrackEnded({ isLastInQueue: true })).toBe(true)
    expect(store.mode).toBe('off')
    expect(store.preset).toBe(0)
    expect(notify).toHaveBeenLastCalledWith('当前队列已播完，定时关闭已生效')

    wrapper.unmount()
  })

  it('hides end-of-queue option when queueLength <= 1 and shows it when queueLength > 1', async () => {
    const single = mount(SleepTimerPanel, {
      props: {
        mode: 'off',
        preset: 0,
        formattedRemaining: '',
        fading: false,
        queueLength: 1,
      },
    })
    expect(single.text()).not.toContain('播完当前队列停止')

    const multi = mount(SleepTimerPanel, {
      props: {
        mode: 'end-of-queue',
        preset: 'end-of-queue',
        formattedRemaining: '队列后停',
        fading: false,
        queueLength: 3,
      },
    })
    expect(multi.text()).toContain('播完当前队列停止')
    expect(multi.text()).toContain('当前队列播完后自动停止')

    const buttons = multi.findAll('button[role="radio"]')
    await buttons[buttons.length - 1]!.trigger('click')
    expect(multi.emitted('select')?.[0]).toEqual(['end-of-queue'])

    // Remains visible if preset is already end-of-queue even if queue shrinks to 1
    const shrunk = mount(SleepTimerPanel, {
      props: {
        mode: 'end-of-queue',
        preset: 'end-of-queue',
        formattedRemaining: '队列后停',
        fading: false,
        queueLength: 1,
      },
    })
    expect(shrunk.text()).toContain('播完当前队列停止')
  })
})
