import assert from 'node:assert/strict'
import test from 'node:test'
import {
  mapApiArchive,
  mapApiCheck,
  mapApiHistory,
  mapApiListItem,
  mapApiListResponse,
  mapApiReportDetail,
  validateReportHistory,
  ReportHistoryValidationError,
  type ReportApiCheckResponse,
  type ReportApiDetailResponse,
  type ReportApiHistoryResponse,
  type ReportApiListItemResponse,
} from '../src/api/reportApiMapper.js'
import {
  canDownloadFlashback,
  getReportCheckLink,
  getReportCheckResult,
  getReportMaterialsStatus,
  hasPassedWithUnavailableMaterials,
} from '../src/components/admin/reports/reportPresentation.js'

const reporterUuid = '10000000-0000-4000-8000-000000000001'
const reportedUuid = '10000000-0000-4000-8000-000000000002'
const reporterCheckId = '20000000-0000-4000-8000-000000000001'
const reportedCheckId = '20000000-0000-4000-8000-000000000002'
const reportId = '30000000-0000-4000-8000-000000000001'

function apiCheck(role: 'reporter' | 'reported', playerUuid: string): ReportApiCheckResponse {
  const checkId = role === 'reporter' ? reporterCheckId : reportedCheckId
  return {
    role,
    playerUuid,
    checkId,
    deliveryStatus: 'ACCEPTED',
    failureReason: null,
    materialsStatus: 'READY',
    materialsError: null,
    littlemiceStatus: 'passed',
    littlemiceUrl: `/api/admin/littlemice/checks/${checkId}`,
    screenshotUrl: `/api/admin/littlemice/checks/${checkId}/screenshot`,
    screenshot2Url: `/api/admin/littlemice/checks/${checkId}/screenshot2`,
    logUrl: `/api/admin/littlemice/checks/${checkId}/log`,
    updatedAt: '2027-01-01T10:20:00.000Z',
  }
}

function apiDetail(): ReportApiDetailResponse {
  return {
    id: reportId,
    matchId: '30000000-0000-4000-8000-000000000002',
    submittedAt: '2027-01-01T10:15:00.000Z',
    recordTick: 12052,
    map: 'Деревня',
    mode: 'CTF',
    reason: 'Полная причина\nбез обрезки',
    reporter: { uuid: reporterUuid, name: 'Author', team: 'Blue', role: 'reporter', siteAccountId: null, avatarUrl: null },
    reported: {
      uuid: reportedUuid,
      name: 'Target',
      team: 'Red',
      role: 'reported',
      siteAccountId: 'site-account-2',
      avatarUrl: '/avatar.png',
    },
    checks: [apiCheck('reporter', reporterUuid), apiCheck('reported', reportedUuid)],
    archive: { status: 'READY', ready: true, error: null, updatedAt: '2027-01-01T10:30:00.000Z' },
    createdAt: '2027-01-01T10:14:00.000Z',
    updatedAt: '2027-01-01T10:30:00.000Z',
  }
}

function apiListItem(): ReportApiListItemResponse {
  const detail = apiDetail()
  return {
    id: detail.id,
    matchId: detail.matchId,
    submittedAt: detail.submittedAt,
    map: detail.map,
    mode: detail.mode,
    reason: detail.reason,
    reporter: detail.reporter,
    reported: detail.reported,
    archiveStatus: 'PROCESSING',
  }
}

function apiHistory(): ReportApiHistoryResponse {
  const detail = apiDetail()
  return {
    reportId,
    reporter: {
      player: detail.reporter,
      reports: {
        status: 'ok',
        items: [{
          source: 'report',
          id: '40000000-0000-4000-8000-000000000001',
          matchId: '40000000-0000-4000-8000-000000000002',
          submittedAt: '2026-12-31T10:15:00.000Z',
          map: 'Old map',
          mode: 'CTF',
          reason: 'Previous report',
          role: 'reporter',
          otherPlayerUuid: reportedUuid,
          otherPlayerName: 'Target',
        }],
      },
      site: { status: 'ok', items: [] },
      libertybans: { status: 'unconfigured', items: [], message: 'Not configured' },
    },
    reported: {
      player: detail.reported,
      reports: { status: 'ok', items: [] },
      site: {
        status: 'ok',
        items: [{
          source: 'site',
          restrictionKey: 'chat',
          state: 'active',
          reason: 'Reason',
          grantedAt: '2027-01-01T00:00:00.000Z',
          revokedAt: null,
          revocationReason: null,
        }],
      },
      libertybans: { status: 'unavailable', items: [], message: 'Temporarily unavailable' },
    },
  }
}

test('confirmed DTO сохраняет причину, аккаунт, аватар и материалы своего участника', () => {
  const detail = mapApiReportDetail(apiDetail())
  const [reporter, reported] = detail.participants

  assert.equal(detail.createdAt, '2027-01-01T10:15:00.000Z')
  assert.equal(detail.updatedAt, '2027-01-01T10:30:00.000Z')
  assert.equal(detail.reason, 'Полная причина\nбез обрезки')
  assert.equal(reporter.siteAccountId, null)
  assert.equal(reporter.avatarUrl, null)
  assert.equal(reported.siteAccountId, 'site-account-2')
  assert.equal(reported.avatarUrl, '/avatar.png')
  assert.equal(reporter.screenshotUrl, `/api/admin/littlemice/checks/${reporterCheckId}/screenshot`)
  assert.deepEqual(getReportCheckLink(reporter.check, reporter), {
    userId: reporterUuid,
    checkId: reporterCheckId,
  })
})

test('passed с UNAVAILABLE не маскирует результат и не удаляет валидную проверку', () => {
  const response = apiDetail()
  response.checks[0] = {
    ...response.checks[0]!,
    materialsStatus: 'UNAVAILABLE',
    materialsError: 'LittleMice check has no screenshot',
    screenshotUrl: null,
    screenshot2Url: null,
  }
  const reporter = mapApiReportDetail(response).participants[0]

  assert.equal(reporter.check.status, 'PASSED')
  assert.equal(getReportCheckResult(reporter.check), 'PASSED')
  assert.equal(getReportMaterialsStatus(reporter.check), 'UNAVAILABLE')
  assert.equal(hasPassedWithUnavailableMaterials(reporter.check), true)
  assert.equal(reporter.materialsHidden, false)
  assert.equal(reporter.check.checkId, reporterCheckId)
  assert.deepEqual(getReportCheckLink(reporter.check, reporter), {
    userId: reporterUuid,
    checkId: reporterCheckId,
  })
})

test('check not found скрывает ID, ссылку и материалы', () => {
  const response = apiDetail()
  response.checks[0] = {
    ...response.checks[0]!,
    deliveryStatus: 'SEND_FAILED',
    materialsStatus: 'UNAVAILABLE',
    materialsError: 'LittleMice check not found',
    littlemiceStatus: null,
    littlemiceUrl: null,
    screenshotUrl: null,
    screenshot2Url: null,
  }
  const reporter = mapApiReportDetail(response).participants[0]

  assert.equal(reporter.check.checkId, null)
  assert.equal(reporter.check.littlemiceUrl, null)
  assert.equal(reporter.screenshotUrl, null)
  assert.equal(reporter.materialsHidden, true)
  assert.equal(getReportCheckLink(reporter.check, reporter), null)
})

test('чужой UUID скрывает проверку даже при правдоподобном URL', () => {
  const response = apiDetail()
  response.checks[0] = { ...response.checks[0]!, playerUuid: reportedUuid }
  const reporter = mapApiReportDetail(response).participants[0]

  assert.equal(reporter.check.checkId, null)
  assert.equal(reporter.screenshotUrl, null)
  assert.equal(reporter.screenshot2Url, null)
  assert.equal(reporter.materialsHidden, true)
  assert.equal(getReportCheckLink(reporter.check, reporter), null)
})

test('BUSY и NOT_REQUESTED не получают переход, а ошибка после ID сохраняет его', () => {
  const busy = {
    ...apiCheck('reporter', reporterUuid),
    deliveryStatus: 'BUSY',
    checkId: null,
    materialsStatus: 'UNAVAILABLE',
    littlemiceStatus: null,
    littlemiceUrl: null,
    screenshotUrl: null,
    screenshot2Url: null,
  }
  assert.equal(mapApiCheck(busy).checkId, null)
  assert.equal(mapApiCheck(busy).status, 'BUSY')
  const busyDetail = apiDetail()
  busyDetail.checks[0] = busy
  const busyParticipant = mapApiReportDetail(busyDetail).participants[0]
  assert.equal(busyParticipant.materialsHidden, false)
  assert.doesNotMatch(busyParticipant.check.message ?? '', /скрыты/)

  const notRequested = { ...busy, deliveryStatus: 'NOT_REQUESTED' }
  assert.equal(mapApiCheck(notRequested).status, 'NOT_REQUESTED')

  const sendFailed = {
    ...apiCheck('reporter', reporterUuid),
    deliveryStatus: 'SEND_FAILED',
    failureReason: 'Send failed',
    materialsStatus: 'FAILED',
  }
  const detail = apiDetail()
  detail.checks[0] = sendFailed
  const reporter = mapApiReportDetail(detail).participants[0]
  assert.equal(reporter.check.status, 'ERROR')
  assert.equal(reporter.check.checkId, reporterCheckId)
  assert.deepEqual(getReportCheckLink(reporter.check, reporter), {
    userId: reporterUuid,
    checkId: reporterCheckId,
  })
})

test('новый компактный список разделяет результат и материалы', () => {
  const item = apiListItem()
  item.checks = [
    {
      role: 'reporter',
      playerUuid: reporterUuid,
      deliveryStatus: 'ACCEPTED',
      materialsStatus: 'UNAVAILABLE',
      littlemiceStatus: 'passed',
    },
    {
      role: 'reported',
      playerUuid: reportedUuid,
      deliveryStatus: 'BUSY',
      materialsStatus: 'UNAVAILABLE',
      littlemiceStatus: null,
    },
  ]
  const mapped = mapApiListItem(item)
  assert.equal(getReportCheckResult(mapped.reporterCheck), 'PASSED')
  assert.equal(getReportMaterialsStatus(mapped.reporterCheck), 'UNAVAILABLE')
  assert.equal(hasPassedWithUnavailableMaterials(mapped.reporterCheck), true)
  assert.equal(mapped.reportedCheck.status, 'BUSY')
})

test('старый список без checks явно отправляет статусы в карточку', () => {
  const mapped = mapApiListItem(apiListItem())
  assert.equal(mapped.reporterCheck.status, 'DETAIL_REQUIRED')
  assert.equal(mapped.reportedCheck.status, 'DETAIL_REQUIRED')
  assert.notEqual(mapped.reporterCheck.status, 'NOT_REQUESTED')
  assert.match(mapped.reporterCheck.message ?? '', /открытии карточки/)
})

test('compact checks с чужим или отсутствующим UUID не приписываются участнику', () => {
  const item = apiListItem()
  item.checks = [{
    role: 'reporter',
    playerUuid: reportedUuid,
    deliveryStatus: 'ACCEPTED',
    materialsStatus: 'READY',
    littlemiceStatus: 'passed',
  }]
  const mapped = mapApiListItem(item)
  assert.equal(mapped.reporterCheck.status, 'UNAVAILABLE')
  assert.equal(mapped.reportedCheck.status, 'UNAVAILABLE')
})

test('пагинация списка сохраняется при преобразовании', () => {
  const item = apiListItem()
  const mapped = mapApiListResponse({ items: [item], total: 21, page: 2, perPage: 20, totalPages: 2 })
  assert.equal(mapped.total, 21)
  assert.equal(mapped.page, 2)
  assert.equal(mapped.perPage, 20)
  assert.equal(mapped.totalPages, 2)
  assert.equal(mapped.items.length, 1)
})

test('compact archive подтверждает готовность и размер без запроса карточки', () => {
  const item = apiListItem()
  item.archive = { status: 'READY', ready: true, sizeBytes: 155686 }
  const ready = mapApiListItem(item)
  assert.equal(ready.flashback.status, 'READY')
  assert.equal(ready.flashback.ready, true)
  assert.equal(ready.flashback.sizeBytes, 155686)
  assert.equal(canDownloadFlashback(ready.flashback, true), true)

  item.archive = { status: 'READY', ready: false, sizeBytes: null }
  const legacy = mapApiListItem(item)
  assert.equal(legacy.flashback.status, 'ERROR')
  assert.equal(legacy.flashback.ready, false)
  assert.equal(canDownloadFlashback(legacy.flashback, true), false)
})

test('статусы архива требуют подтверждённый ready только для карточки', () => {
  assert.equal(mapApiArchive({ status: 'PENDING', error: null }).status, 'WAITING_FOR_MATCH_END')
  assert.equal(mapApiArchive({ status: 'PROCESSING', error: null }).status, 'PROCESSING')
  assert.equal(mapApiArchive({ status: 'READY', error: null }).status, 'READY')
  assert.equal(mapApiArchive({ status: 'READY', error: null }, true).status, 'ERROR')
  assert.equal(mapApiArchive({ status: 'READY', ready: false, error: null }, true).status, 'ERROR')
  const ready = mapApiArchive({ status: 'READY', ready: true, error: null }, true)
  assert.equal(ready.status, 'READY')
  assert.equal(canDownloadFlashback(ready, false), false)
  assert.equal(mapApiArchive({ status: 'FAILED', error: 'Failed' }).status, 'ERROR')
  assert.equal(mapApiArchive({ status: 'UNAVAILABLE', error: null }).status, 'UNAVAILABLE')
})

test('история преобразуется и валидируется по reportId, ролям и UUID', () => {
  const report = mapApiReportDetail(apiDetail())
  const history = mapApiHistory(apiHistory())
  assert.equal(validateReportHistory(history, report), history)
  assert.equal(history.reporter.reports.items[0]?.otherPlayerName, 'Target')
  assert.equal(history.reporter.libertyBans.status, 'unconfigured')
  assert.equal(history.reported.libertyBans.status, 'unavailable')
  assert.equal(history.reported.siteRestrictions.items[0]?.title, 'chat')
})

test('поздняя история другой карточки и неверные UUID отклоняются', () => {
  const report = mapApiReportDetail(apiDetail())
  const otherReport = { ...report, id: 'another-report' }
  const history = mapApiHistory(apiHistory())
  assert.throws(() => validateReportHistory(history, otherReport), ReportHistoryValidationError)

  const wrongReporter = apiHistory()
  wrongReporter.reporter.player = { ...wrongReporter.reporter.player, uuid: reportedUuid }
  assert.throws(() => validateReportHistory(mapApiHistory(wrongReporter), report), ReportHistoryValidationError)

  const wrongReported = apiHistory()
  wrongReported.reported.player = { ...wrongReported.reported.player, uuid: reporterUuid }
  assert.throws(() => validateReportHistory(mapApiHistory(wrongReported), report), ReportHistoryValidationError)
})

test('неверная роль и non-ok source не превращаются в пустую историю', () => {
  const wrongRole = apiHistory()
  wrongRole.reporter.player = { ...wrongRole.reporter.player, role: 'reported' }
  assert.throws(() => mapApiHistory(wrongRole), ReportHistoryValidationError)

  const unavailable = apiHistory()
  unavailable.reported.reports = {
    status: 'unavailable',
    items: unavailable.reporter.reports.items,
    message: 'Failed',
  }
  const mapped = mapApiHistory(unavailable)
  assert.equal(mapped.reported.reports.status, 'unavailable')
  assert.deepEqual(mapped.reported.reports.items, [])
})
