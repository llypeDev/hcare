import { MonthControl } from './DateControl'
import { useState } from 'react'
import { exportCSV } from './csv'
import { duration, today, useReport, type Line } from './time'
import { Avatar, EmptyState, Icon, Loading, Lozenge, matches, Message, NoResults, SearchField, ExportButton } from './ui'

function totals(lines: Line[]) {
  return lines.reduce((sum, line) => ({
    planned: sum.planned + line.planned,
    worked: sum.worked + line.worked,
    paused: sum.paused + line.paused,
    pending: sum.pending + line.pending + Number(line.gap > 0),
  }), { planned: 0, worked: 0, paused: 0, pending: 0 })
}

function status(line: Line) {
  if (line.pending) return 'Jornada aberta'
  if (line.gap > 0) return line.gap === line.planned ? 'Sem registro' : 'Registro parcial'
  return line.completed ? 'Com saída' : line.ended ? 'Substituído' : 'Previsto'
}

function download(month: string, lines: Line[]) {
  const data = [
    ['Competência', 'ID profissional', 'Profissional', 'Plantão', 'Local', 'Início previsto', 'Fim previsto',
      'Previsto (s)', 'Intervalo (s)', 'Trabalhado (s)', 'Trabalhado (h:mm:ss)', 'Períodos encerrados', 'Sem registro no plantão (s)', 'Situação'],
    ...lines.map(l => [month, l.professional_id, l.professional, l.shift_id, l.location, l.starts_at, l.ends_at,
      l.planned, l.paused, l.worked, duration(l.worked), l.completed, l.gap, status(l)]),
  ]
  exportCSV('pre-folha-' + month + '.csv', data)
}

function Person({ lines }: { lines: Line[] }) {
  const total = totals(lines)
  const first = lines[0]
  return <details className="pay-person">
    <summary>
      <span className="person"><Avatar name={first.professional} /><span>{first.professional}
        <small>#{first.professional_id} · {lines.length} {lines.length === 1 ? 'plantão' : 'plantões'}</small></span></span>
      {total.pending > 0 && <Lozenge appearance="warning">Conferir ({total.pending})</Lozenge>}
      <span className="pay-hours"><small>Trabalhado</small><strong>{duration(total.worked)}</strong></span>
      <Icon name="down" />
    </summary>
    <p>Previsão de {duration(total.planned)} · Intervalos de {duration(total.paused)}</p>
    {lines.map(l => <div className="pay-line" key={l.shift_id}>
      <span><strong>{l.location} · #{l.shift_id}</strong><small>{l.starts_at} até {l.ends_at}</small></span>
      <span><small>Previsto</small>{duration(l.planned)}</span>
      <span><small>Intervalo</small>{duration(l.paused)}</span>
      <span><small>Trabalhado</small>{duration(l.worked)}</span>
      <span><Lozenge appearance={l.pending || l.gap ? 'warning' : l.completed ? 'success' : 'neutral'}>{status(l)}</Lozenge>
        {l.gap > 0 && <small>{duration(l.gap)} sem registro</small>}</span>
    </div>)}
  </details>
}

export function Payroll() {
  const [month, setMonth] = useState(() => today().slice(0, 7))
  const [search, setSearch] = useState('')
  const { rows, refresh, error } = useReport<Line>('/api/payroll?month=' + month)
  const visible = (rows ?? []).filter(l => matches(search, l.professional, l.professional_id))
  const groups = new Map<number, Line[]>()
  for (const l of visible) {
    if (!groups.has(l.professional_id)) groups.set(l.professional_id, [])
    groups.get(l.professional_id)!.push(l)
  }
  const total = totals(visible)
  return <>
    <div className="card time-tools">
      <div className="card-header">
        <MonthControl label="Competência" value={month} onChange={v => { if (v) setMonth(v) }} />
        <button className="square" onClick={refresh} aria-label="Atualizar"><Icon name="refresh" /></button>
        <ExportButton disabled={!visible.length} onPress={() => download(month, visible)} />
        <SearchField placeholder="Nome ou nº do profissional" value={search} onChange={setSearch} />
      </div>
      <p>Somente períodos encerrados entram nas horas trabalhadas. O CSV inclui os profissionais filtrados, sem valores de pagamento.</p>
    </div>
    {error ? <Message appearance="danger" role="alert">Não foi possível carregar a pré-folha. Tente atualizar.</Message>
      : !rows ? <Loading>Apurando horas…</Loading>
      : !rows.length ? <section className="card"><EmptyState icon="calendar" title="Nenhum plantão nesta competência" /></section>
      : !visible.length ? <NoResults clear={() => setSearch('')} /> : <>
        <div className="pay-totals">
          <div><span>Trabalhado</span><strong>{duration(total.worked)}</strong></div>
          <div><span>Previsto no mês</span><strong>{duration(total.planned)}</strong></div>
          <div><span>Intervalos</span><strong>{duration(total.paused)}</strong></div>
          <div><span>Pendências</span><strong>{total.pending}</strong></div>
        </div>
        {total.pending > 0 && <Message appearance="warning" role="status">Confira as jornadas abertas e os trechos de plantões encerrados sem registro. A ausência de marcações não comprova falta.</Message>}
        <section className="card">
          <div className="card-header"><Icon name="clock" /><h2>Horas por profissional</h2><span className="badge">{groups.size}</span>
            <span className="card-hint">Selecione uma pessoa para conferir cada plantão.</span></div>
          {Array.from(groups, ([id, lines]) => <Person key={month + '-' + id} lines={lines} />)}
          <p className="card-footer hint">Durações em horas, minutos e segundos. Cada mês contabiliza somente o trecho correspondente no horário de São Paulo. A previsão inclui plantões futuros.</p>
        </section>
      </>}
  </>
}
