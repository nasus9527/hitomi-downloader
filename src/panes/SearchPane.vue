<script setup lang="tsx">
import { computed, nextTick, ref, watch } from 'vue'
import { commands, Suggestion } from '../bindings.ts'
import { InputInst, SelectOption, useMessage } from 'naive-ui'
import ComicCard from '../components/ComicCard.vue'
import { useStore } from '../store.ts'
import { useI18n } from '../utils.ts'
import {
  PhMagnifyingGlass,
  PhSlidersHorizontal,
  PhBookmarkSimple,
  PhCompass,
  PhSparkle,
} from '@phosphor-icons/vue'
import appIcon from '../../src-tauri/icons/128x128.png'
import { appendFilterTags, parseHitomiInput } from '../utils/hitomiUrl.ts'
import { loadTagTranslationDb, tagDbError, tagDbLoaded, tagDbLoading } from '../utils/tagTranslation.ts'
import { BrowseSearchEntry } from '../types.ts'

const { t } = useI18n()
const store = useStore()
const message = useMessage()

const searchInput = ref<string>('')
const searchInputRef = ref<InputInst>()
const currentPage = ref<number>(1)
const comicCardContainerRef = ref<HTMLElement>()

const filterModalShowing = ref<boolean>(false)
const presetModalShowing = ref<boolean>(false)
const presetNameInput = ref<string>('')
const presetQueryInput = ref<string>('')

const activeSearchEntry = computed<BrowseSearchEntry | undefined>(() =>
  store.activeEntry.kind === 'search' ? store.activeEntry : undefined,
)

const isCurrentTabLoading = computed<boolean>(() => store.activeTab.loading)

const currentSearchResult = computed(() => activeSearchEntry.value?.searchResult)

const {
  onSuggestionSelect,
  getSearchSuggestions,
  suggestionOptions,
  suggestionsShowing,
  dropdownFocused,
  dropdownX,
  dropdownY,
} = useSuggestion()

async function hydrateEntryIfNeeded(tabId: string, entryIndex: number) {
  const tab = store.getTabById(tabId)
  const entry = tab?.history[entryIndex]
  if (!tab || !entry || entry.kind !== 'search') {
    return
  }
  if (!entry.needsHydrate || entry.query.trim() === '' || entry.searchResult !== undefined) {
    return
  }

  entry.needsHydrate = false
  tab.loading = true
  const result = await commands.search(entry.query, entry.pageNum, false)
  tab.loading = false

  if (result.status === 'error') {
    console.warn('Failed to restore search session:', result.error)
    return
  }

  store.updateSearchEntryResult(tabId, entryIndex, result.data)
  if (tabId === store.activeTabId && store.activeTab.historyIndex === entryIndex) {
    nextTick(() => {
      if (comicCardContainerRef.value) {
        comicCardContainerRef.value.scrollTop = entry.scrollTop
      }
    })
  }
}

function syncLocalStateFromActiveEntry() {
  const entry = activeSearchEntry.value
  if (!entry) {
    return
  }
  searchInput.value = entry.query
  currentPage.value = entry.pageNum
  if (entry.needsHydrate && entry.query.trim() !== '' && entry.searchResult === undefined) {
    hydrateEntryIfNeeded(store.activeTabId, store.activeTab.historyIndex)
    return
  }
  nextTick(() => {
    if (comicCardContainerRef.value) {
      comicCardContainerRef.value.scrollTop = entry.scrollTop
    }
  })
}

watch(
  [() => store.activeTabId, () => store.activeTab.historyIndex],
  () => {
    syncLocalStateFromActiveEntry()
  },
  { immediate: true },
)

watch(
  () => store.enableTagTranslation,
  (enabled) => {
    if (enabled && !tagDbLoaded.value && !tagDbLoading.value) {
      loadTagTranslationDb(false)
    }
  },
)

function handleScroll() {
  if (!comicCardContainerRef.value || store.activeEntry.kind !== 'search') {
    return
  }
  store.updateEntryScrollTop(
    store.activeTabId,
    store.activeTab.historyIndex,
    comicCardContainerRef.value.scrollTop,
  )
}

async function openComicById(comicId: number, options?: { newTab?: boolean; activate?: boolean }) {
  const tab = store.activeTab
  if (!options?.newTab) {
    tab.loading = true
  }
  const result = await commands.getComic(comicId)
  if (!options?.newTab) {
    tab.loading = false
  }
  if (result.status === 'error') {
    message.error(() => result.error.err_title)
    return
  }

  store.openComicInTab(result.data, {
    newTab: options?.newTab,
    activate: options?.activate ?? !options?.newTab,
  })
}

function makeSearchEntry(query: string, pageNum: number): BrowseSearchEntry {
  return {
    kind: 'search',
    title: query || t('common.search_tab_title'),
    query,
    pageNum,
    searchResult: undefined,
    scrollTop: 0,
  }
}

async function search(
  query: string,
  pageNum: number,
  options?: { skipAutoFilter?: boolean; newTab?: boolean; activate?: boolean },
) {
  const parsed = parseHitomiInput(query)
  if (parsed.type === 'comic') {
    await openComicById(parsed.comicId, options)
    return
  }

  const targetPage = parsed.isUrl ? parsed.pageNum : pageNum
  const finalQuery =
    store.autoFilterEnabled && !options?.skipAutoFilter
      ? appendFilterTags(parsed.query, store.defaultLanguage, store.autoFilterTags, true)
      : parsed.query

  suggestionsShowing.value = false

  const entry = makeSearchEntry(finalQuery, targetPage)
  let targetTabId: string
  let entryIndex: number

  if (options?.newTab) {
    const newTab = store.createNewTab(options.activate ?? false, entry)
    targetTabId = newTab.id
    entryIndex = 0
  } else {
    const tab = store.activeTab
    targetTabId = tab.id
    const current = tab.history[tab.historyIndex]
    if (current.kind === 'search' && current.query === '' && current.searchResult === undefined) {
      store.replaceCurrentEntry(tab.id, entry)
      entryIndex = tab.historyIndex
    } else if (current.kind === 'search' && current.query === finalQuery && current.pageNum === targetPage) {
      entryIndex = tab.historyIndex
    } else {
      entryIndex = store.pushEntry(tab.id, entry)
    }
    searchInput.value = finalQuery
    currentPage.value = targetPage
  }

  const targetTab = store.getTabById(targetTabId)
  if (!targetTab) {
    return
  }

  targetTab.loading = true
  const result = await commands.search(finalQuery, targetPage, false)
  targetTab.loading = false

  if (result.status === 'error') {
    message.error(() => result.error.err_title)
    return
  }

  store.updateSearchEntryResult(targetTabId, entryIndex, result.data)
  if (targetTabId === store.activeTabId && store.activeTab.historyIndex === entryIndex) {
    nextTick(() => {
      if (comicCardContainerRef.value) {
        comicCardContainerRef.value.scrollTop = 0
      }
    })
  }
}

async function browseDefault(newTab = false) {
  const defaultQuery = appendFilterTags('', store.defaultLanguage, store.autoFilterTags, true)
  await search(defaultQuery, 1, { skipAutoFilter: true, newTab, activate: !newTab })
}

async function handlePageChange(pageNum: number) {
  const entry = activeSearchEntry.value
  const prevResult = entry?.searchResult
  if (!entry || !prevResult || pageNum === entry.pageNum) {
    return
  }

  const tab = store.activeTab
  const nextEntry = makeSearchEntry(entry.query, pageNum)
  const entryIndex = store.pushEntry(tab.id, nextEntry)
  currentPage.value = pageNum
  searchInput.value = entry.query

  tab.loading = true
  const result = await commands.getPage(prevResult.ids, pageNum)
  tab.loading = false

  if (result.status === 'error') {
    message.error(() => result.error.err_title)
    return
  }

  store.updateSearchEntryResult(tab.id, entryIndex, result.data)
  nextTick(() => {
    if (comicCardContainerRef.value) {
      comicCardContainerRef.value.scrollTop = 0
    }
  })
}

function openPresetModal() {
  const candidate = searchInput.value.trim()
  const parsed = parseHitomiInput(candidate)
  presetQueryInput.value = parsed.type === 'search' ? parsed.query : candidate
  presetNameInput.value = ''
  presetModalShowing.value = true
}

function savePreset() {
  const name = presetNameInput.value.trim()
  const rawQuery = presetQueryInput.value.trim()
  if (!name || !rawQuery) {
    message.warning(() => t('search_pane.preset_invalid'))
    return
  }

  const parsed = parseHitomiInput(rawQuery)
  const storedQuery = parsed.type === 'search' ? parsed.query : rawQuery
  if (!storedQuery) {
    message.warning(() => t('search_pane.preset_invalid'))
    return
  }

  store.addSearchPreset(name, storedQuery)
  presetModalShowing.value = false
  message.success(() => t('search_pane.preset_saved'))
}

async function refreshTagDb() {
  const ok = await loadTagTranslationDb(true)
  if (ok) {
    message.success(() => t('search_pane.tag_translation_refreshed'))
  } else {
    message.error(() => tagDbError.value || t('search_pane.tag_translation_failed'))
  }
}

function handleSearchInputKeydown(e: KeyboardEvent) {
  if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
    dropdownFocused.value = suggestionsShowing.value
  } else if (e.key === 'Enter') {
    if (!dropdownFocused.value) {
      search(searchInput.value.trim(), 1)
    }
  } else if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
    e.stopPropagation()
  }
}

function handleSearchInputKeyup(e: KeyboardEvent) {
  const { key } = e
  if (key !== 'Enter' && key !== 'ArrowUp' && key !== 'ArrowDown' && key !== 'ArrowLeft' && key !== 'ArrowRight') {
    getSearchSuggestions()
  }
}

function useSuggestion() {
  const suggestionsShowing = ref<boolean>(false)
  const suggestions = ref<Suggestion[]>([])
  const dropdownFocused = ref<boolean>(false)

  const dropdownX = computed<number>(() => {
    const x = searchInputRef.value?.inputElRef?.getBoundingClientRect().left
    return x ? x - 2 : 0
  })

  const dropdownY = computed<number>(() => {
    const y = searchInputRef.value?.inputElRef?.getBoundingClientRect().bottom
    return y ? y + 4 : 0
  })

  watch(suggestionsShowing, (showing) => {
    if (!showing) {
      dropdownFocused.value = false
    }
  })

  const suggestionOptions = computed<SelectOption[]>(() => {
    return suggestions.value.map((suggestion) => {
      const { s, n, t } = suggestion
      return {
        label: () => (
          <div class="flex items-center gap-1.5">
            <span class="font-semibold">{s}</span>
            <span class="text-gray-4 text-xs">({n})</span>
            <span class="ml-auto text-gray-4 text-xs">{t}</span>
          </div>
        ),
        key: `${n}:${s.replace(/\s+/g, '_')}`,
      }
    })
  })

  async function getSearchSuggestions() {
    suggestionsShowing.value = false
    let lastWord = searchInput.value.split(' ').pop()
    if (lastWord === undefined || lastWord === '' || /^https?:\/\//i.test(lastWord) || /^\d+$/.test(lastWord)) {
      suggestions.value = []
      return
    }

    if (lastWord.startsWith('-')) {
      lastWord = lastWord.substring(1)
    }

    const result = await commands.getSearchSuggestions(lastWord)
    if (result.status === 'error') {
      console.warn(result.error)
      return
    }

    suggestions.value = result.data
    suggestionsShowing.value = suggestions.value.length > 0
  }

  async function onSuggestionSelect(key: string) {
    const words = searchInput.value.split(' ')
    const isNegative = words.pop()?.startsWith('-')
    if (isNegative === true) {
      words.push(`-${key}`)
    } else {
      words.push(key)
    }

    searchInput.value = words.join(' ') + ' '
    suggestionsShowing.value = false

    await nextTick()
    searchInputRef.value?.scrollTo({
      behavior: 'smooth',
      left: 10000,
    })
  }

  return {
    suggestionsShowing,
    suggestionOptions,
    getSearchSuggestions,
    onSuggestionSelect,
    dropdownFocused,
    dropdownX,
    dropdownY,
  }
}

defineExpose({ search })
</script>

<template>
  <div class="h-full flex flex-col overflow-hidden">
    <!-- Top Omnibox + Quick Toolbar -->
    <div class="px-4 pt-3 pb-2.5 flex flex-col gap-2 border-b border-black/6 dark:border-white/6 bg-white dark:bg-[#17181E] shrink-0">
      <div class="flex items-center gap-2">
        <n-input
          ref="searchInputRef"
          v-model:value="searchInput"
          size="medium"
          clearable
          class="flex-1"
          :placeholder="t('search_pane.omnibox_placeholder')"
          @keyup="handleSearchInputKeyup"
          @keydown="handleSearchInputKeydown">
          <template #prefix>
            <n-icon size="17" class="opacity-55 mr-1">
              <PhMagnifyingGlass />
            </n-icon>
          </template>
        </n-input>
        <n-button type="primary" size="medium" class="px-4" :loading="isCurrentTabLoading" @click="search(searchInput.trim(), 1)">
          {{ t('search_pane.name') }}
        </n-button>
      </div>

      <n-dropdown
        v-if="suggestionsShowing"
        :x="dropdownX"
        :y="dropdownY"
        size="small"
        :show="suggestionsShowing"
        :options="suggestionOptions"
        @select="onSuggestionSelect"
        @clickoutside="() => (suggestionsShowing = false)" />

      <div class="flex flex-wrap items-center gap-1.5 text-xs">
        <n-button
          size="tiny"
          secondary
          type="primary"
          @click="browseDefault(false)"
          @mousedown.middle.prevent
          @auxclick.middle="browseDefault(true)">
          <template #icon>
            <n-icon size="14">
              <PhCompass />
            </n-icon>
          </template>
          {{ t('search_pane.default_browse') }}
        </n-button>
        <n-button size="tiny" secondary @click="openPresetModal">
          <template #icon>
            <n-icon size="14">
              <PhBookmarkSimple />
            </n-icon>
          </template>
          {{ t('search_pane.save_preset') }}
        </n-button>
        <n-button size="tiny" secondary @click="filterModalShowing = true">
          <template #icon>
            <n-icon size="14">
              <PhSlidersHorizontal />
            </n-icon>
          </template>
          {{ t('search_pane.filter_settings') }}
        </n-button>

        <div class="h-3.5 w-[1px] bg-black/10 dark:bg-white/10 mx-0.5 hidden sm:block" />

        <n-tooltip v-for="preset in store.searchPresets" :key="preset.id" trigger="hover">
          <template #trigger>
            <n-tag
              size="small"
              round
              closable
              class="cursor-pointer transition-transform active:scale-97"
              type="info"
              :bordered="false"
              @click="search(preset.query, 1, { skipAutoFilter: true })"
              @mousedown.middle.prevent
              @auxclick.middle.stop="search(preset.query, 1, { skipAutoFilter: true, newTab: true, activate: false })"
              @close.stop="store.removeSearchPreset(preset.id)">
              {{ preset.name }}
            </n-tag>
          </template>
          {{ preset.query }}
        </n-tooltip>

        <div class="flex items-center gap-1.5 ml-auto pl-2">
          <span class="text-gray-5 dark:text-gray-4">{{ t('search_pane.auto_filter') }}</span>
          <n-switch size="small" v-model:value="store.autoFilterEnabled" />
        </div>
      </div>
    </div>

    <!-- Search Results -->
    <div v-if="isCurrentTabLoading && !currentSearchResult" class="flex-1 flex items-center justify-center bg-[#F4F5F7] dark:bg-[#111215]">
      <n-spin size="large" />
    </div>

    <div
      v-else-if="currentSearchResult !== undefined"
      ref="comicCardContainerRef"
      class="flex-1 overflow-auto p-3.5 flex flex-col gap-2.5 bg-[#F4F5F7] dark:bg-[#111215]"
      @scroll="handleScroll">
      <comic-card
        v-for="(comic, index) in currentSearchResult.comics"
        :key="comic.id"
        :search="search"
        v-model:comic="currentSearchResult.comics[index]" />
    </div>

    <!-- Polished Start Page -->
    <div
      v-else
      class="flex-1 flex flex-col items-center justify-center p-6 bg-[#F4F5F7] dark:bg-[#111215] select-none overflow-auto">
      <div
        class="w-full max-w-460px p-6 rounded-2xl border border-black/8 dark:border-white/8 bg-white dark:bg-[#1C1E24] shadow-[0_8px_30px_rgba(0,0,0,0.04)] dark:shadow-[0_8px_30px_rgba(0,0,0,0.28)] flex flex-col items-center gap-4 text-center">
        <img :src="appIcon" alt="" class="w-14 h-14 rounded-2xl shadow-sm" />
        <div class="flex flex-col gap-1">
          <div class="text-lg font-bold tracking-tight">Hitomi Downloader</div>
          <div class="text-xs text-gray-5 dark:text-gray-4 leading-relaxed">
            {{ t('search_pane.omnibox_placeholder') }}
          </div>
        </div>

        <div class="flex flex-wrap items-center justify-center gap-2 w-full pt-1">
          <n-button type="primary" size="small" @click="browseDefault(false)">
            <template #icon>
              <n-icon size="15">
                <PhCompass />
              </n-icon>
            </template>
            {{ t('search_pane.default_browse') }}
          </n-button>
          <n-button
            v-for="preset in store.searchPresets"
            :key="preset.id"
            size="small"
            secondary
            @click="search(preset.query, 1, { skipAutoFilter: true })"
            @mousedown.middle.prevent
            @auxclick.middle.stop="search(preset.query, 1, { skipAutoFilter: true, newTab: true, activate: false })">
            <template #icon>
              <n-icon size="14">
                <PhSparkle />
              </n-icon>
            </template>
            {{ preset.name }}
          </n-button>
        </div>

        <div class="w-full h-[1px] bg-black/6 dark:bg-white/6 my-0.5" />

        <div class="flex flex-wrap items-center justify-center gap-x-4 gap-y-1.5 text-11px text-gray-4">
          <span>{{ t('common.go_back') }} / {{ t('common.go_forward') }}</span>
          <span>·</span>
          <span>{{ t('common.middle_click_tip') }}</span>
          <span>·</span>
          <span>{{ t('everything_panel.empty_hint') }}</span>
        </div>
      </div>
    </div>

    <!-- Pagination Footer -->
    <div
      v-if="currentSearchResult !== undefined"
      class="px-4 py-2 border-t border-black/6 dark:border-white/6 bg-white dark:bg-[#17181E] flex items-center justify-between gap-2 flex-wrap shrink-0">
      <n-pagination
        size="small"
        :page-count="currentSearchResult.totalPage"
        :page="currentPage"
        @update:page="handlePageChange" />
      <span class="px-2 py-0.5 rounded-full bg-black/5 dark:bg-white/8 text-xs text-gray-6 dark:text-gray-3 font-medium whitespace-nowrap">
        {{ t('search_pane.total_results', { count: currentSearchResult.ids.length }) }}
      </span>
    </div>

    <!-- Save Preset Modal -->
    <n-modal
      v-model:show="presetModalShowing"
      preset="card"
      class="w-420px max-w-90vw"
      :title="t('search_pane.save_preset_title')">
      <div class="flex flex-col gap-2.5">
        <div>
          <div class="text-xs text-gray-5 mb-1">{{ t('search_pane.preset_name') }}</div>
          <n-input
            v-model:value="presetNameInput"
            size="small"
            :placeholder="t('search_pane.preset_name_placeholder')"
            @keydown.enter="savePreset" />
        </div>
        <div>
          <div class="text-xs text-gray-5 mb-1">{{ t('search_pane.preset_query') }}</div>
          <n-input
            v-model:value="presetQueryInput"
            type="textarea"
            size="small"
            :autosize="{ minRows: 2, maxRows: 4 }"
            :placeholder="t('search_pane.preset_query_placeholder')" />
        </div>
        <div class="flex justify-end gap-2 mt-1">
          <n-button size="small" @click="presetModalShowing = false">{{ t('common.cancel') }}</n-button>
          <n-button size="small" type="primary" @click="savePreset">{{ t('search_pane.save_preset') }}</n-button>
        </div>
      </div>
    </n-modal>

    <!-- Filter & Tag Translation Settings Modal -->
    <n-modal
      v-model:show="filterModalShowing"
      preset="card"
      class="w-460px max-w-90vw"
      :title="t('search_pane.filter_settings')">
      <div class="flex flex-col gap-3">
        <div>
          <div class="text-xs text-gray-5 mb-1">{{ t('search_pane.default_language') }}</div>
          <n-input
            v-model:value="store.defaultLanguage"
            size="small"
            clearable
            :placeholder="t('search_pane.default_language_placeholder')" />
        </div>
        <div>
          <div class="text-xs text-gray-5 mb-1">{{ t('search_pane.exclude_tags') }}</div>
          <n-input
            v-model:value="store.autoFilterTags"
            type="textarea"
            size="small"
            clearable
            :autosize="{ minRows: 2, maxRows: 5 }"
            :placeholder="t('search_pane.exclude_tags_placeholder')" />
        </div>
        <div class="flex items-center justify-between gap-2">
          <div class="flex items-center gap-2">
            <span class="text-sm">{{ t('search_pane.tag_translation') }}</span>
            <n-switch size="small" v-model:value="store.enableTagTranslation" />
            <span class="text-xs text-gray-5">
              {{
                tagDbLoading
                  ? t('search_pane.tag_translation_loading')
                  : tagDbLoaded
                    ? t('search_pane.tag_translation_loaded')
                    : tagDbError
                      ? t('search_pane.tag_translation_failed')
                      : ''
              }}
            </span>
          </div>
          <n-button size="tiny" secondary :loading="tagDbLoading" @click="refreshTagDb">
            {{ t('search_pane.tag_translation_refresh') }}
          </n-button>
        </div>
        <div class="flex justify-between mt-1">
          <n-button size="small" secondary @click="store.resetFilterDefaults">
            {{ t('search_pane.reset_defaults') }}
          </n-button>
          <n-button size="small" type="primary" @click="filterModalShowing = false">OK</n-button>
        </div>
      </div>
    </n-modal>
  </div>
</template>
