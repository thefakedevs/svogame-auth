import type {
  ReportArchiveFilter,
  ReportListFilters,
  ReportListQuery,
  ReportMaterialFilter,
} from './reports.js'

export interface ReportListStateLike {
  page: number
  perPage: number
  q: string
  period: string
  materials: string
  replay: string
  sort: 'desc' | 'asc'
}

export function normalizeReportArchiveFilter(value: string | null | undefined): ReportArchiveFilter {
  switch (value?.trim().toLowerCase()) {
    case 'pending':
      return 'PENDING'
    case 'processing':
      return 'PROCESSING'
    case 'ready':
      return 'READY'
    case 'failed':
      return 'FAILED'
    case 'unavailable':
      return 'UNAVAILABLE'
    default:
      return 'all'
  }
}

export function normalizeReportMaterialFilter(value: string | null | undefined): ReportMaterialFilter {
  return value === 'ready' || value === 'partial' || value === 'unavailable' ? value : 'all'
}

export function getReportPeriodRange(period: string, now = new Date()): Pick<ReportListFilters, 'from' | 'to'> {
  if (period !== 'today' && period !== 'yesterday' && period !== 'week') return {}

  const startOfToday = new Date(now.getFullYear(), now.getMonth(), now.getDate())
  const from = new Date(startOfToday)
  const to = new Date(startOfToday)

  if (period === 'yesterday') from.setDate(from.getDate() - 1)
  if (period === 'week') from.setDate(from.getDate() - 6)
  if (period !== 'yesterday') to.setDate(to.getDate() + 1)

  return { from: from.toISOString(), to: to.toISOString() }
}

export function reportListStateToQuery(state: ReportListStateLike, now = new Date()): ReportListQuery {
  const q = state.q.trim().slice(0, 128)
  return {
    page: Math.max(1, state.page),
    perPage: state.perPage,
    ...(q ? { q } : {}),
    ...getReportPeriodRange(state.period, now),
    materials: normalizeReportMaterialFilter(state.materials),
    archiveStatus: normalizeReportArchiveFilter(state.replay),
    sort: state.sort === 'asc' ? 'asc' : 'desc',
  }
}

export function reportFiltersToSearchParams(
  filters: ReportListFilters,
  pagination?: { page: number; perPage: number },
) {
  const params = new URLSearchParams()
  if (pagination) {
    params.set('page', String(Math.max(1, pagination.page)))
    params.set('perPage', String(pagination.perPage))
  }

  const q = filters.q?.trim().slice(0, 128)
  if (q) params.set('q', q)
  if (filters.from) params.set('from', filters.from)
  if (filters.to) params.set('to', filters.to)
  if (filters.materials && filters.materials !== 'all') params.set('materials', filters.materials)
  if (filters.archiveStatus && filters.archiveStatus !== 'all') {
    params.set('archiveStatus', filters.archiveStatus)
  }
  if (filters.sort === 'asc') params.set('sort', 'asc')
  return params
}
