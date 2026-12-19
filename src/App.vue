<script setup lang="ts">
// This starter template is using Vue 3 <script setup> SFCs
// Check out https://vuejs.org/api/sfc-script-setup.html#script-setup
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

const themeOverrides: GlobalThemeOverrides = {
  common: {
    primaryColor: '#6275C0FF',
    primaryColorHover: '#8998CCFF',
    primaryColorPressed: '#465499FF',
    primaryColorSuppl: '#8998CCFF',
  },
}
</script>

<template>
  <n-config-provider :theme="theme" :theme-overrides="themeOverrides">
    <n-global-style />
    <n-modal-provider>
      <n-notification-provider placement="bottom-right">
        <n-message-provider>
          <app-content />
        </n-message-provider>
      </n-notification-provider>
    </n-modal-provider>
  </n-config-provider>
</template>