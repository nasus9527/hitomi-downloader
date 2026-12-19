<script setup lang="tsx">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useMessage, useNotification } from 'naive-ui'
import { commands } from './bindings.ts'
import { useStore } from './store.ts'
import LogViewer from './components/LogViewer.vue'
import { useI18n } from './utils.ts'
import AboutDialog from './components/AboutDialog.vue'
import SearchPane from './panes/SearchPane.vue'
import ComicPane from './panes/ComicPane.vue'
import DownloadingPane from './panes/DownloadingPane.vue'
import {
  PhArrowLeft,
  PhArrowRight,
  PhBookOpen,
  PhClockCounterClockwise,
  PhInfo,
  PhMagnifyingGlass,
  PhPlus,
  PhTranslate,
  PhX,
} from '@phosphor-icons/vue'
import { locales } from './locales'
import { loadTagTranslationDb } from './utils/tagTranslation.ts'
import { BrowseTab } from './types.ts'

const { t, locale } = useI18n()
const store = useStore()

const message = useMessage()
const notification = useNotification()

const logViewerShowing = ref<boolean>(false)
const aboutDialogShowing = ref<boolean>(false)

const localeOptions = Object.entries(locales).map(([key, value]) => ({
  label: value.name,
  value: key,
}))

const searchPaneRef = ref<InstanceType<typeof SearchPane>>()

function getTabCurrentEntry(tab: BrowseTab) {
  return tab.history[tab.historyIndex] ?? tab.history[0]
}

function getTabLabel(tab: BrowseTab): string {
  const entry = getTabCurrentEntry(tab)
  if (entry.title && entry.title.trim() !== '') {
    return entry.title
  }
  if (entry.kind === 'search') {
    return entry.query ? entry.query : t('common.search_tab_title')
  }
  return `#${entry.comic.id}`
}

async function handleSearch(
  query: string,
  pageNum: number,
  options?: { skipAutoFilter?: boolean; newTab?: boolean; activate?: boolean },
) {
  if (!searchPaneRef.value) {
    return
  }
  await searchPaneRef.value.search(query, pageNum, options)
}

function handleMouseButtonPrevent(e: MouseEvent) {
  if (e.button === 3 || e.button === 4) {
    e.preventDefault()
    e.stopPropagation()
  }
}

function handleMouseNav(e: MouseEvent) {
  if (e.button === 3) {
    e.preventDefault()
    e.stopPropagation()
    store.goBack()
  } else if (e.button === 4) {
    e.preventDefault()
    e.stopPropagation()
    store.goForward()
  }
}

function handleKeyShortcuts(e: KeyboardEvent) {
  if (e.altKey && e.key === 'ArrowLeft') {
    e.preventDefault()
    store.goBack()
  } else if (e.altKey && e.key === 'ArrowRight') {
    e.preventDefault()
    store.goForward()
  } else if (e.ctrlKey && e.key.toLowerCase() === 't') {
    e.preventDefault()
    store.createNewTab(true)
  } else if (e.ctrlKey && e.key.toLowerCase() === 'w') {
    e.preventDefault()
    store.closeTab(store.activeTabId)
  }
}

watch(
  () => store.config,
  async () => {
    if (store.config === undefined) {
      return
    }
    await commands.saveConfig(store.config)
    message.success(() => t('app_content.save_config_success'))
  },
  { deep: true },
)

onMounted(async () => {
  // block the browser right-click menu
  document.oncontextmenu = (event) => {
    event.preventDefault()
  }

  window.addEventListener('mousedown', handleMouseButtonPrevent, true)
  window.addEventListener('auxclick', handleMouseButtonPrevent, true)
  window.addEventListener('mouseup', handleMouseNav, true)
  window.addEventListener('keydown', handleKeyShortcuts)

  // get the configuration
  store.config = await commands.getConfig()
  // load EhTagTranslation dictionary asynchronously when enabled
  if (store.enableTagTranslation) {
    loadTagTranslationDb(false)
  }
  // check the logs directory size
  const result = await commands.getLogsDirSize()
  if (result.status === 'error') {
    console.error(result.error)
    return
  }
  if (result.data > 50 * 1024 * 1024) {
    notification.warning({
      title: () => t('app_content.logs_directory_size_too_big'),
      description: () => t('app_content.log_cleanup_reminder'),
      duration: 8000,
      content: () => (
        <>
          <div>
            {t('app_content.click_top_center')}
            <span class="bg-gray-2 dark:bg-white/15 px-1 rounded">{t('log_viewer.name')}</span>
          </div>
          <div>
            {t('app_content.there_is')}
            <span class="bg-gray-2 dark:bg-white/15 px-1 rounded">{t('log_viewer.open_logs_directory')}</span>
          </div>
          <div>
            {t('app_content.you_can_also_uncheck')}
            <span class="bg-gray-2 dark:bg-white/15 px-1 rounded">{t('log_viewer.enable_file_logging')}</span>
          </div>
          <div>{t('app_content.this_will_disable_file_logging')}</div>
        </>
      ),
    })
  }
})

onBeforeUnmount(() => {
  window.removeEventListener('mousedown', handleMouseButtonPrevent, true)
  window.removeEventListener('auxclick', handleMouseButtonPrevent, true)
  window.removeEventListener('mouseup', handleMouseNav, true)
  window.removeEventListener('keydown', handleKeyShortcuts)
})
</script>

<template>
  <div v-if="store.config !== undefined" class="h-screen w-screen flex overflow-hidden">
    <!-- Left Browse Workspace -->
    <div class="flex-1 min-w-0 h-full flex flex-col border-r border-black/8 dark:border-white/8">
      <!-- Browser Chrome: Back / Forward / Tabs / New Tab -->
      <div
        class="h-11 px-2 flex items-center gap-1.5 border-b border-black/8 dark:border-white/8 bg-black/[0.025] dark:bg-white/[0.025] shrink-0 select-none">
        <div class="flex items-center gap-0.5 shrink-0">
          <n-tooltip trigger="hover">
            <template #trigger>
              <n-button quaternary circle size="small" :disabled="!store.canGoBack" @click="store.goBack">
                <template #icon>
                  <n-icon size="16">
                    <PhArrowLeft />
                  </n-icon>
                </template>
              </n-button>
            </template>
            {{ t('common.go_back') }}
          </n-tooltip>
          <n-tooltip trigger="hover">
            <template #trigger>
              <n-button quaternary circle size="small" :disabled="!store.canGoForward" @click="store.goForward">
                <template #icon>
                  <n-icon size="16">
                    <PhArrowRight />
                  </n-icon>
                </template>
              </n-button>
            </template>
            {{ t('common.go_forward') }}
          </n-tooltip>
        </div>

        <div class="flex-1 min-w-0 flex items-center gap-1 overflow-x-auto tab-strip py-1">
          <div
            v-for="tab in store.tabs"
            :key="tab.id"
            class="group relative h-8 max-w-190px min-w-100px px-2.5 rounded-lg flex items-center gap-1.5 cursor-pointer transition-all text-xs shrink-0 border"
            :class="
              tab.id === store.activeTabId
                ? 'bg-white dark:bg-[#242429] border-black/10 dark:border-white/12 shadow-sm font-medium'
                : 'bg-transparent border-transparent text-gray-5 dark:text-gray-4 hover:bg-black/5 dark:hover:bg-white/6'
            "
            :title="getTabLabel(tab)"
            @click="store.switchTab(tab.id)"
            @mousedown.middle.prevent
            @auxclick.middle.stop="store.closeTab(tab.id)">
            <n-spin v-if="tab.loading" :size="12" class="shrink-0" />
            <n-icon v-else size="14" class="shrink-0 opacity-75">
              <PhBookOpen v-if="getTabCurrentEntry(tab).kind === 'comic'" />
              <PhMagnifyingGlass v-else />
            </n-icon>
            <span class="truncate flex-1">{{ getTabLabel(tab) }}</span>
            <button
              type="button"
              class="w-4 h-4 rounded flex items-center justify-center border-0 bg-transparent text-inherit cursor-pointer opacity-0 group-hover:opacity-70 hover:opacity-100! hover:bg-black/10 dark:hover:bg-white/15 transition-opacity shrink-0 p-0"
              :title="t('common.close_tab')"
              @click.stop="store.closeTab(tab.id)">
              <n-icon size="11">
                <PhX />
              </n-icon>
            </button>
          </div>

          <n-tooltip trigger="hover">
            <template #trigger>
              <n-button quaternary circle size="small" class="shrink-0" @click="store.createNewTab(true)">
                <template #icon>
                  <n-icon size="16">
                    <PhPlus />
                  </n-icon>
                </template>
              </n-button>
            </template>
            {{ t('common.new_tab') }}
          </n-tooltip>
        </div>
      </div>

      <!-- Browse Content -->
      <div class="flex-1 min-h-0 overflow-hidden">
        <SearchPane ref="searchPaneRef" v-show="store.activeEntry.kind === 'search'" />
        <ComicPane v-if="store.activeEntry.kind === 'comic'" :search="handleSearch" />
      </div>
    </div>

    <!-- Right Download Sidebar -->
    <div class="w-400px min-w-320px max-w-44% h-full flex flex-col bg-black/[0.015] dark:bg-white/[0.015] shrink-0">
      <div
        class="h-11 px-3 flex items-center gap-2 border-b border-black/8 dark:border-white/8 bg-black/[0.025] dark:bg-white/[0.025] shrink-0">
        <n-badge :value="store.unreadErrorCount" :max="99" :offset="[-4, 2]">
          <n-button size="small" quaternary @click="logViewerShowing = true">
            <template #icon>
              <n-icon size="17">
                <PhClockCounterClockwise />
              </n-icon>
            </template>
            {{ t('log_viewer.name') }}
          </n-button>
        </n-badge>
        <n-button size="small" quaternary @click="aboutDialogShowing = true">
          <template #icon>
            <n-icon size="17">
              <PhInfo />
            </n-icon>
          </template>
          {{ t('about_dialog.name') }}
        </n-button>

        <div class="ml-auto flex items-center gap-1">
          <n-icon size="18" class="opacity-70">
            <PhTranslate />
          </n-icon>
          <n-select class="w-28" size="small" v-model:value="locale" :options="localeOptions" />
        </div>
      </div>

      <DownloadingPane class="flex-1 min-h-0 overflow-hidden" :search="handleSearch" />
    </div>

    <log-viewer v-model:showing="logViewerShowing" />
    <about-dialog v-model:showing="aboutDialogShowing" />
  </div>
</template>

<style scoped>
:global(.n-notification-main__header) {
  @apply break-words;
}

.tab-strip::-webkit-scrollbar {
  height: 0;
}
</style>
