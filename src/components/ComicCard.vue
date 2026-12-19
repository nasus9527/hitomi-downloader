<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { Comic, commands } from '../bindings.ts'
import { useStore } from '../store.ts'
import { useI18n } from '../utils.ts'
import DownloadButton from './DownloadButton.vue'
import { PhArrowClockwise } from '@phosphor-icons/vue'
import { translateTag } from '../utils/tagTranslation.ts'

const MAX_COLLAPSED_TAGS = 10

const { t } = useI18n()

const props = defineProps<{
  comic: Comic
  search: (query: string, pageNum: number) => Promise<void>
}>()

const store = useStore()

const cover = computed<string | undefined>(() => store.covers.get(props.comic.id))
const tagsExpanded = ref<boolean>(false)

const visibleTags = computed(() => {
  if (tagsExpanded.value || props.comic.tags.length <= MAX_COLLAPSED_TAGS) {
    return props.comic.tags
  }
  return props.comic.tags.slice(0, MAX_COLLAPSED_TAGS)
})

const hiddenTagCount = computed(() => Math.max(0, props.comic.tags.length - MAX_COLLAPSED_TAGS))

function getTagNamespace(female: number, male: number): string {
  return female !== 0 ? 'female' : male !== 0 ? 'male' : 'tag'
}

function getTagTooltip(namespace: string, raw: string): string {
  const info = translateTag(namespace, raw)
  if (!info.translated && !info.intro) {
    return ''
  }
  return info.intro ? `${info.original} - ${info.intro}` : info.original
}

onMounted(() => {
  if (cover.value !== undefined) {
    return
  }

  store.loadCover(props.comic.id, props.comic.coverUrl)
})

// Get comic information, store the comic information in pickedComic, and switch to comic details
async function pickComic() {
  store.pickedComic = props.comic
  store.currentTabName = 'comic'
}

async function showComicDownloadDirInFileManager() {
  if (store.config === undefined) {
    return
  }

  const comicDownloadDir = props.comic.comicDownloadDir
  if (comicDownloadDir === undefined || comicDownloadDir === null) {
    console.error('Comic download directory is undefined or null')
    return
  }

  const result = await commands.showPathInFileManager(comicDownloadDir)
  if (result.status === 'error') {
    console.error(result.error)
  }
}
</script>

<template>
  <n-card content-style="padding: 0.25rem;" hoverable>
    <div class="flex h-full">
      <img
        v-if="cover !== undefined"
        class="w-24 object-contain mr-4 cursor-pointer transition-transform duration-200 hover:scale-108"
        :src="cover"
        alt=""
        @click="pickComic" />
      <n-icon v-else size="50" class="w-28 h-full flex items-center justify-center flex-shrink-0">
        <PhArrowClockwise
          class="cursor-pointer transition-transform duration-500 hover:rotate-360"
          @click="store.loadCover(props.comic.id, props.comic.coverUrl)" />
      </n-icon>
      <div class="flex flex-col w-full overflow-hidden gap-row-1">
        <div
          class="font-bold text-xl line-clamp-2 cursor-pointer transition-colors duration-200 hover:text-blue-5"
          v-html="comic.title"
          @click="pickComic" />
        <div class="flex items-start gap-1 flex-wrap">
          <div class="whitespace-nowrap">{{ t('common.artist') }}</div>
          <n-button
            v-for="(artist, index) in comic.artists"
            :key="index"
            size="tiny"
            @click="search(`artist:${artist.replace(/\s+/g, '_')}`, 1)">
            {{ artist }}
          </n-button>
        </div>
        <div v-if="comic.parodys.length > 0" class="flex items-start gap-1 flex-wrap">
          <div class="whitespace-nowrap">{{ t('common.series') }}</div>
          <n-tooltip v-for="(series, index) in comic.parodys" :key="index" :disabled="!getTagTooltip('parody', series)">
            <template #trigger>
              <n-button size="tiny" @click="search(`series:${series.replace(/\s+/g, '_')}`, 1)">
                {{ translateTag('parody', series).name }}
              </n-button>
            </template>
            {{ getTagTooltip('parody', series) }}
          </n-tooltip>
        </div>
        <div class="flex items-center gap-1 flex-wrap">
          <div class="whitespace-nowrap">{{ t('common.type') }}</div>
          <n-tooltip :disabled="!getTagTooltip('type', comic.type)">
            <template #trigger>
              <n-button size="tiny" @click="search(`type:${comic.type.replace(/\s+/g, '_')}`, 1)">
                {{ translateTag('type', comic.type).name }}
              </n-button>
            </template>
            {{ getTagTooltip('type', comic.type) }}
          </n-tooltip>
          <span class="whitespace-nowrap ml-2">{{ t('common.language') }}</span>
          <n-button
            v-if="comic.language !== ''"
            size="tiny"
            @click="search(`language:${comic.language.replace(/\s+/g, '_')}`, 1)">
            {{ comic.languageLocalname }}
          </n-button>
        </div>
        <div v-if="comic.tags.length > 0" class="flex items-start gap-1 flex-wrap">
          <div class="whitespace-nowrap">{{ t('common.tag') }}</div>
          <n-tooltip
            v-for="({ tag, female, male }, index) in visibleTags"
            :key="index"
            :disabled="!getTagTooltip(getTagNamespace(female, male), tag)">
            <template #trigger>
              <n-button
                size="tiny"
                :color="female !== 0 ? '#F472B6' : male !== 0 ? '#60A5FA' : undefined"
                @click="search(`${getTagNamespace(female, male)}:${tag.replace(/\s+/g, '_')}`, 1)">
                {{ translateTag(getTagNamespace(female, male), tag).name }}
              </n-button>
            </template>
            {{ getTagTooltip(getTagNamespace(female, male), tag) }}
          </n-tooltip>
          <n-button
            v-if="hiddenTagCount > 0"
            size="tiny"
            text
            type="primary"
            @click="tagsExpanded = !tagsExpanded">
            {{
              tagsExpanded
                ? t('search_pane.collapse_tags')
                : t('search_pane.expand_tags', { count: hiddenTagCount })
            }}
          </n-button>
        </div>
        <div class="flex items-center gap-col-1">
          <!-- TODO: format the date with i18n -->
          <div>{{ comic.date }}</div>
          <div class="ml-auto">{{ comic.files.length }}P</div>
        </div>
        <div class="flex mt-auto">
          <n-button v-if="comic.isDownloaded === true" size="tiny" @click="showComicDownloadDirInFileManager">
            {{ t('common.open_directory') }}
          </n-button>
          <download-button
            type="primary"
            class="ml-auto"
            size="tiny"
            :comic-id="comic.id"
            :comic-downloaded="comic.isDownloaded === true" />
        </div>
      </div>
    </div>
  </n-card>
</template>
