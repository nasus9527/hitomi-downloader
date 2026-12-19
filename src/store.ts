import { defineStore } from 'pinia'
import {
  Comic,
  commands,
  Config,
  DownloadHistoryRecord,
  EverythingSearchResultItem,
  SearchResult,
} from './bindings.ts'
import { computed, ref, watch } from 'vue'
import { BrowseHistoryEntry, BrowseTab, CurrentTabName, ProgressData } from './types.ts'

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
  everythingArchivesOnly: 'hd_everything_archives_only',
  searchPresets: 'hd_search_presets',
  browseSession: 'hd_browse_session_v1',
} as const

interface PersistedSearchEntry {
  kind: 'search'
  title: string
  query: string
  pageNum: number
  scrollTop: number
}

interface PersistedTab {
  id: string
  history: PersistedSearchEntry[]
  historyIndex: number
}

interface PersistedSession {
  activeTabId: string
  tabs: PersistedTab[]
}

function loadBrowseSession(): { tabs: BrowseTab[]; activeTabId: string } {
  try {
    const raw = localStorage.getItem(STORAGE_KEYS.browseSession)
    if (!raw) {
      const initial = createInitialTab()
      return { tabs: [initial], activeTabId: initial.id }
    }
    const parsed = JSON.parse(raw) as PersistedSession
    if (!parsed || !Array.isArray(parsed.tabs) || parsed.tabs.length === 0) {
      const initial = createInitialTab()
      return { tabs: [initial], activeTabId: initial.id }
    }
    const restoredTabs: BrowseTab[] = parsed.tabs
      .map((tab) => {
        const entries: BrowseHistoryEntry[] = Array.isArray(tab.history)
          ? tab.history
              .filter((e) => e && e.kind === 'search' && typeof e.query === 'string')
              .map((e) => ({
                kind: 'search' as const,
                title: typeof e.title === 'string' ? e.title : e.query,
                query: e.query,
                pageNum: typeof e.pageNum === 'number' && e.pageNum >= 1 ? e.pageNum : 1,
                searchResult: undefined,
                scrollTop: typeof e.scrollTop === 'number' && e.scrollTop >= 0 ? e.scrollTop : 0,
                needsHydrate: e.query.trim() !== '',
              }))
          : []
        if (entries.length === 0) {
          entries.push(makeEmptySearchEntry())
        }
        const safeIndex = Math.max(
          0,
          Math.min(entries.length - 1, typeof tab.historyIndex === 'number' ? tab.historyIndex : entries.length - 1),
        )
        return {
          id: typeof tab.id === 'string' && tab.id ? tab.id : makeTabId(),
          history: entries,
          historyIndex: safeIndex,
          loading: false,
        }
      })
    if (restoredTabs.length === 0) {
      const initial = createInitialTab()
      return { tabs: [initial], activeTabId: initial.id }
    }
    const activeExists = restoredTabs.some((t) => t.id === parsed.activeTabId)
    return {
      tabs: restoredTabs,
      activeTabId: activeExists ? parsed.activeTabId : restoredTabs[0].id,
    }
  } catch {
    const initial = createInitialTab()
    return { tabs: [initial], activeTabId: initial.id }
  }
}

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

function makeTabId(): string {
  return `tab-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`
}

function makeEmptySearchEntry(): BrowseHistoryEntry {
  return {
    kind: 'search',
    title: '',
    query: '',
    pageNum: 1,
    searchResult: undefined,
    scrollTop: 0,
  }
}

function createInitialTab(): BrowseTab {
  return {
    id: makeTabId(),
    history: [makeEmptySearchEntry()],
    historyIndex: 0,
    loading: false,
  }
}

export const useStore = defineStore('store', () => {
  const config = ref<Config>()
  const pickedComic = ref<Comic>()
  const currentTabName = ref<CurrentTabName>('search')
  const progresses = ref<Map<number, ProgressData>>(new Map())
  const covers = ref<Map<number, string>>(new Map())
  const searchResult = ref<SearchResult>()
  const unreadErrorCount = ref<number>(0)

  const downloadHistory = ref<DownloadHistoryRecord[]>([])
  const downloadedHistoryIds = computed<Set<number>>(
    () => new Set(downloadHistory.value.map((item) => item.id)),
  )

  const rightSidebarTab = ref<'uncompleted' | 'completed' | 'everything'>('uncompleted')
  const everythingAvailable = ref<boolean>(false)
  const everythingEsPath = ref<string | null>(null)
  const everythingQuery = ref<string>('')
  const everythingArchivesOnly = ref<boolean>(loadBoolean(STORAGE_KEYS.everythingArchivesOnly, true))
  const everythingResults = ref<EverythingSearchResultItem[]>([])
  const everythingSearching = ref<boolean>(false)
  const everythingError = ref<string>('')

  const initialSession = loadBrowseSession()
  const tabs = ref<BrowseTab[]>(initialSession.tabs)
  const activeTabId = ref<string>(initialSession.activeTabId)

  let saveSessionTimer: ReturnType<typeof setTimeout> | undefined
  function scheduleSaveSession() {
    if (saveSessionTimer !== undefined) {
      clearTimeout(saveSessionTimer)
    }
    saveSessionTimer = setTimeout(() => {
      try {
        const persistedTabs: PersistedTab[] = tabs.value.map((tab) => {
          const searchEntries: PersistedSearchEntry[] = []
          let mappedIndex = 0
          for (let i = 0; i < tab.history.length; i++) {
            const entry = tab.history[i]
            if (entry.kind === 'search') {
              if (i <= tab.historyIndex) {
                mappedIndex = searchEntries.length
              }
              searchEntries.push({
                kind: 'search',
                title: entry.title,
                query: entry.query,
                pageNum: entry.pageNum,
                scrollTop: Math.max(0, Math.round(entry.scrollTop)),
              })
            }
          }
          if (searchEntries.length === 0) {
            searchEntries.push({
              kind: 'search',
              title: '',
              query: '',
              pageNum: 1,
              scrollTop: 0,
            })
            mappedIndex = 0
          }
          return {
            id: tab.id,
            history: searchEntries,
            historyIndex: mappedIndex,
          }
        })
        const payload: PersistedSession = {
          activeTabId: activeTabId.value,
          tabs: persistedTabs,
        }
        localStorage.setItem(STORAGE_KEYS.browseSession, JSON.stringify(payload))
      } catch {
        // ignore storage errors
      }
    }, 300)
  }

  watch(
    [activeTabId, () => tabs.value.map((t) => `${t.id}:${t.historyIndex}:${t.history.length}`)],
    () => {
      scheduleSaveSession()
    },
  )

  const activeTab = computed<BrowseTab>(() => {
    return tabs.value.find((tab) => tab.id === activeTabId.value) ?? tabs.value[0]
  })

  const activeEntry = computed<BrowseHistoryEntry>(() => {
    const tab = activeTab.value
    return tab.history[tab.historyIndex] ?? tab.history[0]
  })

  const canGoBack = computed<boolean>(() => activeTab.value.historyIndex > 0)
  const canGoForward = computed<boolean>(
    () => activeTab.value.historyIndex < activeTab.value.history.length - 1,
  )

  const defaultLanguage = ref<string>(loadString(STORAGE_KEYS.defaultLanguage, DEFAULT_LANGUAGE))
  const autoFilterTags = ref<string>(loadString(STORAGE_KEYS.autoFilterTags, DEFAULT_AUTO_FILTER_TAGS))
  const autoFilterEnabled = ref<boolean>(loadBoolean(STORAGE_KEYS.autoFilterEnabled, true))
  const enableTagTranslation = ref<boolean>(loadBoolean(STORAGE_KEYS.enableTagTranslation, true))
  const searchPresets = ref<SearchPreset[]>(loadPresets())

  function syncLegacyRefsFromActiveEntry() {
    const entry = activeEntry.value
    if (entry.kind === 'comic') {
      pickedComic.value = entry.comic
      currentTabName.value = 'comic'
    } else {
      searchResult.value = entry.searchResult
      currentTabName.value = 'search'
    }
  }

  watch(activeEntry, () => {
    syncLegacyRefsFromActiveEntry()
  })

  function createNewTab(activate = true, initialEntry?: BrowseHistoryEntry): BrowseTab {
    const tab: BrowseTab = {
      id: makeTabId(),
      history: [initialEntry ?? makeEmptySearchEntry()],
      historyIndex: 0,
      loading: false,
    }
    tabs.value.push(tab)
    if (activate) {
      activeTabId.value = tab.id
      syncLegacyRefsFromActiveEntry()
    }
    return tab
  }

  function closeTab(tabId: string) {
    const idx = tabs.value.findIndex((t) => t.id === tabId)
    if (idx === -1) {
      return
    }
    if (tabs.value.length === 1) {
      const fresh = createInitialTab()
      tabs.value = [fresh]
      activeTabId.value = fresh.id
      syncLegacyRefsFromActiveEntry()
      return
    }
    const wasActive = activeTabId.value === tabId
    tabs.value.splice(idx, 1)
    if (wasActive) {
      const nextIdx = Math.min(idx, tabs.value.length - 1)
      activeTabId.value = tabs.value[nextIdx].id
      syncLegacyRefsFromActiveEntry()
    }
  }

  function switchTab(tabId: string) {
    if (activeTabId.value === tabId) {
      return
    }
    const target = tabs.value.find((t) => t.id === tabId)
    if (!target) {
      return
    }
    activeTabId.value = tabId
    syncLegacyRefsFromActiveEntry()
  }

  function getTabById(tabId: string): BrowseTab | undefined {
    return tabs.value.find((t) => t.id === tabId)
  }

  function pushEntry(tabId: string, entry: BrowseHistoryEntry): number {
    const tab = getTabById(tabId)
    if (!tab) {
      return 0
    }
    // Truncate forward history like a browser
    if (tab.historyIndex < tab.history.length - 1) {
      tab.history.splice(tab.historyIndex + 1)
    }
    tab.history.push(entry)
    tab.historyIndex = tab.history.length - 1
    if (tab.id === activeTabId.value) {
      syncLegacyRefsFromActiveEntry()
    }
    return tab.historyIndex
  }

  function replaceCurrentEntry(tabId: string, entry: BrowseHistoryEntry) {
    const tab = getTabById(tabId)
    if (!tab) {
      return
    }
    tab.history[tab.historyIndex] = entry
    if (tab.id === activeTabId.value) {
      syncLegacyRefsFromActiveEntry()
    }
    scheduleSaveSession()
  }

  function updateEntryScrollTop(tabId: string, historyIndex: number, scrollTop: number) {
    const tab = getTabById(tabId)
    const entry = tab?.history[historyIndex]
    if (entry) {
      entry.scrollTop = scrollTop
      if (entry.kind === 'search') {
        scheduleSaveSession()
      }
    }
  }

  function updateSearchEntryResult(tabId: string, historyIndex: number, result: SearchResult) {
    const tab = getTabById(tabId)
    const entry = tab?.history[historyIndex]
    if (entry && entry.kind === 'search') {
      entry.searchResult = result
      if (tab?.id === activeTabId.value && tab.historyIndex === historyIndex) {
        searchResult.value = result
      }
    }
  }

  function goBack(): boolean {
    const tab = activeTab.value
    if (tab.historyIndex <= 0) {
      return false
    }
    tab.historyIndex -= 1
    syncLegacyRefsFromActiveEntry()
    return true
  }

  function goForward(): boolean {
    const tab = activeTab.value
    if (tab.historyIndex >= tab.history.length - 1) {
      return false
    }
    tab.historyIndex += 1
    syncLegacyRefsFromActiveEntry()
    return true
  }

  function openComicInTab(comic: Comic, options?: { newTab?: boolean; activate?: boolean }) {
    const entry: BrowseHistoryEntry = {
      kind: 'comic',
      title: comic.title,
      comic,
      scrollTop: 0,
    }
    if (options?.newTab) {
      createNewTab(options.activate ?? false, entry)
    } else {
      const current = activeEntry.value
      if (current.kind === 'comic' && current.comic.id === comic.id) {
        return
      }
      pushEntry(activeTabId.value, entry)
    }
  }

  function syncComicAcrossTabs(updated: Comic) {
    if (pickedComic.value?.id === updated.id) {
      pickedComic.value = updated
    }
    for (const tab of tabs.value) {
      for (const entry of tab.history) {
        if (entry.kind === 'comic' && entry.comic.id === updated.id) {
          entry.comic = { ...updated }
        } else if (entry.kind === 'search' && entry.searchResult) {
          const match = entry.searchResult.comics.find((c) => c.id === updated.id)
          if (match) {
            Object.assign(match, { ...updated })
          }
        }
      }
    }
  }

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

  watch(everythingArchivesOnly, (val) => {
    try {
      localStorage.setItem(STORAGE_KEYS.everythingArchivesOnly, String(val))
    } catch {
      // ignore storage errors
    }
  })

  async function loadDownloadHistory() {
    try {
      downloadHistory.value = await commands.getDownloadHistory()
    } catch (err) {
      console.warn('Failed to load download history:', err)
    }
  }

  async function removeHistoryRecord(id: number) {
    const result = await commands.removeDownloadHistory(id)
    if (result.status === 'error') {
      console.error(result.error)
      return
    }
    downloadHistory.value = downloadHistory.value.filter((item) => item.id !== id)
  }

  async function initEverything() {
    try {
      const status = await commands.getEverythingStatus()
      everythingAvailable.value = status.available
      everythingEsPath.value = status.esPath
    } catch (err) {
      console.warn('Failed to check Everything status:', err)
      everythingAvailable.value = false
      everythingEsPath.value = null
    }
  }

  async function runEverythingSearch(query: string, switchTab = true) {
    const trimmed = query.trim()
    if (!trimmed) {
      return
    }

    everythingQuery.value = trimmed
    if (switchTab) {
      rightSidebarTab.value = 'everything'
    }

    everythingSearching.value = true
    everythingError.value = ''

    try {
      const result = await commands.searchEverything(trimmed, everythingArchivesOnly.value, 50)
      if (result.status === 'error') {
        everythingError.value = result.error.err_message || result.error.err_title
        everythingResults.value = []
        return
      }
      everythingResults.value = result.data
      everythingAvailable.value = true
    } finally {
      everythingSearching.value = false
    }
  }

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
      console.warn(result.error)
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
    unreadErrorCount,
    downloadHistory,
    downloadedHistoryIds,
    loadDownloadHistory,
    removeHistoryRecord,
    rightSidebarTab,
    everythingAvailable,
    everythingEsPath,
    everythingQuery,
    everythingArchivesOnly,
    everythingResults,
    everythingSearching,
    everythingError,
    initEverything,
    runEverythingSearch,
    tabs,
    activeTabId,
    activeTab,
    activeEntry,
    canGoBack,
    canGoForward,
    createNewTab,
    closeTab,
    switchTab,
    getTabById,
    pushEntry,
    replaceCurrentEntry,
    updateEntryScrollTop,
    updateSearchEntryResult,
    goBack,
    goForward,
    openComicInTab,
    syncComicAcrossTabs,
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
