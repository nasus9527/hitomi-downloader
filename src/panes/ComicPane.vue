<script setup lang="ts">
import { useStore } from '../store.ts'
import { Comic, commands } from '../bindings.ts'
import { computed, watch, ref, nextTick, onMounted, onBeforeUnmount } from 'vue'
import { useI18n } from '../utils.ts'
import DownloadButton from '../components/DownloadButton.vue'
import { PhArrowClockwise, PhArrowLeft, PhCaretLeft, PhCaretRight, PhX } from '@phosphor-icons/vue'
import ComicCard from '../components/ComicCard.vue'
import { translateTag } from '../utils/tagTranslation.ts'

const INITIAL_PREVIEW_COUNT = 8
const LOAD_MORE_STEP = 8
const MAX_CONCURRENT_THUMBNAILS = 3

const { t } = useI18n()

defineProps<{
  search: (query: string, pageNum: number) => Promise<void>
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

const cover = computed<string | undefined>(() =>
  store.pickedComic ? store.covers.get(store.pickedComic.id) : undefined,
)

const previewIndices = computed<number[]>(() => {
  const total = store.pickedComic?.files.length ?? 0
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
    console.error(result.error)
    failedThumbs.value.add(index)
    return
  }

  const blob = new Blob([new Uint8Array(result.data)], { type: 'image/webp' })
  previewUrls.value.set(index, URL.createObjectURL(blob))
}

async function loadThumbnailsRange(start: number, end: number) {
  const comic = store.pickedComic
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
  const total = store.pickedComic?.files.length ?? 0
  const start = visiblePreviewCount.value
  const next = Math.min(start + LOAD_MORE_STEP, total)
  visiblePreviewCount.value = next
  loadThumbnailsRange(start, next)
}

function retryThumbnail(index: number) {
  const comic = store.pickedComic
  if (!comic) {
    return
  }
  fetchThumbnail(comic, index, loadGeneration)
}

async function loadFullImage(index: number) {
  const comic = store.pickedComic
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
    console.error(result.error)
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
  const total = store.pickedComic?.files.length ?? 0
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

function initializeComic(comic: Comic | undefined) {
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

  if (containerRef.value !== undefined) {
    nextTick(() => containerRef.value?.scrollTo({ top: 0, behavior: 'instant' }))
  }

  if (store.covers.get(comic.id) === undefined) {
    store.loadCover(comic.id, comic.coverUrl)
  }

  loadThumbnailsRange(0, visiblePreviewCount.value)
  reloadRelatedComics()
}

watch(
  () => store.pickedComic,
  (comic) => {
    initializeComic(comic)
  },
)

onMounted(() => {
  window.addEventListener('keydown', handleLightboxKeydown)
  if (store.pickedComic !== undefined) {
    initializeComic(store.pickedComic)
  }
})

onBeforeUnmount(() => {
  loadGeneration++
  revokeAllPreviewUrls()
  window.removeEventListener('keydown', handleLightboxKeydown)
})

async function pickComic(id: number) {
  const result = await commands.getComic(id)
  if (result.status === 'error') {
    console.error(result.error)
    return
  }
  store.pickedComic = result.data
}

async function reloadRelatedComics() {
  if (store.pickedComic === undefined) {
    return
  }

  const generation = loadGeneration
  relatedComics.value = []

  const promises = store.pickedComic.related.map(async (id) => {
    const result = await commands.getComic(id)
    if (generation !== loadGeneration) {
      return
    }
    if (result.status === 'error') {
      console.error(result.error)
      return
    }
    relatedComics.value.push(result.data)
  })

  await Promise.all(promises)
}

async function showComicDownloadDirInFileManager() {
  if (store.pickedComic === undefined || store.config === undefined) {
    return
  }

  const comicDownloadDir = store.pickedComic.comicDownloadDir
  if (comicDownloadDir === undefined || comicDownloadDir === null) {
    console.error('Comic download directory is undefined or null')
    return
  }

  const result = await commands.showPathInFileManager(comicDownloadDir)
  if (result.status === 'error') {
    console.error(result.error)
  }
}
</script>

<template>
  <n-empty
    class="p-2"
    v-if="store.pickedComic === undefined"
    :description="t('comic_pane.empty_description')"></n-empty>
  <div ref="containerRef" v-else class="flex flex-col h-full overflow-auto box-border p-2 gap-2">
    <div class="flex items-center justify-between gap-2 pb-1 border-b border-gray-2 dark:border-gray-7">
      <n-button size="small" secondary @click="store.currentTabName = 'search'">
        <template #icon>
          <n-icon size="16">
            <PhArrowLeft />
          </n-icon>
        </template>
        {{ t('comic_pane.back_to_search') }}
      </n-button>
      <download-button
        size="small"
        type="primary"
        :comic-id="store.pickedComic.id"
        :comic-downloaded="store.pickedComic.isDownloaded === true" />
    </div>

    <span class="font-bold text-xl">{{ store.pickedComic.title }}</span>
    <div class="flex w-full">
      <img v-if="cover !== undefined" class="w-40 object-cover mr-2" :src="cover" alt="" />
      <n-icon v-else size="50" class="w-40 h-full flex items-center justify-center flex-shrink-0">
        <PhArrowClockwise
          class="cursor-pointer transition-transform duration-500 hover:rotate-360"
          @click="store.loadCover(store.pickedComic.id, store.pickedComic.coverUrl)" />
      </n-icon>
      <div class="flex flex-col w-full gap-1">
        <div>
          <!-- TODO: format the date with i18n -->
          {{ store.pickedComic.date }}
        </div>
        <div class="flex">
          <div>ID: {{ store.pickedComic.id }}</div>
          <div class="ml-auto">{{ store.pickedComic.files.length }}P</div>
        </div>
        <div class="flex flex-col mt-auto mb-2">
          <div class="font-bold">{{ t('comic_pane.other_language') }}</div>
          <div class="flex flex-wrap gap-1">
            <n-button
              v-for="(language, index) in store.pickedComic.languages"
              :key="index"
              size="tiny"
              round
              class="hover:scale-110 transition-transform duration-100"
              @click="pickComic(language.galleryid)">
              {{ language.language_localname }}
            </n-button>
          </div>
        </div>
        <div class="flex flex-col gap-row-2">
          <n-button v-if="store.pickedComic.isDownloaded" size="small" @click="showComicDownloadDirInFileManager">
            {{ t('common.open_directory') }}
          </n-button>
          <download-button
            class="mt-auto"
            size="small"
            type="primary"
            :comic-id="store.pickedComic.id"
            :comic-downloaded="store.pickedComic.isDownloaded === true" />
        </div>
      </div>
    </div>

    <div class="flex flex-col gap-2 mt-1 pb-2">
      <div>
        <div class="font-bold">{{ t('common.artist') }}</div>
        <div class="flex flex-wrap gap-1">
          <n-button
            v-for="(artist, index) in store.pickedComic.artists"
            :key="index"
            size="tiny"
            round
            class="hover:scale-110 transition-transform duration-100"
            @click="search(`artist:${artist.replace(/\s+/g, '_')}`, 1)">
            {{ artist }}
          </n-button>
        </div>
      </div>
      <div>
        <div class="font-bold">{{ t('common.group') }}</div>
        <div class="flex flex-wrap gap-1">
          <n-tooltip v-for="(group, index) in store.pickedComic.groups" :key="index" :disabled="!getTagTooltip('group', group)">
            <template #trigger>
              <n-button
                size="tiny"
                round
                class="hover:scale-110 transition-transform duration-100"
                @click="search(`group:${group.replace(/\s+/g, '_')}`, 1)">
                {{ translateTag('group', group).name }}
              </n-button>
            </template>
            {{ getTagTooltip('group', group) }}
          </n-tooltip>
        </div>
      </div>
      <div>
        <div class="font-bold">{{ t('common.type') }}</div>
        <n-tooltip :disabled="!getTagTooltip('type', store.pickedComic.type)">
          <template #trigger>
            <n-button
              size="tiny"
              round
              class="hover:scale-110 transition-transform duration-100"
              @click="search(`type:${store.pickedComic.type.replace(/\s+/g, '_')}`, 1)">
              {{ translateTag('type', store.pickedComic.type).name }}
            </n-button>
          </template>
          {{ getTagTooltip('type', store.pickedComic.type) }}
        </n-tooltip>
      </div>
      <div>
        <div class="font-bold">{{ t('common.language') }}</div>
        <n-button
          v-if="store.pickedComic.language !== ''"
          size="tiny"
          round
          class="hover:scale-110 transition-transform duration-100"
          @click="search(`language:${store.pickedComic.language.replace(/\s+/g, '_')}`, 1)">
          {{ store.pickedComic.languageLocalname }}
        </n-button>
      </div>
      <div>
        <div class="font-bold">{{ t('common.series') }}</div>
        <div class="flex flex-wrap gap-1">
          <n-tooltip
            v-for="(series, index) in store.pickedComic.parodys"
            :key="index"
            :disabled="!getTagTooltip('parody', series)">
            <template #trigger>
              <n-button
                round
                class="hover:scale-110 transition-transform duration-100"
                size="tiny"
                @click="search(`series:${series.replace(/\s+/g, '_')}`, 1)">
                {{ translateTag('parody', series).name }}
              </n-button>
            </template>
            {{ getTagTooltip('parody', series) }}
          </n-tooltip>
        </div>
      </div>
      <div>
        <div class="font-bold">{{ t('common.character') }}</div>
        <div class="flex flex-wrap gap-1">
          <n-tooltip
            v-for="(character, index) in store.pickedComic.characters"
            :key="index"
            :disabled="!getTagTooltip('character', character)">
            <template #trigger>
              <n-button
                round
                class="hover:scale-110 transition-transform duration-100"
                size="tiny"
                @click="search(`character:${character.replace(/\s+/g, '_')}`, 1)">
                {{ translateTag('character', character).name }}
              </n-button>
            </template>
            {{ getTagTooltip('character', character) }}
          </n-tooltip>
        </div>
      </div>
      <div>
        <div class="font-bold">{{ t('common.tag') }}</div>
        <div class="flex flex-wrap gap-1">
          <n-tooltip
            v-for="({ tag, female, male }, index) in store.pickedComic.tags"
            :key="index"
            :disabled="!getTagTooltip(getTagNamespace(female, male), tag)">
            <template #trigger>
              <n-button
                round
                class="hover:scale-110 transition-transform duration-100"
                :color="female !== 0 ? '#F472B6' : male !== 0 ? '#60A5FA' : undefined"
                size="tiny"
                @click="search(`${getTagNamespace(female, male)}:${tag.replace(/\s+/g, '_')}`, 1)">
                {{ translateTag(getTagNamespace(female, male), tag).name }}
              </n-button>
            </template>
            {{ getTagTooltip(getTagNamespace(female, male), tag) }}
          </n-tooltip>
        </div>
      </div>

      <div v-if="store.pickedComic.files.length > 0" class="flex flex-col gap-2 mt-1">
        <div class="flex items-center justify-between">
          <div class="font-bold">{{ t('comic_pane.preview_pages') }}</div>
          <span class="text-xs text-gray-5">{{ visiblePreviewCount }} / {{ store.pickedComic.files.length }}</span>
        </div>
        <div class="preview-grid">
          <div
            v-for="idx in previewIndices"
            :key="`${store.pickedComic.id}-${idx}`"
            class="relative aspect-[3/4] rounded border border-gray-2 dark:border-gray-7 bg-gray-1 dark:bg-white/5 overflow-hidden flex items-center justify-center cursor-pointer hover:border-blue-4 transition-colors"
            @click="failedThumbs.has(idx) ? retryThumbnail(idx) : openLightbox(idx)">
            <img
              v-if="previewUrls.has(idx)"
              :src="previewUrls.get(idx)"
              class="w-full h-full object-cover"
              :alt="`P${idx + 1}`" />
            <div v-else-if="failedThumbs.has(idx)" class="flex flex-col items-center gap-1 text-xs text-gray-5 p-1 text-center">
              <n-icon size="20">
                <PhArrowClockwise />
              </n-icon>
              <span>{{ t('comic_pane.load_failed') }}</span>
            </div>
            <n-spin v-else size="small" />
            <span class="absolute bottom-1 right-1 bg-black/60 text-white text-10px px-1 rounded">
              {{ idx + 1 }}
            </span>
          </div>
        </div>
        <n-button
          v-if="visiblePreviewCount < store.pickedComic.files.length"
          size="small"
          secondary
          block
          @click="loadMorePreviews">
          {{
            t('comic_pane.load_more_pages', {
              loaded: visiblePreviewCount,
              total: store.pickedComic.files.length,
            })
          }}
        </n-button>
      </div>

      <div>
        <div class="font-bold">{{ t('comic_pane.related') }}</div>
        <div class="flex flex-wrap gap-1">
          <ComicCard v-for="comic in relatedComics" :key="comic.id" :comic="comic" :search="search" />
        </div>
      </div>
    </div>

    <n-modal v-model:show="lightboxShowing" :auto-focus="false">
      <div class="w-92vw h-92vh bg-black/92 rounded-lg flex flex-col overflow-hidden text-white">
        <div class="flex items-center justify-between gap-2 px-3 py-2 bg-black/60 border-b border-white/15">
          <div class="flex items-center gap-2">
            <n-button size="small" secondary :disabled="lightboxIndex <= 0" @click="goLightboxPage(-1)">
              <template #icon>
                <n-icon size="16">
                  <PhCaretLeft />
                </n-icon>
              </template>
              {{ t('comic_pane.prev_page') }}
            </n-button>
            <span class="text-sm whitespace-nowrap">
              {{
                t('comic_pane.page_indicator', {
                  current: lightboxIndex + 1,
                  total: store.pickedComic.files.length,
                })
              }}
            </span>
            <n-button
              size="small"
              secondary
              :disabled="lightboxIndex >= store.pickedComic.files.length - 1"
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
              :comic-id="store.pickedComic.id"
              :comic-downloaded="store.pickedComic.isDownloaded === true" />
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
        <div class="flex-1 overflow-auto flex items-center justify-center p-2 relative">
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
  grid-template-columns: repeat(auto-fill, minmax(96px, 1fr));
  gap: 0.5rem;
}
</style>
