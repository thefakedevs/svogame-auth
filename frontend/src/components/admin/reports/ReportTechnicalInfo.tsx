import type { ReportDetailView } from '../../../api/reports'
import CopyButton from './CopyButton'

function TechnicalRow({ label, value, copyValue }: { label: string; value: string; copyValue?: string }) {
  return (
    <div className="reports-technical-row">
      <dt>{label}</dt>
      <dd><code>{value}</code>{copyValue ? <CopyButton value={copyValue} label={label} /> : null}</dd>
    </div>
  )
}

export default function ReportTechnicalInfo({ report }: { report: ReportDetailView }) {
  const [reporter, reported] = report.participants
  return (
    <details className="reports-technical">
      <summary>Техническая информация</summary>
      <dl>
        <TechnicalRow label="ID репорта" value={report.id} copyValue={report.id} />
        <TechnicalRow label="ID матча" value={report.matchId} copyValue={report.matchId} />
        <TechnicalRow label="Тик записи" value={report.recordTick == null ? 'Недоступен' : String(report.recordTick)} copyValue={report.recordTick == null ? undefined : String(report.recordTick)} />
        <TechnicalRow label="UUID автора" value={reporter.playerUuid} copyValue={reporter.playerUuid} />
        <TechnicalRow label="UUID указанного игрока" value={reported.playerUuid} copyValue={reported.playerUuid} />
        <TechnicalRow label="Check ID автора" value={reporter.check.checkId ?? 'Недоступен'} copyValue={reporter.check.checkId ?? undefined} />
        <TechnicalRow label="Check ID указанного игрока" value={reported.check.checkId ?? 'Недоступен'} copyValue={reported.check.checkId ?? undefined} />
        <TechnicalRow label="Доставка автора" value={reporter.check.deliveryStatus ?? reporter.check.status} />
        <TechnicalRow label="Доставка указанного игрока" value={reported.check.deliveryStatus ?? reported.check.status} />
        <TechnicalRow label="Материалы автора" value={reporter.check.materialsStatus ?? 'Неизвестно'} />
        <TechnicalRow label="Материалы указанного игрока" value={reported.check.materialsStatus ?? 'Неизвестно'} />
      </dl>
    </details>
  )
}
