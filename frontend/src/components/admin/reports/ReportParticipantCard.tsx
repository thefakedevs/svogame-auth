import { useState, type CSSProperties, type ReactNode } from 'react'
import type {
  ReportHistoryEntryView,
  ReportHistorySection,
  ReportParticipantHistoryView,
  ReportParticipantView,
  ReportPunishmentView,
} from '../../../api/reports'
import { adminReportPath, adminUserLittlemiceCheckPath, adminUserPath } from '../../../routes/paths'
import AdminLink from '../AdminLink'
import CopyButton from './CopyButton'
import { ReportIcon } from './ReportIcons'
import type { ReportImageGallery } from './reportImages'
import ReportScreenshotGallery from './ReportScreenshotGallery'
import ReportStatusIndicator from './ReportStatusIndicator'
import { getReportTeamPresentation } from './reportTeams'
import {
  formatReportDateTime,
  formatShortReportId,
  getReportCheckLink,
  getReportMaterialsStatus,
  guardSiteHistorySection,
  reportCheckResultLabel,
  reportMaterialsStatusLabel,
  reportRoleLabel,
  shouldShowReportCheckPendingNote,
} from './reportPresentation'

function initials(value: string) {
  return value.slice(0, 2).toUpperCase() || '?'
}

function ReportAvatar({ participant }: { participant: ReportParticipantView }) {
  const [failedUrl, setFailedUrl] = useState<string | null>(null)
  const showImage = participant.avatarUrl && failedUrl !== participant.avatarUrl
  return showImage ? (
    <img
      className="reports-participant-avatar"
      src={participant.avatarUrl ?? undefined}
      alt={`Аватар ${participant.nickname}`}
      onError={() => setFailedUrl(participant.avatarUrl)}
    />
  ) : (
    <span className="reports-participant-avatar is-fallback" role="img" aria-label={`Аватар ${participant.nickname} отсутствует`}>
      {initials(participant.nickname)}
    </span>
  )
}

function ReportHistoryItem({
  item,
  collisionIds,
}: {
  item: ReportHistoryEntryView
  collisionIds: readonly string[]
}) {
  return (
    <div className="reports-history-report">
      <AdminLink className="reports-history-report-link" href={adminReportPath(item.reportId)}>
        <span className="reports-history-item-head">
          <strong>#{formatShortReportId(item.reportId, collisionIds)}</strong>
          <span>{reportRoleLabel(item.role)}</span>
          <time dateTime={item.createdAt}>{formatReportDateTime(item.createdAt)}</time>
        </span>
        {item.otherPlayerName ? <small>Другой участник: {item.otherPlayerName}</small> : null}
        {item.map || item.mode ? <small>{[item.map, item.mode].filter(Boolean).join(' · ')}</small> : null}
        <span className="reports-history-reason">{item.reason}</span>
      </AdminLink>
      <CopyButton value={item.reportId} label="полный ID репорта" />
    </div>
  )
}

function PunishmentItem({ item }: { item: ReportPunishmentView }) {
  const active = item.isActive === true
  return (
    <article className={`reports-punishment ${active ? 'is-active' : 'is-completed'}`}>
      <span className="reports-history-item-head">
        <strong>{item.title}</strong>
        <span className={`reports-punishment-status ${active ? 'is-active' : ''}`}>
          {active ? 'Действует' : item.state ?? 'Завершено'}
        </span>
      </span>
      {item.reason ? <p>{item.reason}</p> : null}
      <small>Выдано: {formatReportDateTime(item.createdAt)}</small>
      <small>Срок: {item.expiresAt ? formatReportDateTime(item.expiresAt) : 'не указан'}</small>
      {item.revokedAt ? <small>Отозвано: {formatReportDateTime(item.revokedAt)}</small> : null}
      {item.revocationReason ? <small>Причина снятия: {item.revocationReason}</small> : null}
    </article>
  )
}

function HistorySection<T>({
  section,
  emptyLabel,
  limit,
  onShowMore,
  onRetry,
  getItemKey,
  renderItem,
  sortItems,
}: {
  section: ReportHistorySection<T>
  emptyLabel: string
  limit: number
  onShowMore: () => void
  onRetry: () => void
  getItemKey: (item: T) => string
  renderItem: (item: T) => ReactNode
  sortItems?: (items: T[]) => T[]
}) {
  if (section.status !== 'ok') {
    return (
      <div className="reports-history-error" role="alert">
        <span>История временно недоступна</span>
        {section.message ? <small title={section.message}>{section.message}</small> : null}
        <button type="button" className="reports-text-button" onClick={onRetry}>Повторить</button>
      </div>
    )
  }
  if (section.items.length === 0) return <p className="reports-history-empty">{emptyLabel}</p>

  const items = sortItems ? sortItems([...section.items]) : section.items
  const visible = items.slice(0, limit)
  return (
    <>
      <ul className="reports-history-list">
        {visible.map((item) => <li key={getItemKey(item)}>{renderItem(item)}</li>)}
      </ul>
      {items.length > limit ? (
        <button type="button" className="reports-text-button reports-history-more" onClick={onShowMore}>
          Показать ещё {Math.min(5, items.length - limit)}
        </button>
      ) : null}
    </>
  )
}

type HistoryTab = 'reports' | 'libertybans' | 'site'

function ParticipantHistory({
  history,
  loading,
  unavailable,
  siteAccountConfirmed,
  onRetry,
}: {
  history: ReportParticipantHistoryView | null
  loading: boolean
  unavailable: boolean
  siteAccountConfirmed: boolean
  onRetry: () => void
}) {
  const [activeTab, setActiveTab] = useState<HistoryTab>('reports')
  const [limit, setLimit] = useState(5)
  const siteRestrictions = history
    ? guardSiteHistorySection(history.siteRestrictions, siteAccountConfirmed)
    : null

  const selectTab = (tab: HistoryTab) => {
    setActiveTab(tab)
    setLimit(5)
  }

  const tabs: Array<{ id: HistoryTab; label: string; count: number | null }> = [
    { id: 'reports', label: 'Репорты', count: history?.reports.status === 'ok' ? history.reports.items.length : null },
    { id: 'libertybans', label: 'LibertyBans', count: history?.libertyBans.status === 'ok' ? history.libertyBans.items.length : null },
    { id: 'site', label: 'Ограничения', count: siteRestrictions?.status === 'ok' ? siteRestrictions.items.length : null },
  ]

  const punishmentSort = (items: ReportPunishmentView[]) => items.sort((left, right) => {
    const activeDifference = Number(right.isActive === true) - Number(left.isActive === true)
    if (activeDifference) return activeDifference
    return (right.createdAt ?? '').localeCompare(left.createdAt ?? '')
  })

  return (
    <section className="reports-history">
      <div className="reports-history-tabs" role="tablist" aria-label="История участника">
        {tabs.map((tab) => (
          <button
            type="button"
            role="tab"
            aria-selected={activeTab === tab.id}
            className={activeTab === tab.id ? 'is-active' : ''}
            key={tab.id}
            onClick={() => selectTab(tab.id)}
          >
            {tab.label}{tab.count != null ? <span>{tab.count}</span> : null}
          </button>
        ))}
      </div>

      {loading ? <div className="reports-history-loading">Загрузка истории…</div> : null}
      {unavailable && !loading ? (
        <div className="reports-history-error" role="alert">
          <span>История временно недоступна</span>
          <button type="button" className="reports-text-button" onClick={onRetry}>Повторить</button>
        </div>
      ) : null}
      {!history && !loading && !unavailable ? <p className="reports-history-empty">История ещё не загружена.</p> : null}

      {history && siteRestrictions ? (
        <div className="reports-history-panel" role="tabpanel">
          {activeTab === 'reports' ? (
            <HistorySection
              section={history.reports}
              emptyLabel="Других репортов нет."
              limit={limit}
              onShowMore={() => setLimit((current) => current + 5)}
              onRetry={onRetry}
              getItemKey={(item: ReportHistoryEntryView) => item.id}
              renderItem={(item: ReportHistoryEntryView) => (
                <ReportHistoryItem
                  item={item}
                  collisionIds={history.reports.items.map((entry) => entry.reportId)}
                />
              )}
            />
          ) : null}
          {activeTab === 'libertybans' ? (
            <HistorySection
              section={history.libertyBans}
              emptyLabel="Наказаний LibertyBans нет."
              limit={limit}
              onShowMore={() => setLimit((current) => current + 5)}
              onRetry={onRetry}
              getItemKey={(item: ReportPunishmentView) => item.id}
              renderItem={(item: ReportPunishmentView) => <PunishmentItem item={item} />}
              sortItems={punishmentSort}
            />
          ) : null}
          {activeTab === 'site' ? (
            <HistorySection
              section={siteRestrictions}
              emptyLabel="Ограничений сайта нет."
              limit={limit}
              onShowMore={() => setLimit((current) => current + 5)}
              onRetry={onRetry}
              getItemKey={(item: ReportPunishmentView) => item.id}
              renderItem={(item: ReportPunishmentView) => <PunishmentItem item={item} />}
              sortItems={punishmentSort}
            />
          ) : null}
        </div>
      ) : null}
    </section>
  )
}

export default function ReportParticipantCard({
  participant,
  gallery,
  history,
  historyLoading,
  historyUnavailable,
  onRetryHistory,
  collisionIds = [],
  onOpenImage,
}: {
  participant: ReportParticipantView
  gallery: ReportImageGallery
  history: ReportParticipantHistoryView | null
  historyLoading: boolean
  historyUnavailable: boolean
  onRetryHistory: () => void
  collisionIds?: readonly string[]
  onOpenImage: (imageIndex: number) => void
}) {
  const checkLink = getReportCheckLink(participant.check, participant)
  const check = participant.check
  const team = getReportTeamPresentation(participant.team)
  const materials = gallery.images.some((image) => image.error)
    ? 'UNAVAILABLE'
    : getReportMaterialsStatus(check)

  return (
    <section className={`reports-participant is-${participant.role.toLowerCase()}`}>
      <header className="reports-participant-header">
        <ReportAvatar participant={participant} />
        <div className="reports-participant-identity">
          <span className="reports-participant-role">{reportRoleLabel(participant.role)}</span>
          <div className="reports-participant-name-row">
            <h3>{participant.nickname}</h3>
            <CopyButton value={participant.nickname} label="никнейм" />
          </div>
          <span className="reports-participant-team" style={{ '--team-color': team.color } as CSSProperties}>
            <span className="reports-team-dot" />{team.label}
          </span>
          <span className="reports-participant-uuid">
            <span>UUID</span>
            <code>{formatShortReportId(participant.playerUuid, collisionIds)}</code>
            <CopyButton value={participant.playerUuid} label="UUID игрока" />
          </span>
          {check.checkId ? (
            <span className="reports-participant-uuid">
              <span>Check ID</span>
              <code>{formatShortReportId(check.checkId)}</code>
              <CopyButton value={check.checkId} label="ID проверки" />
            </span>
          ) : null}
        </div>
        {participant.siteAccountId ? (
          <AdminLink className="reports-profile-link" href={adminUserPath(participant.siteAccountId)} title="Открыть профиль">
            <ReportIcon name="external" size={15} />
            <span>Профиль</span>
          </AdminLink>
        ) : null}
      </header>

      <div className="reports-participant-check">
        <ReportStatusIndicator check={check} role={participant.role} materialsOverride={materials} />
        <div className="reports-participant-check-text">
          <strong>{reportCheckResultLabel(check)}</strong>
          <span>{reportMaterialsStatusLabel(materials)}</span>
        </div>
        {checkLink ? (
          <AdminLink className="reports-lm-link" href={adminUserLittlemiceCheckPath(checkLink.userId, checkLink.checkId)}>
            LittleMice <ReportIcon name="external" size={14} />
          </AdminLink>
        ) : null}
        {check.message ? <p className="reports-check-message" title={check.message}>{check.message}</p> : null}
        {shouldShowReportCheckPendingNote(check) ? (
          <span className="reports-check-note" title="ACCEPTED означает только отправку запроса контроллеру">Запрос отправлен, результат ожидается</span>
        ) : null}
      </div>

      <ReportScreenshotGallery gallery={gallery} onOpen={onOpenImage} />

      <ParticipantHistory
        history={history}
        loading={historyLoading}
        unavailable={historyUnavailable}
        siteAccountConfirmed={Boolean(participant.siteAccountId)}
        onRetry={onRetryHistory}
      />
    </section>
  )
}
