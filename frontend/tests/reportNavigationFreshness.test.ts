import assert from 'node:assert/strict'
import test from 'node:test'
import type {
  AdminReportsDataSource,
  ReportListFilters,
} from '../src/api/reports.js'
import {
  getFreshReportNeighborId,
  getReportNavigationCandidate,
  listPathFromDetailSearch,
  loadReportListContext,
  reportDetailPath,
  reportListPath,
  saveReportListContext,
  DEFAULT_REPORT_LIST_STATE,
} from '../src/components/admin/reports/reportNavigation.js'

const token = 'isolated-test-token'
const ids = Array.from({ length: 30 }, (_, index) => `R${index + 1}`)
const query: ReportListFilters = {
  q: 'active',
  from: '2027-01-01T00:00:00.000Z',
  to: '2027-02-01T00:00:00.000Z',
  materials: 'ready',
  archiveStatus: 'READY',
  sort: 'desc',
}

function selectionSource(initialIds: string[]) {
  let currentIds = initialIds
  const calls = { list: 0, navigation: 0 }
  let lastQuery: ReportListFilters | undefined
  const source: AdminReportsDataSource = {
    kind: 'api',
    supportsListFilters: true,
    supportsNavigation: true,
    async listReports() {
      calls.list += 1
      throw new Error('Stale list fallback must not be used')
    },
    async getReport() {
      throw new Error('Not used')
    },
    async getHistory() {
      throw new Error('Not used')
    },
    async getReportNavigation(_token, reportId, filters) {
      calls.navigation += 1
      lastQuery = filters
      const index = currentIds.indexOf(reportId)
      if (index < 0) return { previousId: null, nextId: null }
      return {
        previousId: currentIds[index - 1] ?? null,
        nextId: currentIds[index + 1] ?? null,
      }
    },
  }
  return {
    source,
    calls,
    setIds(next: string[]) { currentIds = next },
    getQuery() { return lastQuery },
  }
}

test('после вставки нового репорта next открывает R21, previous — R19', async () => {
  const { source, calls, setIds, getQuery } = selectionSource(ids)
  setIds(['R0', ...ids])

  assert.equal(await getFreshReportNeighborId(source, token, 'R20', query, 'next'), 'R21')
  assert.equal(await getFreshReportNeighborId(source, token, 'R20', query, 'previous'), 'R19')
  assert.equal(calls.navigation, 2)
  assert.equal(calls.list, 0)
  assert.deepEqual(getQuery(), query)
})

test('после удаления первого репорта next остаётся R21, а не R22; previous — R19', async () => {
  const { source, calls, setIds } = selectionSource(ids)
  setIds(ids.slice(1))

  assert.equal(await getFreshReportNeighborId(source, token, 'R20', query, 'next'), 'R21')
  assert.equal(await getFreshReportNeighborId(source, token, 'R20', query, 'previous'), 'R19')
  assert.equal(calls.navigation, 2)
  assert.equal(calls.list, 0)
})

test('отсутствие текущего репорта в выборке не использует устаревший контекст', async () => {
  const { source, calls, setIds } = selectionSource(ids)
  setIds(ids.filter((id) => id !== 'R20'))

  assert.equal(await getFreshReportNeighborId(source, token, 'R20', query, 'next'), null)
  assert.equal(await getFreshReportNeighborId(source, token, 'R20', query, 'previous'), null)
  assert.equal(calls.navigation, 2)
  assert.equal(calls.list, 0)
})

test('повтор currentReportId в ответе API исключается в обе стороны', () => {
  assert.equal(getReportNavigationCandidate({ previousId: 'R20', nextId: 'R20' }, 'next', 'R20'), null)
  assert.equal(getReportNavigationCandidate({ previousId: 'R20', nextId: 'R20' }, 'previous', 'R20'), null)
  assert.equal(getReportNavigationCandidate({ previousId: 'R19', nextId: 'R21' }, 'next', 'R20'), 'R21')
  assert.equal(getReportNavigationCandidate({ previousId: 'R19', nextId: 'R21' }, 'previous', 'R20'), 'R19')
})

test('API-переход сохраняет return path, фильтры и позицию прокрутки', async () => {
  const descriptor = Object.getOwnPropertyDescriptor(globalThis, 'window')
  const values = new Map<string, string>()
  Object.defineProperty(globalThis, 'window', {
    configurable: true,
    value: {
      sessionStorage: {
        getItem: (key: string) => values.get(key) ?? null,
        setItem: (key: string, value: string) => values.set(key, value),
      },
    },
  })

  try {
    const state = { ...DEFAULT_REPORT_LIST_STATE, q: 'active', sort: 'desc' as const }
    const listPath = reportListPath(state)
    saveReportListContext({ state, ids, total: 30, totalPages: 2, scrollY: 420 })
    const { source, setIds } = selectionSource(ids)
    setIds(['R0', ...ids])
    const adjacentId = await getFreshReportNeighborId(source, token, 'R20', query, 'next')
    assert.equal(adjacentId, 'R21')

    const detailPath = reportDetailPath(adjacentId!, listPath)
    assert.equal(listPathFromDetailSearch(detailPath.slice(detailPath.indexOf('?'))), listPath)
    assert.equal(loadReportListContext()?.scrollY, 420)
    assert.deepEqual(loadReportListContext()?.state, state)
  } finally {
    if (descriptor) Object.defineProperty(globalThis, 'window', descriptor)
    else delete (globalThis as { window?: unknown }).window
  }
})
