import type { ReportFlashbackView } from '../../../api/reports'
import { ReportIcon, type ReportIconName } from './ReportIcons'

const STATUS: Record<ReportFlashbackView['status'], { label: string; icon: ReportIconName }> = {
  WAITING_FOR_MATCH_END: { label: 'Ожидание окончания матча', icon: 'clock' },
  PROCESSING: { label: 'Подготовка реплея', icon: 'refresh' },
  READY: { label: 'Реплей готов', icon: 'check' },
  ERROR: { label: 'Ошибка подготовки', icon: 'alert' },
  UNAVAILABLE: { label: 'Реплей недоступен', icon: 'minus' },
}

export default function FlashbackStatus({ flashback }: { flashback: ReportFlashbackView }) {
  const status = STATUS[flashback.status]
  return (
    <span
      className={`reports-flashback-status is-${flashback.status.toLowerCase()}`}
      title={`До 2 минут до жалобы и 1 минуты после${flashback.message ? `\n${flashback.message}` : ''}`}
    >
      <ReportIcon name={status.icon} size={16} className={flashback.status === 'PROCESSING' ? 'is-spinning' : undefined} />
      <span>{status.label}</span>
    </span>
  )
}
