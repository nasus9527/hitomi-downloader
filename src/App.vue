<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watchEffect } from 'vue'
import { darkTheme, GlobalThemeOverrides, useOsTheme } from 'naive-ui'
import { getCurrentWindow } from '@tauri-apps/api/window'
import AppContent from './AppContent.vue'

const osTheme = useOsTheme()
const tauriTheme = ref<'light' | 'dark' | null>(null)
let unlistenThemeChanged: (() => void) | undefined
let isUnmounted = false

onMounted(async () => {
  try {
    const appWindow = getCurrentWindow()
    const currentTheme = await appWindow.theme()
    if (!isUnmounted && currentTheme) {
      tauriTheme.value = currentTheme
    }
    const unlisten = await appWindow.onThemeChanged(({ payload }) => {
      tauriTheme.value = payload
    })
    if (isUnmounted) {
      unlisten()
    } else {
      unlistenThemeChanged = unlisten
    }
  } catch (err) {
    console.warn('Failed to subscribe to Tauri window theme changes, falling back to CSS prefers-color-scheme:', err)
  }
})

onBeforeUnmount(() => {
  isUnmounted = true
  unlistenThemeChanged?.()
})

const isDark = computed(() => {
  if (tauriTheme.value !== null) {
    return tauriTheme.value === 'dark'
  }
  return osTheme.value === 'dark'
})

const theme = computed(() => (isDark.value ? darkTheme : null))

watchEffect(() => {
  document.documentElement.classList.toggle('dark', isDark.value)
  document.documentElement.style.colorScheme = isDark.value ? 'dark' : 'light'
})

const themeOverrides = computed<GlobalThemeOverrides>(() => ({
  common: {
    primaryColor: isDark.value ? '#6E7AE6FF' : '#5E6AD2FF',
    primaryColorHover: isDark.value ? '#8892EDFF' : '#737EDBFF',
    primaryColorPressed: isDark.value ? '#5561C7FF' : '#4A55B8FF',
    primaryColorSuppl: isDark.value ? '#8892EDFF' : '#737EDBFF',
    borderRadius: '8px',
    fontFamily: "'Segoe UI Variable', 'Segoe UI', 'Microsoft YaHei UI', system-ui, -apple-system, sans-serif",
  },
}))
</script>

<template>
  <n-config-provider :theme="theme" :theme-overrides="themeOverrides">
    <n-global-style />
    <n-modal-provider>
      <n-notification-provider placement="bottom-right" :max="4">
        <n-message-provider placement="top">
          <app-content />
        </n-message-provider>
      </n-notification-provider>
    </n-modal-provider>
  </n-config-provider>
</template>
