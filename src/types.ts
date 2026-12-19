import { Comic, DownloadTaskEvent, SearchResult } from './bindings.ts'

export type CurrentTabName = 'search' | 'downloaded' | 'comic'

export type ProgressData = Extract<DownloadTaskEvent, { event: 'Create' }>['data'] & {
  percentage: number
  indicator: string
}

export type BrowseSearchEntry = {
  kind: 'search'
  title: string
  query: string
  pageNum: number
  searchResult?: SearchResult
  scrollTop: number
  needsHydrate?: boolean
}

export type BrowseComicEntry = {
  kind: 'comic'
  title: string
  comic: Comic
  scrollTop: number
}

export type BrowseHistoryEntry = BrowseSearchEntry | BrowseComicEntry

export type BrowseTab = {
  id: string
  history: BrowseHistoryEntry[]
  historyIndex: number
  loading: boolean
}
