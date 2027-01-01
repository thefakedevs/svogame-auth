import type { ReportCheckView } from '../../../api/reports'
import {
  getReportCheckResult,
  getReportMaterialsStatus,
  hasPassedWithUnavailableMaterials,
  reportCheckResultLabel,
  reportCheckStatusClass,
  reportMaterialsStatusClass,
  reportMaterialsStatusLabel,
} from './reportPresentation'

export default function ReportCheckStatusBadges({ check }: { check: ReportCheckView }) {
  const result = getReportCheckResult(check)
  const materials = getReportMaterialsStatus(check)

  return (
    <span className="admin-report-check-badges">
      <span className={reportCheckStatusClass(result)}>Проверка: {reportCheckResultLabel(check)}</span>
      <span className={reportMaterialsStatusClass(materials)}>{reportMaterialsStatusLabel(materials)}</span>
      {hasPassedWithUnavailableMaterials(check) ? (
        <span className="admin-report-materials-warning">Проверка пройдена, но материалы недоступны.</span>
      ) : null}
    </span>
  )
}
