import { mount } from '@vue/test-utils'
import { describe, expect, it } from 'vitest'
import EqPanel from '@/components/player/EqPanel.vue'
import {
  AUDIO_EFFECT_PRESETS,
  DEFAULT_AUDIO_EFFECTS,
  EQ_FREQUENCIES,
  normalizeAudioEffects,
} from '@/playback/AudioEffectsChain'

describe('EqPanel', () => {
  it('renders header, 7 preset chips, 3 macro sliders, and 10 EQ bands with formatted readouts', () => {
    const view = mount(EqPanel, {
      props: { modelValue: normalizeAudioEffects({ enabled: true, preset: 'vocal' }) },
      attachTo: document.body,
    })

    expect(view.text()).toContain('音效增强')
    expect(view.find('.custom-badge').exists()).toBe(false)

    const chips = view.findAll('.preset-chip')
    expect(chips.map((c) => c.text())).toEqual(['原声', '人声', '现场', '流行', '摇滚', '低音', '电子'])
    expect(chips[1]!.attributes('aria-pressed')).toBe('true')

    expect(view.text()).toContain('低音增强')
    expect(view.text()).toContain('立体声场')
    expect(view.text()).toContain('空间混响')
    expect(view.findAll('.band-row')).toHaveLength(EQ_FREQUENCIES.length)
    expect(view.text()).toContain('31 Hz')
    expect(view.text()).toContain('1k Hz')
    expect(view.text()).toContain('16k Hz')
    expect(view.text()).toContain('+3.5 dB')
    expect(view.text()).toContain('-2.0 dB')

    view.unmount()
  })

  it('shows custom badge when preset is custom and emits patches for switch, presets, and reset', async () => {
    const view = mount(EqPanel, {
      props: {
        modelValue: normalizeAudioEffects({
          enabled: false,
          preset: 'custom',
          bands: [4, 2, 0, 0, 0, 0, 0, 0, 0, 0],
          bassBoost: 30,
          stereoWidth: 120,
          reverb: 20,
        }),
      },
      attachTo: document.body,
    })

    expect(view.find('.custom-badge').text()).toBe('自定义')

    // Toggle switch
    const switchInput = view.get('m-switch input')
    await switchInput.setValue(true)
    expect(view.emitted('update:modelValue')?.[0]).toEqual([{ enabled: true }])

    // Select rock preset
    const rockChip = view.findAll('.preset-chip').find((c) => c.text() === '摇滚')!
    await rockChip.trigger('click')
    expect(view.emitted('update:modelValue')?.[1]).toEqual([
      {
        preset: 'rock',
        bands: [...AUDIO_EFFECT_PRESETS.rock.bands],
        bassBoost: AUDIO_EFFECT_PRESETS.rock.bassBoost,
        stereoWidth: AUDIO_EFFECT_PRESETS.rock.stereoWidth,
        reverb: AUDIO_EFFECT_PRESETS.rock.reverb,
      },
    ])

    // Click reset -> flat preset
    await view.get('.reset-button').trigger('click')
    expect(view.emitted('update:modelValue')?.[2]).toEqual([
      {
        preset: 'flat',
        bands: [...AUDIO_EFFECT_PRESETS.flat.bands],
        bassBoost: 0,
        stereoWidth: 100,
        reverb: 0,
      },
    ])

    view.unmount()
  })

  it('emits macro slider and 10-band EQ updates accurately', async () => {
    const view = mount(EqPanel, {
      props: { modelValue: normalizeAudioEffects({ ...DEFAULT_AUDIO_EFFECTS, enabled: true }) },
      attachTo: document.body,
    })

    const setRange = async (ariaLabel: string, value: string) => {
      const sliderHost = view.get(`m-slider[aria-label="${ariaLabel}"]`)
      const input = sliderHost.get('input')
      ;(input.element as HTMLInputElement).value = value
      await input.trigger('input')
    }

    await setRange('低音增强', '45')
    await setRange('立体声场', '140')
    await setRange('空间混响', '35')

    // Expand 10-band EQ accordion and adjust 1k Hz band (index 5)
    await view.get('m-accordion button').trigger('click')
    expect(view.get('m-accordion button').attributes('aria-expanded')).toBe('true')
    await setRange('1k Hz 均衡增益', '5.5')

    const emitted = view.emitted('update:modelValue') ?? []
    expect(emitted[0]).toEqual([{ bassBoost: 45 }])
    expect(emitted[1]).toEqual([{ stereoWidth: 140 }])
    expect(emitted[2]).toEqual([{ reverb: 35 }])
    expect(emitted[3]).toEqual([
      {
        preset: 'custom',
        bands: [0, 0, 0, 0, 0, 5.5, 0, 0, 0, 0],
      },
    ])

    view.unmount()
  })
})
