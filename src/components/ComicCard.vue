<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { Comic, commands } from '../bindings.ts'
import { useStore } from '../store.ts'
import { useI18n } from '../utils.ts'
import DownloadButton from './DownloadButton.vue'
import { PhArrowClockwise, PhFolderOpen, PhMagnifyingGlass } from '@phosphor-icons/vue'
import { translateTag } from '../utils/tagTranslation.ts'
import { formatHitomiDate } from '../utils/formatDate.ts'

const MAX_COLLAPSED_TAGS = 10

const { t } = useI18n()

const props = defineProps<{
  comic: Comic
  search: (
    query: string,
    pageNum: number,
    options?: { skipAutoFilter?: boolean; newTab?: boolean; activate?: boolean },
  ) => Promise<void>
}>()

const store = useStore()

const cover = computed<string | undefined>(() => store.covers.get(props.comic.id))
const tagsExpanded = ref<boolean>(false)

const visibleTags = computed(() => {
  if (tagsExpanded.value || props.comic.tags.length <= MAX_COLLAPSED_TAGS) {
    return props.comic.tags
  }
  return props.comic.tags.slice(0, MAX_COLLAPSED_TAGS)
})

const hiddenTagCount = computed(() => Math.max(0, props.comic.tags.length - MAX_COLLAPSED_TAGS))

const formattedDate = computed(() => formatHitomiDate(props.comic.date))

const isInHistory = computed(
  () => props.comic.isDownloaded === true || store.downloadedHistoryIds.has(props.comic.id),
)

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

onMounted(() => {
  if (cover.value === undefined) {
    store.loadCover(props.comic.id, props.comic.coverUrl)
  }
})

function openComic(newTab = false, checkSelection = false) {
  if (checkSelection && window.getSelection()?.toString().trim()) {
    return
  }
  store.openComicInTab(props.comic, { newTab, activate: !newTab })
}

async function revealPath(targetPath: string) {
  const result = await commands.showPathInFileManager(targetPath)
  if (result.status === 'error') {
    console.error(result.error)
  }
}

async function showComicFileInFileManager() {
  const targetPath = props.comic.comicDownloadDir
  if (!targetPath) {
    return
  }
  await revealPath(targetPath)
}

async function searchInEverything() {
  await store.runEverythingSearch(props.comic.title, true)
}
</script>

<template>
  <div
    class="group flex gap-3.5 p-3 rounded-2xl border border-black/[0.07] dark:border-white/[0.07] bg-white dark:bg-[#1C1E24] hover:border-indigo-400/50 dark:hover:border-indigo-400/45 shadow-[0_1px_3px_rgba(0,0,0,0.03)] hover:shadow-[0_4px_14px_rgba(0,0,0,0.07)] dark:shadow-[0_1px_3px_rgba(0,0,0,0.2)] transition-all">
    <!-- Cover Thumbnail with Prominent Page Count Badge -->
    <div
      class="relative w-27 shrink-0 rounded-xl overflow-hidden bg-black/[0.04] dark:bg-white/[0.04] border border-black/[0.06] dark:border-white/[0.06] flex items-center justify-center cursor-pointer self-start aspect-[3/4]"
      @click="openComic(false)"
      @mousedown.middle.prevent
      @auxclick.middle="openComic(true)">
      <img
        v-if="cover !== undefined"
        class="w-full h-full object-cover transition-transform duration-300 group-hover:scale-105"
        :src="cover"
        alt="" />
      <n-icon v-else size="28" class="text-gray-4 cursor-pointer">
        <PhArrowClockwise
          class="transition-transform duration-500 hover:rotate-360"
          @click.stop="store.loadCover(props.comic.id, props.comic.coverUrl)" />
      </n-icon>
      <span
        v-if="isInHistory"
        class="absolute top-1.5 left-1.5 px-1.5 py-0.5 rounded-md text-10px font-semibold leading-none shadow-sm backdrop-blur-sm"
        :class="
          comic.comicDownloadDir
            ? 'bg-emerald-500/90 text-white'
            : 'bg-sky-500/90 text-white'
        ">
        {{ comic.comicDownloadDir ? 'CBZ' : t('common.ever_downloaded') }}
      </span>
      <span
        class="absolute bottom-1.5 right-1.5 px-1.5 py-0.5 rounded-md bg-amber-400 text-neutral-950 font-bold text-11px leading-none shadow-sm">
        {{ comic.files.length }}P
      </span>
    </div>

    <!-- Content -->
    <div class="flex-1 min-w-0 flex flex-col gap-1.5">
      <div
        class="font-semibold text-base leading-snug line-clamp-2 cursor-pointer select-text hover:text-indigo-500 dark:hover:text-indigo-400 transition-colors"
        :title="comic.title"
        v-html="comic.title"
        @click="openComic(false, true)"
        @mousedown.middle.prevent
        @auxclick.middle="openComic(true)" />

      <!-- Compact Meta Row -->
      <div class="flex items-center gap-1.5 flex-wrap text-11px text-gray-5 dark:text-gray-4">
        <span class="px-1.5 py-0.5 rounded bg-black/5 dark:bg-white/8 font-mono">{{ comic.id }}</span>
        <span
          class="px-2 py-0.5 rounded-md bg-amber-500/18 text-amber-700 dark:text-amber-300 font-bold text-xs leading-tight">
          {{ comic.files.length }}P
        </span>
        <n-tooltip :disabled="!getTagTooltip('type', comic.type)">
          <template #trigger>
            <button
              type="button"
              class="px-1.5 py-0.5 rounded bg-black/5 dark:bg-white/8 border-0 text-inherit cursor-pointer hover:bg-indigo-500/15 hover:text-indigo-600 dark:hover:text-indigo-300 transition-colors"
              @click="search(`type:${comic.type.replace(/\s+/g, '_')}`, 1)"
              @mousedown.middle.prevent
              @auxclick.middle="search(`type:${comic.type.replace(/\s+/g, '_')}`, 1, { newTab: true, activate: false })">
              {{ translateTag('type', comic.type).name }}
            </button>
          </template>
          {{ getTagTooltip('type', comic.type) }}
        </n-tooltip>
        <button
          v-if="comic.language !== ''"
          type="button"
          class="px-1.5 py-0.5 rounded bg-black/5 dark:bg-white/8 border-0 text-inherit cursor-pointer hover:bg-indigo-500/15 hover:text-indigo-600 dark:hover:text-indigo-300 transition-colors"
          @click="search(`language:${comic.language.replace(/\s+/g, '_')}`, 1)"
          @mousedown.middle.prevent
          @auxclick.middle="search(`language:${comic.language.replace(/\s+/g, '_')}`, 1, { newTab: true, activate: false })">
          {{ comic.languageLocalname }}
        </button>

        <span
          v-if="isInHistory && !comic.comicDownloadDir"
          class="px-1.5 py-0.5 rounded bg-sky-500/16 text-sky-700 dark:text-sky-300 font-medium">
          {{ t('common.ever_downloaded') }}
        </span>

        <span class="ml-auto" :title="comic.date">{{ formattedDate }}</span>
      </div>

      <!-- Artists -->
      <div v-if="comic.artists.length > 0" class="flex items-center gap-1 flex-wrap text-xs">
        <span class="text-gray-4 text-11px mr-0.5">{{ t('common.artist') }}</span>
        <n-button
          v-for="(artist, index) in comic.artists"
          :key="index"
          size="tiny"
          secondary
          @click="search(`artist:${artist.replace(/\s+/g, '_')}`, 1)"
          @mousedown.middle.prevent
          @auxclick.middle="search(`artist:${artist.replace(/\s+/g, '_')}`, 1, { newTab: true, activate: false })">
          {{ artist }}
        </n-button>
      </div>

      <!-- Series -->
      <div v-if="comic.parodys.length > 0" class="flex items-center gap-1 flex-wrap text-xs">
        <span class="text-gray-4 text-11px mr-0.5">{{ t('common.series') }}</span>
        <n-tooltip v-for="(series, index) in comic.parodys" :key="index" :disabled="!getTagTooltip('parody', series)">
          <template #trigger>
            <n-button
              size="tiny"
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

      <!-- Tags -->
      <div v-if="comic.tags.length > 0" class="flex items-center gap-1 flex-wrap">
        <n-tooltip
          v-for="({ tag, female, male }, index) in visibleTags"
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
        <n-button
          v-if="hiddenTagCount > 0"
          size="tiny"
          text
          type="primary"
          @click="tagsExpanded = !tagsExpanded">
          {{
            tagsExpanded
              ? t('search_pane.collapse_tags')
              : t('search_pane.expand_tags', { count: hiddenTagCount })
          }}
        </n-button>
      </div>

      <!-- Action Footer -->
      <div class="flex items-center gap-1.5 mt-auto pt-1.5 border-t border-black/[0.05] dark:border-white/[0.05]">
        <n-button
          v-if="comic.isDownloaded === true && comic.comicDownloadDir"
          size="tiny"
          secondary
          @click="showComicFileInFileManager">
          <template #icon>
            <n-icon size="13">
              <PhFolderOpen />
            </n-icon>
          </template>
          {{ t('common.open_file_location') }}
        </n-button>
        <n-tooltip trigger="hover">
          <template #trigger>
            <n-button size="tiny" quaternary @click="searchInEverything">
              <template #icon>
                <n-icon size="13">
                  <PhMagnifyingGlass />
                </n-icon>
              </template>
              Everything
            </n-button>
          </template>
          {{ t('common.search_in_everything') }}
        </n-tooltip>
        <download-button
          type="primary"
          class="ml-auto"
          size="tiny"
          :comic-id="comic.id"
          :comic-downloaded="isInHistory" />
      </div>
    </div>
  </div>
</template>
