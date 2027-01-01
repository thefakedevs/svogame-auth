import assert from 'node:assert/strict'
import test from 'node:test'
import { getReportTeamPresentation } from '../src/components/admin/reports/reportTeams.js'

test('известные игровые команды используют игровые цвета и русские названия', () => {
  assert.deepEqual(getReportTeamPresentation('red'), { color: '#FF5555', label: 'Красные' })
  assert.deepEqual(getReportTeamPresentation('blue'), { color: '#5555FF', label: 'Синие' })
  assert.deepEqual(getReportTeamPresentation('green'), { color: '#55FF55', label: 'Зелёные' })
  assert.deepEqual(getReportTeamPresentation('attack'), { color: '#FF5555', label: 'Атака' })
  assert.deepEqual(getReportTeamPresentation('defense'), { color: '#5555FF', label: 'Оборона' })
  assert.deepEqual(getReportTeamPresentation('defence'), { color: '#5555FF', label: 'Оборона' })
  assert.deepEqual(getReportTeamPresentation('spectators'), { color: '#AAAAAA', label: 'Наблюдатели' })
  assert.deepEqual(getReportTeamPresentation('svo_tr_blue'), { color: '#5555FF', label: 'Синие' })
})

test('русские alias, demo yellow и fallback обрабатываются отдельно', () => {
  assert.deepEqual(getReportTeamPresentation('Синие'), { color: '#5555FF', label: 'Синие' })
  assert.deepEqual(getReportTeamPresentation('Защита'), { color: '#5555FF', label: 'Оборона' })
  assert.deepEqual(getReportTeamPresentation('Зрители'), { color: '#AAAAAA', label: 'Наблюдатели' })
  assert.deepEqual(getReportTeamPresentation('Жёлтые'), { color: '#FFFF55', label: 'Жёлтые' })
  assert.deepEqual(getReportTeamPresentation('custom-squad'), { color: '#FFFFFF', label: 'custom-squad' })
  assert.deepEqual(getReportTeamPresentation(null), { color: '#AAAAAA', label: 'Без команды' })
  assert.deepEqual(getReportTeamPresentation('  '), { color: '#AAAAAA', label: 'Без команды' })
})
