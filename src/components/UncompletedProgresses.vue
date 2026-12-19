<script setup lang="tsx">
import { ProgressData } from '../types.ts'
import { ref, watch, computed, nextTick } from 'vue'
import { SelectionArea, SelectionEvent } from '@viselect/vue'
import { commands, DownloadTaskState } from '../bindings.ts'
import { DropdownOption, NIcon } from 'naive-ui'
import { useStore } from '../store.ts'

import {
  PhPause,
  PhChecks,
  PhTrash,
  PhCaretRight,
  PhCloudArrowDown,
  PhClock,
  PhWarningCircle,
} from '@phosphor-icons/vue'

import { useI18n } from '../utils.ts'

const { t } = useI18n()

const store = useStore()

const selectedIds = ref<Set<number>>(new Set())
const selectionAreaRef = ref<InstanceType<typeof SelectionArea>>()
const selectableRefs = ref<HTMLDivElement[]>([])
const { dropdownX, dropdownY, dropdownShowing, dropdownOptions, showDropdown } = useDropdown()

const uncompletedProgresses = computed<[number, ProgressData][]>(() =>
  Array.from(store.progresses.entries())
    .filter(([, { state }]) => state !== 'Completed' && state !== 'Cancelled')
    .sort((a, b) => b[1].totalImgCount - a[1].totalImgCount),
)

watch(uncompletedProgresses, () => {
  const uncompletedIds = new Set(uncompletedProgresses.value.map(([chapterId]) => chapterId))
  // only retain selected ids that are uncompleted
  selectedIds.value = new Set([...selectedIds.value].filter((comicId) => uncompletedIds.has(comicId)))
})

function extractIds(elements: Element[]): number[] {
  return elements
    .map((element) => element.getAttribute('data-key'))
    .filter(Boolean)
    .map(Number)
}

function updateSelectedIds({
  store: {
    changed: { added, removed },
  },
}: SelectionEvent) {
  extractIds(added).forEach((comicId) => selectedIds.value.add(comicId))
  extractIds(removed).forEach((comicId) => selectedIds.value.delete(comicId))
}

function unselectAll({ event, selection }: SelectionEvent) {
  if (!event?.ctrlKey && !event?.metaKey) {
    selection.clearSelection()
    selectedIds.value.clear()
  }
}

async function onProgressDoubleClick(state: DownloadTaskState, comicId: number) {
  if (state === 'Downloading' || state === 'Pending') {
    const result = await commands.pauseDownloadTask(comicId)
    if (result.status === 'error') {
      console.error(result.error)
    }
  } else {
    const result = await commands.resumeDownloadTask(comicId)
    if (result.status === 'error') {
      console.error(result.error)
    }
  }
}

function onProgressContextMenu(comicId: number) {
  if (selectedIds.value.has(comicId)) {
    return
  }
  selectedIds.value.clear()
  selectedIds.value.add(comicId)
}

function useDropdown() {
  const dropdownX = ref<number>(0)
  const dropdownY = ref<number>(0)
  const dropdownShowing = ref<boolean>(false)
  const dropdownOptions: DropdownOption[] = [
    {
      label: t('common.select_all'),
      key: 'select-all',
      icon: () => (
        <n-icon size="20">
          <PhChecks />
        </n-icon>
      ),
      props: {
        onClick: () => {
          if (selectionAreaRef.value === undefined) {
            return
          }
          const selection = selectionAreaRef.value.selection
          if (selection === undefined) {
            return
          }
          selection.select(selectableRefs.value)
          dropdownShowing.value = false
        },
      },
    },
    {
      label: t('common.continue'),
      key: 'resume',
      icon: () => (
        <n-icon size="20">
          <PhCaretRight />
        </n-icon>
      ),
      props: {
        onClick: () => {
          selectedIds.value.forEach(async (comicId) => {
            const result = await commands.resumeDownloadTask(comicId)
            if (result.status === 'error') {
              console.error(result.error)
            }
          })
          dropdownShowing.value = false
        },
      },
    },
    {
      label: t('common.pause'),
      key: 'pause',
      icon: () => (
        <n-icon size="20">
          <PhPause />
        </n-icon>
      ),
      props: {
        onClick: () => {
          selectedIds.value.forEach(async (comicId) => {
            const result = await commands.pauseDownloadTask(comicId)
            if (result.status === 'error') {
              console.error(result.error)
            }
          })
          dropdownShowing.value = false
        },
      },
    },
    {
      label: t('common.cancel'),
      key: 'cancel',
      icon: () => (
        <n-icon size="20">
          <PhTrash />
        </n-icon>
      ),
      props: {
        onClick: () => {
          selectedIds.value.forEach(async (comicId) => {
            const result = await commands.cancelDownloadTask(comicId)
            if (result.status === 'error') {
              console.error(result.error)
            }
          })
          dropdownShowing.value = false
        },
      },
    },
  ]

  async function showDropdown(e: MouseEvent) {
    dropdownShowing.value = false
    await nextTick()
    dropdownShowing.value = true
    dropdownX.value = e.clientX
    dropdownY.value = e.clientY
  }

  return {
    dropdownX,
    dropdownY,
    dropdownShowing,
    dropdownOptions,
    showDropdown,
  }
}

function stateToStatus(state: DownloadTaskState): 'default' | 'info' | 'success' | 'warning' | 'error' {
  if (state === 'Completed') {
    return 'success'
  } else if (state === 'Paused') {
    return 'warning'
  } else if (state === 'Failed') {
    return 'error'
  } else {
    return 'default'
  }
}

function stateToColorClass(state: DownloadTaskState) {
  if (state === 'Downloading') {
    return 'text-blue-500'
  } else if (state === 'Pending') {
    return 'text-gray-500'
  } else if (state === 'Paused') {
    return 'text-yellow-500'
  } else if (state === 'Failed') {
    return 'text-red-500'
  } else if (state === 'Completed') {
    return 'text-green-500'
  } else if (state === 'Cancelled') {
    return 'text-stone-500'
  }

  return ''
}

const hasResumableTasks = computed<boolean>(() =>
  uncompletedProgresses.value.some(
    ([, { state }]) => state === 'Paused' || state === 'Failed',
  ),
)

async function resumeAll() {
  const targets = uncompletedProgresses.value.filter(
    ([, { state }]) => state === 'Paused' || state === 'Failed',
  )
  for (const [comicId] of targets) {
    await commands.resumeDownloadTask(comicId)
  }
}
</script>

<template>
  <SelectionArea
    ref="selectionAreaRef"
    class="h-full flex flex-col selection-container box-border p-2.5 gap-2"
    :options="{ selectables: '.selectable', features: { deselectOnBlur: true } }"
    @contextmenu="showDropdown"
    @move="updateSelectedIds"
    @start="unselectAll">
    <div v-if="uncompletedProgresses.length > 0" class="flex items-center justify-between gap-2 px-0.5">
      <n-button v-if="hasResumableTasks" size="tiny" type="primary" secondary @click="resumeAll">
        {{ t('uncompleted_progresses.resume_all') }}
      </n-button>
      <span class="text-11px text-gray-4 ml-auto select-none truncate">
        {{ t('uncompleted_progresses.usage_tips') }}
      </span>
    </div>
    <div v-if="uncompletedProgresses.length === 0" class="flex-1 flex items-center justify-center p-4">
      <n-empty size="small" :description="t('uncompleted_progresses.name')" />
    </div>
    <div v-else class="flex-1 select-none flex flex-col gap-2">
      <div
        v-for="[comicId, { state, comic, percentage, indicator }] in uncompletedProgresses"
        :key="comicId"
        ref="selectableRefs"
        :data-key="comicId"
        :class="[
          'selectable p-3 rounded-xl border transition-all cursor-pointer',
          selectedIds.has(comicId)
            ? 'selected border-indigo-400/70 shadow-sm'
            : 'border-black/[0.07] dark:border-white/[0.07] bg-white dark:bg-[#1C1E24] hover:border-indigo-400/40',
        ]"
        @dblclick="() => onProgressDoubleClick(state, comicId)"
        @contextmenu="() => onProgressContextMenu(comicId)">
        <div class="flex items-center gap-2 mb-1.5" :title="comic.title">
          <div class="text-xs font-medium text-ellipsis whitespace-nowrap overflow-hidden flex-1">
            {{ comic.title }}
          </div>
          <span class="px-1.5 py-0.2 rounded bg-amber-500/18 text-amber-700 dark:text-amber-300 text-10px font-bold shrink-0">
            {{ comic.files.length }}P
          </span>
        </div>
        <div class="flex items-center gap-2" :title="comic.title">
          <n-icon :class="[stateToColorClass(state), 'shrink-0']" :size="18">
            <PhCloudArrowDown v-if="state === 'Downloading'" />
            <PhClock v-else-if="state === 'Pending'" />
            <PhPause v-else-if="state === 'Paused'" />
            <PhWarningCircle v-else-if="state === 'Failed'" />
          </n-icon>
          <n-progress
            :class="stateToColorClass(state)"
            :status="stateToStatus(state)"
            :percentage="percentage"
            :processing="state === 'Downloading'">
            {{ indicator }}
          </n-progress>
        </div>
      </div>
    </div>
    <n-dropdown
      placement="bottom-start"
      trigger="manual"
      :x="dropdownX"
      :y="dropdownY"
      :options="dropdownOptions"
      :show="dropdownShowing"
      :on-clickoutside="() => (dropdownShowing = false)" />
  </SelectionArea>
</template>

<style scoped>
.selection-container {
  @apply select-none overflow-auto;
}

.selection-container .selected {
  background-color: rgba(94, 106, 210, 0.14);
}

:global(html.dark) .selection-container .selected {
  background-color: rgba(116, 128, 240, 0.22);
}

:global(.selection-area) {
  background-color: rgba(94, 106, 210, 0.22);
  border: 1px solid rgba(94, 106, 210, 0.5);
  border-radius: 6px;
}
</style>
