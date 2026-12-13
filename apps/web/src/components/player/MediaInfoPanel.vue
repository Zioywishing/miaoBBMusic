<script setup lang="ts">
import { computed } from 'vue'
import { ArrowLeft } from '@lucide/vue'
import type { MediaStreamInfo } from '@contracts/player'

const props = withDefaults(defineProps<{
  streamInfo?: (MediaStreamInfo & { offline?: boolean; audioOnly?: boolean }) | null
  audioFocusMode?: boolean
  activePluginNames?: string[]
  qualityLabel?: string
  audioQualityLabel?: string
  showBack?: boolean
}>(), {
  streamInfo: null,
  audioFocusMode: false,
  activePluginNames: () => [],
  qualityLabel: '',
  audioQualityLabel: '',
  showBack: false,
})

const emit = defineEmits<{ back: [] }>()

function formatBitrate(kbps: number): string {
  if (!Number.isFinite(kbps) || kbps <= 0) return ''
  if (kbps >= 1_000) return `${(kbps / 1_000).toFixed(1)} Mbps`
  return `${Math.round(kbps)} kbps`
}

const isOfflineSource = computed(() => Boolean(props.streamInfo?.offline))

const videoSpecText = computed(() => {
  const info = props.streamInfo
  if (info?.audioOnly) return '仅音频'
  if (info && info.videoWidth > 0 && info.videoHeight > 0) {
    const fpsPart = typeof info.fps === 'number' && info.fps > 0
      ? ` · ${Number(info.fps.toFixed(2))}fps`
      : ''
    return `${info.videoWidth} × ${info.videoHeight}${fpsPart}`
  }
  return props.qualityLabel || '—'
})

const videoCodecText = computed(() => {
  const info = props.streamInfo
  if (!info) return '—'
  const label = info.videoCodecLabel || info.videoCodec || ''
  const bitrate = formatBitrate(info.videoBitrateKbps)
  if (label && bitrate) return `${label} · ${bitrate}`
  return label || bitrate || '—'
})

const audioSpecText = computed(() => {
  const info = props.streamInfo
  if (!info) return props.audioQualityLabel || '—'
  const isFlac = info.audioQuality === 30251 || /flac/i.test(info.audioCodec || info.audioCodecLabel)
  if (isFlac) {
    const bitrate = formatBitrate(info.audioBitrateKbps)
    return bitrate ? `Hi-Res FLAC · ${bitrate} · 48 kHz · 立体声` : 'Hi-Res FLAC · 48 kHz · 立体声'
  }
  const label = info.audioCodecLabel || info.audioCodec || 'AAC'
  const bitrate = formatBitrate(info.audioBitrateKbps)
  return bitrate ? `${label} · ${bitrate} · 立体声` : `${label} · 立体声`
})

const decodePathText = computed(() =>
  props.audioFocusMode ? '纯听模式 · 视频解码已暂停' : '视频运行中',
)

const pluginChainText = computed(() =>
  props.activePluginNames.length > 0 ? props.activePluginNames.join(' → ') : '直通（未启用插件）',
)

const fallbackNoticeText = computed(() =>
  props.streamInfo?.audioFallbackReason === 'flac-to-aac'
    ? '设备不支持无损 FLAC，已自动回落高品质 AAC'
    : '',
)
</script>

<template>
  <section class="media-info-panel" aria-label="媒体信息" data-testid="media-info-panel">
    <div v-if="showBack" class="info-back-bar">
      <button
        type="button"
        class="info-back-btn"
        aria-label="返回更多菜单"
        @click="emit('back')"
      >
        <ArrowLeft aria-hidden="true" />
        <span>返回更多</span>
      </button>
    </div>

    <dl class="info-list">
      <div v-if="isOfflineSource" class="info-row">
        <dt>播放来源</dt>
        <dd data-testid="media-info-source">本地离线缓存</dd>
      </div>
      <div class="info-row">
        <dt>视频规格</dt>
        <dd data-testid="media-info-video-spec">{{ videoSpecText }}</dd>
      </div>
      <div class="info-row">
        <dt>视频编码</dt>
        <dd data-testid="media-info-video-codec">{{ videoCodecText }}</dd>
      </div>
      <div class="info-row">
        <dt>音频规格</dt>
        <dd data-testid="media-info-audio-spec">{{ audioSpecText }}</dd>
      </div>
      <div class="info-row">
        <dt>解码路径</dt>
        <dd data-testid="media-info-decode-path">{{ decodePathText }}</dd>
      </div>
      <div class="info-row">
        <dt>活跃插件链</dt>
        <dd data-testid="media-info-plugin-chain">{{ pluginChainText }}</dd>
      </div>
      <div v-if="fallbackNoticeText" class="info-row">
        <dt>音轨状态</dt>
        <dd class="info-fallback" data-testid="media-info-fallback">{{ fallbackNoticeText }}</dd>
      </div>
    </dl>
  </section>
</template>

<style scoped>
.media-info-panel {
  display: grid;
  gap: 0.75rem;
  min-width: 0;
}

.info-back-bar {
  display: flex;
  align-items: center;
}

.info-back-btn {
  display: inline-flex;
  align-items: center;
  gap: 0.4rem;
  min-height: 2.25rem;
  padding: 0.25rem 0.75rem 0.25rem 0.5rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing);
}

.info-back-btn:hover {
  background: var(--surface-2);
  color: var(--ink);
}

.info-back-btn:active {
  opacity: 0.76;
}

.info-back-btn svg {
  width: 0.95rem;
  height: 0.95rem;
}

.info-list {
  display: grid;
  margin: 0;
  min-width: 0;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
  overflow: hidden;
}

.info-row {
  position: relative;
  display: grid;
  grid-template-columns: 5.5rem minmax(0, 1fr);
  align-items: baseline;
  gap: 0.75rem;
  min-height: 3rem;
  padding: 0.75rem 0.875rem;
}

.info-row + .info-row::before {
  content: '';
  position: absolute;
  top: 0;
  left: 0.875rem;
  right: 0;
  height: 1px;
  background: var(--border-subtle);
}

.info-row dt {
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
  white-space: nowrap;
}

.info-row dd {
  margin: 0;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--ink);
  text-align: right;
  font-variant-numeric: tabular-nums;
  overflow-wrap: anywhere;
  line-height: 1.48;
}

.info-fallback {
  color: var(--muted);
  font-size: var(--text-micro, 0.75rem);
}

@media (max-width: 600px), (pointer: coarse) {
  .info-back-btn {
    min-height: 2.75rem;
  }
}
</style>
