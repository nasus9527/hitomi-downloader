<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useNotification } from 'naive-ui'
import { events, commands } from '../bindings.ts'
import { open } from '@tauri-apps/plugin-dialog'
import UncompletedProgresses from '../components/UncompletedProgresses.vue'
import CompletedProgresses from '../components/CompletedProgresses.vue'
import EverythingPanel from '../components/EverythingPanel.vue'
import { useStore } from '../store.ts'
import { useI18n } from '../utils.ts'
import { PhFolderOpen, PhGearSix, PhGauge } from '@phosphor-icons/vue'
import SettingsDialog from '../components/SettingsDialog.vue'
import { ProgressData } from '../types.ts'

const { t } = useI18n()

const store = useStore()
const notification = useNotification()

defineProps<{
  search: (
    query: string,
    pageNum: number,
    options?: { skipAutoFilter?: boolean; newTab?: boolean; activate?: boolean },
  ) => Promise<void>
}>()

const downloadSpeed = ref<string>('0.00 MB/s')
const settingsDialogShowing = ref<boolean>(false)

const uncompletedCount = computed<number>(
  () => Array.from(store.progresses.values()).filter((p) => p.state !== 'Completed').length,
)

const historyCount = computed<number>(() => store.downloadHistory.length)

function formatIndicator(
  state: string,
  downloadedImgCount: number,
  totalImgCount: number,
): string {
  let indicator = ''
  if (state === 'Pending') {
    indicator = t('downloading_pane.pending')
  } else if (state === 'Downloading') {
    indicator = t('downloading_pane.downloading')
  } else if (state === 'Paused') {
    indicator = t('downloading_pane.paused')
  } else if (state === 'Cancelled') {
    indicator = t('downloading_pane.cancelled')
  } else if (state === 'Completed') {
    indicator = t('downloading_pane.completed')
  } else if (state === 'Failed') {
    indicator = t('downloading_pane.failed')
  }
  if (totalImgCount !== 0) {
    indicator += ` ${downloadedImgCount}/${totalImgCount}`
  }
  return indicator
}

onMounted(async () => {
  await events.downloadSpeedEvent.listen(async ({ payload: { speed } }) => {
    downloadSpeed.value = speed
  })

  await events.downloadTaskEvent.listen(async ({ payload: { event, data } }) => {
    if (event === 'Create') {
      const { comic } = data

      store.progresses.set(comic.id, {
        ...data,
        percentage:
          data.totalImgCount > 0 ? (data.downloadedImgCount / data.totalImgCount) * 100 : 0,
        indicator: formatIndicator(data.state, data.downloadedImgCount, data.totalImgCount),
      })
    } else if (event === 'Update') {
      const { comicId, state, downloadedImgCount, totalImgCount } = data

      const progressData = store.progresses.get(comicId)
      if (progressData === undefined) {
        return
      }

      const prevState = progressData.state
      progressData.state = state
      progressData.downloadedImgCount = downloadedImgCount
      progressData.totalImgCount = totalImgCount

      if (state === 'Completed') {
        progressData.comic.isDownloaded = true
        await syncCompletedComic(progressData)
        await store.loadDownloadHistory()
      } else if (state === 'Failed' && prevState !== 'Failed') {
        notification.error({
          title: () => t('downloading_pane.failed'),
          description: () => progressData.comic.title,
          duration: 4000,
        })
      }

      progressData.percentage = totalImgCount > 0 ? (downloadedImgCount / totalImgCount) * 100 : 0
      progressData.indicator = formatIndicator(state, downloadedImgCount, totalImgCount)
    }
  })

  // Restore any interrupted/paused/failed tasks persisted before the last exit
  const restoredTasks = await commands.getUncompletedDownloadTasks()
  for (const task of restoredTasks) {
    if (!store.progresses.has(task.comic.id)) {
      store.progresses.set(task.comic.id, {
        ...task,
        percentage:
          task.totalImgCount > 0 ? (task.downloadedImgCount / task.totalImgCount) * 100 : 0,
        indicator: formatIndicator(task.state, task.downloadedImgCount, task.totalImgCount),
      })
    }
  }
})

async function syncCompletedComic(progressData: ProgressData) {
  const result = await commands.getSyncedComic(progressData.comic)
  if (result.status === 'error') {
    console.error(result.error)
    return
  }
  progressData.comic = result.data
  store.syncComicAcrossTabs(result.data)
}

async function selectDownloadDir() {
  if (store.config === undefined) {
    return
  }

  const selectedDirPath = await open({ directory: true })
  if (selectedDirPath === null) {
    return
  }
  store.config.downloadDir = selectedDirPath
}

async function showDownloadDirInFileManager() {
  if (store.config === undefined) {
    return
  }

  const result = await commands.showPathInFileManager(store.config.downloadDir)
  if (result.status === 'error') {
    console.error(result.error)
  }
}
</script>

<template>
  <div v-if="store.config !== undefined" class="flex flex-col h-full overflow-hidden">
    <div class="flex items-center gap-1.5 px-3 py-2.5 border-b border-black/6 dark:border-white/6">
      <n-input-group class="flex-1 min-w-0">
        <n-input
          :value="store.config.downloadDir"
          size="small"
          readonly
          class="cursor-pointer"
          @click="selectDownloadDir" />
        <n-tooltip trigger="hover">
          <template #trigger>
            <n-button size="small" @click="showDownloadDirInFileManager">
              <template #icon>
                <n-icon size="16">
                  <PhFolderOpen />
                </n-icon>
              </template>
            </n-button>
          </template>
          {{ t('common.open_directory') }}
        </n-tooltip>
      </n-input-group>
      <n-tooltip trigger="hover">
        <template #trigger>
          <n-button size="small" secondary @click="settingsDialogShowing = true">
            <template #icon>
              <n-icon size="16">
                <PhGearSix />
              </n-icon>
            </template>
          </n-button>
        </template>
        {{ t('settings_dialog.name') }}
      </n-tooltip>
    </div>

    <n-tabs
      v-model:value="store.rightSidebarTab"
      class="flex-1 overflow-hidden px-1"
      pane-class="h-full overflow-auto p-0!"
      type="line"
      size="small"
      animated>
      <n-tab-pane
        name="uncompleted"
        :tab="
          uncompletedCount > 0
            ? `${t('uncompleted_progresses.name')} (${uncompletedCount})`
            : t('uncompleted_progresses.name')
        ">
        <uncompleted-progresses />
      </n-tab-pane>
      <n-tab-pane
        name="completed"
        :tab="
          historyCount > 0
            ? `${t('completed_progresses.name')} (${historyCount})`
            : t('completed_progresses.name')
        ">
        <completed-progresses :search="search" />
      </n-tab-pane>
      <n-tab-pane
        name="everything"
        :tab="
          store.everythingResults.length > 0
            ? `${t('everything_panel.tab_name')} (${store.everythingResults.length})`
            : t('everything_panel.tab_name')
        ">
        <everything-panel />
      </n-tab-pane>
    </n-tabs>

    <div
      class="flex items-center justify-between px-3 py-2 text-xs text-gray-5 dark:text-gray-4 border-t border-black/6 dark:border-white/6">
      <span class="truncate">{{ t('common.middle_click_tip') }}</span>
      <div class="flex items-center gap-1 px-2 py-0.5 rounded-full bg-black/5 dark:bg-white/8 font-mono shrink-0">
        <n-icon size="14">
          <PhGauge />
        </n-icon>
        <span>{{ downloadSpeed }}</span>
      </div>
    </div>

    <settings-dialog v-model:showing="settingsDialogShowing" />
  </div>
</template>

<style scoped>
:deep(.n-tabs-nav) {
  @apply px-2;
}

:deep(.n-tabs-pane-wrapper) {
  @apply flex-1 overflow-hidden;
}

:deep(.n-progress-content) {
  @apply h-full;
}
</style>
