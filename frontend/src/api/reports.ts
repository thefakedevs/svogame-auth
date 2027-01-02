export type ReportParticipantRole = 'REPORTER' | 'REPORTED'

export type ReportCheckStatus =
  | 'NOT_REQUESTED'
  | 'ACCEPTED'
  | 'BUSY'
  | 'PENDING'
  | 'PASSED'
  | 'FAILED'
  | 'ERROR'
  | 'UNAVAILABLE'
  | 'DETAIL_REQUIRED'

export type ReportFlashbackStatus = 'WAITING_FOR_MATCH_END' | 'PROCESSING' | 'READY' | 'ERROR' | 'UNAVAILABLE'

interface ReportCheckBaseView {
  role: ReportParticipantRole
  playerUuid: string
  message: string | null
  deliveryStatus?: string
  materialsStatus?: string
  littlemiceStatus?: string | null
  littlemiceUrl: string | null
}

export type ReportCheckView = ReportCheckBaseView & (
  | { status: 'NOT_REQUESTED' | 'BUSY' | 'UNAVAILABLE' | 'DETAIL_REQUIRED'; checkId: null }
  | {
    status: 'ACCEPTED' | 'PENDING' | 'PASSED' | 'FAILED' | 'ERROR'
    checkId: string | null
  }
)

export interface ReportPersonView {
  participantId: string
  role: ReportParticipantRole
  nickname: string
  avatarUrl: string | null
  playerUuid: string
  siteAccountId: string | null
  team: string | null
}

export interface ReportListParticipantView extends ReportPersonView {
  check: ReportCheckView
}

export interface ReportParticipantView extends ReportListParticipantView {
  screenshotUrl: string | null
  screenshot2Url?: string | null
  materialsHidden?: boolean
}

export interface ReportFlashbackView {
  status: ReportFlashbackStatus
  message: string | null
  fileName: string | null
  sizeBytes?: number | null
  ready?: boolean
}

export type ReviewStatus = 'PENDING' | 'REVIEWED' | 'REJECTED'

export interface ReportBaseView {
  reviewStatus?: ReviewStatus
  id: string
  createdAt: string
  updatedAt?: string | null
  reason: string
  map: string
  mode: string
  flashback: ReportFlashbackView
}

export interface ReportListPersonView {
  nickname: string
  avatarUrl: string | null
  playerUuid: string
  siteAccountId: string | null
}

export interface ReportListItemView extends ReportBaseView {
  author: ReportListPersonView
  target: ReportListPersonView
  reporterCheck: ReportCheckView
  reportedCheck: ReportCheckView
}

export interface ReportDetailView extends ReportBaseView {
  matchId: string
  recordTick: number | null
  participants: [ReportParticipantView, ReportParticipantView]
}

export interface ReportListResponse {
  items: ReportListItemView[]
  total: number
  page: number
  perPage: number
  totalPages: number
}

export interface ReportHistoryEntryView {
  id: string
  reportId: string
  createdAt: string
  role: ReportParticipantRole
  reason: string
  matchId?: string
  map?: string
  mode?: string
  otherPlayerUuid?: string
  otherPlayerName?: string
}

export interface ReportPunishmentView {
  id: string
  title: string
  reason: string | null
  createdAt: string | null
  expiresAt: string | null
  isActive: boolean | null
  state?: string
  revokedAt?: string | null
  revocationReason?: string | null
}

export type ReportHistorySourceStatus = 'ok' | 'unconfigured' | 'unavailable' | 'error'

export interface ReportHistorySection<T> {
  status: ReportHistorySourceStatus
  items: T[]
  message: string | null
}

export interface ReportParticipantHistoryView {
  player: {
    playerUuid: string
    role: ReportParticipantRole
  }
  reports: ReportHistorySection<ReportHistoryEntryView>
  siteRestrictions: ReportHistorySection<ReportPunishmentView>
  libertyBans: ReportHistorySection<ReportPunishmentView>
}

export interface ReportHistoryView {
  reportId: string
  reporter: ReportParticipantHistoryView
  reported: ReportParticipantHistoryView
}

export type ReportMaterialFilter = 'all' | 'ready' | 'partial' | 'unavailable'
export type ReportArchiveFilter = 'all' | 'PENDING' | 'PROCESSING' | 'READY' | 'FAILED' | 'UNAVAILABLE'

export interface ReportListFilters {
  q?: string
  from?: string
  to?: string
  materials?: ReportMaterialFilter
  archiveStatus?: ReportArchiveFilter
  sort?: 'desc' | 'asc'
}

export interface ReportListQuery extends ReportListFilters {
  page: number
  perPage: number
}

export interface ReportNavigationView {
  previousId: string | null
  nextId: string | null
}

export interface ReportDownloadProgress {
  loaded: number
  total: number | null
}

export interface AdminReportsDataSource {
  readonly kind: 'api' | 'fixtures' | 'unavailable'
  readonly supportsListFilters?: boolean
  readonly supportsNavigation?: boolean
  listReports(token: string, query: ReportListQuery, signal?: AbortSignal): Promise<ReportListResponse>
  getReport(token: string, reportId: string, signal?: AbortSignal): Promise<ReportDetailView>
  getHistory(token: string, reportId: string, signal?: AbortSignal): Promise<ReportHistoryView>
  getReportNavigation?(
    token: string,
    reportId: string,
    query: ReportListFilters,
    signal?: AbortSignal,
  ): Promise<ReportNavigationView>
  downloadFlashback?(
    token: string,
    reportId: string,
    signal?: AbortSignal,
    onProgress?: (progress: ReportDownloadProgress) => void,
  ): Promise<Blob>
}

export class ReportsSourceUnavailableError extends Error {
  constructor(message = 'Источник репортов ещё не подключён. Данные недоступны.') {
    super(message)
    this.name = 'ReportsSourceUnavailableError'
  }
}

function unavailable<T>(): Promise<T> {
  return Promise.reject(new ReportsSourceUnavailableError())
}

export const unavailableReportsDataSource: AdminReportsDataSource = {
  kind: 'unavailable',
  listReports: () => unavailable(),
  getReport: () => unavailable(),
  getHistory: () => unavailable(),
}
