import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { ApiError, authHeaders, isAbortError, request, toDisplayError } from '../../../api/http'
import type {
  AdminReportsDataSource,
  ReportDetailView,
  ReportHistoryView,
} from '../../../api/reports'
import { validateReportHistory } from '../../../api/reportApiMapper'
import { pushUrl, useSearch } from '../../../shared/navigation/history'
import AdminLink from '../AdminLink'
import FlashbackDownloadButton from './FlashbackDownloadButton'
import FlashbackStatus from './FlashbackStatus'
import CopyButton from './CopyButton'
import { ReportIcon } from './ReportIcons'
import ReportImageViewer from './ReportImageViewer'
import ReportParticipantCard from './ReportParticipantCard'
import ReportTechnicalInfo from './ReportTechnicalInfo'
import { ReportDecision, PlayerActions, type PunishmentJob } from './ReportActions'
import { useReportImageGalleries } from './reportImages'
import {
  formatReportDateTime,
  formatShortReportId,
  shouldPollFlashback,
} from './reportPresentation'
import {
  boundaryReportId,
  getFreshReportNeighborId,
  getReportNeighborTarget,
  listPathFromDetailSearch,
  loadReportListContext,
  parseReportListState,
  reportDetailPath,
  reportListPath,
  reportListStateToQuery,
  saveReportListContext,
  type ReportListContext,
} from './reportNavigation'

type Direction = 'previous' | 'next'
type ViewerState = { participantIndex: 0 | 1; imageIndex: number }

function isEditableTarget(target: EventTarget | null) {
  if (!(target instanceof HTMLElement)) return false
  return target.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName)
}

function ReportDetailContent({
  report,
  token,
  source,
  listPath,
  history,
  historyLoading,
  historyError,
  onRetryHistory,
  onRefresh,
  refreshing,
  previousDisabled,
  nextDisabled,
  onNavigate,
  navigationError,
  reportIds,
}: {
  report: ReportDetailView
  reportIds: readonly string[]
  token: string
  source: AdminReportsDataSource
  listPath: string
  history: ReportHistoryView | null
  historyLoading: boolean
  historyError: string
  onRetryHistory: () => void
  onRefresh: () => void
  refreshing: boolean
  previousDisabled: boolean
  nextDisabled: boolean
  onNavigate: (direction: Direction) => void
  navigationError: string
}) {
  const galleries = useReportImageGalleries(token, report)
  const [jobs, setJobs] = useState<PunishmentJob[]>([])
  const [jobError, setJobError] = useState(false)
  const [jobsVersion, setJobsVersion] = useState(0)
  const pending = jobs.some(job => job.status === 'PENDING' || job.status === 'CLAIMED')
  const applied = jobs.filter(job => job.status === 'APPLIED').length
  const previousApplied = useRef(0)

  useEffect(() => {
    if (applied > previousApplied.current) onRetryHistory()
    previousApplied.current = applied
  }, [applied, onRetryHistory])

  useEffect(() => {
    if (source.kind !== 'api') return
    const controller = new AbortController()
    let timer: number | undefined
    const load = async () => {
      try {
        const items = await request<PunishmentJob[]>('/api/admin/reports/' + encodeURIComponent(report.id) + '/punishment', {
          headers: authHeaders(token), signal: controller.signal,
        })
        if (controller.signal.aborted) return
        setJobError(false)
        setJobs(items)
        if (items.some(job => job.status === 'PENDING' || job.status === 'CLAIMED')) {
          timer = window.setTimeout(load, 1500)
        }
      } catch {
        if (controller.signal.aborted) return
        setJobError(true)
        timer = window.setTimeout(load, 5000)
      }
    }
    void load()
    return () => { controller.abort(); window.clearTimeout(timer) }
  }, [source.kind, token, report, jobsVersion])
  const [viewer, setViewer] = useState<ViewerState | null>(null)
  const [mobileParticipant, setMobileParticipant] = useState<0 | 1>(0)
  const [reasonExpanded, setReasonExpanded] = useState(false)
  const reasonExpandable = report.reason.length > 320 || report.reason.split('\n').length > 5

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (viewer || isEditableTarget(event.target)) return
      if (event.key === 'ArrowLeft') {
        event.preventDefault()
        onNavigate('previous')
      }
      if (event.key === 'ArrowRight') {
        event.preventDefault()
        onNavigate('next')
      }
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  })

  const openImage = (participantIndex: 0 | 1, imageIndex: number) => {
    setViewer({ participantIndex, imageIndex })
  }

  return (
    <>
      <div className="reports-detail-topbar">
        <AdminLink className="reports-back-link" href={listPath}>
          <ReportIcon name="left" size={16} /> К репортам
        </AdminLink>
        <div className="reports-neighbor-nav">
          <button type="button" disabled={previousDisabled} onClick={() => onNavigate('previous')} title="Предыдущий репорт (←)">
            <ReportIcon name="left" size={16} /> Предыдущий
          </button>
          <button type="button" disabled={nextDisabled} onClick={() => onNavigate('next')} title="Следующий репорт (→)">
            Следующий <ReportIcon name="right" size={16} />
          </button>
        </div>
        <button type="button" className="reports-icon-button" onClick={onRefresh} disabled={refreshing} title="Обновить">
          <ReportIcon name="refresh" size={16} className={refreshing ? 'is-spinning' : undefined} />
        </button>
      </div>

      {source.kind === 'fixtures' ? <p className="reports-demo-notice">Демонстрационный режим: вымышленные жалобы и изображения.</p> : null}
      {navigationError ? <p className="reports-filter-warning" role="alert">{navigationError}</p> : null}
      {historyError ? <p className="reports-filter-warning" role="alert">{historyError}</p> : null}

      <section className="reports-detail-header">
        <div className="reports-detail-heading">
          <div className="reports-detail-title-line">
            <h1>Репорт #{formatShortReportId(report.id, reportIds)}</h1>
            <CopyButton value={report.id} label="полный ID репорта" />
            <time dateTime={report.createdAt}>{formatReportDateTime(report.createdAt)}</time>
          </div>
          <div className="reports-detail-subline"><span>{report.map}</span><span>•</span><span>{report.mode}</span></div>
        </div>
        <div className="reports-detail-replay">
          <FlashbackStatus flashback={report.flashback} />
          <FlashbackDownloadButton token={token} source={source} reportId={report.id} flashback={report.flashback} />
          {report.updatedAt ? <span className="reports-updated-at">Обновлено: {formatReportDateTime(report.updatedAt)}</span> : null}
        </div>
      </section>

      <section className="reports-reason-section">
        {jobError && <p role="alert">Не удалось обновить наказания. Повторяем запрос…</p>}
        <ReportDecision pending={pending} report={report} token={token} enabled={source.kind === 'api'} refresh={onRefresh} />
        <h2>Причина жалобы</h2>
        <p className={reasonExpanded || !reasonExpandable ? '' : 'is-collapsed'}>{report.reason}</p>
        {reasonExpandable ? (
          <button type="button" className="reports-text-button" onClick={() => setReasonExpanded((value) => !value)}>
            {reasonExpanded ? 'Свернуть' : 'Показать полностью'}
          </button>
        ) : null}
      </section>

      <div className="reports-mobile-participants" aria-label="Переключение участников">
        {report.participants.map((participant, index) => (
          <button
            type="button"
            key={participant.participantId}
            className={mobileParticipant === index ? 'is-active' : ''}
            onClick={() => setMobileParticipant(index as 0 | 1)}
          >
            {index === 0 ? 'Автор' : 'Указанный игрок'}: {participant.nickname}
          </button>
        ))}
      </div>


      <div className="reports-participants">
        {report.participants.map((participant, index) => (
          <div key={participant.participantId} className={mobileParticipant === index ? 'is-mobile-active' : 'is-mobile-hidden'}>
            <ReportParticipantCard
              participant={participant}
              gallery={galleries[index]}
              history={participant.role === 'REPORTER' ? history?.reporter ?? null : history?.reported ?? null}
              historyLoading={historyLoading}
              historyUnavailable={Boolean(historyError)}
              onRetryHistory={onRetryHistory}
              actions={source.kind === 'api' ? (
                <PlayerActions report={report} participant={participant} token={token} jobs={jobs}
                  refresh={() => setJobsVersion(value => value + 1)}
                  queued={job => {
                    setJobs(current => [job, ...current.filter(item => item.id !== job.id)])
                    setJobsVersion(value => value + 1)
                  }} />
              ) : null}
              onOpenImage={(imageIndex) => openImage(index as 0 | 1, imageIndex)}
            />
          </div>
        ))}
      </div>

      <ReportTechnicalInfo report={report} />

      {viewer ? (
        <ReportImageViewer
          key={`${report.id}:${viewer.participantIndex}:${viewer.imageIndex}`}
          galleries={galleries}
          initialParticipant={viewer.participantIndex}
          initialImage={viewer.imageIndex}
          onClose={() => setViewer(null)}
        />
      ) : null}
    </>
  )
}

export default function AdminReportDetail({
  token,
  source,
  reportId,
}: {
  token: string
  source: AdminReportsDataSource
  reportId: string
}) {
  const search = useSearch()
  const listPath = listPathFromDetailSearch(search)
  const listState = useMemo(() => parseReportListState(listPath.slice(listPath.indexOf('?'))), [listPath])
  const [retryKey, setRetryKey] = useState(0)
  const [report, setReport] = useState<ReportDetailView | null>(null)
  const reportRef = useRef<ReportDetailView | null>(null)
  reportRef.current = report
  const [error, setError] = useState('')
  const [denied, setDenied] = useState(false)
  const [refreshing, setRefreshing] = useState(false)
  const refreshLock = useRef(false)
  const [pageVisible, setPageVisible] = useState(() => typeof document === 'undefined' || document.visibilityState === 'visible')
  const [historyRetryKey, setHistoryRetryKey] = useState(0)
  const [history, setHistory] = useState<ReportHistoryView | null>(null)
  const [historyError, setHistoryError] = useState('')
  const [historyLoading, setHistoryLoading] = useState(false)
  const [context, setContext] = useState<ReportListContext | null>(() => loadReportListContext())
  const [neighborLoading, setNeighborLoading] = useState<Direction | null>(null)
  const [navigationError, setNavigationError] = useState('')
  const neighborController = useRef<AbortController | null>(null)
  const reportKey = report
    ? `${report.id}:${report.participants.map((participant) => participant.playerUuid).join(':')}`
    : ''
  const flashbackStatus = report?.flashback.status

  const refresh = useCallback(() => setRetryKey((current) => current + 1), [])

  useEffect(() => {
    const onVisibilityChange = () => setPageVisible(document.visibilityState === 'visible')
    document.addEventListener('visibilitychange', onVisibilityChange)
    return () => document.removeEventListener('visibilitychange', onVisibilityChange)
  }, [])

  useEffect(() => {
    if (refreshLock.current) return
    const controller = new AbortController()
    refreshLock.current = true
    const run = async () => {
      setRefreshing(true)
      setError('')
      setDenied(false)
      try {
        const loaded = await source.getReport(token, reportId, controller.signal)
        if (controller.signal.aborted) return
        reportRef.current = loaded
        setReport(loaded)
      } catch (cause) {
        if (controller.signal.aborted || isAbortError(cause)) return
        setDenied(cause instanceof ApiError && cause.isAuthError())
        setError(toDisplayError(cause, 'Не удалось загрузить репорт.'))
      } finally {
        if (!controller.signal.aborted) {
          refreshLock.current = false
          setRefreshing(false)
        }
      }
    }
    void run()
    return () => {
      controller.abort()
      refreshLock.current = false
    }
  }, [reportId, retryKey, source, token])

  useEffect(() => {
    if (!flashbackStatus || !shouldPollFlashback(flashbackStatus, pageVisible)) return
    const interval = window.setInterval(refresh, 15_000)
    return () => window.clearInterval(interval)
  }, [flashbackStatus, pageVisible, refresh])

  useEffect(() => {
    const controller = new AbortController()
    if (!reportKey) {
      setHistory(null)
      setHistoryError('')
      setHistoryLoading(false)
      return () => controller.abort()
    }

    const run = async () => {
      setHistory(null)
      setHistoryError('')
      setHistoryLoading(true)
      try {
        const loaded = await source.getHistory(token, reportId, controller.signal)
        if (controller.signal.aborted) return
        const currentReport = reportRef.current
        if (!currentReport || currentReport.id !== reportId) return
        try {
          setHistory(validateReportHistory(loaded, currentReport))
        } catch (cause) {
          if (!controller.signal.aborted && !isAbortError(cause)) {
            setHistoryError(toDisplayError(cause, 'История не совпадает с открытой карточкой.'))
          }
        }
      } catch (cause) {
        if (!controller.signal.aborted && !isAbortError(cause)) {
          setHistoryError(toDisplayError(cause, 'Не удалось загрузить историю участников.'))
        }
      } finally {
        if (!controller.signal.aborted) setHistoryLoading(false)
      }
    }
    void run()
    return () => controller.abort()
  }, [historyRetryKey, reportId, reportKey, source, token])

  useEffect(() => () => neighborController.current?.abort(), [reportId, token])

  const activeContext = useMemo(() => context
    && JSON.stringify(context.state) === JSON.stringify(listState)
    ? context
    : null, [context, listState])
  const contextPreviousTarget = useMemo(
    () => activeContext ? getReportNeighborTarget(activeContext, reportId, 'previous') : null,
    [activeContext, reportId],
  )
  const contextNextTarget = useMemo(
    () => activeContext ? getReportNeighborTarget(activeContext, reportId, 'next') : null,
    [activeContext, reportId],
  )
  const navigationSupported = Boolean(source.supportsNavigation && source.getReportNavigation)
  const previousTarget = contextPreviousTarget
  const nextTarget = contextNextTarget

  const navigate = useCallback(async (direction: Direction) => {
    if (neighborLoading) return

    if (navigationSupported) {
      const controller = new AbortController()
      neighborController.current?.abort()
      neighborController.current = controller
      setNeighborLoading(direction)
      setNavigationError('')
      try {
        const adjacentId = await getFreshReportNeighborId(
          source,
          token,
          reportId,
          reportListStateToQuery(listState),
          direction,
          controller.signal,
        )
        if (!adjacentId) {
          setNavigationError('Соседний репорт в текущей выборке отсутствует. Возможно, текущий репорт больше не входит в выборку.')
          return
        }
        pushUrl(reportDetailPath(adjacentId, listPath))
      } catch (cause) {
        if (!controller.signal.aborted && !isAbortError(cause)) {
          setNavigationError(toDisplayError(cause, 'Не удалось открыть соседний репорт.'))
        }
      } finally {
        if (!controller.signal.aborted) setNeighborLoading(null)
      }
      return
    }

    const target = direction === 'previous' ? previousTarget : nextTarget
    if (!target) return
    if (target.kind === 'report') {
      pushUrl(reportDetailPath(target.reportId, listPath))
      return
    }

    const controller = new AbortController()
    neighborController.current?.abort()
    neighborController.current = controller
    setNeighborLoading(direction)
    setNavigationError('')
    try {
      const nextState = { ...listState, page: target.page }
      const response = await source.listReports(token, reportListStateToQuery(nextState), controller.signal)
      const adjacentId = boundaryReportId(response.items.map((item) => item.id), direction)
      if (!adjacentId) throw new Error('Соседний репорт не найден.')
      const nextContext: ReportListContext = {
        state: nextState,
        ids: response.items.map((item) => item.id),
        total: response.total,
        totalPages: response.totalPages,
        scrollY: 0,
      }
      saveReportListContext(nextContext)
      setContext(nextContext)
      pushUrl(reportDetailPath(adjacentId, reportListPath(nextState)))
    } catch (cause) {
      if (!controller.signal.aborted && !isAbortError(cause)) {
        setNavigationError(toDisplayError(cause, 'Не удалось открыть соседний репорт.'))
      }
    } finally {
      if (!controller.signal.aborted) setNeighborLoading(null)
    }
  }, [listPath, listState, navigationSupported, neighborLoading, nextTarget, previousTarget, reportId, source, token])

  return (
    <div className="reports-page reports-detail-page">
      {refreshing && !report ? <div className="reports-loading" role="status">Загрузка репорта…</div> : null}
      {error ? (
        <div className="reports-error-panel" role="alert">
          <strong>{denied ? 'Доступ запрещен' : 'Не удалось загрузить репорт'}</strong>
          <span>{error}</span>
          <button type="button" className="btn btn-sm" onClick={refresh}>Повторить</button>
        </div>
      ) : null}
      {report ? (
        <ReportDetailContent
          key={report.id}
          report={report}
          reportIds={context?.ids ?? [report.id]}
          token={token}
          source={source}
          listPath={listPath}
          history={history}
          historyLoading={historyLoading}
          historyError={historyError}
          onRetryHistory={() => setHistoryRetryKey((current) => current + 1)}
          onRefresh={refresh}
          refreshing={refreshing || neighborLoading != null}
          previousDisabled={neighborLoading != null || (!navigationSupported && !previousTarget)}
          nextDisabled={neighborLoading != null || (!navigationSupported && !nextTarget)}
          onNavigate={(direction) => void navigate(direction)}
          navigationError={navigationError}
        />
      ) : null}
    </div>
  )
}
