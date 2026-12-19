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
    primaryColor: isDark.value ? '#7480F0FF' : '#5E6AD2FF',
    primaryColorHover: isDark.value ? '#8C97F5FF' : '#6F7BE0FF',
    primaryColorPressed: isDark.value ? '#5A66D6FF' : '#4A55B8FF',
    primaryColorSuppl: isDark.value ? '#8C97F5FF' : '#6F7BE0FF',
    bodyColor: isDark.value ? '#111215' : '#F4F5F7',
    cardColor: isDark.value ? '#1C1E24' : '#FFFFFF',
    modalColor: isDark.value ? '#1C1E24' : '#FFFFFF',
    popoverColor: isDark.value ? '#22252D' : '#FFFFFF',
    borderRadius: '8px',
    fontFamily: "'Segoe UI Variable', 'Segoe UI', 'Microsoft YaHei UI', system-ui, -apple-system, sans-serif",
  },
  Card: {
    borderRadius: '12px',
  },
  Dialog: {
    borderRadius: '12px',
  },
  Modal: {
    borderRadius: '12px',
  },
  Button: {
    borderRadiusMedium: '8px',
    borderRadiusSmall: '7px',
    borderRadiusTiny: '6px',
  },
}))
</script>

<template>
  <n-config-provider :theme="theme" :theme-overrides="themeOverrides">
    <n-global-style />
    <n-modal-provider>
      <n-dialog-provider>
        <n-notification-provider placement="bottom-right" :max="4">
          <n-message-provider placement="top">
            <app-content />
          </n-message-provider>
        </n-notification-provider>
      </n-dialog-provider>
    </n-modal-provider>
  </n-config-provider>
</template>

<style>
*,
*::before,
*::after {
  box-sizing: border-box;
}

body {
  margin: 0;
  overflow: hidden;
  -webkit-font-smoothing: antialiased;
}

::-webkit-scrollbar {
  width: 6px;
  height: 6px;
}

::-webkit-scrollbar-track {
  background: transparent;
}

::-webkit-scrollbar-thumb {
  background-color: rgba(120, 128, 144, 0.28);
  border-radius: 9999px;
}

::-webkit-scrollbar-thumb:hover {
  background-color: rgba(120, 128, 144, 0.48);
}

html.dark ::-webkit-scrollbar-thumb {
  background-color: rgba(255, 255, 255, 0.16);
}

html.dark ::-webkit-scrollbar-thumb:hover {
  background-color: rgba(255, 255, 255, 0.28);
}
</style>
