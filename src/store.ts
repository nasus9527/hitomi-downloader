import { defineStore } from 'pinia'
import { Comic, commands, Config, SearchResult } from './bindings.ts'
import { ref, watch } from 'vue'
import { CurrentTabName, ProgressData } from './types.ts'

export interface SearchPreset {
  id: string
  name: string
  query: string
}

const DEFAULT_LANGUAGE = 'chinese'
const DEFAULT_AUTO_FILTER_TAGS =
  '-tag:full_censorship -tag:mosaic_censorship -female:futanari -male:yaoi -male:tomgirl'
const DEFAULT_PRESETS: SearchPreset[] = [
  {
    id: 'default-zh-clean',
    name: '中文日常筛选',
    query: `language:${DEFAULT_LANGUAGE} ${DEFAULT_AUTO_FILTER_TAGS}`,
  },
]

const STORAGE_KEYS = {
  defaultLanguage: 'hd_default_language',
  autoFilterTags: 'hd_auto_filter_tags',
  autoFilterEnabled: 'hd_auto_filter_enabled',
  enableTagTranslation: 'hd_enable_tag_translation',
  searchPresets: 'hd_search_presets',
} as const

function loadString(key: string, fallback: string): string {
  try {
    const value = localStorage.getItem(key)
    return value !== null ? value : fallback
  } catch {
    return fallback
  }
}

function loadBoolean(key: string, fallback: boolean): boolean {
  try {
    const value = localStorage.getItem(key)
    if (value === null) return fallback
    return value === 'true'
  } catch {
    return fallback
  }
}

function loadPresets(): SearchPreset[] {
  try {
    const raw = localStorage.getItem(STORAGE_KEYS.searchPresets)
    if (!raw) return [...DEFAULT_PRESETS]
    const parsed = JSON.parse(raw)
    if (!Array.isArray(parsed)) return [...DEFAULT_PRESETS]
    return parsed.filter(
      (item): item is SearchPreset =>
        item &&
        typeof item.id === 'string' &&
        typeof item.name === 'string' &&
        typeof item.query === 'string',
    )
  } catch {
    return [...DEFAULT_PRESETS]
  }
}

export const useStore = defineStore('store', () => {
  const config = ref<Config>()
  const pickedComic = ref<Comic>()
  const currentTabName = ref<CurrentTabName>('search')
  const progresses = ref<Map<number, ProgressData>>(new Map())
  const covers = ref<Map<number, string>>(new Map())
  const searchResult = ref<SearchResult>()

  const defaultLanguage = ref<string>(loadString(STORAGE_KEYS.defaultLanguage, DEFAULT_LANGUAGE))
  const autoFilterTags = ref<string>(loadString(STORAGE_KEYS.autoFilterTags, DEFAULT_AUTO_FILTER_TAGS))
  const autoFilterEnabled = ref<boolean>(loadBoolean(STORAGE_KEYS.autoFilterEnabled, true))
  const enableTagTranslation = ref<boolean>(loadBoolean(STORAGE_KEYS.enableTagTranslation, true))
  const searchPresets = ref<SearchPreset[]>(loadPresets())

  watch(defaultLanguage, (val) => {
    try {
      localStorage.setItem(STORAGE_KEYS.defaultLanguage, val)
    } catch {
      // ignore storage errors
    }
  })

  watch(autoFilterTags, (val) => {
    try {
      localStorage.setItem(STORAGE_KEYS.autoFilterTags, val)
    } catch {
      // ignore storage errors
    }
  })

  watch(autoFilterEnabled, (val) => {
    try {
      localStorage.setItem(STORAGE_KEYS.autoFilterEnabled, String(val))
    } catch {
      // ignore storage errors
    }
  })

  watch(enableTagTranslation, (val) => {
    try {
      localStorage.setItem(STORAGE_KEYS.enableTagTranslation, String(val))
    } catch {
      // ignore storage errors
    }
  })

  watch(
    searchPresets,
    (val) => {
      try {
        localStorage.setItem(STORAGE_KEYS.searchPresets, JSON.stringify(val))
      } catch {
        // ignore storage errors
      }
    },
    { deep: true },
  )

  function addSearchPreset(name: string, query: string) {
    const trimmedName = name.trim()
    const trimmedQuery = query.trim()
    if (!trimmedName || !trimmedQuery) {
      return
    }
    searchPresets.value.push({
      id: `preset-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
      name: trimmedName,
      query: trimmedQuery,
    })
  }

  function removeSearchPreset(id: string) {
    searchPresets.value = searchPresets.value.filter((preset) => preset.id !== id)
  }

  function resetFilterDefaults() {
    defaultLanguage.value = DEFAULT_LANGUAGE
    autoFilterTags.value = DEFAULT_AUTO_FILTER_TAGS
    autoFilterEnabled.value = true
  }

  async function loadCover(id: number, url: string) {
    const result = await commands.getCoverData(url)
    if (result.status === 'error') {
      console.error(result.error)
      return
    }
    const coverData: number[] = result.data
    const coverBlob = new Blob([new Uint8Array(coverData)])
    const cover = URL.createObjectURL(coverBlob)
    covers.value.set(id, cover)
  }

  return {
    config,
    pickedComic,
    currentTabName,
    progresses,
    covers,
    loadCover,
    searchResult,
    defaultLanguage,
    autoFilterTags,
    autoFilterEnabled,
    enableTagTranslation,
    searchPresets,
    addSearchPreset,
    removeSearchPreset,
    resetFilterDefaults,
  }
})
