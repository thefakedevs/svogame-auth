import { useEffect, useState } from 'react'
import { authHeaders, request } from '../../api/http'
import PlayerPunishments from '../PlayerPunishments'
import { PunishmentForm, type PunishmentJob } from './reports/ReportActions'

export default function AdminPlayerPunishments({ token, userId, nickname }: {
  token: string; userId: string; nickname: string
}) {
  const endpoint = '/api/admin/users/' + encodeURIComponent(userId) + '/libertybans'
  const [jobs, setJobs] = useState<PunishmentJob[]>([])
  const [retry, setRetry] = useState(0)
  const [error, setError] = useState(false)
  const refresh = () => setRetry(n => n + 1)

  useEffect(() => {
    const controller = new AbortController()
    let timer: number | undefined
    async function load() {
      try {
        const items = await request<PunishmentJob[]>(endpoint + '/jobs', {
          headers: authHeaders(token), signal: controller.signal, cache: 'no-store',
        })
        if (controller.signal.aborted) return
        setError(false)
        setJobs(items)
        if (items.length) {
          const pending = items.some(job => job.status === 'PENDING' || job.status === 'CLAIMED')
          timer = window.setTimeout(load, pending ? 1500 : 30000)
        }
      } catch {
        if (controller.signal.aborted) return
        setError(true)
        timer = window.setTimeout(load, 5000)
      }
    }
    void load()
    return () => { controller.abort(); window.clearTimeout(timer) }
  }, [token, endpoint, retry])

  return <section className="admin-card-subsection admin-player-punishments">
    <h3 className="card-title">Наказания LibertyBans</h3>
    {error && <p role="alert">Не удалось проверить последние запросы. Повторяем попытку…</p>}
    <PunishmentForm nickname={nickname} token={token} endpoint={endpoint} open={!error}
      jobs={jobs} refresh={refresh} queued={job => {
        setJobs(current => [job, ...current.filter(item => item.id !== job.id)])
        refresh()
      }} />
    <PlayerPunishments token={token} adminEndpoint={endpoint}
      version={jobs.filter(job => job.status === 'APPLIED').length} />
  </section>
}
