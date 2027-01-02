import { useEffect, useState } from 'react'
import { authHeaders, request } from '../api/http'
import type { ReportApiLibertyBansHistoryItem as Item } from '../api/reportApiMapper'
import './PlayerPunishments.css'

const kinds: Record<string, string> = { BAN: 'Бан', MUTE: 'Мут', WARN: 'Варн', KICK: 'Кик' }
const states: Record<string, string> = { revoked: 'Снято', expired: 'Срок истёк', completed: 'Завершено' }
const date = new Intl.DateTimeFormat('ru-RU', { dateStyle: 'short', timeStyle: 'short' })
type History = { status: string; items: Item[] }

function Entry({ item }: { item: Item }) {
  const active = item.state === 'active'
  const name = kinds[item.punishmentType] ?? item.punishmentType
  return <li>
    <div className="punishment-heading">
      {active ? <span className={'ui-badge ' + (item.punishmentType === 'BAN' ? 'ui-badge-danger' : 'ui-badge-warning')}>{name}</span>
        : <strong>{name}</strong>}
      <span>{active ? (item.expiresAt ? 'До ' + date.format(new Date(item.expiresAt)) : 'Бессрочно') : states[item.state] ?? item.state}</span>
    </div>
    <div>{item.reason || 'Причина не указана'}</div>
    <small>№{item.id}{item.createdAt && ' · ' + date.format(new Date(item.createdAt))}
      {!active && item.expiresAt && item.state === 'expired' && ' — ' + date.format(new Date(item.expiresAt))}</small>
  </li>
}

export default function PlayerPunishments({ token, adminEndpoint, version = 0 }: {
  token: string; adminEndpoint?: string; version?: number
}) {
  const [history, setHistory] = useState<History | null>(null)
  const [retry, setRetry] = useState(0)
  useEffect(() => {
    const controller = new AbortController()
    request<History>(adminEndpoint ?? '/api/user/me/libertybans', {
      headers: authHeaders(token), signal: controller.signal, cache: 'no-store',
    }).then(data => {
      if (!controller.signal.aborted) setHistory(data)
    }).catch(() => {
      if (!controller.signal.aborted) setHistory({ status: 'unavailable', items: [] })
    })
    return () => controller.abort()
  }, [token, adminEndpoint, version, retry])

  if (!history) return null
  if (history.status !== 'ok') {
    if (!adminEndpoint && history.status === 'unconfigured') return null
    return <div className="punishment-history" role="status">
      {history.status === 'unconfigured' ? 'История LibertyBans не настроена.' : 'Не удалось загрузить наказания.'}
      <button type="button" className="btn btn-sm" onClick={() => setRetry(n => n + 1)}>Обновить</button>
    </div>
  }
  if (!history.items.length) return null
  const active = history.items.filter(item => item.state === 'active')
  const past = history.items.filter(item => item.state !== 'active')
  return <section className="punishment-history" aria-label="Наказания LibertyBans">
    {!adminEndpoint && <span className="ui-section-title">Наказания</span>}
    {active.length > 0 && <ul>{active.map(item => <Entry key={item.id} item={item} />)}</ul>}
    {past.length > 0 && <details>
      <summary>История наказаний · {past.length}</summary>
      <ul>{past.map(item => <Entry key={item.id} item={item} />)}</ul>
    </details>}
  </section>
}
