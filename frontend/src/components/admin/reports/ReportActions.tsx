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

export type PunishmentJob = {
  id: string
  playerUuid: string
  action: keyof typeof actions
  duration: keyof typeof durations
  status: 'PENDING' | 'CLAIMED' | 'APPLIED' | 'EXPIRED' | 'UNKNOWN' | 'REJECTED'
  punishmentId: string | null
}

function resultLabel(job: PunishmentJob) {
  switch (job.status) {
    case 'PENDING': return 'Ожидание Velocity…'
    case 'CLAIMED': return 'LibertyBans обрабатывает запрос…'
    case 'APPLIED': return 'Выдано · №' + job.punishmentId
    case 'EXPIRED': return 'Velocity не забрал запрос. Можно повторить.'
    case 'REJECTED': return 'LibertyBans отклонил запрос. Проверьте действующие наказания.'
    case 'UNKNOWN': return 'Нет подтверждения. Проверьте историю LibertyBans перед дальнейшими действиями.'
  }
}

function postAction<T = unknown>({ report, token }: Props, path: string, body: object) {
  return request<T>('/api/admin/reports/' + encodeURIComponent(report.id) + '/' + path, {
    method: 'POST',
    headers: authHeaders(token, { 'Content-Type': 'application/json' }),
    body: JSON.stringify(body),
  })
}

export function ReportDecision(props: Props & { enabled: boolean; pending: boolean }) {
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
      <button type="button" className="btn btn-sm primary" disabled={busy || props.pending} onClick={() => void decide('REVIEWED')}>Завершить рассмотрение</button>
      <button type="button" className="btn btn-sm danger" disabled={busy || props.pending} onClick={() => void decide('REJECTED')}>Отклонить</button>
    </>}
  </div>
}

export function PlayerActions(props: Props & { participant: ReportParticipantView; jobs: PunishmentJob[]; queued: (job: PunishmentJob) => void }) {
  return <PunishmentForm
    nickname={props.participant.nickname}
    token={props.token}
    open={(props.report.reviewStatus ?? 'PENDING') === 'PENDING'}
    jobs={props.jobs.filter(job => job.playerUuid === props.participant.playerUuid)}
    endpoint={'/api/admin/reports/' + encodeURIComponent(props.report.id) + '/punishment'}
    role={props.participant.role}
    refresh={props.refresh}
    queued={props.queued}
  />
}

export function PunishmentForm(props: {
  nickname: string
  token: string
  open: boolean
  jobs: PunishmentJob[]
  endpoint: string
  role?: ReportParticipantView['role']
  refresh: () => void
  queued: (job: PunishmentJob) => void
}) {
  const [action, select] = useState<keyof typeof actions | null>(null)
  const [duration, setDuration] = useState<keyof typeof durations>('1d')
  const [reason, setReason] = useState('')
  const [busy, setBusy] = useState(false)
  const { role, nickname, jobs, open } = props
  const blocked = (key: keyof typeof actions) => jobs.some(job =>
    job.action === key && (job.status === 'PENDING' || job.status === 'CLAIMED' || job.status === 'UNKNOWN' ||
      (role && job.status === 'APPLIED')))
  if (!open && !jobs.length) return null
  async function submit() {
    if (!action || !reason.trim() || busy || blocked(action)) return
    if (!window.confirm(actions[action] + ' для ' + nickname + ' · ' + durations[duration] + '\n' + reason.trim())) return
    setBusy(true)
    try {
      const job = await request<PunishmentJob>(props.endpoint, {
        method: 'POST',
        headers: authHeaders(props.token, { 'Content-Type': 'application/json' }),
        body: JSON.stringify({ role, action, duration, reason: reason.trim() }),
      })
      props.queued(job)
      select(null)
      setReason('')
    } catch (error) {
      props.refresh()
      toast.error(toDisplayError(error, 'Проверьте статус запроса перед повтором.'))
    } finally {
      setBusy(false)
    }
  }
  return <div className="report-actions" role="group" aria-label={'Наказание для ' + nickname}>
    {jobs.map(job => <div key={job.id} className={'report-punishment-result ' + job.status} role="status">
      <strong>{actions[job.action]} · {durations[job.duration]}</strong> — {resultLabel(job)}
    </div>)}
    {open && (Object.keys(actions) as (keyof typeof actions)[]).map(key =>
      <button key={key} type="button" disabled={busy || blocked(key)} aria-pressed={action === key}
        className={key === 'ban' ? 'btn btn-sm danger' : 'btn btn-sm'}
        onClick={() => { select(action === key ? null : key); setDuration(key === 'warn' ? 'permanent' : '1d') }}>
        {actions[key]}
      </button>)}
    {open && action && !blocked(action) && <form onSubmit={event => { event.preventDefault(); void submit() }}>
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
