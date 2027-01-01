import assert from 'node:assert/strict'
import test from 'node:test'
import { ApiError, isAbortError } from '../src/api/http.js'
import type {
  ReportApiDetailResponse,
  ReportApiHistoryResponse,
  ReportApiListItemResponse,
  ReportApiListResponse,
} from '../src/api/reportApiMapper.js'
import {
  adminReportsDataSource,
  createAdminReportsDataSource,
  type ReportsApiClient,
} from '../src/api/reportsApi.js'
import { createLatestTaskGate } from '../src/components/admin/reports/latestTaskGate.js'

const token = 'isolated-test-token'

function deferred<T = void>() {
  let resolve!: (value: T | PromiseLike<T>) => void
  let reject!: (cause: unknown) => void
  const promise = new Promise<T>((resolvePromise, rejectPromise) => {
    resolve = resolvePromise
    reject = rejectPromise
  })
  return { promise, resolve, reject }
}

function listItem(index: number, withChecks: boolean): ReportApiListItemResponse {
  const reporterUuid = `reporter-${index}`
  const reportedUuid = `reported-${index}`
  return {
    id: `report-${index}`,
    matchId: `match-${index}`,
    submittedAt: '2027-01-01T10:15:00.000Z',
    map: 'Map',
    mode: 'Mode',
    reason: 'Reason',
    reporter: { uuid: reporterUuid, name: `Author ${index}`, team: 'Blue', role: 'reporter' },
    reported: { uuid: reportedUuid, name: `Target ${index}`, team: 'Red', role: 'reported' },
    archiveStatus: 'PROCESSING',
    ...(withChecks ? {
      checks: [
        {
          role: 'reporter',
          playerUuid: reporterUuid,
          deliveryStatus: 'ACCEPTED',
          materialsStatus: 'READY',
          littlemiceStatus: 'passed',
        },
        {
          role: 'reported',
          playerUuid: reportedUuid,
          deliveryStatus: 'BUSY',
          materialsStatus: 'UNAVAILABLE',
          littlemiceStatus: null,
        },
      ],
    } : {}),
  }
}

function listResponse(withChecks: boolean, count = 20): ReportApiListResponse {
  return {
    items: Array.from({ length: count }, (_, index) => listItem(index + 1, withChecks)),
    total: count,
    page: 1,
    perPage: 20,
    totalPages: 1,
  }
}

function historyResponse(): ReportApiHistoryResponse {
  const player = (role: 'reporter' | 'reported') => ({
    uuid: `${role}-1`,
    name: role,
    team: 'Blue',
    role,
  })
  const empty = { status: 'ok', items: [] }
  return {
    reportId: 'report-1',
    reporter: {
      player: player('reporter'),
      reports: empty,
      site: empty,
      libertybans: { status: 'unconfigured', items: [], message: 'Not configured' },
    },
    reported: {
      player: player('reported'),
      reports: empty,
      site: empty,
      libertybans: { status: 'unavailable', items: [], message: 'Unavailable' },
    },
  }
}

function clientHarness(withChecks: boolean) {
  const calls = { list: 0, detail: 0, history: 0, download: 0 }
  const client: ReportsApiClient = {
    async listReports() {
      calls.list += 1
      return listResponse(withChecks)
    },
    async getReport(): Promise<ReportApiDetailResponse> {
      calls.detail += 1
      throw new Error('Detail must not be requested for list rows')
    },
    async getHistory() {
      calls.history += 1
      return historyResponse()
    },
  }
  return { calls, client }
}

test('20 строк с compact checks требуют один list-запрос и ноль карточек', async () => {
  const { calls, client } = clientHarness(true)
  const source = createAdminReportsDataSource(client)
  const response = await source.listReports(token, { page: 1, perPage: 20 })

  assert.equal(calls.list, 1)
  assert.equal(calls.detail, 0)
  assert.equal(response.items.length, 20)
  assert.equal(response.items[0]?.reporterCheck.status, 'PASSED')
  assert.equal(response.items[0]?.reportedCheck.status, 'BUSY')
})

test('20 строк старого ответа требуют один запрос и marked DETAIL_REQUIRED', async () => {
  const { calls, client } = clientHarness(false)
  const source = createAdminReportsDataSource(client)
  const response = await source.listReports(token, { page: 1, perPage: 20 })

  assert.equal(calls.list, 1)
  assert.equal(calls.detail, 0)
  assert.equal(response.items.length, 20)
  assert.ok(response.items.every((item) => item.reporterCheck.status === 'DETAIL_REQUIRED'))
  assert.ok(response.items.every((item) => item.reportedCheck.status === 'DETAIL_REQUIRED'))
})

test('403 списка пробрасывается без запросов карточек и подмены данных', async () => {
  const { calls, client } = clientHarness(true)
  const error = new ApiError({ kind: 'http', status: 403, message: 'Forbidden' })
  client.listReports = async () => {
    calls.list += 1
    throw error
  }
  const source = createAdminReportsDataSource(client)

  await assert.rejects(source.listReports(token, { page: 1, perPage: 20 }), (cause) => cause === error)
  assert.equal(calls.list, 1)
  assert.equal(calls.detail, 0)
})

test('история обеих сторон загружается одним запросом', async () => {
  const { calls, client } = clientHarness(true)
  const source = createAdminReportsDataSource(client)
  const history = await source.getHistory(token, 'report-1')

  assert.equal(calls.history, 1)
  assert.equal(calls.list, 0)
  assert.equal(calls.detail, 0)
  assert.equal(history.reporter.reports.status, 'ok')
  assert.equal(history.reported.reports.status, 'ok')
  assert.equal(history.reporter.libertyBans.status, 'unconfigured')
  assert.equal(history.reported.libertyBans.status, 'unavailable')
})

test('401 истории не скрывается и не создаёт повторных запросов', async () => {
  const { calls, client } = clientHarness(true)
  const error = new ApiError({ kind: 'http', status: 401, message: 'Unauthorized' })
  client.getHistory = async () => {
    calls.history += 1
    throw error
  }
  const source = createAdminReportsDataSource(client)

  await assert.rejects(source.getHistory(token, 'report-1'), (cause) => cause === error)
  assert.equal(calls.history, 1)
})

test('чтение списка, карточки и истории не инициирует скачивание ZIP', async () => {
  const { calls, client } = clientHarness(true)
  client.downloadFlashback = async () => {
    calls.download += 1
    return new Blob()
  }
  const source = createAdminReportsDataSource(client)

  await source.listReports(token, { page: 1, perPage: 20 })
  await assert.rejects(source.getReport(token, 'report-1'))
  await source.getHistory(token, 'report-1')
  assert.equal(calls.download, 0)
})

test('ZIP GET использует авторизацию и не сохраняет ошибку или JSON как архив', async () => {
  const originalFetch = globalThis.fetch
  const calls: Array<{ url: string; authorization: string | null }> = []
  const responses = [
    new Response(new Uint8Array([0x50, 0x4b, 0x05, 0x06]), {
      status: 200,
      headers: { 'Content-Type': 'application/zip', 'Content-Length': '4' },
    }),
    new Response('{}', { status: 200, headers: { 'Content-Type': 'application/json' } }),
    new Response(JSON.stringify({ error: 'Not ready' }), {
      status: 409,
      headers: { 'Content-Type': 'application/json' },
    }),
  ]
  globalThis.fetch = async (input, init) => {
    calls.push({
      url: String(input),
      authorization: new Headers(init?.headers).get('authorization'),
    })
    return responses.shift()!
  }

  try {
    const progress: Array<{ loaded: number; total: number | null }> = []
    const blob = await adminReportsDataSource.downloadFlashback!(token, 'report/1', undefined, (next) => progress.push(next))
    assert.equal(blob.type, 'application/zip')
    assert.deepEqual(progress[0], { loaded: 0, total: 4 })
    assert.deepEqual(progress.at(-1), { loaded: 4, total: 4 })
    await assert.rejects(adminReportsDataSource.downloadFlashback!(token, 'report-2'), /файл не сохранён/)
    await assert.rejects(
      adminReportsDataSource.downloadFlashback!(token, 'report-3'),
      (cause) => cause instanceof ApiError && cause.status === 409,
    )
    assert.deepEqual(calls.map((call) => call.url), [
      '/api/admin/reports/report%2F1/archive',
      '/api/admin/reports/report-2/archive',
      '/api/admin/reports/report-3/archive',
    ])
    assert.ok(calls.every((call) => call.authorization === `Bearer ${token}`))
  } finally {
    globalThis.fetch = originalFetch
  }
})

test('ZIP GET различает серверные 401/403/404/409/503', async () => {
  const originalFetch = globalThis.fetch
  try {
    for (const status of [401, 403, 404, 409, 503]) {
      globalThis.fetch = async () => new Response(JSON.stringify({ error: `Status ${status}` }), {
        status,
        headers: { 'Content-Type': 'application/json' },
      })
      await assert.rejects(
        adminReportsDataSource.downloadFlashback!(token, `report-${status}`),
        (cause) => cause instanceof ApiError && cause.status === status,
      )
    }
  } finally {
    globalThis.fetch = originalFetch
  }
})

test('отмена во время чтения JSON истории сохраняет AbortError', async () => {
  const originalFetch = globalThis.fetch
  const controller = new AbortController()
  const started = deferred()
  let rejectJson!: (cause: unknown) => void
  const jsonBody = new Promise<unknown>((_, reject) => {
    rejectJson = reject
  })

  globalThis.fetch = async (_input, init) => {
    const signal = init?.signal
    if (!signal) throw new Error('AbortSignal was not forwarded to fetch')
    const response = new Response('{}', {
      status: 200,
      headers: { 'Content-Type': 'application/json' },
    })
    Object.defineProperty(response, 'json', {
      value: () => {
        started.resolve()
        return jsonBody
      },
    })
    signal.addEventListener('abort', () => rejectJson(new DOMException('Aborted', 'AbortError')), { once: true })
    return response
  }

  try {
    const pending = adminReportsDataSource.getHistory(token, 'report-json', controller.signal)
    await started.promise
    controller.abort()
    await assert.rejects(pending, (cause) => isAbortError(cause))
  } finally {
    controller.abort()
    globalThis.fetch = originalFetch
  }
})

test('отмена во время чтения Blob даёт stale и позволяет повторить ZIP', async () => {
  const originalFetch = globalThis.fetch
  const gate = createLatestTaskGate()
  const started = deferred()
  let rejectBlob!: (cause: unknown) => void
  let firstSignal: AbortSignal | null | undefined
  let failFirst = true

  globalThis.fetch = async (_input, init) => {
    const signal = init?.signal
    if (!signal) throw new Error('AbortSignal was not forwarded to fetch')
    if (failFirst) {
      failFirst = false
      firstSignal = signal
      const response = new Response(null, {
        status: 200,
        headers: { 'Content-Type': 'application/zip' },
      })
      const blobBody = new Promise<Blob>((_, reject) => {
        rejectBlob = reject
      })
      Object.defineProperty(response, 'blob', {
        value: () => {
          started.resolve()
          return blobBody
        },
      })
      signal.addEventListener('abort', () => rejectBlob(new DOMException('Aborted', 'AbortError')), { once: true })
      return response
    }
    return new Response(new Uint8Array([0x50, 0x4b, 0x05, 0x06]), {
      status: 200,
      headers: { 'Content-Type': 'application/zip' },
    })
  }

  try {
    const pending = gate.run((signal) => adminReportsDataSource.downloadFlashback!(token, 'report-abort', signal))
    await started.promise
    gate.invalidate()
    assert.deepEqual(await pending, { status: 'stale' })
    assert.equal(firstSignal?.aborted, true)

    const retry = await gate.run((signal) => adminReportsDataSource.downloadFlashback!(token, 'report-retry', signal))
    if (retry.status !== 'completed') throw new Error(`Unexpected retry result: ${retry.status}`)
    assert.equal(retry.value.type, 'application/zip')
  } finally {
    gate.invalidate()
    globalThis.fetch = originalFetch
  }
})

test('A0 list и navigation передают фильтры, авторизацию и signal', async () => {
  const originalFetch = globalThis.fetch
  const controller = new AbortController()
  const calls: Array<{ url: string; authorization: string | null; signal: AbortSignal | null | undefined }> = []
  const responses = [
    new Response(JSON.stringify({ items: [], total: 0, page: 2, perPage: 50, totalPages: 0 }), {
      status: 200,
      headers: { 'Content-Type': 'application/json' },
    }),
    new Response(JSON.stringify({ previousId: null, nextId: null }), {
      status: 200,
      headers: { 'Content-Type': 'application/json' },
    }),
  ]
  globalThis.fetch = async (input, init) => {
    calls.push({
      url: String(input),
      authorization: new Headers(init?.headers).get('authorization'),
      signal: init?.signal,
    })
    return responses.shift()!
  }

  const filters = {
    q: ' Demo ',
    from: '2027-01-01T00:00:00.000Z',
    to: '2027-01-02T00:00:00.000Z',
    materials: 'partial' as const,
    archiveStatus: 'PROCESSING' as const,
    sort: 'asc' as const,
  }

  try {
    assert.equal(adminReportsDataSource.supportsListFilters, true)
    assert.equal(adminReportsDataSource.supportsNavigation, true)
    await adminReportsDataSource.listReports(token, {
      page: 2,
      perPage: 50,
      ...filters,
    }, controller.signal)
    await adminReportsDataSource.getReportNavigation!(token, 'report/1', filters, controller.signal)

    assert.equal(calls.length, 2)
    const listUrl = new URL(calls[0]!.url, 'http://localhost')
    assert.equal(listUrl.pathname, '/api/admin/reports')
    assert.equal(listUrl.searchParams.get('page'), '2')
    assert.equal(listUrl.searchParams.get('perPage'), '50')
    assert.equal(listUrl.searchParams.get('q'), 'Demo')
    assert.equal(listUrl.searchParams.get('from'), filters.from)
    assert.equal(listUrl.searchParams.get('to'), filters.to)
    assert.equal(listUrl.searchParams.get('materials'), 'partial')
    assert.equal(listUrl.searchParams.get('archiveStatus'), 'PROCESSING')
    assert.equal(listUrl.searchParams.get('sort'), 'asc')

    const navigationUrl = new URL(calls[1]!.url, 'http://localhost')
    assert.equal(navigationUrl.pathname, '/api/admin/reports/report%2F1/navigation')
    assert.equal(navigationUrl.searchParams.get('page'), null)
    assert.equal(navigationUrl.searchParams.get('perPage'), null)
    assert.equal(navigationUrl.searchParams.get('q'), 'Demo')
    assert.equal(navigationUrl.searchParams.get('archiveStatus'), 'PROCESSING')
    assert.ok(calls.every((call) => call.authorization === `Bearer ${token}`))
    assert.ok(calls.every((call) => call.signal === controller.signal))
  } finally {
    globalThis.fetch = originalFetch
  }
})
