export type ParsedHitomiInput =
  | { type: 'comic'; comicId: number }
  | { type: 'search'; query: string; pageNum: number; isUrl: boolean }

function safeDecodeURIComponent(value: string): string {
  try {
    return decodeURIComponent(value)
  } catch {
    return value
  }
}

function parsePageFromHash(hash: string): number {
  const match = hash.match(/^#(\d+)$/)
  if (!match) {
    return 1
  }
  const page = parseInt(match[1], 10)
  return Number.isFinite(page) && page >= 1 ? page : 1
}

export function parseHitomiInput(raw: string): ParsedHitomiInput {
  const trimmed = raw.trim()
  if (trimmed === '') {
    return { type: 'search', query: '', pageNum: 1, isUrl: false }
  }

  // Pure numeric comic ID
  if (/^\d+$/.test(trimmed)) {
    return { type: 'comic', comicId: parseInt(trimmed, 10) }
  }

  // Normalize URLs without protocol (e.g. hitomi.la/search.html?...)
  let urlCandidate = trimmed
  if (/^(?:www\.)?hitomi\.la(?:\/|$|\?)/i.test(urlCandidate)) {
    urlCandidate = `https://${urlCandidate}`
  }

  let parsedUrl: URL | undefined
  try {
    parsedUrl = new URL(urlCandidate)
  } catch {
    parsedUrl = undefined
  }

  if (parsedUrl && /(?:^|\.)hitomi\.la$/i.test(parsedUrl.hostname)) {
    const pathname = parsedUrl.pathname
    const pageNum = parsePageFromHash(parsedUrl.hash)

    // Search page: /search.html?query#page
    if (/\/search\.html$/i.test(pathname)) {
      const rawQuery = parsedUrl.search.startsWith('?') ? parsedUrl.search.slice(1) : ''
      const query = safeDecodeURIComponent(rawQuery.replace(/\+/g, ' ')).trim()
      return { type: 'search', query, pageNum, isUrl: true }
    }

    // Comic detail / reader URLs: /galleries/123.html, /reader/123.html, /doujinshi/name-123.html
    const directComicMatch = pathname.match(/\/(?:galleries|reader)\/(\d+)\.html$/i)
    if (directComicMatch) {
      return { type: 'comic', comicId: parseInt(directComicMatch[1], 10) }
    }

    // Language index page: /index-chinese.html or root /
    const indexMatch = pathname.match(/^\/index-([^/#?]+)\.html$/i)
    if (indexMatch) {
      const lang = safeDecodeURIComponent(indexMatch[1]).toLowerCase()
      return {
        type: 'search',
        query: lang === 'all' ? '' : `language:${lang}`,
        pageNum,
        isUrl: true,
      }
    }
    if (pathname === '/' || pathname === '') {
      return { type: 'search', query: '', pageNum, isUrl: true }
    }

    // Area list pages: /(tag|artist|group|series|character|type)/name-lang.html
    const areaMatch = pathname.match(/^\/(tag|artist|group|series|character|type)\/([^/#?]+)-([^/#?]+)\.html$/i)
    if (areaMatch) {
      const area = areaMatch[1].toLowerCase()
      const decodedTag = safeDecodeURIComponent(areaMatch[2]).trim().replace(/\s+/g, '_')
      const lang = safeDecodeURIComponent(areaMatch[3]).trim().toLowerCase()

      const parts: string[] = []
      if (area === 'tag' && /^(?:female|male):/i.test(decodedTag)) {
        parts.push(decodedTag)
      } else {
        parts.push(`${area}:${decodedTag}`)
      }
      if (lang !== 'all' && lang !== '') {
        parts.push(`language:${lang}`)
      }

      return {
        type: 'search',
        query: parts.join(' '),
        pageNum,
        isUrl: true,
      }
    }

    // Fallback comic URL ending with -<id>.html
    const comicIdMatch = pathname.match(/-(\d+)\.html$/i)
    if (comicIdMatch) {
      return { type: 'comic', comicId: parseInt(comicIdMatch[1], 10) }
    }
  }

  // Fallback for partial/non-URL comic link like "title-123456.html"
  const fallbackComicMatch = trimmed.match(/-(\d+)\.html(?:[?#].*)?$/i)
  if (fallbackComicMatch && !/\/(?:tag|artist|group|series|character|type)\//i.test(trimmed)) {
    return { type: 'comic', comicId: parseInt(fallbackComicMatch[1], 10) }
  }

  return { type: 'search', query: trimmed, pageNum: 1, isUrl: false }
}

export function appendFilterTags(
  query: string,
  defaultLanguage: string,
  filterTags: string,
  applyLanguage: boolean,
): string {
  const tokens = query.split(/\s+/).filter(Boolean)
  const lowerSet = new Set(tokens.map((t) => t.toLowerCase()))

  const lang = defaultLanguage.trim().toLowerCase()
  if (applyLanguage && lang !== '' && lang !== 'all') {
    const hasLanguage = tokens.some((t) => {
      const lower = t.toLowerCase()
      return lower.startsWith('language:') || lower.startsWith('-language:')
    })
    if (!hasLanguage) {
      const langToken = `language:${lang}`
      tokens.unshift(langToken)
      lowerSet.add(langToken)
    }
  }

  const excludes = filterTags.split(/\s+/).filter(Boolean)
  for (const tag of excludes) {
    const lower = tag.toLowerCase()
    if (!lowerSet.has(lower)) {
      tokens.push(tag)
      lowerSet.add(lower)
    }
  }

  return tokens.join(' ')
}
