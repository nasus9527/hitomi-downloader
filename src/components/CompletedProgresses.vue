<script setup lang="ts">
import { computed, ref } from 'vue'
import { commands, DownloadHistoryRecord } from '../bindings.ts'
import { useStore } from '../store.ts'
import { useI18n } from '../utils.ts'
import { PhFolderOpen, PhMagnifyingGlass, PhTrash } from '@phosphor-icons/vue'
import { translateTag } from '../utils/tagTranslation.ts'

const { t } = useI18n()
const store = useStore()

defineProps<{
  search: (
    query: string,
    pageNum: number,
    options?: { skipAutoFilter?: boolean; newTab?: boolean; activate?: boolean },
  ) => Promise<void>
}>()

const filterText = ref<string>('')

const filteredHistory = computed<DownloadHistoryRecord[]>(() => {
  const keyword = filterText.value.trim().toLowerCase()
  if (!keyword) {
    return store.downloadHistory
  }
  return store.downloadHistory.filter(
    (item) =>
      item.title.toLowerCase().includes(keyword) ||
      String(item.id).includes(keyword) ||
      item.artists.some((a) => a.toLowerCase().includes(keyword)),
  )
})

async function openHistoryComic(record: DownloadHistoryRecord, newTab = false) {
  const result = await commands.getComic(record.id)
  if (result.status === 'error') {
    console.warn(result.error)
    return
  }
  store.openComicInTab(result.data, { newTab, activate: !newTab })
}

async function revealHistoryFile(record: DownloadHistoryRecord) {
  const targetPath = record.cbzPath
  if (!targetPath) {
    return
  }
  const result = await commands.showPathInFileManager(targetPath)
  if (result.status === 'error') {
    console.warn(result.error)
  }
}

async function searchInEverything(record: DownloadHistoryRecord) {
  await store.runEverythingSearch(record.title, true)
}
</script>

<template>
  <div class="h-full flex flex-col overflow-hidden">
    <div class="px-2 pt-2 pb-1 shrink-0">
      <n-input
        v-model:value="filterText"
        size="small"
        clearable
        :placeholder="t('common.history_search_placeholder')">
        <template #prefix>
          <n-icon size="14" class="opacity-60">
            <PhMagnifyingGlass />
          </n-icon>
        </template>
      </n-input>
    </div>

    <div v-if="filteredHistory.length === 0" class="flex-1 flex items-center justify-center p-4">
      <n-empty size="small" :description="t('common.history_empty')" />
    </div>

    <div v-else class="flex-1 overflow-auto p-2 flex flex-col gap-2">
      <div
        v-for="record in filteredHistory"
        :key="record.id"
        class="flex flex-col gap-1.5 p-2.5 rounded-xl border border-black/[0.07] dark:border-white/[0.07] bg-white dark:bg-[#1C1E24] hover:border-indigo-400/50 shadow-[0_1px_2px_rgba(0,0,0,0.025)] transition-all">
        <div
          class="text-sm font-semibold line-clamp-2 leading-snug cursor-pointer hover:text-indigo-500 dark:hover:text-indigo-400 transition-colors"
          :title="record.title"
          @click="openHistoryComic(record, false)"
          @mousedown.middle.prevent
          @auxclick.middle="openHistoryComic(record, true)">
          {{ record.title }}
        </div>

        <div class="flex items-center gap-1.5 flex-wrap text-11px text-gray-5 dark:text-gray-4">
          <span class="px-1.5 py-0.5 rounded bg-black/5 dark:bg-white/8 font-mono">{{ record.id }}</span>
          <span
            class="px-1.5 py-0.5 rounded bg-amber-500/18 text-amber-700 dark:text-amber-300 font-bold">
            {{ record.pageCount }}P
          </span>
          <span v-if="record.type" class="px-1.5 py-0.5 rounded bg-black/5 dark:bg-white/8">
            {{ translateTag('type', record.type).name }}
          </span>
          <span v-if="record.languageLocalname" class="px-1.5 py-0.5 rounded bg-black/5 dark:bg-white/8">
            {{ record.languageLocalname }}
          </span>
          <span class="ml-auto text-10px opacity-80">{{ record.downloadedAt }}</span>
        </div>

        <div class="flex items-center gap-1 pt-0.5">
          <n-button
            v-if="record.cbzPath"
            size="tiny"
            secondary
            @click="revealHistoryFile(record)">
            <template #icon>
              <n-icon size="13">
                <PhFolderOpen />
              </n-icon>
            </template>
            {{ t('common.open_file_location') }}
          </n-button>
          <n-tooltip trigger="hover">
            <template #trigger>
              <n-button size="tiny" quaternary @click="searchInEverything(record)">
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
          <n-tooltip trigger="hover">
            <template #trigger>
              <n-button
                size="tiny"
                quaternary
                class="ml-auto"
                @click="store.removeHistoryRecord(record.id)">
                <template #icon>
                  <n-icon size="13">
                    <PhTrash />
                  </n-icon>
                </template>
              </n-button>
            </template>
            {{ t('common.remove_history') }}
          </n-tooltip>
        </div>
      </div>
    </div>
  </div>
</template>
