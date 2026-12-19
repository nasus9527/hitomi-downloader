<script setup lang="ts">
import { useStore } from '../store.ts'
import { Comic, commands } from '../bindings.ts'
import { computed, watch, ref, nextTick, onMounted, onBeforeUnmount } from 'vue'
import { useI18n } from '../utils.ts'
import DownloadButton from '../components/DownloadButton.vue'
import { PhArrowClockwise, PhArrowLeft, PhCaretLeft, PhCaretRight, PhFolderOpen, PhMagnifyingGlass, PhX } from '@phosphor-icons/vue'
import ComicCard from '../components/ComicCard.vue'
import { translateTag } from '../utils/tagTranslation.ts'
import { formatHitomiDate } from '../utils/formatDate.ts'

const INITIAL_PREVIEW_COUNT = 8
const LOAD_MORE_STEP = 8
const MAX_CONCURRENT_THUMBNAILS = 3

const { t } = useI18n()

defineProps<{
  search: (
    query: string,
    pageNum: number,
    options?: { skipAutoFilter?: boolean; newTab?: boolean; activate?: boolean },
  ) => Promise<void>
}>()

const store = useStore()

const relatedComics = ref<Comic[]>([])
const containerRef = ref<HTMLElement>()

const previewUrls = ref<Map<number, string>>(new Map())
const fullImageUrls = ref<Map<number, string>>(new Map())
const loadingThumbs = ref<Set<number>>(new Set())
const failedThumbs = ref<Set<number>>(new Set())
const visiblePreviewCount = ref<number>(INITIAL_PREVIEW_COUNT)

const lightboxShowing = ref<boolean>(false)
const lightboxIndex = ref<number>(0)
const lightboxLoading = ref<boolean>(false)
const lightboxError = ref<boolean>(false)

let loadGeneration = 0

const activeComic = computed<Comic | undefined>(() =>
  store.activeEntry.kind === 'comic' ? store.activeEntry.comic : undefined,
)

const cover = computed<string | undefined>(() =>
  activeComic.value ? store.covers.get(activeComic.value.id) : undefined,
)

const formattedDate = computed(() => (activeComic.value ? formatHitomiDate(activeComic.value.date) : ''))

const isInHistory = computed(() =>
  activeComic.value
    ? activeComic.value.isDownloaded === true || store.downloadedHistoryIds.has(activeComic.value.id)
    : false,
)

const previewIndices = computed<number[]>(() => {
  const total = activeComic.value?.files.length ?? 0
  const count = Math.min(visiblePreviewCount.value, total)
  return Array.from({ length: count }, (_, i) => i)
})

const currentFullImageUrl = computed<string | undefined>(() => fullImageUrls.value.get(lightboxIndex.value))

function getTagNamespace(female: number, male: number): string {
  return female !== 0 ? 'female' : male !== 0 ? 'male' : 'tag'
}

function getTagTooltip(namespace: string, raw: string): string {
  const info = translateTag(namespace, raw)
  if (!info.translated && !info.intro) {
    return ''
  }
  return info.intro ? `${info.original} - ${info.intro}` : info.original
}

function revokeAllPreviewUrls() {
  for (const url of previewUrls.value.values()) {
    URL.revokeObjectURL(url)
  }
  for (const url of fullImageUrls.value.values()) {
    URL.revokeObjectURL(url)
  }
  previewUrls.value = new Map()
  fullImageUrls.value = new Map()
  loadingThumbs.value = new Set()
  failedThumbs.value = new Set()
}

function handleScroll() {
  if (!containerRef.value || store.activeEntry.kind !== 'comic') {
    return
  }
  store.updateEntryScrollTop(
    store.activeTabId,
    store.activeTab.historyIndex,
    containerRef.value.scrollTop,
  )
}

function handleBack() {
  if (!store.goBack()) {
    store.replaceCurrentEntry(store.activeTabId, {
      kind: 'search',
      title: t('common.search_tab_title'),
      query: '',
      pageNum: 1,
      searchResult: undefined,
      scrollTop: 0,
    })
  }
}

async function fetchThumbnail(comic: Comic, index: number, generation: number) {
  if (
    generation !== loadGeneration ||
    previewUrls.value.has(index) ||
    loadingThumbs.value.has(index)
  ) {
    return
  }

  const file = comic.files[index]
  if (!file) {
    return
  }

  loadingThumbs.value.add(index)
  failedThumbs.value.delete(index)

  const result = await commands.getPreviewImageData(comic.id, file, true)
  loadingThumbs.value.delete(index)

  if (generation !== loadGeneration) {
    return
  }

  if (result.status === 'error') {
    console.warn(result.error)
    failedThumbs.value.add(index)
    return
  }

  const blob = new Blob([new Uint8Array(result.data)], { type: 'image/webp' })
  previewUrls.value.set(index, URL.createObjectURL(blob))
}

async function loadThumbnailsRange(start: number, end: number) {
  const comic = activeComic.value
  if (!comic) {
    return
  }

  const generation = loadGeneration
  const queue: number[] = []
  for (let i = start; i < Math.min(end, comic.files.length); i++) {
    if (!previewUrls.value.has(i) && !loadingThumbs.value.has(i)) {
      queue.push(i)
    }
  }

  const workers = Array.from({ length: Math.min(MAX_CONCURRENT_THUMBNAILS, queue.length) }, async () => {
    while (queue.length > 0 && generation === loadGeneration) {
      const idx = queue.shift()
      if (idx === undefined) {
        break
      }
      await fetchThumbnail(comic, idx, generation)
    }
  })

  await Promise.all(workers)
}

function loadMorePreviews() {
  const total = activeComic.value?.files.length ?? 0
  const start = visiblePreviewCount.value
  const next = Math.min(start + LOAD_MORE_STEP, total)
  visiblePreviewCount.value = next
  loadThumbnailsRange(start, next)
}

function retryThumbnail(index: number) {
  const comic = activeComic.value
  if (!comic) {
    return
  }
  fetchThumbnail(comic, index, loadGeneration)
}

async function loadFullImage(index: number) {
  const comic = activeComic.value
  if (!comic) {
    return
  }
  const file = comic.files[index]
  if (!file) {
    return
  }

  if (fullImageUrls.value.has(index)) {
    lightboxLoading.value = false
    lightboxError.value = false
    return
  }

  const generation = loadGeneration
  lightboxLoading.value = true
  lightboxError.value = false

  const result = await commands.getPreviewImageData(comic.id, file, false)
  if (generation !== loadGeneration) {
    return
  }

  if (result.status === 'error') {
    console.warn(result.error)
    lightboxLoading.value = false
    lightboxError.value = true
    return
  }

  const blob = new Blob([new Uint8Array(result.data)], { type: 'image/webp' })
  fullImageUrls.value.set(index, URL.createObjectURL(blob))
  if (lightboxIndex.value === index) {
    lightboxLoading.value = false
  }
}

function openLightbox(index: number) {
  lightboxIndex.value = index
  lightboxShowing.value = true
  loadFullImage(index)
}

function goLightboxPage(delta: number) {
  const total = activeComic.value?.files.length ?? 0
  if (total === 0) {
    return
  }
  const next = Math.max(0, Math.min(total - 1, lightboxIndex.value + delta))
  if (next === lightboxIndex.value) {
    return
  }
  lightboxIndex.value = next
  loadFullImage(next)
}

function handleLightboxKeydown(e: KeyboardEvent) {
  if (!lightboxShowing.value) {
    return
  }
  if (e.key === 'ArrowLeft') {
    e.preventDefault()
    goLightboxPage(-1)
  } else if (e.key === 'ArrowRight') {
    e.preventDefault()
    goLightboxPage(1)
  } else if (e.key === 'Escape') {
    lightboxShowing.value = false
  }
}

function initializeComic(comic: Comic | undefined, scrollTop = 0) {
  loadGeneration++
  revokeAllPreviewUrls()
  lightboxShowing.value = false
  lightboxIndex.value = 0
  lightboxLoading.value = false
  lightboxError.value = false
  visiblePreviewCount.value = Math.min(INITIAL_PREVIEW_COUNT, comic?.files.length ?? 0)

  if (comic === undefined) {
    return
  }

  nextTick(() => {
    if (containerRef.value) {
      containerRef.value.scrollTop = scrollTop
    }
  })

  if (store.covers.get(comic.id) === undefined) {
    store.loadCover(comic.id, comic.coverUrl)
  }

  loadThumbnailsRange(0, visiblePreviewCount.value)
  reloadRelatedComics(comic)
}

watch(
  [() => store.activeTabId, () => store.activeTab.historyIndex, () => activeComic.value?.id],
  () => {
    if (store.activeEntry.kind === 'comic') {
      initializeComic(store.activeEntry.comic, store.activeEntry.scrollTop)
    }
  },
)

onMounted(() => {
  window.addEventListener('keydown', handleLightboxKeydown)
  if (store.activeEntry.kind === 'comic') {
    initializeComic(store.activeEntry.comic, store.activeEntry.scrollTop)
  }
})

onBeforeUnmount(() => {
  loadGeneration++
  revokeAllPreviewUrls()
  window.removeEventListener('keydown', handleLightboxKeydown)
})

async function pickComic(id: number, newTab = false) {
  const result = await commands.getComic(id)
  if (result.status === 'error') {
    console.warn(result.error)
    return
  }
  store.openComicInTab(result.data, { newTab, activate: !newTab })
}

async function reloadRelatedComics(comic: Comic) {
  const generation = loadGeneration
  relatedComics.value = []

  const promises = comic.related.map(async (id) => {
    const result = await commands.getComic(id)
    if (generation !== loadGeneration) {
      return
    }
    if (result.status === 'error') {
      console.warn(result.error)
      return
    }
    relatedComics.value.push(result.data)
  })

  await Promise.all(promises)
}

async function revealPath(targetPath: string) {
  const result = await commands.showPathInFileManager(targetPath)
  if (result.status === 'error') {
    console.error(result.error)
  }
}

async function showComicFileInFileManager() {
  const targetPath = activeComic.value?.comicDownloadDir
  if (!targetPath) {
    return
  }
  await revealPath(targetPath)
}

async function searchInEverything() {
  if (!activeComic.value) {
    return
  }
  await store.runEverythingSearch(activeComic.value.title, true)
}
</script>

<template>
  <div v-if="activeComic" class="h-full flex flex-col overflow-hidden">
    <!-- Sticky Top Action Bar -->
    <div
      class="px-4 py-2 flex items-center justify-between gap-2 border-b border-black/8 dark:border-white/8 bg-white dark:bg-[#17181E] shrink-0">
      <div class="flex items-center gap-2 min-w-0">
        <n-button size="small" secondary @click="handleBack">
          <template #icon>
            <n-icon size="15">
              <PhArrowLeft />
            </n-icon>
          </template>
          {{ t('comic_pane.back_to_search') }}
        </n-button>
        <span class="px-2 py-0.5 rounded-full text-xs bg-black/5 dark:bg-white/8 font-mono shrink-0">
          #{{ activeComic.id }}
        </span>
        <span
          class="px-2.5 py-0.5 rounded-full text-xs bg-amber-500/20 text-amber-700 dark:text-amber-300 font-bold shrink-0">
          {{ activeComic.files.length }}P
        </span>
      </div>
      <div class="flex items-center gap-2 shrink-0">
        <n-tooltip trigger="hover">
          <template #trigger>
            <n-button size="small" quaternary @click="searchInEverything">
              <template #icon>
                <n-icon size="15">
                  <PhMagnifyingGlass />
                </n-icon>
              </template>
              Everything
            </n-button>
          </template>
          {{ t('common.search_in_everything') }}
        </n-tooltip>
        <n-button
          v-if="activeComic.isDownloaded && activeComic.comicDownloadDir"
          size="small"
          secondary
          @click="showComicFileInFileManager">
          <template #icon>
            <n-icon size="15">
              <PhFolderOpen />
            </n-icon>
          </template>
          {{ t('common.open_file_location') }}
        </n-button>
        <download-button
          size="small"
          type="primary"
          :comic-id="activeComic.id"
          :comic-downloaded="isInHistory" />
      </div>
    </div>

    <!-- Scrollable Body -->
    <div ref="containerRef" class="flex-1 overflow-auto p-4 flex flex-col gap-3.5 bg-[#F4F5F7] dark:bg-[#111215]" @scroll="handleScroll">
      <!-- Hero Metadata Card -->
      <div
        class="flex gap-4 p-4 rounded-2xl border border-black/[0.07] dark:border-white/[0.07] bg-white dark:bg-[#1C1E24] shadow-[0_1px_3px_rgba(0,0,0,0.03)]">
        <div
          class="w-40 shrink-0 rounded-xl overflow-hidden bg-black/5 dark:bg-white/5 flex items-center justify-center self-start aspect-[3/4]">
          <img v-if="cover !== undefined" class="w-full h-full object-cover" :src="cover" alt="" />
          <n-icon v-else size="36" class="text-gray-4 cursor-pointer">
            <PhArrowClockwise
              class="transition-transform duration-500 hover:rotate-360"
              @click="store.loadCover(activeComic.id, activeComic.coverUrl)" />
          </n-icon>
        </div>

        <div class="flex-1 min-w-0 flex flex-col gap-2">
          <div class="font-bold text-xl leading-snug select-text">{{ activeComic.title }}</div>
          <div class="flex items-center gap-2 flex-wrap text-xs text-gray-5 dark:text-gray-4">
            <span :title="activeComic.date">{{ formattedDate }}</span>
            <n-tooltip :disabled="!getTagTooltip('type', activeComic.type)">
              <template #trigger>
                <n-button
                  size="tiny"
                  secondary
                  @click="search(`type:${activeComic.type.replace(/\s+/g, '_')}`, 1)"
                  @mousedown.middle.prevent
                  @auxclick.middle="search(`type:${activeComic.type.replace(/\s+/g, '_')}`, 1, { newTab: true, activate: false })">
                  {{ translateTag('type', activeComic.type).name }}
                </n-button>
              </template>
              {{ getTagTooltip('type', activeComic.type) }}
            </n-tooltip>
            <n-button
              v-if="activeComic.language !== ''"
              size="tiny"
              secondary
              @click="search(`language:${activeComic.language.replace(/\s+/g, '_')}`, 1)"
              @mousedown.middle.prevent
              @auxclick.middle="
                search(`language:${activeComic.language.replace(/\s+/g, '_')}`, 1, {
                  newTab: true,
                  activate: false,
                })
              ">
              {{ activeComic.languageLocalname }}
            </n-button>
            <span
              v-if="isInHistory && !activeComic.comicDownloadDir"
              class="px-2 py-0.5 rounded bg-sky-500/16 text-sky-700 dark:text-sky-300 font-medium">
              {{ t('common.ever_downloaded') }}
            </span>
          </div>

          <div v-if="activeComic.languages.length > 0" class="flex flex-col gap-1 mt-auto">
            <div class="text-xs font-medium text-gray-5 dark:text-gray-4">{{ t('comic_pane.other_language') }}</div>
            <div class="flex flex-wrap gap-1">
              <n-button
                v-for="(language, index) in activeComic.languages"
                :key="index"
                size="tiny"
                round
                secondary
                @click="pickComic(language.galleryid, false)"
                @mousedown.middle.prevent
                @auxclick.middle="pickComic(language.galleryid, true)">
                {{ language.language_localname }}
              </n-button>
            </div>
          </div>
        </div>
      </div>

      <!-- Structured Metadata Tags -->
      <div class="flex flex-col gap-2.5 text-sm p-4 rounded-2xl border border-black/[0.07] dark:border-white/[0.07] bg-white dark:bg-[#1C1E24]">
        <div v-if="activeComic.artists.length > 0" class="flex items-start gap-2">
          <span class="text-xs text-gray-5 dark:text-gray-4 w-12 shrink-0 pt-0.5">{{ t('common.artist') }}</span>
          <div class="flex flex-wrap gap-1">
            <n-button
              v-for="(artist, index) in activeComic.artists"
              :key="index"
              size="tiny"
              round
              secondary
              @click="search(`artist:${artist.replace(/\s+/g, '_')}`, 1)"
              @mousedown.middle.prevent
              @auxclick.middle="search(`artist:${artist.replace(/\s+/g, '_')}`, 1, { newTab: true, activate: false })">
              {{ artist }}
            </n-button>
          </div>
        </div>

        <div v-if="activeComic.groups.length > 0" class="flex items-start gap-2">
          <span class="text-xs text-gray-5 dark:text-gray-4 w-12 shrink-0 pt-0.5">{{ t('common.group') }}</span>
          <div class="flex flex-wrap gap-1">
            <n-tooltip
              v-for="(group, index) in activeComic.groups"
              :key="index"
              :disabled="!getTagTooltip('group', group)">
              <template #trigger>
                <n-button
                  size="tiny"
                  round
                  secondary
                  @click="search(`group:${group.replace(/\s+/g, '_')}`, 1)"
                  @mousedown.middle.prevent
                  @auxclick.middle="search(`group:${group.replace(/\s+/g, '_')}`, 1, { newTab: true, activate: false })">
                  {{ translateTag('group', group).name }}
                </n-button>
              </template>
              {{ getTagTooltip('group', group) }}
            </n-tooltip>
          </div>
        </div>

        <div v-if="activeComic.parodys.length > 0" class="flex items-start gap-2">
          <span class="text-xs text-gray-5 dark:text-gray-4 w-12 shrink-0 pt-0.5">{{ t('common.series') }}</span>
          <div class="flex flex-wrap gap-1">
            <n-tooltip
              v-for="(series, index) in activeComic.parodys"
              :key="index"
              :disabled="!getTagTooltip('parody', series)">
              <template #trigger>
                <n-button
                  size="tiny"
                  round
                  secondary
                  @click="search(`series:${series.replace(/\s+/g, '_')}`, 1)"
                  @mousedown.middle.prevent
                  @auxclick.middle="search(`series:${series.replace(/\s+/g, '_')}`, 1, { newTab: true, activate: false })">
                  {{ translateTag('parody', series).name }}
                </n-button>
              </template>
              {{ getTagTooltip('parody', series) }}
            </n-tooltip>
          </div>
        </div>

        <div v-if="activeComic.characters.length > 0" class="flex items-start gap-2">
          <span class="text-xs text-gray-5 dark:text-gray-4 w-12 shrink-0 pt-0.5">{{ t('common.character') }}</span>
          <div class="flex flex-wrap gap-1">
            <n-tooltip
              v-for="(character, index) in activeComic.characters"
              :key="index"
              :disabled="!getTagTooltip('character', character)">
              <template #trigger>
                <n-button
                  size="tiny"
                  round
                  secondary
                  @click="search(`character:${character.replace(/\s+/g, '_')}`, 1)"
                  @mousedown.middle.prevent
                  @auxclick.middle="
                    search(`character:${character.replace(/\s+/g, '_')}`, 1, {
                      newTab: true,
                      activate: false,
                    })
                  ">
                  {{ translateTag('character', character).name }}
                </n-button>
              </template>
              {{ getTagTooltip('character', character) }}
            </n-tooltip>
          </div>
        </div>

        <div v-if="activeComic.tags.length > 0" class="flex items-start gap-2">
          <span class="text-xs text-gray-5 dark:text-gray-4 w-12 shrink-0 pt-0.5">{{ t('common.tag') }}</span>
          <div class="flex flex-wrap gap-1">
            <n-tooltip
              v-for="({ tag, female, male }, index) in activeComic.tags"
              :key="index"
              :disabled="!getTagTooltip(getTagNamespace(female, male), tag)">
              <template #trigger>
                <button
                  type="button"
                  class="px-2 py-0.5 rounded-full text-11px font-medium border cursor-pointer transition-colors leading-tight"
                  :class="
                    female !== 0
                      ? 'bg-pink-500/12 text-pink-700 dark:text-pink-300 border-pink-500/20 hover:bg-pink-500/22'
                      : male !== 0
                        ? 'bg-sky-500/12 text-sky-700 dark:text-sky-300 border-sky-500/20 hover:bg-sky-500/22'
                        : 'bg-black/[0.045] dark:bg-white/[0.06] text-gray-7 dark:text-gray-3 border-transparent hover:bg-black/10 dark:hover:bg-white/12'
                  "
                  @click="search(`${getTagNamespace(female, male)}:${tag.replace(/\s+/g, '_')}`, 1)"
                  @mousedown.middle.prevent
                  @auxclick.middle="
                    search(`${getTagNamespace(female, male)}:${tag.replace(/\s+/g, '_')}`, 1, {
                      newTab: true,
                      activate: false,
                    })
                  ">
                  {{ translateTag(getTagNamespace(female, male), tag).name }}
                </button>
              </template>
              {{ getTagTooltip(getTagNamespace(female, male), tag) }}
            </n-tooltip>
          </div>
        </div>
      </div>

      <!-- Page Preview Grid -->
      <div
        v-if="activeComic.files.length > 0"
        class="flex flex-col gap-2.5 p-4 rounded-2xl border border-black/[0.07] dark:border-white/[0.07] bg-white dark:bg-[#1C1E24]">
        <div class="flex items-center justify-between">
          <div class="font-semibold text-sm">{{ t('comic_pane.preview_pages') }}</div>
          <span class="text-xs text-gray-5 dark:text-gray-4">
            {{ visiblePreviewCount }} / {{ activeComic.files.length }}
          </span>
        </div>
        <div class="preview-grid">
          <div
            v-for="idx in previewIndices"
            :key="`${activeComic.id}-${idx}`"
            class="relative aspect-[3/4] rounded-xl border border-black/8 dark:border-white/8 bg-black/5 dark:bg-white/5 overflow-hidden flex items-center justify-center cursor-pointer hover:border-indigo-400 transition-colors"
            @click="failedThumbs.has(idx) ? retryThumbnail(idx) : openLightbox(idx)">
            <img
              v-if="previewUrls.has(idx)"
              :src="previewUrls.get(idx)"
              class="w-full h-full object-cover"
              :alt="`P${idx + 1}`" />
            <div v-else-if="failedThumbs.has(idx)" class="flex flex-col items-center gap-1 text-11px text-gray-5 p-1 text-center">
              <n-icon size="18">
                <PhArrowClockwise />
              </n-icon>
              <span>{{ t('comic_pane.load_failed') }}</span>
            </div>
            <n-spin v-else size="small" />
            <span class="absolute bottom-1 right-1 bg-black/60 text-white text-10px px-1.5 py-0.2 rounded-md">
              {{ idx + 1 }}
            </span>
          </div>
        </div>
        <n-button
          v-if="visiblePreviewCount < activeComic.files.length"
          size="small"
          secondary
          block
          @click="loadMorePreviews">
          {{
            t('comic_pane.load_more_pages', {
              loaded: visiblePreviewCount,
              total: activeComic.files.length,
            })
          }}
        </n-button>
      </div>

      <!-- Related Comics -->
      <div v-if="relatedComics.length > 0" class="flex flex-col gap-2 pb-2">
        <div class="font-semibold text-sm">{{ t('comic_pane.related') }}</div>
        <div class="flex flex-col gap-2">
          <ComicCard v-for="comic in relatedComics" :key="comic.id" :comic="comic" :search="search" />
        </div>
      </div>
    </div>

    <!-- Lightbox Modal -->
    <n-modal v-model:show="lightboxShowing" :auto-focus="false">
      <div class="w-92vw h-92vh bg-black/94 rounded-2xl flex flex-col overflow-hidden text-white border border-white/10">
        <div class="flex items-center justify-between gap-2 px-4 py-2.5 bg-black/60 border-b border-white/12">
          <div class="flex items-center gap-2">
            <n-button size="small" secondary :disabled="lightboxIndex <= 0" @click="goLightboxPage(-1)">
              <template #icon>
                <n-icon size="16">
                  <PhCaretLeft />
                </n-icon>
              </template>
              {{ t('comic_pane.prev_page') }}
            </n-button>
            <span class="text-sm whitespace-nowrap px-1">
              {{
                t('comic_pane.page_indicator', {
                  current: lightboxIndex + 1,
                  total: activeComic.files.length,
                })
              }}
            </span>
            <n-button
              size="small"
              secondary
              :disabled="lightboxIndex >= activeComic.files.length - 1"
              @click="goLightboxPage(1)">
              {{ t('comic_pane.next_page') }}
              <template #icon>
                <n-icon size="16">
                  <PhCaretRight />
                </n-icon>
              </template>
            </n-button>
          </div>
          <div class="flex items-center gap-2">
            <download-button
              size="small"
              type="primary"
              :comic-id="activeComic.id"
              :comic-downloaded="activeComic.isDownloaded === true" />
            <n-button size="small" secondary @click="lightboxShowing = false">
              <template #icon>
                <n-icon size="16">
                  <PhX />
                </n-icon>
              </template>
              {{ t('comic_pane.close_preview') }}
            </n-button>
          </div>
        </div>
        <div class="flex-1 overflow-auto flex items-center justify-center p-3 relative">
          <img
            v-if="currentFullImageUrl"
            :src="currentFullImageUrl"
            class="max-w-full max-h-full object-contain select-none"
            :alt="`P${lightboxIndex + 1}`" />
          <div v-else-if="lightboxError" class="flex flex-col items-center gap-2 text-gray-300">
            <n-button size="small" secondary @click="loadFullImage(lightboxIndex)">
              <template #icon>
                <n-icon size="16">
                  <PhArrowClockwise />
                </n-icon>
              </template>
              {{ t('comic_pane.load_failed') }}
            </n-button>
          </div>
          <n-spin v-else-if="lightboxLoading" size="large" />
        </div>
      </div>
    </n-modal>
  </div>
</template>

<style scoped>
.preview-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(100px, 1fr));
  gap: 0.5rem;
}
</style>
