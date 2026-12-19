<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { DropdownOption, useDialog, useMessage } from 'naive-ui'
import { commands, EverythingSearchResultItem } from '../bindings.ts'
import { useStore } from '../store.ts'
import { useI18n } from '../utils.ts'
import {
  PhArrowSquareOut,
  PhFileZip,
  PhFolder,
  PhMagnifyingGlass,
} from '@phosphor-icons/vue'

const { t } = useI18n()
const store = useStore()
const message = useMessage()
const dialog = useDialog()

const menuShowing = ref<boolean>(false)
const menuX = ref<number>(0)
const menuY = ref<number>(0)
const selectedItem = ref<EverythingSearchResultItem | null>(null)

const renameModalShowing = ref<boolean>(false)
const renameInput = ref<string>('')
const renameTarget = ref<EverythingSearchResultItem | null>(null)

watch(
  () => store.everythingArchivesOnly,
  () => {
    if (store.everythingQuery.trim()) {
      store.runEverythingSearch(store.everythingQuery, false)
    }
  },
)

const contextMenuOptions = computed<DropdownOption[]>(() => [
  { label: t('everything_panel.menu_open'), key: 'open' },
  { label: t('everything_panel.menu_reveal'), key: 'reveal' },
  { label: t('everything_panel.menu_copy_path'), key: 'copy_path' },
  { label: t('everything_panel.menu_copy_name'), key: 'copy_name' },
  { type: 'divider', key: 'd1' },
  { label: t('everything_panel.menu_rename'), key: 'rename' },
  { label: t('everything_panel.menu_recycle'), key: 'recycle' },
  {
    label: t('everything_panel.menu_delete_permanent'),
    key: 'delete_permanent',
    props: { style: 'color: #ef4444' },
  },
])

function formatBytes(bytes: number): string {
  if (!bytes || bytes <= 0) {
    return '-'
  }
  const units = ['B', 'KB', 'MB', 'GB', 'TB']
  let val = bytes
  let idx = 0
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024
    idx += 1
  }
  return `${val.toFixed(idx === 0 ? 0 : 1)} ${units[idx]}`
}

function openExternalWindow() {
  commands.openInEverything(store.everythingQuery)
}

function handleContextMenu(e: MouseEvent, item: EverythingSearchResultItem) {
  e.preventDefault()
  e.stopPropagation()
  selectedItem.value = item
  menuX.value = e.clientX
  menuY.value = e.clientY
  menuShowing.value = true
}

async function openFile(item: EverythingSearchResultItem) {
  const result = await commands.openLocalFile(item.path)
  if (result.status === 'error') {
    message.error(() => result.error.err_message || result.error.err_title)
  }
}

async function revealFile(item: EverythingSearchResultItem) {
  const result = await commands.showPathInFileManager(item.path)
  if (result.status === 'error') {
    message.error(() => result.error.err_message || result.error.err_title)
  }
}

async function copyText(text: string) {
  try {
    await navigator.clipboard.writeText(text)
    message.success(() => t('everything_panel.copied'))
  } catch {
    message.error(() => t('everything_panel.copy_failed'))
  }
}

function startRename(item: EverythingSearchResultItem) {
  renameTarget.value = item
  renameInput.value = item.name
  renameModalShowing.value = true
}

async function confirmRename() {
  const target = renameTarget.value
  const newName = renameInput.value.trim()
  if (!target || !newName || newName === target.name) {
    renameModalShowing.value = false
    return
  }

  const result = await commands.renameLocalFile(target.path, newName)
  if (result.status === 'error') {
    message.error(() => result.error.err_message || result.error.err_title)
    return
  }

  const newPath = result.data
  const sep = newPath.includes('\\') ? '\\' : '/'
  const lastSep = newPath.lastIndexOf(sep)
  target.path = newPath
  target.name = lastSep >= 0 ? newPath.slice(lastSep + 1) : newName
  target.dir = lastSep >= 0 ? newPath.slice(0, lastSep) : target.dir
  renameModalShowing.value = false
  message.success(() => t('everything_panel.renamed'))
}

function confirmDelete(item: EverythingSearchResultItem, toRecycleBin: boolean) {
  const d = toRecycleBin ? dialog.warning : dialog.error
  d({
    title: toRecycleBin
      ? t('everything_panel.confirm_recycle_title')
      : t('everything_panel.confirm_delete_title'),
    content: item.path,
    positiveText: toRecycleBin
      ? t('everything_panel.menu_recycle')
      : t('everything_panel.menu_delete_permanent'),
    negativeText: t('common.cancel'),
    onPositiveClick: async () => {
      const result = await commands.deleteLocalFile(item.path, toRecycleBin)
      if (result.status === 'error') {
        message.error(() => result.error.err_message || result.error.err_title)
        return
      }
      store.everythingResults = store.everythingResults.filter((r) => r.path !== item.path)
      message.success(() => t('everything_panel.deleted'))
    },
  })
}

async function handleMenuSelect(key: string) {
  menuShowing.value = false
  const item = selectedItem.value
  if (!item) {
    return
  }

  if (key === 'open') {
    await openFile(item)
  } else if (key === 'reveal') {
    await revealFile(item)
  } else if (key === 'copy_path') {
    await copyText(item.path)
  } else if (key === 'copy_name') {
    await copyText(item.name)
  } else if (key === 'rename') {
    startRename(item)
  } else if (key === 'recycle') {
    confirmDelete(item, true)
  } else if (key === 'delete_permanent') {
    confirmDelete(item, false)
  }
}
</script>

<template>
  <div class="h-full flex flex-col overflow-hidden">
    <!-- Search Bar -->
    <div class="px-2 pt-2 pb-1.5 flex flex-col gap-1.5 border-b border-black/6 dark:border-white/6 shrink-0">
      <div class="flex items-center gap-1.5">
        <n-input
          v-model:value="store.everythingQuery"
          size="small"
          clearable
          :placeholder="t('everything_panel.search_placeholder')"
          @keydown.enter="store.runEverythingSearch(store.everythingQuery, false)">
          <template #prefix>
            <n-icon size="14" class="opacity-60">
              <PhMagnifyingGlass />
            </n-icon>
          </template>
        </n-input>
        <n-button
          size="small"
          type="primary"
          :loading="store.everythingSearching"
          @click="store.runEverythingSearch(store.everythingQuery, false)">
          {{ t('everything_panel.search_btn') }}
        </n-button>
      </div>

      <div class="flex items-center gap-2 text-11px text-gray-5 dark:text-gray-4">
        <div class="flex items-center gap-1">
          <n-switch size="small" v-model:value="store.everythingArchivesOnly" />
          <span>{{ t('everything_panel.archives_only') }}</span>
        </div>
        <span
          class="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-full"
          :class="
            store.everythingAvailable
              ? 'bg-emerald-500/12 text-emerald-700 dark:text-emerald-300'
              : 'bg-amber-500/15 text-amber-700 dark:text-amber-300'
          ">
          <span
            class="w-1.5 h-1.5 rounded-full"
            :class="store.everythingAvailable ? 'bg-emerald-500' : 'bg-amber-500'" />
          {{ store.everythingAvailable ? t('everything_panel.connected') : t('everything_panel.unavailable') }}
        </span>
        <n-button size="tiny" quaternary class="ml-auto" @click="openExternalWindow">
          <template #icon>
            <n-icon size="13">
              <PhArrowSquareOut />
            </n-icon>
          </template>
          {{ t('everything_panel.open_external') }}
        </n-button>
      </div>
    </div>

    <!-- Body -->
    <div v-if="store.everythingSearching" class="flex-1 flex items-center justify-center">
      <n-spin size="medium" />
    </div>

    <div v-else-if="store.everythingError" class="flex-1 flex flex-col items-center justify-center p-4 gap-2 text-center">
      <div class="text-xs text-red-500 break-all">{{ store.everythingError }}</div>
      <n-button size="tiny" secondary @click="store.initEverything()">
        {{ t('settings_dialog.everything_recheck') }}
      </n-button>
    </div>

    <div v-else-if="store.everythingResults.length === 0" class="flex-1 flex items-center justify-center p-4">
      <n-empty
        size="small"
        :description="
          store.everythingQuery
            ? t('everything_panel.no_matches')
            : t('everything_panel.empty_hint')
        " />
    </div>

    <div v-else class="flex-1 overflow-auto p-2 flex flex-col gap-1.5">
      <div class="text-11px text-gray-4 px-1 flex items-center justify-between">
        <span>{{ t('everything_panel.result_count', { count: store.everythingResults.length }) }}</span>
        <span>{{ t('everything_panel.right_click_hint') }}</span>
      </div>

      <div
        v-for="item in store.everythingResults"
        :key="item.path"
        class="flex items-start gap-2.5 p-2.5 rounded-xl border border-black/[0.07] dark:border-white/[0.07] bg-white dark:bg-[#1C1E24] hover:border-indigo-400/50 hover:bg-indigo-500/[0.03] shadow-[0_1px_2px_rgba(0,0,0,0.025)] transition-all cursor-pointer select-none"
        :title="item.path"
        @dblclick="openFile(item)"
        @contextmenu="handleContextMenu($event, item)">
        <n-icon size="20" class="shrink-0 mt-0.5 text-indigo-500 dark:text-indigo-400">
          <PhFolder v-if="item.isDir" />
          <PhFileZip v-else />
        </n-icon>
        <div class="flex-1 min-w-0 flex flex-col gap-1">
          <div class="text-xs font-semibold leading-snug break-all">{{ item.name }}</div>
          <div class="text-11px text-gray-5 dark:text-gray-4 font-mono truncate" :title="item.dir">
            {{ item.dir }}
          </div>
          <div class="flex items-center gap-1.5 text-10px text-gray-5 dark:text-gray-4">
            <span v-if="!item.isDir" class="px-1.5 py-0.2 rounded bg-black/5 dark:bg-white/8 font-mono font-medium">
              {{ formatBytes(item.size) }}
            </span>
            <span v-if="item.modifiedAt">{{ item.modifiedAt }}</span>
          </div>
        </div>
      </div>
    </div>

    <!-- Context Menu -->
    <n-dropdown
      placement="bottom-start"
      trigger="manual"
      :x="menuX"
      :y="menuY"
      :options="contextMenuOptions"
      :show="menuShowing"
      :on-clickoutside="() => (menuShowing = false)"
      @select="handleMenuSelect" />

    <!-- Rename Modal -->
    <n-modal
      v-model:show="renameModalShowing"
      preset="card"
      class="w-400px max-w-90vw"
      :title="t('everything_panel.menu_rename')">
      <div class="flex flex-col gap-2.5">
        <n-input v-model:value="renameInput" size="small" @keydown.enter="confirmRename" />
        <div class="flex justify-end gap-2">
          <n-button size="small" @click="renameModalShowing = false">{{ t('common.cancel') }}</n-button>
          <n-button size="small" type="primary" @click="confirmRename">OK</n-button>
        </div>
      </div>
    </n-modal>
  </div>
</template>
