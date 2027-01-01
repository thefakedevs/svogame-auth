import { useEffect, useState } from 'react'
import { toDisplayError } from '../../../api/http'
import type { AdminReportsDataSource } from '../../../api/reports'
import { getAdminReportsDataSource } from '../../../api/reportsSource'
import { adminReportsPath, paths } from '../../../routes/paths'
import AdminLink from '../AdminLink'
import AdminReportDetail from './AdminReportDetail'
import AdminReportsList from './AdminReportsList'
import { ReportIcon } from './ReportIcons'
import './AdminReports.css'

export default function AdminReportsView({ token, reportId }: { token: string; reportId?: string }) {
  const [retryKey, setRetryKey] = useState(0)
  const [source, setSource] = useState<AdminReportsDataSource | null>(null)
  const [sourceError, setSourceError] = useState('')

  useEffect(() => {
    let cancelled = false
    const run = async () => {
      setSource(null)
      setSourceError('')
      try {
        const loaded = await getAdminReportsDataSource()
        if (!cancelled) setSource(loaded)
      } catch (cause) {
        if (!cancelled) setSourceError(toDisplayError(cause, 'Не удалось инициализировать источник репортов.'))
      }
    }
    void run()
    return () => {
      cancelled = true
    }
  }, [retryKey])

  if (sourceError) {
    return (
      <div className="reports-page">
        <AdminLink className="reports-back-link" href={reportId ? adminReportsPath() : paths.admin}>
          <ReportIcon name="left" size={16} /> {reportId ? 'К репортам' : 'Админка'}
        </AdminLink>
        <div className="reports-error-panel" role="alert">
          <strong>Источник репортов недоступен</strong>
          <span>{sourceError}</span>
          <button type="button" className="btn btn-sm" onClick={() => setRetryKey((current) => current + 1)}>Повторить</button>
        </div>
      </div>
    )
  }

  if (!source) return <div className="reports-page reports-loading" role="status">Подключение к репортам…</div>

  return reportId ? (
    <AdminReportDetail key={reportId} token={token} source={source} reportId={reportId} />
  ) : (
    <AdminReportsList token={token} source={source} />
  )
}
