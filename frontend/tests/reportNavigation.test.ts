import assert from 'node:assert/strict'
import test from 'node:test'
import {
  DEFAULT_REPORT_LIST_STATE,
  boundaryReportId,
  getReportNeighborTarget,
  listPathFromDetailSearch,
  loadReportListContext,
  parseReportListState,
  reportDetailPath,
  reportListPath,
  serializeReportListState,
  saveReportListContext,
  type ReportListContext,
} from '../src/components/admin/reports/reportNavigation.js'

test('состояние списка читается и сохраняется в URL', () => {
  const state = parseReportListState('?page=3&perPage=50&q=Demo&period=today&materials=ready&replay=ready&sort=asc')
  assert.deepEqual(state, {
    page: 3,
    perPage: 50,
    q: 'Demo',
    period: 'today',
    materials: 'ready',
    replay: 'READY',
    sort: 'asc',
  })
  const serialized = serializeReportListState(state)
  assert.deepEqual(parseReportListState(serialized), state)
  assert.equal(reportListPath(state), `/admin/reports${serialized}`)
})

test('некорректные page и perPage заменяются безопасными значениями', () => {
  assert.deepEqual(parseReportListState('?page=-2&perPage=13&sort=unknown'), DEFAULT_REPORT_LIST_STATE)
})

test('ссылка карточки сохраняет контекст списка', () => {
  const listPath = reportListPath({ ...DEFAULT_REPORT_LIST_STATE, page: 2, perPage: 50 })
  const detailPath = reportDetailPath('report-1', listPath)
  assert.equal(listPathFromDetailSearch(detailPath.slice(detailPath.indexOf('?'))), listPath)
  assert.equal(
    listPathFromDetailSearch('?from=/admin/reports-evil'),
    reportListPath(DEFAULT_REPORT_LIST_STATE),
  )
})

test('previous/next работают внутри страницы и на её границах', () => {
  const context: ReportListContext = {
    state: { ...DEFAULT_REPORT_LIST_STATE, page: 2 },
    ids: ['a', 'b', 'c'],
    total: 6,
    totalPages: 3,
    scrollY: 0,
  }
  assert.deepEqual(getReportNeighborTarget(context, 'b', 'previous'), { kind: 'report', reportId: 'a' })
  assert.deepEqual(getReportNeighborTarget(context, 'b', 'next'), { kind: 'report', reportId: 'c' })
  assert.deepEqual(getReportNeighborTarget(context, 'a', 'previous'), { kind: 'page', page: 1 })
  assert.deepEqual(getReportNeighborTarget(context, 'c', 'next'), { kind: 'page', page: 3 })
  assert.deepEqual(getReportNeighborTarget(context, 'missing', 'next'), null)
  assert.equal(boundaryReportId(['a', 'b', 'c'], 'previous'), 'c')
  assert.equal(boundaryReportId(['a', 'b', 'c'], 'next'), 'a')
})

test('контекст возврата сохраняет фильтры и позицию прокрутки', () => {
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
    const state = {
      ...DEFAULT_REPORT_LIST_STATE,
      page: 2,
      q: 'Demo',
      period: 'today',
      materials: 'partial',
      replay: 'PROCESSING',
      sort: 'asc' as const,
    }
    saveReportListContext({ state, ids: ['a'], total: 1, totalPages: 1, scrollY: 420 })
    const loaded = loadReportListContext()
    assert.deepEqual(loaded?.state, state)
    assert.equal(loaded?.scrollY, 420)
  } finally {
    if (descriptor) Object.defineProperty(globalThis, 'window', descriptor)
    else delete (globalThis as { window?: unknown }).window
  }
})

test('на внешних границах навигация отключена', () => {
  const context: ReportListContext = {
    state: DEFAULT_REPORT_LIST_STATE,
    ids: ['only'],
    total: 1,
    totalPages: 1,
    scrollY: 0,
  }
  assert.equal(getReportNeighborTarget(context, 'only', 'previous'), null)
  assert.equal(getReportNeighborTarget(context, 'only', 'next'), null)
})
