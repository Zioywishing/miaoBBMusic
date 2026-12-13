<script setup lang="ts">
import { computed, inject, onMounted, ref } from 'vue'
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
            class="cache-btn add-rule-btn"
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
        class="rule-list"
        data-testid="blocklist-keyword-list"
      >
        <li
          v-for="rule in visibleKeywords"
          :key="rule.id"
          class="rule-row"
        >
          <span class="rule-main">
            <span class="rule-pattern">{{ rule.pattern }}</span>
            <span v-if="rule.isRegex" class="rule-regex-tag">正则</span>
          </span>
          <button
            type="button"
            class="rule-remove-btn"
            :disabled="removingKeywordId === rule.id"
            :aria-label="`移除屏蔽词 ${rule.pattern}`"
            data-testid="remove-keyword-btn"
            @click="handleRemoveKeyword(rule.id)"
          >
            移除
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
  gap: 1.25rem;
  padding: .65rem 0 .25rem;
  min-width: 0;
}

.blocklist-group {
  display: grid;
  gap: .55rem;
  min-width: 0;
}

.blocklist-group.is-up-group {
  padding-top: .85rem;
  border-top: 1px solid var(--line);
}

.blocklist-header {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: .75rem;
}

.blocklist-title {
  font-size: .8rem;
  font-weight: 550;
  color: var(--ink);
}

.blocklist-count {
  font-size: .74rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.keyword-form {
  display: flex;
  align-items: center;
  gap: .75rem;
  min-width: 0;
}

.blocklist-input {
  flex: 1 1 0;
  min-width: 0;
  min-height: 2.5rem;
  padding: .35rem 0;
  border: 0;
  border-bottom: 1px solid var(--line);
  border-radius: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: .84rem;
  transition: border-color var(--motion-duration) var(--motion-easing);
}

.blocklist-input::placeholder {
  color: var(--muted);
}

.blocklist-input:focus {
  outline: none;
  border-bottom-color: var(--ink);
}

.keyword-form-controls {
  display: inline-flex;
  align-items: center;
  gap: .65rem;
  flex-shrink: 0;
}

.regex-toggle {
  display: inline-flex;
  align-items: center;
  gap: .35rem;
  min-height: 2.5rem;
  font-size: .78rem;
  color: var(--muted);
  cursor: pointer;
  white-space: nowrap;
}

.add-rule-btn {
  min-height: 2.5rem;
  padding: .3rem .8rem;
  font-size: .82rem;
  white-space: nowrap;
}

.rule-list {
  display: grid;
  margin: 0;
  padding: 0;
  list-style: none;
}

.rule-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .75rem;
  min-height: 2.5rem;
  padding: .15rem 0;
  border-top: 1px solid var(--line);
  min-width: 0;
}

.rule-row:first-child {
  border-top: 0;
}

.rule-main {
  display: inline-flex;
  align-items: baseline;
  gap: .45rem;
  min-width: 0;
  flex: 1 1 auto;
}

.rule-pattern {
  font-size: .83rem;
  color: var(--ink);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}

.rule-regex-tag,
.rule-uid {
  font-size: .72rem;
  color: var(--muted);
  font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
  font-variant-numeric: tabular-nums;
  flex-shrink: 0;
}

.rule-remove-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 2.5rem;
  padding: .25rem .35rem;
  margin-right: -.35rem;
  border: 0;
  border-radius: var(--ui-radius, .25rem);
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: .78rem;
  cursor: pointer;
  flex-shrink: 0;
  transition: color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.rule-remove-btn:hover:not(:disabled) {
  color: var(--error);
  background: var(--soft);
}

.rule-remove-btn:active:not(:disabled) {
  background: var(--soft);
  opacity: .72;
}

.rule-remove-btn:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.blocklist-empty {
  font-size: .76rem;
  color: var(--muted);
  line-height: 1.5;
}

.expand-list-btn {
  justify-self: start;
  min-height: 2.5rem;
  padding: .2rem 0;
  border: 0;
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: .78rem;
  text-decoration: underline;
  text-underline-offset: .22em;
  cursor: pointer;
}

.expand-list-btn:hover {
  color: var(--ink);
}

@media (max-width: 600px), (pointer: coarse) {
  .blocklist-input,
  .regex-toggle,
  .add-rule-btn,
  .rule-remove-btn,
  .expand-list-btn {
    min-height: 2.75rem;
  }
}

@media (max-width: 480px) {
  .keyword-form {
    flex-direction: column;
    align-items: stretch;
    gap: .5rem;
  }

  .keyword-form-controls {
    justify-content: space-between;
  }
}
</style>
