<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { Comic, commands } from '../bindings.ts'
import { useStore } from '../store.ts'
import { useI18n } from '../utils.ts'
import DownloadButton from './DownloadButton.vue'
import { PhArrowClockwise, PhFolderOpen } from '@phosphor-icons/vue'
import { translateTag } from '../utils/tagTranslation.ts'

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
  if (cover.value !== undefined) {
    return
  }

  store.loadCover(props.comic.id, props.comic.coverUrl)
})

function openComic(newTab = false) {
  store.openComicInTab(props.comic, { newTab, activate: !newTab })
}

async function showComicFileInFileManager() {
  const targetPath = props.comic.comicDownloadDir
  if (!targetPath) {
    return
  }

  const result = await commands.showPathInFileManager(targetPath)
  if (result.status === 'error') {
    console.error(result.error)
  }
}
</script>

<template>
  <div
    class="group flex gap-3 p-3 rounded-xl border border-black/8 dark:border-white/8 bg-white dark:bg-white/[0.03] hover:border-indigo-400/50 dark:hover:border-indigo-400/40 hover:shadow-sm transition-all">
    <!-- Cover Thumbnail -->
    <div
      class="w-26 shrink-0 rounded-lg overflow-hidden bg-black/5 dark:bg-white/5 flex items-center justify-center cursor-pointer self-start aspect-[3/4]"
      @click="openComic(false)"
      @mousedown.middle.prevent
      @auxclick.middle="openComic(true)">
      <img
        v-if="cover !== undefined"
        class="w-full h-full object-cover transition-transform duration-200 group-hover:scale-104"
        :src="cover"
        alt="" />
      <n-icon v-else size="28" class="text-gray-4 cursor-pointer">
        <PhArrowClockwise
          class="transition-transform duration-500 hover:rotate-360"
          @click.stop="store.loadCover(props.comic.id, props.comic.coverUrl)" />
      </n-icon>
    </div>

    <!-- Content -->
    <div class="flex-1 min-w-0 flex flex-col gap-1.5">
      <div
        class="font-semibold text-base leading-snug line-clamp-2 cursor-pointer hover:text-indigo-500 dark:hover:text-indigo-400 transition-colors"
        :title="comic.title"
        v-html="comic.title"
        @click="openComic(false)"
        @mousedown.middle.prevent
        @auxclick.middle="openComic(true)" />

      <!-- Compact Meta Row -->
      <div class="flex items-center gap-1.5 flex-wrap text-11px text-gray-5 dark:text-gray-4">
        <span class="px-1.5 py-0.5 rounded bg-black/5 dark:bg-white/8 font-mono">{{ comic.id }}</span>
        <span class="px-1.5 py-0.5 rounded bg-black/5 dark:bg-white/8 font-medium">{{ comic.files.length }}P</span>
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
        <span class="ml-auto">{{ comic.date }}</span>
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
            <n-button
              size="tiny"
              round
              :color="female !== 0 ? '#E879A9' : male !== 0 ? '#5AA2F0' : undefined"
              :secondary="female === 0 && male === 0"
              @click="search(`${getTagNamespace(female, male)}:${tag.replace(/\s+/g, '_')}`, 1)"
              @mousedown.middle.prevent
              @auxclick.middle="
                search(`${getTagNamespace(female, male)}:${tag.replace(/\s+/g, '_')}`, 1, {
                  newTab: true,
                  activate: false,
                })
              ">
              {{ translateTag(getTagNamespace(female, male), tag).name }}
            </n-button>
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
      <div class="flex items-center gap-2 mt-auto pt-1">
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
        <download-button
          type="primary"
          class="ml-auto"
          size="tiny"
          :comic-id="comic.id"
          :comic-downloaded="comic.isDownloaded === true" />
      </div>
    </div>
  </div>
</template>
