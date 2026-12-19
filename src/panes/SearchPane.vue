<script setup lang="tsx">
import { computed, nextTick, ref, watch } from 'vue'
import { commands, Suggestion } from '../bindings.ts'
import { SelectOption, useMessage, useNotification } from 'naive-ui'
import ComicCard from '../components/ComicCard.vue'
import { useStore } from '../store.ts'
import { useI18n } from '../utils.ts'
import { PhMagnifyingGlass, PhArrowRight, PhSlidersHorizontal, PhBookmarkSimple, PhCompass } from '@phosphor-icons/vue'
import FloatLabelInput from '../components/FloatLabelInput.vue'
import { appendFilterTags, parseHitomiInput } from '../utils/hitomiUrl.ts'
import { loadTagTranslationDb, tagDbError, tagDbLoaded, tagDbLoading } from '../utils/tagTranslation.ts'

const { t } = useI18n()

const store = useStore()

const message = useMessage()
const notification = useNotification()

const searchInput = ref<string>('')
const searchInputRef = ref<InstanceType<typeof FloatLabelInput>>()
const comicIdInput = ref<string>('')
const currentPage = ref<number>(1)
const comicCardContainerRef = ref<HTMLElement>()
const {
  onSuggestionSelect,
  getSearchSuggestions,
  suggestionOptions,
  suggestionsShowing,
  dropdownFocused,
  dropdownX,
  dropdownY,
} = useSuggestion()

const searching = ref<boolean>(false)
const filterModalShowing = ref<boolean>(false)
const presetModalShowing = ref<boolean>(false)
const presetNameInput = ref<string>('')
const presetQueryInput = ref<string>('')

watch(
  () => store.searchResult,
  () => {
    if (comicCardContainerRef.value !== undefined) {
      comicCardContainerRef.value.scrollTo({ top: 0, behavior: 'instant' })
    }
  },
)

watch(
  () => store.enableTagTranslation,
  (enabled) => {
    if (enabled && !tagDbLoaded.value && !tagDbLoading.value) {
      loadTagTranslationDb(false)
    }
  },
)

async function openComicById(comicId: number) {
  const result = await commands.getComic(comicId)
  if (result.status === 'error') {
    console.error(result.error)
    notification.error({
      title: result.error.err_title,
      description: result.error.err_message,
    })
    return
  }

  store.pickedComic = result.data
  store.currentTabName = 'comic'
}

async function search(query: string, pageNum: number, options?: { skipAutoFilter?: boolean }) {
  if (searching.value) {
    message.warning(() => t('search_pane.searching_warning'))
    return
  }

  const parsed = parseHitomiInput(query)
  if (parsed.type === 'comic') {
    await openComicById(parsed.comicId)
    return
  }

  const targetPage = parsed.isUrl ? parsed.pageNum : pageNum
  const finalQuery =
    store.autoFilterEnabled && !options?.skipAutoFilter
      ? appendFilterTags(parsed.query, store.defaultLanguage, store.autoFilterTags, true)
      : parsed.query

  searchInput.value = finalQuery
  currentPage.value = targetPage
  store.currentTabName = 'search'
  searching.value = true
  suggestionsShowing.value = false

  // TODO: support sort by popularity
  const result = await commands.search(finalQuery, targetPage, false)
  if (result.status === 'error') {
    console.error(result.error)
    notification.error({
      title: result.error.err_title,
      description: result.error.err_message,
    })
    searching.value = false
    return
  }
  store.searchResult = result.data

  searching.value = false
}

async function browseDefault() {
  const defaultQuery = appendFilterTags('', store.defaultLanguage, store.autoFilterTags, true)
  await search(defaultQuery, 1, { skipAutoFilter: true })
}

async function handlePageChange(pageNum: number) {
  if (store.searchResult === undefined || searching.value) {
    return
  }

  currentPage.value = pageNum
  searching.value = true

  const result = await commands.getPage(store.searchResult.ids, pageNum)
  if (result.status === 'error') {
    console.error(result.error)
    notification.error({
      title: result.error.err_title,
      description: result.error.err_message,
    })
    searching.value = false
    return
  }

  store.searchResult = result.data
  searching.value = false
}

async function pickComic() {
  const parsed = parseHitomiInput(comicIdInput.value)
  if (parsed.type === 'comic') {
    await openComicById(parsed.comicId)
    return
  }

  if (parsed.isUrl) {
    await search(comicIdInput.value, 1)
    return
  }

  notification.error({
    title: () => t('search_pane.comic_id_invalid'),
    description: () => t('search_pane.enter_comic_id_or_url'),
  })
}

function openPresetModal() {
  const candidate = searchInput.value.trim() || comicIdInput.value.trim()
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
    const x = searchInputRef.value?.NInputRef?.inputElRef?.getBoundingClientRect().left
    return x ? x - 2 : 0
  })

  const dropdownY = computed<number>(() => {
    const y = searchInputRef.value?.NInputRef?.inputElRef?.getBoundingClientRect().bottom
    return y ? y - 2 : 0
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
          <div class="flex">
            <span class="font-bold">{s}</span>
            <span class="text-gray-5 px-1">({n})</span>
            <span class="ml-auto text-gray-5">{t}</span>
          </div>
        ),
        key: `${n}:${s.replace(' ', '_')}`,
      }
    })
  })

  async function getSearchSuggestions() {
    suggestionsShowing.value = false
    let lastWord = searchInput.value.split(' ').pop()
    if (lastWord === undefined || lastWord === '' || /^https?:\/\//i.test(lastWord)) {
      suggestions.value = []
      return
    }

    if (lastWord.startsWith('-')) {
      lastWord = lastWord.substring(1)
    }

    const result = await commands.getSearchSuggestions(lastWord)
    if (result.status === 'error') {
      console.error(result.error)
      return
    }

    suggestions.value = result.data
    suggestionsShowing.value = true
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
    searchInputRef.value?.NInputRef?.scrollTo({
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
  <div class="h-full flex flex-col gap-2">
    <n-input-group class="box-border px-2 pt-2">
      <FloatLabelInput
        :label="t('search_pane.search_by_query')"
        ref="searchInputRef"
        size="small"
        v-model:value="searchInput"
        clearable
        @keyup="handleSearchInputKeyup"
        @keydown="handleSearchInputKeydown" />
      <n-dropdown
        v-if="suggestionsShowing"
        :x="dropdownX"
        :y="dropdownY"
        size="small"
        :show="suggestionsShowing"
        :options="suggestionOptions"
        @select="onSuggestionSelect"
        @clickoutside="() => (suggestionsShowing = false)" />
      <n-button :loading="searching" type="primary" class="w-15%" size="small" @click="search(searchInput.trim(), 1)">
        <template #icon>
          <n-icon size="22">
            <PhMagnifyingGlass />
          </n-icon>
        </template>
      </n-button>
    </n-input-group>

    <n-input-group class="box-border px-2">
      <FloatLabelInput
        :label="t('search_pane.search_by_id')"
        class="text-align-left"
        size="small"
        v-model:value="comicIdInput"
        clearable
        @keydown.enter="pickComic" />
      <n-button type="primary" class="w-15%" size="small" @click="pickComic">
        <template #icon>
          <n-icon size="22">
            <PhArrowRight />
          </n-icon>
        </template>
      </n-button>
    </n-input-group>

    <div class="box-border px-2 flex flex-wrap items-center gap-1.5 text-xs">
      <n-button size="tiny" secondary type="primary" :loading="searching" @click="browseDefault">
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
      <div class="flex items-center gap-1 ml-auto">
        <span class="text-gray-5">{{ t('search_pane.auto_filter') }}</span>
        <n-switch size="small" v-model:value="store.autoFilterEnabled" />
      </div>
    </div>

    <div v-if="store.searchPresets.length > 0" class="box-border px-2 flex flex-wrap items-center gap-1">
      <span class="text-xs text-gray-5 mr-1">{{ t('search_pane.presets_label') }}:</span>
      <n-tooltip v-for="preset in store.searchPresets" :key="preset.id" trigger="hover">
        <template #trigger>
          <n-tag
            size="small"
            closable
            class="cursor-pointer"
            type="info"
            :bordered="false"
            @click="search(preset.query, 1, { skipAutoFilter: true })"
            @close.stop="store.removeSearchPreset(preset.id)">
            {{ preset.name }}
          </n-tag>
        </template>
        {{ preset.query }}
      </n-tooltip>
    </div>

    <div
      v-if="store.searchResult !== undefined"
      ref="comicCardContainerRef"
      class="flex flex-col gap-row-2 overflow-auto box-border px-2 flex-1">
      <comic-card
        v-for="(comic, index) in store.searchResult.comics"
        :key="comic.id"
        :search="search"
        v-model:comic="store.searchResult.comics[index]" />
    </div>

    <div
      v-if="store.searchResult !== undefined"
      class="box-border p-2 pt-0 mt-auto flex items-center justify-between gap-2 flex-wrap">
      <n-pagination
        :page-count="store.searchResult.totalPage"
        :page="currentPage"
        @update:page="handlePageChange" />
      <span class="text-xs text-gray-5 whitespace-nowrap">
        {{ t('search_pane.total_results', { count: store.searchResult.ids.length }) }}
      </span>
    </div>

    <n-modal v-model:show="presetModalShowing" preset="card" class="w-420px max-w-90vw" :title="t('search_pane.save_preset_title')">
      <div class="flex flex-col gap-2">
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
        <div class="flex justify-end gap-2 mt-2">
          <n-button size="small" @click="presetModalShowing = false">{{ t('common.cancel') }}</n-button>
          <n-button size="small" type="primary" @click="savePreset">{{ t('search_pane.save_preset') }}</n-button>
        </div>
      </div>
    </n-modal>

    <n-modal v-model:show="filterModalShowing" preset="card" class="w-460px max-w-90vw" :title="t('search_pane.filter_settings')">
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
        <div class="flex items-center justify-between">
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
          <n-button size="small" type="primary" @click="filterModalShowing = false">
            OK
          </n-button>
        </div>
      </div>
    </n-modal>
  </div>
</template>
