import { ReviewBadge } from './ReportActions'
import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent, type MouseEvent } from 'react'
import { ApiError, isAbortError, toDisplayError } from '../../../api/http'
import type {
  AdminReportsDataSource,
  ReportListItemView,
  ReportListPersonView,
  ReportListResponse,
} from '../../../api/reports'
import { paths } from '../../../routes/paths'
import { pushUrl, replaceUrl, useSearch } from '../../../shared/navigation/history'
import AdminLink from '../AdminLink'
import FlashbackDownloadButton from './FlashbackDownloadButton'
import FlashbackStatus from './FlashbackStatus'
import { ReportIcon } from './ReportIcons'
import ReportStatusIndicator from './ReportStatusIndicator'
import { formatReportListDate, getPaginationPages } from './reportPresentation'
import {
  DEFAULT_REPORT_LIST_STATE,
  loadReportListContext,
  parseReportListState,
  reportDetailPath,
  reportListPath,
  reportListStateToQuery,
  saveReportListContext,
  type ReportListContext,
  type ReportListState,
} from './reportNavigation'

function PersonCell({ person }: { person: ReportListPersonView }) {
  const [failed, setFailed] = useState(false)
  return (
    <span className="reports-person-cell">
      {person.avatarUrl && !failed ? (
        <img src={person.avatarUrl} alt="" onError={() => setFailed(true)} />
      ) : (
        <span className="reports-person-avatar-fallback" aria-hidden="true">
          {person.nickname.slice(0, 2).toUpperCase()}
        </span>
      )}
      <strong title={person.nickname} data-long-name={person.nickname.length > 18 ? 'true' : 'false'}>{person.nickname}</strong>
    </span>
  )
}

function ReplayAction({
  token,
  source,
  item,
}: {
  token: string
  source: AdminReportsDataSource
  item: ReportListItemView
}) {
  return (
    <FlashbackDownloadButton
      token={token}
      source={source}
      reportId={item.id}
      flashback={item.flashback}
      compact
      confirmReady={item.flashback.ready === undefined ? async (signal) => {
        const detail = await source.getReport(token, item.id, signal)
        return detail.flashback.status === 'READY' && detail.flashback.ready !== false
      } : undefined}
      fallback={<FlashbackStatus flashback={item.flashback} />}
    />
  )
}

function ReportRow({
  token,
  source,
  item,
  state,
  onOpen,
}: {
  token: string
  source: AdminReportsDataSource
  item: ReportListItemView
  state: ReportListState
  onOpen: (item: ReportListItemView, state: ReportListState, newTab: boolean) => void
}) {
  const date = formatReportListDate(item.createdAt)
  const href = reportDetailPath(item.id, reportListPath(state))
  const open = (event: MouseEvent<HTMLTableRowElement>) => {
    if ((event.target as HTMLElement).closest('button, a, input, select, textarea, .reports-status-indicator')) return
    onOpen(item, state, event.metaKey || event.ctrlKey || event.shiftKey || event.altKey)
  }
  const keyboardOpen = (event: KeyboardEvent<HTMLTableRowElement>) => {
    if (event.key !== 'Enter' || (event.target as HTMLElement).closest('button, a, input, select, textarea, .reports-status-indicator')) return
    event.preventDefault()
    onOpen(item, state, event.metaKey || event.ctrlKey)
  }

  return (
    <tr
      className="reports-table-row"
      tabIndex={0}
      aria-label={`Открыть репорт ${item.id}`}
      data-href={href}
      onClick={open}
      onKeyDown={keyboardOpen}
      onAuxClick={(event) => {
        if (event.button === 1 && !(event.target as HTMLElement).closest('button, a, .reports-status-indicator')) {
          event.preventDefault()
          onOpen(item, state, true)
        }
      }}
    >
      <td className="reports-date-cell" data-label="Дата">
        <time dateTime={item.createdAt} title={date.title}>
          <span>{date.day}</span>
          <small>{date.time}</small>
        </time>
      </td>
      <td data-label="Автор"><PersonCell person={item.author} /></td>
      <td data-label="Указанный игрок"><PersonCell person={item.target} /></td>
      <td className="reports-reason-cell" data-label="Причина">
        <ReviewBadge status={item.reviewStatus} />
        <span title={item.reason}>{item.reason}</span>
        <small className="reports-row-map-secondary">{item.map} · {item.mode}</small>
      </td>
      <td className="reports-map-cell" data-label="Карта / режим"><strong>{item.map}</strong><small>{item.mode}</small></td>
      <td data-label="LittleMice">
        <span className="reports-lm-indicators">
          <ReportStatusIndicator check={item.reporterCheck} role="REPORTER" />
          <ReportStatusIndicator check={item.reportedCheck} role="REPORTED" />
        </span>
      </td>
      <td className="reports-replay-cell" data-label="Реплей"><ReplayAction token={token} source={source} item={item} /></td>
    </tr>
  )
}

function Pagination({
  state,
  response,
  onPageChange,
  onPerPageChange,
}: {
  state: ReportListState
  response: ReportListResponse
  onPageChange: (page: number) => void
  onPerPageChange: (perPage: number) => void
}) {
  const totalPages = Math.max(1, response.totalPages)
  const pages = getPaginationPages(state.page, totalPages)
  const start = response.items.length ? (state.page - 1) * state.perPage + 1 : 0
  const end = response.items.length ? start + response.items.length - 1 : 0

  return (
    <footer className="reports-list-footer">
      <span>Показано {start}–{end} из {response.total}</span>
      <label className="reports-page-size">
        На странице
        <select value={state.perPage} onChange={(event) => onPerPageChange(Number(event.target.value))} data-page-size>
          <option value={20}>20</option>
          <option value={50}>50</option>
          <option value={100}>100</option>
        </select>
      </label>
      <nav className="reports-pagination" aria-label="Страницы репортов">
        <button type="button" disabled={state.page <= 1} onClick={() => onPageChange(state.page - 1)} aria-label="Предыдущая страница">
          <ReportIcon name="left" size={16} />
        </button>
        {pages.map((page, index) => (
          <span key={page} className="reports-pagination-item">
            {index > 0 && page - pages[index - 1] > 1 ? <span>…</span> : null}
            <button
              type="button"
              className={state.page === page ? 'is-active' : ''}
              aria-current={state.page === page ? 'page' : undefined}
              onClick={() => onPageChange(page)}
            >
              {page}
            </button>
          </span>
        ))}
        <button type="button" disabled={state.page >= totalPages} onClick={() => onPageChange(state.page + 1)} aria-label="Следующая страница">
          <ReportIcon name="right" size={16} />
        </button>
      </nav>
    </footer>
  )
}

export default function AdminReportsList({ token, source }: { token: string; source: AdminReportsDataSource }) {
  const search = useSearch()
  const parsedState = useMemo(() => parseReportListState(search), [search])
  const filtersEnabled = source.kind === 'fixtures' || source.supportsListFilters === true
  const state = useMemo<ReportListState>(() => filtersEnabled ? parsedState : {
    ...parsedState,
    q: '',
    period: 'all',
    materials: 'all',
    replay: 'all',
    sort: 'desc',
  }, [filtersEnabled, parsedState])
  const [retryKey, setRetryKey] = useState(0)
  const [response, setResponse] = useState<ReportListResponse | null>(null)
  const [error, setError] = useState('')
  const [denied, setDenied] = useState(false)
  const [loading, setLoading] = useState(true)
  const [searchInput, setSearchInput] = useState(state.q)
  const [filtersOpen, setFiltersOpen] = useState(false)
  const [initialContext] = useState<ReportListContext | null>(() => loadReportListContext())
  const previousQuery = useRef<string | null>(null)
  const initialScrollRestored = useRef(false)
  const responseRef = useRef<ReportListResponse | null>(null)
  const requestController = useRef<AbortController | null>(null)
  responseRef.current = response

  const updateState = useCallback((next: ReportListState, replace = false) => {
    const path = reportListPath(next)
    if (replace) replaceUrl(path)
    else pushUrl(path)
  }, [])

  useEffect(() => {
    if (!filtersEnabled && JSON.stringify(parsedState) !== JSON.stringify(state)) {
      replaceUrl(reportListPath(state))
    }
  }, [filtersEnabled, parsedState, state])

  useEffect(() => setSearchInput(state.q), [state.q])

  useEffect(() => {
    if (!filtersEnabled || searchInput === state.q) return
    const timer = window.setTimeout(() => {
      updateState({ ...state, q: searchInput, page: 1 })
    }, 300)
    return () => window.clearTimeout(timer)
  }, [filtersEnabled, searchInput, state, updateState])

  useEffect(() => {
    requestController.current?.abort()
    const controller = new AbortController()
    requestController.current = controller
    const queryKey = JSON.stringify(state)
    const previous = previousQuery.current
    const queryChanged = previous !== null && previous !== queryKey
    previousQuery.current = queryKey
    let frame = 0

    const run = async () => {
      setLoading(true)
      setResponse(null)
      setError('')
      setDenied(false)
      try {
        const loaded = await source.listReports(token, reportListStateToQuery(state), controller.signal)
        if (controller.signal.aborted) return
        if (loaded.totalPages > 0 && state.page > loaded.totalPages) {
          replaceUrl(reportListPath({ ...state, page: loaded.totalPages }))
          return
        }

        const shouldRestoreInitialScroll = Boolean(
          initialContext
          && !initialScrollRestored.current
          && JSON.stringify(initialContext.state) === JSON.stringify(state),
        )
        if (shouldRestoreInitialScroll) initialScrollRestored.current = true
        const scrollY = shouldRestoreInitialScroll
          ? initialContext?.scrollY ?? 0
          : queryChanged
            ? 0
            : window.scrollY
        const context: ReportListContext = {
          state,
          ids: loaded.items.map((item) => item.id),
          total: loaded.total,
          totalPages: loaded.totalPages,
          scrollY,
        }
        saveReportListContext(context)
        setResponse(loaded)
        frame = window.requestAnimationFrame(() => window.scrollTo({ top: scrollY }))
      } catch (cause) {
        if (controller.signal.aborted || isAbortError(cause)) return
        setDenied(cause instanceof ApiError && cause.isAuthError())
        setError(toDisplayError(cause, 'Не удалось загрузить репорты.'))
      } finally {
        if (!controller.signal.aborted) setLoading(false)
      }
    }
    void run()
    return () => {
      controller.abort()
      if (requestController.current === controller) requestController.current = null
      if (frame) window.cancelAnimationFrame(frame)
    }
  }, [initialContext, retryKey, source, state, token])

  const openReport = (item: ReportListItemView, currentState: ReportListState, newTab: boolean) => {
    const current = responseRef.current
    if (current) {
      saveReportListContext({
        state: currentState,
        ids: current.items.map((entry) => entry.id),
        total: current.total,
        totalPages: current.totalPages,
        scrollY: window.scrollY,
      })
    }
    const href = reportDetailPath(item.id, reportListPath(currentState))
    if (newTab) window.open(href, '_blank', 'noopener,noreferrer')
    else pushUrl(href)
  }

  const changePage = (page: number) => updateState({ ...state, page: Math.max(1, page) })
  const changeFilters = (next: Partial<ReportListState>) => updateState({ ...state, ...next, page: 1 })
  const hasActiveFilters = Boolean(
    searchInput || state.q || state.period !== 'all' || state.materials !== 'all' || state.replay !== 'all' || state.sort !== 'desc',
  )
  const activeFilterCount = [
    Boolean(state.q),
    state.period !== 'all',
    state.materials !== 'all',
    state.replay !== 'all',
    state.sort !== 'desc',
  ].filter(Boolean).length
  const resetFilters = () => {
    const next = { ...DEFAULT_REPORT_LIST_STATE, perPage: state.perPage }
    setSearchInput('')
    if (reportListPath(next) === reportListPath(state)) setRetryKey((current) => current + 1)
    else updateState(next)
  }

  return (
    <div className="reports-page reports-list-page">
      <header className="reports-list-header">
        <AdminLink className="reports-back-link" href={paths.admin}>
          <ReportIcon name="left" size={16} /> Админка
        </AdminLink>
        <h1>Репорты{response ? <span>{response.total}</span> : null}</h1>
        <button type="button" className="reports-icon-button" disabled={loading} onClick={() => setRetryKey((current) => current + 1)} title="Обновить">
          <ReportIcon name="refresh" size={17} className={loading ? 'is-spinning' : undefined} />
          <span>Обновить</span>
        </button>
      </header>

      {filtersEnabled ? (
        <section className="reports-filter-bar" aria-label="Фильтры репортов">
          <label className="reports-search-field">
            <ReportIcon name="search" size={17} />
            <input
              value={searchInput}
              maxLength={128}
              placeholder="Ник автора, цели или ID"
              onChange={(event) => {
                setError('')
                setDenied(false)
                setLoading(true)
                setSearchInput(event.target.value)
              }}
            />
          </label>
          <button
            type="button"
            className="reports-filter-toggle"
            aria-expanded={filtersOpen}
            aria-controls="reports-filter-panel"
            aria-label={`Фильтры, активных: ${activeFilterCount}`}
            onClick={() => setFiltersOpen((current) => !current)}
          >
            Фильтры{activeFilterCount > 0 ? <span>{activeFilterCount}</span> : null}
          </button>
          <div id="reports-filter-panel" className={`reports-filter-panel ${filtersOpen ? 'is-open' : ''}`}>
            <label><span>Период</span><select value={state.period} onChange={(event) => changeFilters({ period: event.target.value })}><option value="all">Все</option><option value="today">Сегодня</option><option value="yesterday">Вчера</option><option value="week">7 дней</option></select></label>
            <label><span>Материалы</span><select value={state.materials} onChange={(event) => changeFilters({ materials: event.target.value })}><option value="all">Все</option><option value="ready">Доступны</option><option value="partial">Частично</option><option value="unavailable">Недоступны</option></select></label>
            <label><span>Реплей</span><select value={state.replay} onChange={(event) => changeFilters({ replay: event.target.value })}><option value="all">Все</option><option value="PENDING">Ожидание</option><option value="PROCESSING">Обработка</option><option value="READY">Готов</option><option value="FAILED">Ошибка</option><option value="UNAVAILABLE">Недоступен</option></select></label>
            <label><span>Сортировка</span><select value={state.sort} onChange={(event) => changeFilters({ sort: event.target.value as ReportListState['sort'] })}><option value="desc">Сначала новые</option><option value="asc">Сначала старые</option></select></label>
            <button type="button" className="reports-reset-button" disabled={!hasActiveFilters} onClick={resetFilters}>Сбросить</button>
          </div>
        </section>
      ) : null}
      {source.kind === 'fixtures' ? <p className="reports-demo-notice">Демонстрационный режим: вымышленные жалобы и изображения.</p> : null}

      {loading ? <div className="reports-loading" role="status">Загрузка репортов…</div> : null}
      {error ? (
        <div className="reports-error-panel" role="alert">
          <strong>{denied ? 'Доступ запрещен' : 'Не удалось загрузить репорты'}</strong>
          <span>{error}</span>
          <button type="button" className="btn btn-sm" onClick={() => setRetryKey((current) => current + 1)}>Повторить</button>
        </div>
      ) : null}
      {!loading && !error && response?.items.length === 0 ? <div className="reports-empty">Репорты не найдены.</div> : null}

      {response && response.items.length > 0 ? (
        <>
          <div className="reports-table-wrapper">
            <table className="reports-table">
              <thead><tr><th>Дата</th><th>Автор</th><th>Указанный игрок</th><th>Причина</th><th>Карта / режим</th><th>LM</th><th>Реплей</th></tr></thead>
              <tbody>
                {response.items.map((item) => (
                  <ReportRow key={item.id} token={token} source={source} item={item} state={state} onOpen={openReport} />
                ))}
              </tbody>
            </table>
          </div>
          <Pagination
            state={state}
            response={response}
            onPageChange={changePage}
            onPerPageChange={(perPage) => updateState({ ...state, page: 1, perPage })}
          />
        </>
      ) : null}
    </div>
  )
}
