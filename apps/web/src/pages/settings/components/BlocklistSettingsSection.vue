<script setup lang="ts">
import { computed, inject, onMounted, ref } from 'vue'
import { X } from '@lucide/vue'
import { UiButton, UiInlineMessage, UiSwitch } from '@/components/ui'
import { SERVICES_KEY } from '@/services/context'
import { useBlocklistStore } from '@/stores/blocklist'
import {
  MAX_BLOCKED_KEYWORDS,
  MAX_BLOCKED_UPS,
  MAX_BLOCKLIST_PATTERN_LEN,
} from '@/types/blocklist'
import { validateBlocklistPattern } from '@/utils/blocklist'

defineOptions({ name: 'BlocklistSettingsSection' })

const COLLAPSED_PREVIEW_COUNT = 6

const services = inject(SERVICES_KEY, null)
const blocklistStore = useBlocklistStore()

const draftPattern = ref('')
const draftIsRegex = ref(false)
const keywordError = ref('')
const upError = ref('')
const addingKeyword = ref(false)
const removingKeywordId = ref('')
const removingUpMid = ref('')
const showAllKeywords = ref(false)
const showAllUps = ref(false)

const atKeywordLimit = computed(() => blocklistStore.keywords.length >= MAX_BLOCKED_KEYWORDS)
const visibleKeywords = computed(() =>
  showAllKeywords.value
    ? blocklistStore.keywords
    : blocklistStore.keywords.slice(0, COLLAPSED_PREVIEW_COUNT),
)
const hasMoreKeywords = computed(() => blocklistStore.keywords.length > COLLAPSED_PREVIEW_COUNT)

const visibleUps = computed(() =>
  showAllUps.value
    ? blocklistStore.ups
    : blocklistStore.ups.slice(0, COLLAPSED_PREVIEW_COUNT),
)
const hasMoreUps = computed(() => blocklistStore.ups.length > COLLAPSED_PREVIEW_COUNT)

onMounted(() => {
  if (!blocklistStore.loaded && typeof services?.blocklist?.get === 'function') {
    void services.blocklist
      .get()
      .then((data) => {
        blocklistStore.hydrate(data)
      })
      .catch(() => undefined)
  }
})

function clearKeywordError() {
  if (keywordError.value) keywordError.value = ''
}

async function handleAddKeyword() {
  if (addingKeyword.value) return
  keywordError.value = ''
  if (atKeywordLimit.value) {
    keywordError.value = `关键词屏蔽最多支持 ${MAX_BLOCKED_KEYWORDS} 条规则`
    return
  }

  const trimmed = draftPattern.value.trim()
  const validation = validateBlocklistPattern(trimmed, draftIsRegex.value)
  if (!validation.ok) {
    keywordError.value = validation.reason
    return
  }

  const duplicate = blocklistStore.keywords.some(
    (rule) =>
      rule.isRegex === draftIsRegex.value &&
      rule.pattern.trim().toLowerCase() === trimmed.toLowerCase(),
  )
  if (duplicate) {
    keywordError.value = '该屏蔽规则已存在'
    return
  }

  if (typeof services?.blocklist?.addKeyword !== 'function') {
    keywordError.value = '屏蔽服务暂不可用'
    return
  }

  addingKeyword.value = true
  try {
    const updated = await services.blocklist.addKeyword({
      pattern: trimmed,
      isRegex: draftIsRegex.value,
    })
    blocklistStore.replace(updated)
    draftPattern.value = ''
  } catch {
    keywordError.value = '添加屏蔽词失败，请检查表达式后重试'
  } finally {
    addingKeyword.value = false
  }
}

async function handleRemoveKeyword(id: string) {
  if (!id || removingKeywordId.value || typeof services?.blocklist?.removeKeyword !== 'function') {
    return
  }
  keywordError.value = ''
  removingKeywordId.value = id
  try {
    const updated = await services.blocklist.removeKeyword({ id })
    blocklistStore.replace(updated)
  } catch {
    keywordError.value = '移除屏蔽词失败，请重试'
  } finally {
    removingKeywordId.value = ''
  }
}

async function handleRemoveUp(mid: string) {
  if (!mid || removingUpMid.value || typeof services?.blocklist?.removeUp !== 'function') {
    return
  }
  upError.value = ''
  removingUpMid.value = mid
  try {
    const updated = await services.blocklist.removeUp({ mid })
    blocklistStore.replace(updated)
  } catch {
    upError.value = '取消屏蔽 UP 主失败，请重试'
  } finally {
    removingUpMid.value = ''
  }
}
</script>

<template>
  <div class="blocklist-section" data-testid="blocklist-settings-section">
    <!-- 关键词屏蔽 -->
    <div class="blocklist-group">
      <header class="blocklist-header">
        <span class="blocklist-title">关键词屏蔽</span>
        <span class="blocklist-count">{{ blocklistStore.keywords.length }} / {{ MAX_BLOCKED_KEYWORDS }}</span>
      </header>

      <form class="keyword-form" @submit.prevent="handleAddKeyword">
        <input
          v-model="draftPattern"
          type="text"
          class="blocklist-input"
          :maxlength="MAX_BLOCKLIST_PATTERN_LEN"
          :disabled="addingKeyword"
          placeholder="输入关键词或正则表达式…"
          aria-label="添加屏蔽关键词"
          data-testid="blocklist-keyword-input"
          @input="clearKeywordError"
        />
        <div class="keyword-form-controls">
          <label class="regex-toggle">
            <span>正则</span>
            <UiSwitch
              :model-value="draftIsRegex"
              :disabled="addingKeyword"
              aria-label="启用正则匹配"
              data-testid="blocklist-regex-switch"
              @update:model-value="(val) => { draftIsRegex = val; clearKeywordError() }"
            />
          </label>
          <UiButton
            type="submit"
            class="add-rule-btn"
            :class="{ primary: draftPattern.trim().length > 0 }"
            :loading="addingKeyword"
            :disabled="addingKeyword || atKeywordLimit"
            data-testid="blocklist-add-btn"
          >
            添加
          </UiButton>
        </div>
      </form>

      <UiInlineMessage
        v-if="keywordError"
        error
        data-testid="blocklist-keyword-error"
      >
        {{ keywordError }}
      </UiInlineMessage>

      <ul
        v-if="visibleKeywords.length > 0"
        class="rule-pills"
        data-testid="blocklist-keyword-list"
      >
        <li
          v-for="rule in visibleKeywords"
          :key="rule.id"
          class="rule-pill"
        >
          <span class="rule-pill-text">{{ rule.pattern }}</span>
          <span v-if="rule.isRegex" class="rule-regex-tag">正则</span>
          <button
            type="button"
            class="pill-remove-btn"
            :disabled="removingKeywordId === rule.id"
            :aria-label="`移除屏蔽词 ${rule.pattern}`"
            data-testid="remove-keyword-btn"
            @click="handleRemoveKeyword(rule.id)"
          >
            <X aria-hidden="true" />
          </button>
        </li>
      </ul>
      <p v-else class="blocklist-empty">暂无关键词屏蔽规则，添加后将静默过滤推荐、搜索、弹幕与评论</p>

      <button
        v-if="hasMoreKeywords"
        type="button"
        class="expand-list-btn"
        @click="showAllKeywords = !showAllKeywords"
      >
        {{ showAllKeywords ? '收起关键词列表' : `展开全部 ${blocklistStore.keywords.length} 条` }}
      </button>
    </div>

    <!-- UP 主屏蔽 -->
    <div class="blocklist-group is-up-group">
      <header class="blocklist-header">
        <span class="blocklist-title">UP 主屏蔽</span>
        <span class="blocklist-count">{{ blocklistStore.ups.length }} / {{ MAX_BLOCKED_UPS }}</span>
      </header>

      <UiInlineMessage v-if="upError" error>
        {{ upError }}
      </UiInlineMessage>

      <ul
        v-if="visibleUps.length > 0"
        class="rule-list"
        data-testid="blocklist-up-list"
      >
        <li
          v-for="up in visibleUps"
          :key="up.mid"
          class="rule-row"
        >
          <span class="rule-main">
            <span class="rule-pattern">{{ up.name || `UID ${up.mid}` }}</span>
            <span class="rule-uid">UID {{ up.mid }}</span>
          </span>
          <button
            type="button"
            class="rule-remove-btn"
            :disabled="removingUpMid === up.mid"
            :aria-label="`取消屏蔽 ${up.name || up.mid}`"
            data-testid="remove-up-btn"
            @click="handleRemoveUp(up.mid)"
          >
            移除
          </button>
        </li>
      </ul>
      <p v-else class="blocklist-empty">暂无已屏蔽的 UP 主，可在视频卡片「⋯」菜单中屏蔽</p>

      <button
        v-if="hasMoreUps"
        type="button"
        class="expand-list-btn"
        @click="showAllUps = !showAllUps"
      >
        {{ showAllUps ? '收起 UP 主列表' : `展开全部 ${blocklistStore.ups.length} 位` }}
      </button>
    </div>
  </div>
</template>

<style scoped>
.blocklist-section {
  display: grid;
  gap: 1.15rem;
  min-width: 0;
}

.blocklist-group {
  display: grid;
  gap: 0.65rem;
  min-width: 0;
}

.blocklist-group.is-up-group {
  padding-top: 0.85rem;
  border-top: 1px solid var(--border-subtle);
}

.blocklist-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
}

.blocklist-title {
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  color: var(--ink-secondary);
}

.blocklist-count {
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.keyword-form {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  min-width: 0;
}

.blocklist-input {
  flex: 1 1 0;
  min-width: 0;
  min-height: 2.35rem;
  padding: 0.45rem 0.95rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  color: var(--ink);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  outline: none;
  transition:
    border-color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing);
}

.blocklist-input::placeholder {
  color: var(--ink-tertiary);
}

.blocklist-input:hover:not(:disabled) {
  border-color: var(--border-strong);
}

.blocklist-input:focus {
  border-color: var(--focus);
  background: var(--surface-1);
}

.keyword-form-controls {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
  flex-shrink: 0;
}

.regex-toggle {
  display: inline-flex;
  align-items: center;
  gap: 0.35rem;
  min-height: 2.35rem;
  padding: 0 0.55rem 0 0.7rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  cursor: pointer;
  white-space: nowrap;
}

.regex-toggle :deep(m-switch) {
  min-height: auto;
}

.add-rule-btn {
  min-height: 2.35rem;
  padding: 0.35rem 0.95rem;
  font-size: var(--text-meta, 0.8125rem);
  flex-shrink: 0;
}

.rule-pills {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-wrap: wrap;
  gap: 0.45rem;
}

.rule-pill {
  display: inline-flex;
  align-items: center;
  gap: 0.3rem;
  max-width: 100%;
  min-height: 2rem;
  padding: 0.2rem 0.35rem 0.2rem 0.7rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  font-size: 0.8rem;
  line-height: 1.25;
  color: var(--ink);
}

.rule-pill-text {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}

.rule-regex-tag {
  padding: 0.08rem 0.4rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  font-size: 0.68rem;
  color: var(--muted);
  font-family: var(--font-mono);
  flex-shrink: 0;
}

.pill-remove-btn {
  display: grid;
  place-items: center;
  width: 1.65rem;
  height: 1.65rem;
  padding: 0;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  flex-shrink: 0;
  transition:
    color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing);
}

.pill-remove-btn svg {
  width: 0.85rem;
  height: 0.85rem;
}

.pill-remove-btn:hover:not(:disabled) {
  color: var(--danger);
  background: var(--danger-soft);
}

.pill-remove-btn:active:not(:disabled) {
  opacity: 0.72;
}

.pill-remove-btn:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.rule-list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: grid;
  gap: 0.4rem;
}

.rule-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  min-height: 2.75rem;
  padding: 0.35rem 0.5rem 0.35rem 0.85rem;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  min-width: 0;
}

.rule-main {
  display: grid;
  gap: 0.15rem;
  min-width: 0;
  flex: 1 1 auto;
}

.rule-pattern {
  font-size: 0.85rem;
  color: var(--ink);
  font-weight: 500;
  line-height: 1.35;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}

.rule-uid {
  font-size: 0.72rem;
  color: var(--muted);
  font-family: var(--font-mono);
  font-variant-numeric: tabular-nums;
  line-height: 1.25;
}

.rule-remove-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 2rem;
  padding: 0.25rem 0.65rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  cursor: pointer;
  flex-shrink: 0;
  transition:
    color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.rule-remove-btn:hover:not(:disabled) {
  color: var(--danger);
  background: var(--danger-soft);
}

.rule-remove-btn:active:not(:disabled) {
  opacity: 0.72;
}

.rule-remove-btn:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.blocklist-empty {
  margin: 0;
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  line-height: 1.5;
}

.expand-list-btn {
  justify-self: start;
  min-height: 2.25rem;
  padding: 0.25rem 0.7rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  color: var(--ink-secondary);
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing);
}

.expand-list-btn:hover {
  background: var(--surface-hover);
  color: var(--ink);
}

@media (max-width: 600px), (pointer: coarse) {
  .blocklist-input,
  .regex-toggle,
  .add-rule-btn,
  .rule-remove-btn,
  .expand-list-btn {
    min-height: 2.65rem;
  }

  .rule-pill {
    min-height: 2rem;
    padding: 0.2rem 0.35rem 0.2rem 0.7rem;
  }

  .pill-remove-btn {
    width: 1.65rem;
    height: 1.65rem;
  }
}

@media (max-width: 480px) {
  .keyword-form {
    flex-direction: column;
    align-items: stretch;
    gap: 0.5rem;
  }

  .keyword-form-controls {
    justify-content: space-between;
  }
}
</style>
