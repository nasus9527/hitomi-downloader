import { ref, shallowRef } from 'vue'
import { commands } from '../bindings.ts'
import { useStore } from '../store.ts'

interface TagEntry {
  name: string
  intro: string
}

interface EhTagNamespace {
  namespace: string
  data: Record<string, TagEntry>
}

interface EhTagDbFile {
  data: EhTagNamespace[]
}

export interface TranslatedTag {
  name: string
  intro: string
  original: string
  translated: boolean
}

const ALIAS_MAP: Record<string, string> = {
  loli: 'lolicon',
  shota: 'shotacon',
  'artist cg': 'artistcg',
  'game cg': 'gamecg',
  'image set': 'imageset',
}

const dbMap = shallowRef<Record<string, Record<string, TagEntry>>>({})
export const tagDbLoaded = ref<boolean>(false)
export const tagDbLoading = ref<boolean>(false)
export const tagDbError = ref<string>('')

function normalizeKey(raw: string): string {
  const lower = raw.trim().toLowerCase().replace(/_/g, ' ')
  return ALIAS_MAP[lower] ?? lower
}

export async function loadTagTranslationDb(forceRefresh = false): Promise<boolean> {
  if (tagDbLoading.value) {
    return tagDbLoaded.value
  }

  tagDbLoading.value = true
  tagDbError.value = ''
  try {
    const result = await commands.getTagTranslationDb(forceRefresh)
    if (result.status === 'error') {
      tagDbError.value = result.error.err_message || result.error.err_title
      console.error(result.error)
      return false
    }

    const parsed = JSON.parse(result.data) as EhTagDbFile
    if (!parsed || !Array.isArray(parsed.data)) {
      tagDbError.value = 'Invalid tag translation database format'
      return false
    }

    const nextMap: Record<string, Record<string, TagEntry>> = {}
    for (const ns of parsed.data) {
      if (ns && typeof ns.namespace === 'string' && ns.data && typeof ns.data === 'object') {
        nextMap[ns.namespace] = ns.data
      }
    }

    dbMap.value = nextMap
    tagDbLoaded.value = true
    return true
  } catch (err) {
    tagDbError.value = err instanceof Error ? err.message : String(err)
    console.error('Failed to load tag translation db:', err)
    return false
  } finally {
    tagDbLoading.value = false
  }
}

export function translateTag(namespace: string, raw: string): TranslatedTag {
  const store = useStore()
  if (!store.enableTagTranslation || !tagDbLoaded.value) {
    return {
      name: raw,
      intro: '',
      original: raw,
      translated: false,
    }
  }

  const key = normalizeKey(raw)
  const map = dbMap.value

  const searchOrder =
    namespace === 'tag'
      ? ['other', 'mixed', 'female', 'male', 'tag']
      : namespace === 'type'
        ? ['reclass']
        : namespace === 'series'
          ? ['parody']
          : [namespace]

  for (const ns of searchOrder) {
    const entry = map[ns]?.[key]
    if (entry && entry.name) {
      return {
        name: entry.name,
        intro: entry.intro ?? '',
        original: raw,
        translated: true,
      }
    }
  }

  return {
    name: raw,
    intro: '',
    original: raw,
    translated: false,
  }
}
