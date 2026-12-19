<script setup lang="ts">
import { computed, onMounted } from 'vue'
import { Comic, commands } from '../bindings.ts'
import { useStore } from '../store.ts'
import { useI18n } from '../utils.ts'
import { PhArrowClockwise, PhFolderOpen } from '@phosphor-icons/vue'
import { translateTag } from '../utils/tagTranslation.ts'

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
    class="group flex gap-3 p-2.5 rounded-xl border border-black/8 dark:border-white/8 bg-white dark:bg-white/[0.03] hover:border-indigo-400/50 hover:shadow-sm transition-all">
    <div
      class="w-16 h-22 shrink-0 rounded-lg overflow-hidden bg-black/5 dark:bg-white/5 flex items-center justify-center cursor-pointer"
      @click="openComic(false)"
      @mousedown.middle.prevent
      @auxclick.middle="openComic(true)">
      <img v-if="cover !== undefined" class="w-full h-full object-cover" :src="cover" alt="" />
      <n-icon v-else size="22" class="text-gray-4 cursor-pointer">
        <PhArrowClockwise @click.stop="store.loadCover(props.comic.id, props.comic.coverUrl)" />
      </n-icon>
    </div>

    <div class="flex-1 min-w-0 flex flex-col gap-1">
      <div
        class="text-sm font-semibold line-clamp-2 leading-snug cursor-pointer hover:text-indigo-500 dark:hover:text-indigo-400 transition-colors"
        :title="comic.title"
        @click="openComic(false)"
        @mousedown.middle.prevent
        @auxclick.middle="openComic(true)">
        {{ comic.title }}
      </div>

      <div class="flex items-center gap-1.5 flex-wrap text-xs text-gray-5 dark:text-gray-4">
        <span class="px-1.5 py-0.5 rounded bg-black/5 dark:bg-white/8 font-mono">{{ comic.id }}</span>
        <span class="px-1.5 py-0.5 rounded bg-black/5 dark:bg-white/8">{{ comic.files.length }}P</span>
        <span
          v-if="comic.type"
          class="px-1.5 py-0.5 rounded bg-black/5 dark:bg-white/8 cursor-pointer hover:text-indigo-500"
          @click="search(`type:${comic.type.replace(/\s+/g, '_')}`, 1)"
          @mousedown.middle.prevent
          @auxclick.middle="search(`type:${comic.type.replace(/\s+/g, '_')}`, 1, { newTab: true, activate: false })">
          {{ translateTag('type', comic.type).name }}
        </span>
        <span class="ml-auto px-1.5 py-0.5 rounded bg-emerald-500/12 text-emerald-600 dark:text-emerald-400 font-medium">
          CBZ
        </span>
      </div>

      <div class="flex items-center justify-between mt-auto pt-0.5">
        <span class="text-11px text-gray-4 truncate">{ {{ comic.id }} }</span>
        <n-button
          v-if="comic.comicDownloadDir"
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
      </div>
    </div>
  </div>
</template>
