import { RefreshCw01 } from '@untitledui/icons'
import { Button } from '@/components/base/buttons/button'
import { useEffect, useState } from 'react'
import { useCanEdit } from './auth'
import { AlertBanner } from './AttendanceAlerts'
import { ShiftForm, type EditableShift } from './ShiftForm'
import { currentMonday, editableShift, type Booking } from './WeeklySchedule'
import { Avatar, CreateButton, EmptyState, Icon, Loading, Lozenge, Message, NoResults, SearchField, matches, type Appearance, type IconName } from './ui'

export type Shift = {
  id: number
  needs_coverage: boolean
  professional: string
  location: string
  starts_at: string
  ends_at: string
}

type Situation = 'active' | 'upcoming' | 'done'
export type Filter = 'all' | Situation
export const situations: Record<Situation, [string, Appearance]> = {
  active: ['Em andamento', 'success'], upcoming: ['A iniciar', 'warning'], done: ['Encerrado', 'information'],
}
const filters: [Filter, string, IconName][] = [
  ['all', 'Total de plantões', 'today'], ['active', 'Em andamento', 'clock'],
  ['upcoming', 'A iniciar', 'soon'], ['done', 'Encerrados', 'success'],
]

const timeZone = 'America/Sao_Paulo'
const dateFormat = new Intl.DateTimeFormat('pt-BR', { dateStyle: 'full', timeZone })
const timeFormat = new Intl.DateTimeFormat('pt-BR', { timeZone, hour: '2-digit', minute: '2-digit', hourCycle: 'h23' })

function minutes(time: string) {
  const [h, m] = time.split(':')
  return Number(h) * 60 + Number(m)
}

// Every result intersects today. Clip overnight shifts only for drawing the 24-hour bar.
export function interval(shift: Shift, today: string, now: number) {
  const [startDay, startTime] = shift.starts_at.split(' ')
  const [endDay, endTime] = shift.ends_at.split(' ')
  const start = startDay === today ? minutes(startTime) : 0
  const end = endDay === today ? minutes(endTime) : 1440
  const situation: Situation = now < start ? 'upcoming' : now < end ? 'active' : 'done'
  return { shift, start, end, situation }
}

function TimeScale() {
  return <div className="hours">{[0, 6, 12, 18, 24].map(h => <span key={h}>{h}h</span>)}</div>
}

function Moment({ value, today }: { value: string, today: string }) {
  const [date, time] = value.split(' ')
  return <span className="time">{time}{date !== today && <small> {date}</small>}</span>
}

export function Today({ openCoverage, openAlerts, create, initialFilter, initialSearch }: {
  openCoverage?: () => void, openAlerts?: () => void, create?: boolean, initialFilter?: Filter, initialSearch?: string
}) {
  const [shifts, setShifts] = useState<Shift[]>([])
  const [status, setStatus] = useState<'loading' | 'ready' | 'error'>('loading')
  const [revision, setRevision] = useState(0)
  const [editor, setEditor] = useState<'new' | EditableShift | null>(create ? 'new' : null)
  const [notice, setNotice] = useState('')
  const [filter, setFilter] = useState<Filter>(initialFilter ?? 'all')
  const [search, setSearch] = useState(initialSearch ?? '')
  const [timeline, setTimeline] = useState(false)
  const [probe, setProbe] = useState<number | null>(null)
  const [date, setDate] = useState(() => new Date())
  const [opening, setOpening] = useState<number | null>(null)
  const [editError, setEditError] = useState(false)
  const canEdit = useCanEdit('escala')
  const today = date.toLocaleDateString('pt-BR', { timeZone, day: '2-digit', month: '2-digit' })
  const time = timeFormat.format(date)
  const now = minutes(time)
  const refresh = () => { setRevision(n => n + 1); setEditError(false) }

  useEffect(() => {
    const tick = () => setDate(new Date())
    const timer = setInterval(tick, 15000)
    window.addEventListener('focus', tick)
    return () => { clearInterval(timer); window.removeEventListener('focus', tick) }
  }, [])

  useEffect(() => {
    const controller = new AbortController()
    let timer: number
    async function load() {
      try {
        const response = await fetch('/api/shifts/today', { signal: controller.signal })
        if (!response.ok) throw new Error()
        const data = await response.json()
        if (controller.signal.aborted) return
        setShifts(data)
        setStatus('ready')
      } catch {
        if (!controller.signal.aborted) setStatus('error')
      } finally {
        if (!controller.signal.aborted) timer = window.setTimeout(load, 20000)
      }
    }
    setStatus('loading')
    void load()
    return () => { controller.abort(); window.clearTimeout(timer) }
  }, [revision, today])

  // The daily response omits the version and IDs needed by the editor.
  useEffect(() => {
    if (opening === null) return
    const controller = new AbortController()
    async function open() {
      try {
        const result = await fetch('/api/shifts/week?start=' + currentMonday(), { signal: controller.signal })
        if (!result.ok) throw new Error()
        const bookings: Booking[] = await result.json()
        const shift = editableShift(bookings.find(b => b.id === opening))
        if (!shift) throw new Error()
        setEditor(shift)
      } catch {
        if (!controller.signal.aborted) setEditError(true)
      } finally { if (!controller.signal.aborted) setOpening(null) }
    }
    void open()
    return () => controller.abort()
  }, [opening])

  const rows = shifts.map(shift => interval(shift, today, now))
  const visible = rows.filter(({ shift, situation }) =>
    (filter === 'all' || filter === situation) && matches(search, shift.professional, shift.location))
  const ready = status === 'ready'
  const pending = rows.filter(r => r.shift.needs_coverage && r.situation !== 'done').length
  const probeTime = probe === null ? '' : String(Math.floor(probe / 60)).padStart(2, '0') + ':' + String(probe % 60).padStart(2, '0')
  const coverage = probe === null ? 0 : visible.filter(row => row.start <= probe && row.end > probe).length
  const probeText = probeTime + ' · ' + coverage + (coverage === 1 ? ' plantão' : ' plantões')
  const reset = () => { setSearch(''); setFilter('all') }
  const createShift = () => { setNotice(''); setEditError(false); setEditor('new') }
  return <>
    <section className="heading">
      <div>
        <h1>Plantões de hoje</h1>
        <p className="date"><span>{dateFormat.format(date)}</span><span className="clock" title="Horário de São Paulo"><Icon name="clock" size={16} />{time}</span></p>
      </div>
      <div className="actions">
        <Button size="md" color="secondary" iconLeading={RefreshCw01} aria-label="Atualizar"
          isDisabled={status === 'loading' || opening !== null} onPress={refresh}><span className="long-label">Atualizar</span></Button>
        {canEdit && <CreateButton disabled={opening !== null} onPress={createShift}>Novo plantão</CreateButton>}
      </div>
    </section>
    {notice && <Message appearance="success" role="status">{notice}</Message>}
    {editError && <Message appearance="danger" role="alert">Não foi possível abrir o plantão. Atualize a escala e tente novamente.</Message>}
    {editor && <ShiftForm initial={editor === 'new' ? undefined : editor} onClose={() => setEditor(null)} onSaved={message => {
      setEditor(null); setNotice(message); reset(); refresh()
    }} />}
    <div className="tiles" role="group" aria-label="Filtrar por situação">
      {filters.map(([key, label, icon]) =>
        <button key={key} className={'tile tile-' + key} aria-pressed={filter === key} onClick={() => setFilter(filter === key ? 'all' : key)}>
          <span className="tile-icon"><Icon name={icon} size={20} /></span>
          <span className="tile-value"><span>{label}</span>
            <strong>{ready ? key === 'all' ? rows.length : rows.filter(r => r.situation === key).length : '–'}</strong>
          </span>
        </button>)}
    </div>
    <div className="daily-notices">
      {openAlerts && <AlertBanner key={revision} open={openAlerts} />}
      {ready && pending > 0 && openCoverage && <button className="coverage-alert" onClick={openCoverage}>
        <Icon name="warning" />
        <span>{pending === 1 ? '1 plantão de hoje precisa de cobertura' : pending + ' plantões de hoje precisam de cobertura'}</span>
        <strong>Ver coberturas <Icon name="arrow" size={17} /></strong>
      </button>}
    </div>
    <section className="card" aria-label="Escala do dia">
      <div className="card-header">
        <Icon name="calendar" /><h2>Escala do dia</h2>{ready && <span className="badge" aria-live="polite">{visible.length}</span>}
        <SearchField placeholder="Buscar profissional ou local" value={search} onChange={setSearch} />
        <div className="switcher" role="group" aria-label="Visualização">
          <button aria-label="Lista" title="Lista" aria-pressed={!timeline} onClick={() => { setProbe(null); setTimeline(false) }}><Icon name="list" size={21} /></button>
          <button aria-label="Linha do tempo" title="Linha do tempo" aria-pressed={timeline} onClick={() => setTimeline(true)}><Icon name="layout" /></button>
        </div>
      </div>
      {status === 'loading' ? <Loading>Consultando a escala…</Loading>
        : status === 'error' ? <EmptyState icon="danger" title="Não foi possível consultar a escala" role="alert">
            <p>Confira a conexão e tente novamente.</p>
            <button onClick={refresh}><Icon name="refresh" />Tentar novamente</button>
          </EmptyState>
        : shifts.length === 0 ? <EmptyState icon="calendar" title="Nenhum plantão previsto para hoje">
            {canEdit && <><p>Cadastre um plantão para vê-lo aqui e na escala semanal.</p>
            <button onClick={createShift}><Icon name="plus" />Novo plantão</button></>}
          </EmptyState>
        : !visible.length ? <NoResults clear={reset} />
        : <div className={'table-scroll day-table' + (timeline ? ' timeline' : '')}>
          <table><thead><tr><th>Profissional</th><th>Local de atendimento</th><th>Horário</th>
            {timeline && <th className="track-cell">
              <div className="time-probe">
                <TimeScale />
                <input type="range" min="0" max="1439" value={probe ?? now} aria-label="Consultar plantões por horário"
                  aria-valuetext={probe === null ? time : probeText}
                  onChange={e => setProbe(e.target.valueAsNumber)}
                  onFocus={() => setProbe(current => current ?? now)}
                  onBlur={() => setProbe(null)}
                  onPointerMove={e => {
                    const rect = e.currentTarget.getBoundingClientRect()
                    setProbe(Math.min(1439, Math.max(0, Math.floor((e.clientX - rect.left) / rect.width * 1440))))
                  }}
                  onPointerLeave={() => setProbe(null)}
                  onKeyDown={event => { if (event.key === 'Escape') event.currentTarget.blur() }} />
                {probe !== null && <output style={{ left: 'clamp(55px, ' + probe / 14.4 + '%, 100% - 55px)' }}>
                  {probeText}
                </output>}
              </div>
            </th>}
            <th>Situação</th>{canEdit && <th><span className="visually-hidden">Editar</span></th>}</tr></thead>
            <tbody>{visible.map(({ shift: s, situation, start, end }) =>
              <tr key={s.id}>
                <td><span className="person"><Avatar name={s.professional} />{s.professional}</span></td>
                <td><span className="place"><Icon name="location" size={16} />{s.location}</span></td>
                <td><span className="period"><Moment value={s.starts_at} today={today} /><span>–</span><Moment value={s.ends_at} today={today} /></span></td>
                {timeline && <td className="track-cell">
                  <TimeScale />
                  <div className="track" aria-hidden="true">
                    <span className={situation} data-dim={probe !== null && (start > probe || end <= probe)} style={{ left: start / 14.4 + '%', width: (end - start) / 14.4 + '%' }} />
                    <i className={probe === null ? 'current' : 'probe'} title={probeTime || time} style={{ left: (probe ?? now) / 14.4 + '%' }} />
                  </div>
                </td>}
                <td className="situation">{s.needs_coverage && situation !== 'done'
                  ? <Lozenge appearance="danger">Sem cobertura</Lozenge>
                  : <Lozenge appearance={situations[situation][1]}>{situations[situation][0]}</Lozenge>}</td>
                {canEdit && <td className="cell-action"><button className="subtle square" disabled={opening !== null}
                  aria-label={'Editar plantão de ' + s.professional + ', ' + s.starts_at} title="Editar plantão"
                  onClick={() => { setNotice(''); setEditError(false); setOpening(s.id) }}>
                  {opening === s.id ? <span className="spinner" /> : <Icon name="edit" />}</button></td>}
              </tr>)}</tbody>
          </table>
        </div>}
    </section>
  </>
}
