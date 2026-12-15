import { useEffect, useState, type ReactNode } from 'react'
import { useCanEdit, useSession } from './auth'
import { today, useReport } from './time'
import { interval, situations, type Filter, type Shift } from './Today'
import { currentMonday, moveDate, type Booking } from './WeeklySchedule'
import type { Alert } from './AttendanceAlerts'
import type { Charge } from './BillingPage'
import type { Item } from './StockPage'
import type { Link, Page } from './Navigation'
import { Icon, Loading, Lozenge, type IconName } from './ui'

export type HomeOptions = { create?: boolean, pendingOnly?: boolean, filter?: Filter, search?: string }
type Navigate = (page: Page, options?: HomeOptions) => void
type DailyRow = ReturnType<typeof interval>
const clock = new Intl.DateTimeFormat('pt-BR', { timeZone: 'America/Sao_Paulo', hour: '2-digit', minute: '2-digit', hourCycle: 'h23' })
const states = ['active', 'upcoming', 'done'] as const

function Tile({ title, icon, count, action, children }: {
  title: string, icon: IconName, count?: number, action?: ReactNode, children: ReactNode
}) {
  return <section className="card home-card" aria-label={title}>
    <header className="card-header">
      <Icon name={icon} /><h2>{title}</h2>
      {!!count && <span className="badge">{count}</span>}
      {action}
    </header>
    {children}
  </section>
}

function Hint({ icon, children }: { icon: IconName, children: ReactNode }) {
  return <div className="home-hint"><Icon name={icon} size={21} />{children}</div>
}

function Retry({ refresh }: { refresh: () => void }) {
  return <Hint icon="warning">Não foi possível consultar os dados.
    <button onClick={refresh}>Tentar novamente</button>
  </Hint>
}

function DailySummary({ rows, navigate }: { rows: DailyRow[], navigate: Navigate }) {
  const counts = states.map(state => rows.filter(row => row.situation === state).length)
  return <Tile icon="layout" title="Resumo dos plantões" action={<button onClick={() => navigate('shifts')}>Ver todos</button>}>
    <div className="day-summary">
      <strong>{rows.length === 1 ? '1 plantão' : rows.length + ' plantões'} hoje</strong>
      <div className="summary-track" aria-hidden="true">
        {states.map((state, i) => counts[i] > 0 && <span key={state} className={state} style={{ flex: counts[i] }} />)}
      </div>
      <div className="summary-counts">
        {states.map((state, i) => <button key={state} onClick={() => navigate('shifts', { filter: state })}>
          <span><i className={state} />{['Em andamento', 'A iniciar', 'Encerrados'][i]}</span>
          <strong>{counts[i]}</strong>
        </button>)}
      </div>
    </div>
  </Tile>
}

function Agenda({ rows, navigate }: { rows: DailyRow[], navigate: Navigate }) {
  const canCreate = useCanEdit('escala')
  const ordered = states.flatMap(state => rows.filter(r => r.situation === state))
  if (!ordered.length) return <Hint icon="calendar">Nenhum plantão agendado para hoje.
    {canCreate && <button onClick={() => navigate('shifts', { create: true })}><Icon name="plus" size={16} />Novo plantão</button>}
  </Hint>
  return <div className="home-list agenda">
    {ordered.slice(0, 5).map(({ shift, situation }) => {
      const [label, appearance] = situations[situation]
      return <button key={shift.id} onClick={() => navigate('shifts', { search: shift.professional })}>
        <span className="agenda-hour">{shift.starts_at.slice(-5)}<small>{shift.ends_at.slice(-5)}</small></span>
        <span className="row-label">{shift.professional}<small>{shift.location}</small></span>
        {shift.needs_coverage && situation !== 'done' ? <Lozenge appearance="danger">Sem cobertura</Lozenge> :
          <Lozenge appearance={appearance}>{label}</Lozenge>}
      </button>
    })}
    {ordered.length > 5 && <button className="agenda-more" onClick={() => navigate('shifts')}>
      Ver mais {ordered.length - 5} <Icon name="right" size={14} />
    </button>}
  </div>
}

function WeekTrend({ navigate, report, monday }: {
  navigate: Navigate, report: ReturnType<typeof useReport<Booking>>, monday: string
}) {
  const { rows, error, refresh } = report
  const [metric, setMetric] = useState('shifts')
  const shifts = rows?.filter((row): row is Booking & { starts_at: string, ends_at: string } =>
    row.id !== null && !!row.starts_at && !!row.ends_at) ?? []
  const days = Array.from({ length: 7 }, (_, i) => {
    const date = moveDate(monday, i)
    // Include overnight shifts on each day they cover, just like the weekly grid.
    const items = shifts.filter(s => s.starts_at.slice(0, 10) <= date && s.ends_at > date + 'T00:00')
    const count = metric === 'shifts' ? items.length : new Set(items.map(s => s.professional_id)).size
    return { date, label: ['Seg', 'Ter', 'Qua', 'Qui', 'Sex', 'Sáb', 'Dom'][i], count }
  })
  const max = Math.max(2, ...days.map(d => d.count))
  const line = days.map(({ count }, i) => (i * 60) + ',' + (100 - count * 96 / max)).join(' ')
  return <Tile title="Escala da semana" icon="chart" action={<button onClick={() => navigate('week')}>Ver escala</button>}>
    {error ? <Retry refresh={refresh} /> : !rows ? <Loading>Consultando a semana…</Loading> :
      !shifts.length ? <Hint icon="week">Nenhum plantão nesta semana.</Hint> :
      <div className="week-trend">
        <div className="week-stats">
          <div>Plantões<strong>{shifts.length}</strong></div>
          <div>Profissionais<strong>{new Set(shifts.map(s => s.professional_id)).size}</strong></div>
          <div>Locais<strong>{new Set(shifts.map(s => s.location_id)).size}</strong></div>
          <div>Dias com plantão<strong>{days.filter(d => d.count > 0).length}</strong></div>
        </div>
        <div className="trend">
          <select aria-label="Indicador semanal" value={metric} onChange={e => setMetric(e.target.value)}>
            <option value="shifts">Plantões</option><option value="people">Profissionais</option>
          </select>
          <svg viewBox="-6 -6 372 114" role="img" aria-label={days.map(d => d.label + ' ' + d.count).join(', ')}>
            <defs><linearGradient id="trend-fill" x1="0" x2="0" y1="0" y2="1">
              <stop stopColor="currentColor" stopOpacity=".16" /><stop offset="1" stopColor="currentColor" stopOpacity="0" />
            </linearGradient></defs>
            {[4, 52, 100].map(y => <path key={y} d={'M0 ' + y + 'h360'} stroke="var(--line)" />)}
            <polygon points={'0,100 ' + line + ' 360,100'} fill="url(#trend-fill)" />
            <polyline points={line} fill="none" stroke="currentColor" strokeWidth="2" strokeLinejoin="round" />
            {days.map(({ date, count }, i) => <circle key={date} cx={i * 60} cy={100 - count * 96 / max}
              r="3.5" stroke="currentColor" strokeWidth="2" fill={date === today() ? 'var(--lime)' : 'var(--surface)'} />)}
          </svg>
          <div className="trend-days">{days.map(d => <span key={d.date}>{d.label}<strong>{d.count}</strong></span>)}</div>
        </div>
      </div>}
  </Tile>
}

function FirstSchedule({ navigate }: { navigate: Navigate }) {
  return <section className="card first-schedule">
    <div>
      <h2>Monte sua primeira escala</h2>
      <p>Cadastre quem vai atender e onde. Depois, escolha o horário do primeiro plantão.</p>
      <div className="actions">
        <button className="primary" onClick={() => navigate('professionals', { create: true })}>Novo profissional</button>
        <button onClick={() => navigate('locations', { create: true })}>Novo local</button>
      </div>
    </div>
    <ol>
      <li><span>1</span>Cadastre um profissional</li>
      <li><span>2</span>Adicione o local de atendimento</li>
      <li><span>3</span>Agende o plantão na escala</li>
    </ol>
  </section>
}

function quantity(count: number | undefined, one: string, many: string) {
  return count ? count + ' ' + (count === 1 ? one : many) : ''
}

export function Home({ links, navigate }: { links: Link[], navigate: Navigate }) {
  const user = useSession()?.user
  const name = user?.name.trim().split(/\s+/)[0]
  const [now, setNow] = useState(() => new Date())
  useEffect(() => {
    const tick = () => setNow(new Date())
    const timer = window.setInterval(tick, 15000)
    window.addEventListener('focus', tick)
    return () => { window.clearInterval(timer); window.removeEventListener('focus', tick) }
  }, [])
  const [hour, minute] = clock.format(now).split(':').map(Number)
  const greeting = hour < 12 ? 'Bom dia' : hour < 18 ? 'Boa tarde' : 'Boa noite'
  const date = today()
  const can = (page: Page) => links.some(link => link.page === page)
  const monday = currentMonday()
  const week = useReport<Booking>(can('week') ? '/api/shifts/week?start=' + monday : null, 60)
  // The weekly query includes every professional, including those with no bookings.
  const firstSchedule = week.rows?.length === 0 && user?.access.escala === 'write' &&
    user.access.profissionais === 'write' && user.access.locais === 'write'
  const shifts = useReport<Shift>(can('shifts') ? '/api/shifts/today' : null, 20)
  const alerts = useReport<Alert>(can('time') ? '/api/time/alerts?day=' + date : null, 20)
  const coverage = useReport<{ id: number }>(can('coverage') ? '/api/coverage' : null, 30)
  const stock = useReport<Item>(can('stock') ? '/api/stock' : null, 60)
  const billing = useReport<Charge>(can('billing') ? '/api/billing?month=' + date.slice(0, 7) + '&sandbox=false' : null, 60)
  const day = date.slice(8) + '/' + date.slice(5, 7)
  const daily = shifts.rows?.map(shift => interval(shift, day, hour * 60 + minute))
  const pendingAlerts = alerts.rows?.filter(a => !a.reviewed_at).length
  const tasks = [
    { page: 'time', title: 'Alertas de ponto para conferir', count: pendingAlerts, report: alerts, action: 'Conferir' },
    { page: 'coverage', title: 'Pedidos de cobertura', count: coverage.rows?.length, report: coverage, action: 'Ver fila' },
    { page: 'stock', title: 'Materiais para repor', count: stock.rows?.filter(i => i.balance <= i.minimum).length, report: stock, action: 'Ver itens' },
    { page: 'billing', title: 'Cobranças vencidas neste mês', count: billing.rows?.filter(c => c.state === 'overdue').length, report: billing, action: 'Ver cobranças' },
    { page: 'shifts', title: 'Plantões de hoje', count: daily?.length, report: shifts, action: 'Ver escala' },
  ] as const
  const visible = tasks.filter(item => can(item.page))
  const loading = visible.some(item => !item.report.error && !item.report.rows)
  const pending = visible.filter(item => item.count || item.report.error)
  const summary = [
    quantity(daily?.length, 'plantão hoje', 'plantões hoje'),
    quantity(pendingAlerts, 'alerta de ponto', 'alertas de ponto'),
    quantity(coverage.rows?.length, 'cobertura em aberto', 'coberturas em aberto'),
  ].filter(Boolean).join(' · ')
  const shortcuts = links.filter(link => link.page !== 'home' && !['shifts', 'week'].includes(link.page))
  const work = visible.length > 0 && <Tile title="Para você hoje" icon="list">
    {loading && !pending.length ? <Loading>Consultando pendências…</Loading> :
      !pending.length ? <Hint icon="success">Nenhuma pendência por aqui.</Hint> :
      <div className="home-list tasks">{pending.map(item => {
        const link = links.find(link => link.page === item.page)!
        return <button key={item.page} onClick={() => item.report.error ? item.report.refresh() : navigate(item.page, { pendingOnly: true })}>
          <span className="task-icon"><Icon name={link.icon} size={18} />
            {!!item.count && <b>{item.count}</b>}</span>
          <span className="row-label">{item.report.error ? link.title + ' indisponível' : item.title}</span>
          <span className="task-action">{item.report.error ? 'Tentar novamente' : item.action}</span>
        </button>
      })}</div>}
  </Tile>
  return <div className="home">
    <header className="greeting">
      <h1>{greeting}{name && ', ' + name}</h1>
      <p>{firstSchedule ? 'Vamos preparar a sua equipe para o primeiro atendimento.' :
        summary || (loading ? 'Atualizando seu resumo…' : 'Confira suas atividades e acesse as áreas da equipe.')}</p>
    </header>
    {firstSchedule && <FirstSchedule navigate={navigate} />}
    <div className="home-columns">
      <div>
        {work}
        {daily && !firstSchedule && <DailySummary rows={daily} navigate={navigate} />}
        {!!shortcuts.length && <Tile title="Acesso rápido" icon="arrow">
          <div className="home-list shortcuts">{shortcuts.map(link =>
            <button key={link.page} onClick={() => navigate(link.page)}>
              <Icon name={link.icon} size={17} /><span className="row-label">{link.title}</span><Icon name="right" size={15} />
            </button>)}</div>
        </Tile>}
      </div>
      {can('shifts') && !firstSchedule && <div>
        <Tile title="Plantões de hoje" icon="calendar" count={daily?.length}
          action={<button onClick={() => navigate('shifts')}>Ver todos</button>}>
          {shifts.error ? <Retry refresh={shifts.refresh} /> : !daily ? <Loading>Consultando plantões…</Loading> :
            <Agenda rows={daily} navigate={navigate} />}
        </Tile>
        <WeekTrend navigate={navigate} monday={monday} report={week} />
      </div>}
    </div>
  </div>
}
