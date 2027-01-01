import { useId } from 'react'
import type { ReportCheckView, ReportParticipantRole } from '../../../api/reports'
import { ReportIcon } from './ReportIcons'
import {
  getReportCheckResult,
  getReportMaterialsStatus,
  getReportStatusPresentation,
  reportCheckResultLabel,
  reportMaterialsStatusLabel,
  reportRoleLabel,
  type ReportMaterialsStatus,
} from './reportPresentation'

export default function ReportStatusIndicator({
  check,
  role,
  materialsOverride,
}: {
  check: ReportCheckView
  role: ReportParticipantRole
  materialsOverride?: ReportMaterialsStatus
}) {
  const tooltipId = useId()
  const presentation = getReportStatusPresentation(check, materialsOverride)
  const result = getReportCheckResult(check)
  const materials = materialsOverride ?? getReportMaterialsStatus(check)
  const details = [
    reportRoleLabel(role),
    `Проверка: ${reportCheckResultLabel(check)}`,
    reportMaterialsStatusLabel(materials),
    check.deliveryStatus ? `Доставка: ${check.deliveryStatus}` : null,
    check.littlemiceStatus ? `LittleMice: ${check.littlemiceStatus}` : null,
    check.message,
  ].filter(Boolean).join('\n')

  return (
    <span
      className={`reports-status-indicator is-${presentation.tone}`}
      aria-label={details}
      aria-describedby={tooltipId}
      tabIndex={0}
      data-result={result}
      data-materials={materials}
    >
      <span className="reports-status-role" aria-hidden="true">{role === 'REPORTER' ? 'А' : 'Н'}</span>
      <ReportIcon name={presentation.icon} size={15} />
      <span id={tooltipId} role="tooltip" className="reports-status-tooltip">{details}</span>
    </span>
  )
}
