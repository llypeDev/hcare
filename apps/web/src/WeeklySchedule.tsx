import { Choice } from './Choice'
import { useEffect, useState } from 'react'
import { loadCatalog, photoUrl, type Entry } from './catalog'
import { useCanEdit } from './auth'
import { ShiftForm, type EditableShift, type NewShift } from './ShiftForm'
import { confirmationBadges, confirmationLabels } from './WhatsAppConfirmation'
import { Avatar, EmptyState, Icon, Loading, Lozenge, Message, CreateButton } from './ui'

export type Booking = {
  manual_coverage: boolean
  confirmation_state: EditableShift['confirmation_state']
  professional_id: number
  professional: string
  id: number | null
  location_id: number | null
  version: number | null
  weekly_series_id: number | null
  location: string | null
  starts_at: string | null
  ends_at: string | null
}

export function moveDate(day: string, offset: number) {
  const date = new Date(day + 'T12:00:00Z')
  date.setUTCDate(date.getUTCDate() + offset)
  return date.toISOString().slice(0, 10)
}

function todayInSaoPaulo() {
  return new Intl.DateTimeFormat('sv-SE', { timeZone: 'America/Sao_Paulo' }).format(new Date())
}

export function currentMonday() {
  const today = todayInSaoPaulo()
  const weekday = new Date(today + 'T12:00:00Z').getUTCDay()
  return moveDate(today, -((weekday + 6) % 7))
}

function formatDay(day: string, options: Intl.DateTimeFormatOptions) {
  return new Intl.DateTimeFormat('pt-BR', { ...options, timeZone: 'UTC' }).format(new Date(day + 'T12:00:00Z'))
}

export function editableShift(booking?: Booking): EditableShift | null {
  if (!booking) return null
  const { id, version, confirmation_state, weekly_series_id, professional_id, location_id, starts_at, ends_at } = booking
  if (id === null || version === null || location_id === null || !starts_at || !ends_at) return null
  return { id, version, confirmation_state, manual_coverage: booking.manual_coverage, weekly_series_id, professional_id, location_id, starts_at, ends_at }
}

type Segment = { shift: EditableShift, location: string, hours: string }
type Person = { id: number, name: string, days: Segment[][] }

function groupWeek(bookings: Booking[], dates: string[]) {
  const people = new Map<number, Person>()
  for (const booking of bookings) {
    let person = people.get(booking.professional_id)
    if (!person) {
      person = { id: booking.professional_id, name: booking.professional, days: dates.map(() => []) }
      people.set(person.id, person)
    }
    const shift = editableShift(booking)
    if (!shift || booking.location === null) continue
    for (const [index, day] of dates.entries()) {
      const midnight = day + 'T00:00'
      if (shift.starts_at.slice(0, 10) > day || shift.ends_at <= midnight) continue
      const start = shift.starts_at < midnight ? '00:00' : shift.starts_at.slice(11)
      const end = shift.ends_at.slice(0, 10) > day ? '24:00' : shift.ends_at.slice(11)
      person.days[index].push({ shift, location: booking.location, hours: start + '–' + end })
    }
  }
  return Array.from(people.values())
}

function WeekGrid({ start, query, revision, professionals, filtered, selected, setSelected, onEdit, onAdd }: {
  selected: string, setSelected: (day: string) => void,
  start: string, query: string, revision: number, filtered: boolean, professionals?: Entry[],
  onEdit: (shift: EditableShift) => void, onAdd: (day: string, professional: number) => void
}) {
  const today = todayInSaoPaulo()
  const dates = Array.from({ length: 7 }, (_, i) => moveDate(start, i))
  const canEdit = useCanEdit('escala')
  const [bookings, setBookings] = useState<Booking[] | null>(null)
  const [failed, setFailed] = useState(false)
  const [attempt, setAttempt] = useState(0)
  useEffect(() => {
    const controller = new AbortController()
    async function load() {
      setFailed(false)
      try {
        const response = await fetch('/api/shifts/week?' + query, { signal: controller.signal })
        if (!response.ok) throw new Error()
        setBookings(await response.json())
      } catch { if (!controller.signal.aborted) setFailed(true) }
    }
    void load()
    return () => controller.abort()
  }, [query, attempt, revision])
  const awaitingReply = bookings?.some(b => ['pending', 'sent', 'delivered'].includes(b.confirmation_state ?? ''))
  useEffect(() => {
    if (!awaitingReply) return
    const timer = window.setInterval(() => setAttempt(n => n + 1), 20000)
    return () => window.clearInterval(timer)
  }, [awaitingReply])
  if (failed) return <section className="card"><EmptyState icon="danger" title="Não foi possível carregar a escala" role="alert">
    <button onClick={() => setAttempt(n => n + 1)}><Icon name="refresh" />Tentar novamente</button></EmptyState></section>
  if (!bookings) return <section className="card"><Loading>Carregando escala…</Loading></section>
  if (!bookings.length) return <section className="card">{filtered
    ? <EmptyState icon="inbox" title="Nenhum plantão encontrado" role="status"><p>Nenhum plantão corresponde aos filtros nesta semana.</p></EmptyState>
    : <EmptyState icon="people" title="Nenhum profissional cadastrado" role="status"><p>Cadastre os profissionais para montar a escala.</p></EmptyState>}</section>

  const people = groupWeek(bookings, dates)
  const photos = new Map(professionals?.map(p => [p.id, photoUrl(p)]))
  const total = bookings.filter(b => b.id !== null).length
  return <section className="card">
    <div className="card-header"><Icon name="week" /><h2>Escala por profissional</h2><span className="badge">{total}</span>
      {canEdit && <span className="card-hint">Selecione um plantão para editar, duplicar ou pedir confirmação.</span>}</div>
    <div className="day-picker" role="group" aria-label="Dia da semana">
      {dates.map(day => <button key={day} aria-pressed={selected === day} onClick={() => setSelected(day)}>
        {formatDay(day, { weekday: 'short' }).replace('.', '')}<strong>{day.slice(-2)}</strong>
      </button>)}
    </div>
    {total === 0 && <Message appearance="information" role="status">Nenhum plantão previsto nesta semana.</Message>}
    <div className="table-scroll week-grid" tabIndex={0} role="region" aria-label="Escala da semana por profissional">
      <table><thead><tr><th scope="col">Profissional</th>{dates.map(day => <th scope="col" data-selected={selected === day} key={day} className={day === today ? 'is-today' : undefined}>
        <span className="weekday">{formatDay(day, { weekday: 'short' }).replace('.', '')}</span>
        <span className="day-number">{formatDay(day, { day: '2-digit', month: '2-digit' })}</span>
        {day === today && <span className="visually-hidden"> (hoje)</span>}
      </th>)}</tr></thead>
      <tbody>{people.map(person => <tr key={person.id}>
        <th scope="row"><span className="person"><Avatar name={person.name} photo={photos.get(person.id)} /><span>{person.name}<small>#{person.id}</small></span></span></th>
        {person.days.map((segments, i) => <td key={dates[i]} data-selected={selected === dates[i]} className={dates[i] === today ? 'is-today' : undefined}>{segments.length ? segments.map(s => {
          const badge = s.shift.confirmation_state && confirmationBadges[s.shift.confirmation_state]
          return <button type="button" className="week-shift" key={s.shift.id} onClick={() => onEdit(s.shift)} disabled={!canEdit}
            aria-label={`${canEdit ? 'Editar plantão' : 'Plantão'} de ${person.name}, ${s.location}, ${formatDay(dates[i], { dateStyle: 'short' })}, ${s.hours}`}>
            <strong>{s.hours}</strong><span>{s.location}</span>
            {s.shift.manual_coverage && <Lozenge appearance="danger">Sem cobertura</Lozenge>}
            {badge && s.shift.confirmation_state && <Lozenge appearance={badge[1]} title={confirmationLabels[s.shift.confirmation_state]}>{badge[0]}</Lozenge>}
          </button>
        }) : canEdit ? <button type="button" className="add-shift"
          aria-label={'Novo plantão para ' + person.name + ' em ' + formatDay(dates[i], { dateStyle: 'short' })}
          onClick={() => onAdd(dates[i], person.id)}><Icon name="plus" /></button> : <span className="blank" aria-label="Sem plantão">—</span>}</td>)}
      </tr>)}</tbody></table>
    </div>
    <div className="card-footer legend"><span>Confirmação pelo WhatsApp:</span>
      {(['sent', 'delivered', 'confirmed', 'declined', 'failed'] as const).map(state =>
        <Lozenge key={state} appearance={confirmationBadges[state][1]} title={confirmationLabels[state]}>{confirmationBadges[state][0]}</Lozenge>)}
    </div>
  </section>
}

export function WeeklySchedule() {
  const [start, setStart] = useState(currentMonday)
  const [pickedDay, setPickedDay] = useState('')
  const [editing, setEditing] = useState<EditableShift | null>(null)
  const [creating, setCreating] = useState<NewShift | null>(null)
  const canEdit = useCanEdit('escala')
  const [revision, setRevision] = useState(0)
  const [notice, setNotice] = useState('')
  // The grid keeps its rows on screen while it reloads after the editor closes.
  function closeEditor() {
    setEditing(null)
    setCreating(null)
    setRevision(n => n + 1)
  }
  const [professional, setProfessional] = useState('')
  const [location, setLocation] = useState('')
  const [catalogs, setCatalogs] = useState<{ professionals: Entry[], locations: Entry[] } | null>(null)
  const [catalogError, setCatalogError] = useState(false)
  const [retry, setRetry] = useState(0)
  useEffect(() => {
    const controller = new AbortController()
    setCatalogError(false)
    Promise.all([loadCatalog('professionals', controller.signal), loadCatalog('locations', controller.signal)])
      .then(([professionals, locations]) => setCatalogs({ professionals, locations }))
      .catch(() => { if (!controller.signal.aborted) setCatalogError(true) })
    return () => controller.abort()
  }, [retry])
  const params = new URLSearchParams({ start })
  if (professional) params.set('professional_id', professional)
  if (location) params.set('location_id', location)
  const query = params.toString()
  const end = moveDate(start, 6)
  const thisWeek = start === currentMonday()
  const selected = pickedDay >= start && pickedDay <= end ? pickedDay : thisWeek ? todayInSaoPaulo() : start
  const range = new Intl.DateTimeFormat('pt-BR', { dateStyle: 'long', timeZone: 'UTC' })
    .formatRange(new Date(start), new Date(end))
  return <>
    <section className="heading">
      <div>
        <h1>Escala semanal</h1>
        <p aria-live="polite">{range}</p>
      </div>
      <div className="actions">
        {canEdit && <CreateButton onPress={() => { setNotice(''); setCreating({ day: selected, professional: Number(professional) || undefined }) }}>Novo plantão</CreateButton>}
      </div>
    </section>
    <div className="card toolbar">
      <div className="week-nav">
        <div className="button-group">
          <button aria-label="Semana anterior" title="Semana anterior" onClick={() => setStart(s => moveDate(s, -7))}><Icon name="left" /></button>
          <button disabled={thisWeek} onClick={() => setStart(currentMonday())}>Semana atual</button>
          <button aria-label="Próxima semana" title="Próxima semana" onClick={() => setStart(s => moveDate(s, 7))}><Icon name="right" /></button>
        </div>
      </div>
      <div className="week-filters">
        <label><span className="visually-hidden">Profissional</span><Choice entries={catalogs?.professionals} icon="user" value={professional} disabled={!catalogs} onChange={v => setProfessional(v)}>
          <option value="">Todos os profissionais</option>
        </Choice></label>
        <label><span className="visually-hidden">Local de atendimento</span><Choice entries={catalogs?.locations} icon="location" value={location} disabled={!catalogs} onChange={v => setLocation(v)}>
          <option value="">Todos os locais</option>
        </Choice></label>
        {(professional || location) && <button className="subtle" onClick={() => { setProfessional(''); setLocation('') }}><Icon name="close" size={16} />Limpar filtros</button>}
      </div>
    </div>
    {catalogError && <Message appearance="danger" role="alert">Não foi possível carregar os filtros. <button onClick={() => setRetry(n => n + 1)}>Tentar novamente</button></Message>}
    {notice && <Message appearance="success" role="status">{notice}</Message>}
    {editing && <ShiftForm initial={editing} onClose={closeEditor} onSaved={message => { setNotice(message); closeEditor() }} />}
    {creating && <ShiftForm defaults={{ ...creating, location: Number(location) || undefined }} onClose={() => setCreating(null)} onSaved={message => { setNotice(message); closeEditor() }} />}
    <WeekGrid professionals={catalogs?.professionals} selected={selected} setSelected={setPickedDay} key={query} start={start} query={query} revision={revision} filtered={Boolean(professional || location)}
      onAdd={(day, professional) => { setNotice(''); setCreating({ day, professional }) }}
      onEdit={shift => { setNotice(''); setEditing(shift) }} />
  </>
}
