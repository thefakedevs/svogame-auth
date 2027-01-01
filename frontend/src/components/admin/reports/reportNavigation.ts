import { adminReportPath, adminReportsPath } from '../../../routes/paths.js'
import type {
  AdminReportsDataSource,
  ReportListFilters,
  ReportNavigationView,
} from '../../../api/reports.js'
import {
  normalizeReportArchiveFilter,
  normalizeReportMaterialFilter,
} from '../../../api/reportQuery.js'

export { reportListStateToQuery } from '../../../api/reportQuery.js'

export type ReportSortOrder = 'desc' | 'asc'

export interface ReportListState {
  page: number
  perPage: number
  q: string
  period: string
  materials: string
  replay: string
  sort: ReportSortOrder
}

export interface ReportListContext {
  state: ReportListState
  ids: string[]
  total: number
  totalPages: number
  scrollY: number
}

export const DEFAULT_REPORT_LIST_STATE: ReportListState = {
  page: 1,
  perPage: 20,
  q: '',
  period: 'all',
  materials: 'all',
  replay: 'all',
  sort: 'desc',
}

const STORAGE_KEY = 'svocraft:reports:list-context:v1'
const PAGE_SIZES = new Set([20, 50, 100])

function positiveInteger(value: string | null, fallback: number) {
  const parsed = Number.parseInt(value ?? '', 10)
  return Number.isFinite(parsed) && parsed > 0 ? parsed : fallback
}

export function parseReportListState(search: string): ReportListState {
  const params = new URLSearchParams(search)
  const perPage = positiveInteger(params.get('perPage'), DEFAULT_REPORT_LIST_STATE.perPage)
  return {
    page: positiveInteger(params.get('page'), 1),
    perPage: PAGE_SIZES.has(perPage) ? perPage : DEFAULT_REPORT_LIST_STATE.perPage,
    q: params.get('q') ?? '',
    period: params.get('period') ?? 'all',
    materials: normalizeReportMaterialFilter(params.get('materials')),
    replay: normalizeReportArchiveFilter(params.get('replay')),
    sort: params.get('sort') === 'asc' ? 'asc' : 'desc',
  }
}

export function serializeReportListState(state: ReportListState) {
  const params = new URLSearchParams()
  params.set('page', String(Math.max(1, state.page)))
  params.set('perPage', String(state.perPage))
  if (state.q) params.set('q', state.q)
  if (state.period !== 'all') params.set('period', state.period)
  if (state.materials !== 'all') params.set('materials', state.materials)
  if (state.replay !== 'all') params.set('replay', state.replay)
  if (state.sort !== 'desc') params.set('sort', state.sort)
  return `?${params.toString()}`
}

export function reportListPath(state: ReportListState) {
  return `${adminReportsPath()}${serializeReportListState(state)}`
}

export function reportDetailPath(reportId: string, listPath: string) {
  return `${adminReportPath(reportId)}?from=${encodeURIComponent(listPath)}`
}

export function listPathFromDetailSearch(search: string) {
  const from = new URLSearchParams(search).get('from')
  return from && (from === adminReportsPath() || from.startsWith(`${adminReportsPath()}?`))
    ? from
    : reportListPath(DEFAULT_REPORT_LIST_STATE)
}

export function saveReportListContext(context: ReportListContext) {
  if (typeof window === 'undefined') return
  window.sessionStorage.setItem(STORAGE_KEY, JSON.stringify(context))
}

export function loadReportListContext(): ReportListContext | null {
  if (typeof window === 'undefined') return null
  try {
    const raw = window.sessionStorage.getItem(STORAGE_KEY)
    if (!raw) return null
    const parsed = JSON.parse(raw) as Partial<ReportListContext>
    if (!parsed.state || !Array.isArray(parsed.ids)) return null
    return {
      state: parseReportListState(serializeReportListState({ ...DEFAULT_REPORT_LIST_STATE, ...parsed.state })),
      ids: parsed.ids.filter((id): id is string => typeof id === 'string'),
      total: Math.max(0, Number(parsed.total) || 0),
      totalPages: Math.max(0, Number(parsed.totalPages) || 0),
      scrollY: Math.max(0, Number(parsed.scrollY) || 0),
    }
  } catch {
    return null
  }
}

export type ReportNeighborTarget =
  | { kind: 'report'; reportId: string }
  | { kind: 'page'; page: number }
  | null

export function getReportNeighborTarget(
  context: ReportListContext,
  reportId: string,
  direction: 'previous' | 'next',
): ReportNeighborTarget {
  const index = context.ids.indexOf(reportId)
  if (index < 0) return null
  const offset = direction === 'previous' ? -1 : 1
  const adjacent = context.ids[index + offset]
  if (adjacent) return { kind: 'report', reportId: adjacent }

  const page = context.state.page + offset
  if (page < 1 || (context.totalPages > 0 && page > context.totalPages)) return null
  return { kind: 'page', page }
}

export function boundaryReportId(ids: string[], direction: 'previous' | 'next') {
  return direction === 'previous' ? ids.at(-1) ?? null : ids[0] ?? null
}

export function getReportNavigationCandidate(
  navigation: ReportNavigationView,
  direction: 'previous' | 'next',
  currentReportId: string,
) {
  const candidate = direction === 'previous' ? navigation.previousId : navigation.nextId
  return candidate && candidate !== currentReportId ? candidate : null
}

export async function getFreshReportNeighborId(
  source: Pick<AdminReportsDataSource, 'supportsNavigation' | 'getReportNavigation' | 'listReports'>,
  token: string,
  reportId: string,
  query: ReportListFilters,
  direction: 'previous' | 'next',
  signal?: AbortSignal,
) {
  if (!source.supportsNavigation || !source.getReportNavigation) return null
  const navigation = await source.getReportNavigation(token, reportId, query, signal)
  return getReportNavigationCandidate(navigation, direction, reportId)
}
