<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue'
import { commands } from '../bindings.ts'
import { useStore } from '../store.ts'
import { useI18n } from '../utils.ts'
import { PhArrowSquareOut, PhMagnifyingGlass } from '@phosphor-icons/vue'

const { t } = useI18n()
const store = useStore()

const showing = ref<boolean>(false)
const selectedText = ref<string>('')
const posX = ref<number>(0)
const posY = ref<number>(0)

function hide() {
  showing.value = false
}

function updateFromSelection() {
  const active = document.activeElement
  if (
    active &&
    (active.tagName === 'INPUT' ||
      active.tagName === 'TEXTAREA' ||
      (active as HTMLElement).isContentEditable)
  ) {
    hide()
    return
  }

  const selection = window.getSelection()
  if (!selection || selection.isCollapsed || selection.rangeCount === 0) {
    hide()
    return
  }

  const text = selection.toString().trim()
  if (text.length < 2 || text.length > 120) {
    hide()
    return
  }

  const range = selection.getRangeAt(0)
  const rect = range.getBoundingClientRect()
  if (rect.width === 0 && rect.height === 0) {
    hide()
    return
  }

  selectedText.value = text
  const rawX = rect.left + rect.width / 2
  const clampedX = Math.max(120, Math.min(window.innerWidth - 120, rawX))
  const rawY = rect.top - 42
  posX.value = clampedX
  posY.value = rawY < 8 ? rect.bottom + 8 : rawY
  showing.value = true
}

function handleMouseUp() {
  setTimeout(updateFromSelection, 10)
}

function handleSelectionChange() {
  const selection = window.getSelection()
  if (!selection || selection.isCollapsed || !selection.toString().trim()) {
    hide()
  }
}

function handleKeyDown(e: KeyboardEvent) {
  if (e.key === 'Escape') {
    hide()
  }
}

async function searchInsidePanel() {
  const query = selectedText.value
  hide()
  window.getSelection()?.removeAllRanges()
  await store.runEverythingSearch(query, true)
}

async function searchInExternalEverything() {
  const query = selectedText.value
  hide()
  await commands.openInEverything(query)
}

onMounted(() => {
  document.addEventListener('mouseup', handleMouseUp)
  document.addEventListener('selectionchange', handleSelectionChange)
  document.addEventListener('scroll', hide, true)
  window.addEventListener('keydown', handleKeyDown)
})

onBeforeUnmount(() => {
  document.removeEventListener('mouseup', handleMouseUp)
  document.removeEventListener('selectionchange', handleSelectionChange)
  document.removeEventListener('scroll', hide, true)
  window.removeEventListener('keydown', handleKeyDown)
})
</script>

<template>
  <teleport to="body">
    <div
      v-if="showing"
      class="fixed z-9999 flex items-center gap-1 px-1.5 py-1 rounded-xl border border-black/12 dark:border-white/15 bg-white/95 dark:bg-[#24242b]/95 shadow-lg backdrop-blur-md"
      :style="{ left: `${posX}px`, top: `${posY}px`, transform: 'translateX(-50%)' }"
      @mousedown.prevent>
      <n-button size="tiny" type="primary" @click="searchInsidePanel">
        <template #icon>
          <n-icon size="13">
            <PhMagnifyingGlass />
          </n-icon>
        </template>
        {{ t('everything_panel.selection_search') }}
      </n-button>
      <n-tooltip trigger="hover">
        <template #trigger>
          <n-button size="tiny" quaternary @click="searchInExternalEverything">
            <template #icon>
              <n-icon size="13">
                <PhArrowSquareOut />
              </n-icon>
            </template>
          </n-button>
        </template>
        {{ t('everything_panel.open_external') }}
      </n-tooltip>
    </div>
  </teleport>
</template>
