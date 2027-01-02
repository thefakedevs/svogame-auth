import type {
  ReportCheckView,
  ReportDetailView,
  ReportFlashbackView,
  ReportHistoryEntryView,
  ReportHistorySection,
  ReportHistorySourceStatus,
  ReportHistoryView,
  ReportListItemView,
  ReportListResponse,
  ReportParticipantHistoryView,
  ReportParticipantRole,
  ReportParticipantView,
  ReportPunishmentView,
} from './reports.js'

export interface ReportApiPlayerResponse {
  uuid: string
  name: string
  team: string
  role: string
  siteAccountId?: string | null
  avatarUrl?: string | null
}

export interface ReportApiCheckResponse {
  role: string
  playerUuid: string
  checkId: string | null
  deliveryStatus: string
  failureReason: string | null
  materialsStatus: string
  materialsError: string | null
  littlemiceStatus: string | null
  littlemiceUrl: string | null
  screenshotUrl: string | null
  screenshot2Url: string | null
  logUrl: string | null
  updatedAt: string
}

export interface ReportApiListCheckResponse {
  role: string
  playerUuid: string
  deliveryStatus: string
  materialsStatus: string
  littlemiceStatus: string | null
}

export interface ReportApiArchiveResponse {
  status: string
  ready: boolean
  error: string | null
  updatedAt: string
  sizeBytes?: number | null
  fileName?: string | null
}

export interface ReportApiDetailResponse {
  reviewStatus?: ReportDetailView['reviewStatus']
  id: string
  matchId: string
  submittedAt: string
  recordTick: number | null
  map: string
  mode: string
  reason: string
  reporter: ReportApiPlayerResponse
  reported: ReportApiPlayerResponse
  checks: ReportApiCheckResponse[]
  archive: ReportApiArchiveResponse
  createdAt: string
  updatedAt: string
}

export interface ReportApiListItemResponse {
  reviewStatus?: ReportDetailView['reviewStatus']
  id: string
  matchId: string
  submittedAt: string
  map: string
  mode: string
  reason: string
  reporter: ReportApiPlayerResponse
  reported: ReportApiPlayerResponse
  archiveStatus: string
  archive?: {
    status: string
    ready: boolean
    sizeBytes?: number | null
    fileName?: string | null
  }
  checks?: ReportApiListCheckResponse[]
}

export interface ReportApiListResponse {
  items: ReportApiListItemResponse[]
  total: number
  page: number
  perPage: number
  totalPages: number
}

export interface ReportApiHistoryItem {
  source: string
  id: string
  matchId: string
  submittedAt: string
  map: string
  mode: string
  reason: string
  role: string
  otherPlayerUuid: string
  otherPlayerName: string
}

export interface ReportApiSiteRestrictionHistoryItem {
  source: string
  restrictionKey: string
  state: string
  reason: string | null
  grantedAt: string | null
  revokedAt: string | null
  revocationReason: string | null
}

export interface ReportApiLibertyBansHistoryItem {
  source: string
  id: string
  punishmentType: string
  state: string
  reason: string | null
  createdAt: string | null
  expiresAt: string | null
  revokedAt: string | null
}

export interface ReportApiHistorySource<T> {
  status: string
  items: T[]
  message?: string | null
}

export interface ReportApiPlayerHistoryResponse {
  player: ReportApiPlayerResponse
  reports: ReportApiHistorySource<ReportApiHistoryItem>
  site: ReportApiHistorySource<ReportApiSiteRestrictionHistoryItem>
  libertybans: ReportApiHistorySource<ReportApiLibertyBansHistoryItem>
}

export interface ReportApiHistoryResponse {
  reportId: string
  reporter: ReportApiPlayerHistoryResponse
  reported: ReportApiPlayerHistoryResponse
}

export class ReportHistoryValidationError extends Error {
  constructor(message: string) {
    super(message)
    this.name = 'ReportHistoryValidationError'
  }
}

const STATUSES_WITHOUT_CHECK_ID = new Set([
  'NOT_REQUESTED',
  'BUSY',
  'INVALID_PLAYER',
  'PLAYER_NOT_FOUND',
  'NOT_CONFIGURED',
  'CONTROLLER_ABSENT',
])

function apiRole(value: string): ReportParticipantRole {
  return value === 'reporter' ? 'REPORTER' : 'REPORTED'
}

function apiRoleName(role: ReportParticipantRole) {
  return role === 'REPORTER' ? 'reporter' : 'reported'
}

function confirmedLittlemiceUrl(checkId: string) {
  return `/api/admin/littlemice/checks/${encodeURIComponent(checkId)}`
}

function checkMessage(check: ReportApiCheckResponse) {
  const messages = [check.failureReason, check.materialsError].filter(
    (value): value is string => Boolean(value),
  )
  return messages.length > 0 ? Array.from(new Set(messages)).join(' · ') : null
}

function apiCheckStatus(
  check: Pick<ReportApiCheckResponse, 'deliveryStatus' | 'littlemiceStatus'>,
): Exclude<ReportCheckView['status'], 'UNAVAILABLE' | 'DETAIL_REQUIRED'> {
  if (check.deliveryStatus === 'NOT_REQUESTED') return 'NOT_REQUESTED'
  if (check.deliveryStatus === 'BUSY') return 'BUSY'
  if (check.deliveryStatus !== 'ACCEPTED') return 'ERROR'
  if (check.littlemiceStatus === 'passed') return 'PASSED'
  if (check.littlemiceStatus?.startsWith('failed')) return 'FAILED'
  if (check.littlemiceStatus === 'pending') return 'PENDING'
  return 'ACCEPTED'
}

export function mapApiCheck(
  check: ReportApiCheckResponse,
  role: ReportParticipantRole = apiRole(check.role),
): ReportCheckView {
  const status = apiCheckStatus(check)
  const base = {
    role,
    playerUuid: check.playerUuid,
    message: checkMessage(check),
    deliveryStatus: check.deliveryStatus,
    materialsStatus: check.materialsStatus,
    littlemiceStatus: check.littlemiceStatus,
    littlemiceUrl: check.littlemiceUrl,
  }

  if (status === 'NOT_REQUESTED' || status === 'BUSY') {
    return { ...base, status, checkId: null }
  }
  if (STATUSES_WITHOUT_CHECK_ID.has(check.deliveryStatus)) {
    return { ...base, status, checkId: null }
  }
  return { ...base, status, checkId: check.checkId }
}

export function unavailableReportCheck(
  role: ReportParticipantRole,
  playerUuid: string,
  message: string,
): ReportCheckView {
  return {
    status: 'UNAVAILABLE',
    role,
    checkId: null,
    playerUuid,
    message,
    littlemiceUrl: null,
  }
}

export function detailRequiredReportCheck(
  role: ReportParticipantRole,
  playerUuid: string,
): ReportCheckView {
  return {
    status: 'DETAIL_REQUIRED',
    role,
    checkId: null,
    playerUuid,
    message: 'Статусы проверок доступны при открытии карточки.',
    littlemiceUrl: null,
  }
}

function missingReportCheck(role: ReportParticipantRole, playerUuid: string): ReportCheckView {
  return {
    status: 'ERROR',
    role,
    checkId: null,
    playerUuid,
    message: 'Проверка участника отсутствует в ответе.',
    littlemiceUrl: null,
  }
}

function sanitizeParticipantCheck(
  check: ReportCheckView,
  role: ReportParticipantRole,
  exposeConfirmedCheck: boolean,
  additionalMessage: string | null,
): ReportCheckView {
  const base = {
    ...check,
    role,
    message: [check.message, additionalMessage].filter(Boolean).join(' · ') || null,
    littlemiceUrl: exposeConfirmedCheck ? check.littlemiceUrl : null,
  }
  if (check.status === 'NOT_REQUESTED'
    || check.status === 'BUSY'
    || check.status === 'UNAVAILABLE'
    || check.status === 'DETAIL_REQUIRED') {
    return { ...base, status: check.status, checkId: null }
  }
  return {
    ...base,
    status: check.status,
    checkId: exposeConfirmedCheck ? check.checkId : null,
  }
}

function mapApiParticipant(
  player: ReportApiPlayerResponse,
  role: ReportParticipantRole,
  check: ReportApiCheckResponse | null,
): ReportParticipantView {
  const expectedApiRole = apiRoleName(role)
  const mappedCheck = check ? mapApiCheck(check, role) : missingReportCheck(role, player.uuid)
  const ownershipMatches = check?.role === expectedApiRole && check.playerUuid === player.uuid
  const recordConfirmed = Boolean(
    ownershipMatches
    && check?.checkId
    && check.littlemiceUrl === confirmedLittlemiceUrl(check.checkId),
  )
  const ownershipMismatch = Boolean(check && !ownershipMatches)
  const unconfirmedCheckId = Boolean(check?.checkId && !recordConfirmed)
  const exposureError = ownershipMismatch
    ? 'ID, ссылка и материалы скрыты: проверка не принадлежит этому участнику.'
    : unconfirmedCheckId
      ? 'ID, ссылка и материалы скрыты: существование проверки не подтверждено.'
      : null

  return {
    participantId: `${expectedApiRole}:${player.uuid}`,
    role,
    nickname: player.name,
    avatarUrl: player.avatarUrl ?? null,
    playerUuid: player.uuid,
    siteAccountId: player.siteAccountId ?? null,
    team: player.team,
    screenshotUrl: recordConfirmed ? check?.screenshotUrl ?? null : null,
    screenshot2Url: recordConfirmed ? check?.screenshot2Url ?? null : null,
    materialsHidden: ownershipMismatch || unconfirmedCheckId,
    check: sanitizeParticipantCheck(mappedCheck, role, recordConfirmed, exposureError),
  }
}

export function mapApiArchive(
  archive: { status: string; ready?: boolean; error: string | null; sizeBytes?: number | null; fileName?: string | null },
  requireReadyConfirmation = false,
): ReportFlashbackView {
  let status: ReportFlashbackView['status']
  let message = archive.error

  switch (archive.status) {
    case 'PENDING':
      status = 'WAITING_FOR_MATCH_END'
      break
    case 'PROCESSING':
      status = 'PROCESSING'
      break
    case 'READY':
      if (requireReadyConfirmation ? archive.ready !== true : archive.ready === false) {
        status = 'ERROR'
        message = message ?? 'Архив отмечен READY, но источник не подтверждает его готовность.'
      } else {
        status = 'READY'
      }
      break
    case 'FAILED':
      status = 'ERROR'
      break
    case 'UNAVAILABLE':
      status = 'UNAVAILABLE'
      break
    default:
      status = 'ERROR'
      message = message ?? `Неизвестный статус архива: ${archive.status}`
  }

  return {
    status,
    message,
    fileName: archive.fileName ?? null,
    sizeBytes: archive.sizeBytes ?? null,
    ready: archive.ready,
  }
}

export function mapApiReportDetail(response: ReportApiDetailResponse): ReportDetailView {
  const reporterCheck = response.checks.find((check) => check.role === 'reporter') ?? null
  const reportedCheck = response.checks.find((check) => check.role === 'reported') ?? null

  return {
    id: response.id,
    createdAt: response.submittedAt,
    updatedAt: response.updatedAt,
    reviewStatus: response.reviewStatus ?? 'PENDING',
    reason: response.reason,
    matchId: response.matchId,
    recordTick: response.recordTick,
    map: response.map,
    mode: response.mode,
    flashback: mapApiArchive(response.archive, true),
    participants: [
      mapApiParticipant(response.reporter, 'REPORTER', reporterCheck),
      mapApiParticipant(response.reported, 'REPORTED', reportedCheck),
    ],
  }
}

export function mapApiDetailToList(report: ReportDetailView): ReportListItemView {
  const [reporter, reported] = report.participants
  return {
    id: report.id,
    createdAt: report.createdAt,
    updatedAt: report.updatedAt,
    reviewStatus: report.reviewStatus,
    reason: report.reason,
    map: report.map,
    mode: report.mode,
    flashback: report.flashback,
    author: {
      nickname: reporter.nickname,
      avatarUrl: reporter.avatarUrl,
      playerUuid: reporter.playerUuid,
      siteAccountId: reporter.siteAccountId,
    },
    target: {
      nickname: reported.nickname,
      avatarUrl: reported.avatarUrl,
      playerUuid: reported.playerUuid,
      siteAccountId: reported.siteAccountId,
    },
    reporterCheck: reporter.check,
    reportedCheck: reported.check,
  }
}

function mapCompactCheck(
  role: ReportParticipantRole,
  playerUuid: string,
  check: ReportApiListCheckResponse,
): ReportCheckView {
  const status = apiCheckStatus(check)
  const base = {
    role,
    playerUuid,
    message: null,
    deliveryStatus: check.deliveryStatus,
    materialsStatus: check.materialsStatus,
    littlemiceStatus: check.littlemiceStatus,
    littlemiceUrl: null,
  }
  if (status === 'NOT_REQUESTED' || status === 'BUSY') {
    return { ...base, status, checkId: null }
  }
  return { ...base, status, checkId: null }
}

function listParticipantCheck(
  response: ReportApiListItemResponse,
  role: ReportParticipantRole,
) {
  const player = role === 'REPORTER' ? response.reporter : response.reported
  const apiRole = apiRoleName(role)
  if (response.checks === undefined) {
    return detailRequiredReportCheck(role, player.uuid)
  }
  const check = response.checks.find(
    (item) => item.role === apiRole && item.playerUuid === player.uuid,
  )
  return check
    ? mapCompactCheck(role, player.uuid, check)
    : unavailableReportCheck(role, player.uuid, 'Проверка участника отсутствует или UUID не совпадает.')
}

export function mapApiListItem(response: ReportApiListItemResponse): ReportListItemView {
  return {
    id: response.id,
    createdAt: response.submittedAt,
    reviewStatus: response.reviewStatus ?? 'PENDING',
    reason: response.reason,
    map: response.map,
    mode: response.mode,
    flashback: response.archive
      ? mapApiArchive({ ...response.archive, error: null }, true)
      : mapApiArchive({ status: response.archiveStatus, error: null }),
    author: {
      nickname: response.reporter.name,
      avatarUrl: response.reporter.avatarUrl ?? null,
      playerUuid: response.reporter.uuid,
      siteAccountId: response.reporter.siteAccountId ?? null,
    },
    target: {
      nickname: response.reported.name,
      avatarUrl: response.reported.avatarUrl ?? null,
      playerUuid: response.reported.uuid,
      siteAccountId: response.reported.siteAccountId ?? null,
    },
    reporterCheck: listParticipantCheck(response, 'REPORTER'),
    reportedCheck: listParticipantCheck(response, 'REPORTED'),
  }
}

export function mapApiListResponse(response: ReportApiListResponse): ReportListResponse {
  return {
    ...response,
    items: response.items.map(mapApiListItem),
  }
}

function historySourceStatus(value: string): ReportHistorySourceStatus {
  if (value === 'ok' || value === 'unconfigured' || value === 'unavailable') return value
  return 'error'
}

function mapHistorySection<T, U>(
  source: ReportApiHistorySource<T>,
  mapItem: (item: T) => U,
): ReportHistorySection<U> {
  const status = historySourceStatus(source.status)
  return {
    status,
    items: status === 'ok' ? source.items.map(mapItem) : [],
    message: source.message ?? (status === 'ok' ? null : `Источник вернул статус ${source.status}.`),
  }
}

function mapHistoryReport(item: ReportApiHistoryItem): ReportHistoryEntryView {
  if (item.role !== 'reporter' && item.role !== 'reported') {
    throw new ReportHistoryValidationError('Неизвестная роль в истории репортов.')
  }
  return {
    id: item.id,
    reportId: item.id,
    createdAt: item.submittedAt,
    role: apiRole(item.role),
    reason: item.reason,
    matchId: item.matchId,
    map: item.map,
    mode: item.mode,
    otherPlayerUuid: item.otherPlayerUuid,
    otherPlayerName: item.otherPlayerName,
  }
}

function mapSiteRestriction(item: ReportApiSiteRestrictionHistoryItem): ReportPunishmentView {
  return {
    id: `site:${item.restrictionKey}`,
    title: item.restrictionKey,
    reason: item.reason,
    createdAt: item.grantedAt,
    expiresAt: null,
    isActive: item.state === 'active' ? true : item.state === 'revoked' ? false : null,
    state: item.state,
    revokedAt: item.revokedAt,
    revocationReason: item.revocationReason,
  }
}

function mapLibertyBansPunishment(item: ReportApiLibertyBansHistoryItem): ReportPunishmentView {
  return {
    id: item.id,
    title: item.punishmentType,
    reason: item.reason,
    createdAt: item.createdAt,
    expiresAt: item.expiresAt,
    isActive: item.state === 'active' ? true : item.state === 'revoked' || item.state === 'expired' ? false : null,
    state: item.state,
    revokedAt: item.revokedAt,
  }
}

function mapPlayerHistory(
  response: ReportApiPlayerHistoryResponse,
  expectedRole: ReportParticipantRole,
): ReportParticipantHistoryView {
  if (response.player.role !== apiRoleName(expectedRole)) {
    throw new ReportHistoryValidationError('Роль участника в истории не совпадает с карточкой.')
  }
  return {
    player: {
      playerUuid: response.player.uuid,
      role: expectedRole,
    },
    reports: mapHistorySection(response.reports, mapHistoryReport),
    siteRestrictions: mapHistorySection(response.site, mapSiteRestriction),
    libertyBans: mapHistorySection(response.libertybans, mapLibertyBansPunishment),
  }
}

export function mapApiHistory(response: ReportApiHistoryResponse): ReportHistoryView {
  return {
    reportId: response.reportId,
    reporter: mapPlayerHistory(response.reporter, 'REPORTER'),
    reported: mapPlayerHistory(response.reported, 'REPORTED'),
  }
}

export function validateReportHistory(history: ReportHistoryView, report: ReportDetailView) {
  if (history.reportId !== report.id) {
    throw new ReportHistoryValidationError('История относится к другому репорту.')
  }
  const [reporter, reported] = report.participants
  if (history.reporter.player.role !== reporter.role
    || history.reporter.player.playerUuid !== reporter.playerUuid
    || history.reported.player.role !== reported.role
    || history.reported.player.playerUuid !== reported.playerUuid) {
    throw new ReportHistoryValidationError('UUID или роль участника в истории не совпадает с карточкой.')
  }
  return history
}
