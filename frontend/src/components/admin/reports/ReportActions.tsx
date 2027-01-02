import { useState } from 'react'
import toast from 'react-hot-toast'
import { authHeaders, request, toDisplayError } from '../../../api/http'
import type { ReportDetailView, ReportParticipantView, ReviewStatus } from '../../../api/reports'

const labels = { PENDING: 'На рассмотрении', REVIEWED: 'Рассмотрен', REJECTED: 'Отклонён' }
const actions = { warn: 'Варн', mute: 'Мут', ban: 'Бан' }
const durations = { '1h': '1 час', '1d': '1 день', '7d': '7 дней', '30d': '30 дней', permanent: 'Бессрочно' }
type Props = { report: ReportDetailView; token: string; refresh: () => void }

export function ReviewBadge({ status = 'PENDING' }: { status?: ReviewStatus }) {
  return <strong className={'report-review ' + status}>{labels[status]}</strong>
}

function postAction({ report, token }: Props, path: string, body: object) {
  return request('/api/admin/reports/' + encodeURIComponent(report.id) + '/' + path, {
    method: 'POST',
    headers: authHeaders(token, { 'Content-Type': 'application/json' }),
    body: JSON.stringify(body),
  })
}

export function ReportDecision(props: Props & { enabled: boolean }) {
  const [busy, setBusy] = useState(false)
  const status = props.report.reviewStatus ?? 'PENDING'
  async function decide(next: 'REVIEWED' | 'REJECTED') {
    if (!window.confirm(next === 'REJECTED' ? 'Отклонить репорт?' : 'Завершить рассмотрение репорта?')) return
    setBusy(true)
    try {
      await postAction(props, 'decision', { status: next })
      toast.success('Репорт закрыт')
    } catch (error) {
      toast.error(toDisplayError(error, 'Не удалось закрыть репорт'))
    } finally {
      props.refresh()
      setBusy(false)
    }
  }
  return <div className="report-actions report-decision">
    <ReviewBadge status={status} />
    {props.enabled && status === 'PENDING' && <>
      <button type="button" className="btn btn-sm primary" disabled={busy} onClick={() => void decide('REVIEWED')}>Завершить рассмотрение</button>
      <button type="button" className="btn btn-sm danger" disabled={busy} onClick={() => void decide('REJECTED')}>Отклонить</button>
    </>}
  </div>
}

export function PlayerActions(props: Props & { participant: ReportParticipantView }) {
  const [action, select] = useState<keyof typeof actions | null>(null)
  const [duration, setDuration] = useState<keyof typeof durations>('1d')
  const [reason, setReason] = useState('')
  const [busy, setBusy] = useState(false)
  const { role, nickname } = props.participant
  async function submit() {
    if (!action || !reason.trim() || busy) return
    if (!window.confirm(actions[action] + ' для ' + nickname + ' · ' + durations[duration] + '\n' + reason.trim())) return
    setBusy(true)
    try {
      await postAction(props, 'punishment', { role, action, duration, reason: reason.trim() })
      toast.success('Команда отправлена. Проверьте историю LibertyBans.')
      select(null)
      setReason('')
      window.setTimeout(props.refresh, 1500)
    } catch (error) {
      toast.error(toDisplayError(error, 'Не удалось отправить команду'))
    } finally {
      setBusy(false)
    }
  }
  return <div className="report-actions" role="group" aria-label={'Наказание для ' + nickname}>
    {(Object.keys(actions) as (keyof typeof actions)[]).map(key =>
      <button key={key} type="button" disabled={busy} aria-pressed={action === key}
        className={key === 'ban' ? 'btn btn-sm danger' : 'btn btn-sm'}
        onClick={() => { select(action === key ? null : key); setDuration(key === 'warn' ? 'permanent' : '1d') }}>
        {actions[key]}
      </button>)}
    {action && <form onSubmit={event => { event.preventDefault(); void submit() }}>
      <input className="ui-input" required disabled={busy} maxLength={200} value={reason} onChange={event => setReason(event.target.value)}
        aria-label="Причина наказания" placeholder="Причина наказания" />
      <select className="ui-input" disabled={busy} aria-label="Срок" value={duration} onChange={event => setDuration(event.target.value as keyof typeof durations)}>
        {Object.entries(durations).map(([key, text]) => <option key={key} value={key}>{text}</option>)}
      </select>
      <button className={action === 'ban' ? 'btn btn-sm danger' : 'btn btn-sm primary'}
        disabled={busy || !reason.trim()} type="submit">{actions[action]} · {nickname}</button>
    </form>}
  </div>
}
