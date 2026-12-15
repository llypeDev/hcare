import { Choice } from './Choice'
import { DateControl, DateTimeControl } from './DateControl'
import { useEffect, useState, type FormEvent } from 'react'
import { useCanEdit } from './auth'
import { loadCatalog, type Entry } from './catalog'
import { Payroll } from './Payroll'
import { CheckLocation } from './Geolocation'
import { AttendanceAlerts } from './AttendanceAlerts'
import { Presence } from './Presence'
import { duration, record, today, useReport, type WorkShift, type Period } from './time'
import { EmptyState, FormDialog, Icon, Loading, Lozenge, matches, Message, NoResults, SearchField } from './ui'

type Edit = { shift: WorkShift, period?: Period }
const punchLabels = { enter: 'Registrar entrada', pause: 'Iniciar intervalo', resume: 'Registrar retorno', exit: 'Registrar saída' }
type Action = keyof typeof punchLabels

function Adjustment({ edit: { shift, period }, close, saved }: {
  edit: Edit, close: () => void, saved: (message: string) => void
}) {
  const [people, setPeople] = useState<Entry[]>([])
  const [pause, setPause] = useState(false)
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState('')
  useEffect(() => {
    if (period) return
    const controller = new AbortController()
    loadCatalog('professionals', controller.signal).then(setPeople)
      .catch(() => { if (!controller.signal.aborted) setError('Não foi possível carregar a equipe. Reabra o formulário.') })
    return () => controller.abort()
  }, [period])

  async function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault()
    if (saving) return
    const fields = new FormData(e.currentTarget)
    setSaving(true)
    const reason = String(fields.get('reason')).trim()
    const problem = period
      ? await record('periods/' + period.id + '/void', { reason })
      : await record(shift.id + '/manual', {
        reason, version: shift.version, professional_id: Number(fields.get('professional_id')),
        entered_at: fields.get('entered_at'), exited_at: fields.get('exited_at'),
        paused_at: fields.get('paused_at'), resumed_at: fields.get('resumed_at'),
      })
    if (problem) { setError(problem); setSaving(false) }
    else saved(period ? 'Período anulado e retirado da pré-folha.' : 'Período registrado na jornada de ' + shift.location + '.')
  }
  return <FormDialog title={period ? 'Anular período' : 'Lançar período realizado'} saving={saving} onClose={close}>
    <form onSubmit={submit}>
      <div className="summary-box">
        <strong>{shift.location} · Plantão #{shift.id}</strong>
        <span>{period ? period.professional : 'Previsto para ' + shift.professional}</span>
        {period ? <span>{period.entered_at} até {period.exited_at ?? 'agora'}</span> : <span>{shift.starts_at} até {shift.ends_at}</span>}
      </div>
      {period ? <Message appearance="warning" role="status">
        O período ficará no histórico e será excluído da soma de horas. Para corrigir horários, lance um novo período depois.
      </Message> : <fieldset disabled={saving}>
        <label>Quem trabalhou
          <Choice disabled={saving} key={people.length} icon="user" name="professional_id" required defaultValue={shift.professional_id}>
            {people.map(p => <option key={p.id} value={p.id}>{p.name} · #{p.id}</option>)}
          </Choice>
        </label>
        <DateTimeControl label="Entrada" name="entered_at" disabled={saving} />
        <label className="recipient-permission"><input type="checkbox" checked={pause} onChange={e => setPause(e.target.checked)} />Incluir intervalo</label>
        {pause && <><DateTimeControl label="Início do intervalo" name="paused_at" disabled={saving} />
          <DateTimeControl label="Retorno" name="resumed_at" disabled={saving} /></>}
        <DateTimeControl label="Saída" name="exited_at" disabled={saving} />
        <small>Horários de São Paulo. Em caso de troca, registre um período para cada profissional.</small>
      </fieldset>}
      <label>Justificativa<input name="reason" required maxLength={500} disabled={saving} placeholder="Informe o motivo sem dados clínicos" /></label>
      {error && <Message appearance="danger" role="alert">{error}</Message>}
      <div className="actions dialog-footer">
        <button type="button" className="subtle" onClick={close} disabled={saving}>Cancelar</button>
        <button className={period ? 'danger' : 'primary'} disabled={saving || (!period && !people.length)}>
          {saving ? 'Salvando…' : period ? 'Confirmar anulação' : 'Salvar período'}
        </button>
      </div>
    </form>
  </FormDialog>
}

function Markings({ period: p, edit, worker, refresh }: { period: Period, edit?: () => void, worker: boolean, refresh: () => void }) {
  return <div className={'markings' + (p.voided_at ? ' voided' : '')}>
    <div className="time-between">
      <strong>{p.professional}</strong>
      {p.voided_at ? <Lozenge>Anulado</Lozenge> : p.seconds !== null
        ? <Lozenge appearance="success">{duration(p.seconds)} trabalhadas</Lozenge>
        : <Lozenge appearance="warning">{p.paused_at && !p.resumed_at ? 'Em intervalo' : 'Em jornada'}</Lozenge>}
    </div>
    <dl>{[['Entrada', p.entered_at], ['Intervalo', p.paused_at], ['Retorno', p.resumed_at], ['Saída', p.exited_at]].map(([label, stamp]) =>
      <div key={label}><dt>{label}</dt><dd>{stamp ? <>{stamp.slice(11)} <small>{stamp.slice(0, 10)}</small></> : '—'}</dd></div>)}</dl>
    <div className="time-between">
      <small>#{p.id} · {p.manual_reason ? 'Lançamento manual' : 'Ponto pessoal'} · {p.recorded_by}
        {p.manual_reason && ' · ' + p.manual_reason}
        {p.voided_at && <><br />Anulado por {p.voided_by} em {p.voided_at} · {p.void_reason}</>}</small>
      {edit && !p.voided_at && <button className="subtle danger-text" onClick={edit}>Anular</button>}
    </div>
    {p.checks.map(check => <CheckLocation key={check.id} check={check} worker={worker} refresh={refresh} />)}
  </div>
}

function PunchControls({ shift, open, refresh }: { shift: WorkShift, open?: Period, refresh: (notice: string) => void }) {
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState('')
  const paused = open?.paused_at && !open.resumed_at
  const actions: Action[] = !open ? ['enter'] : paused ? ['resume'] : open.paused_at ? ['exit'] : ['pause', 'exit']

  async function punch(action: Action) {
    if (saving) return
    setSaving(true)
    const problem = await record(shift.id + '/punch', {
      action, version: shift.version,
      period_id: open?.id ?? (Math.max(0, ...shift.periods.map(p => p.id)) || null),
    })
    setSaving(false)
    if (problem) setError(problem)
    else refresh('Marcação registrada em ' + shift.location + '. Confira o horário abaixo.')
  }

  if (!open && !shift.can_enter) return null
  return <div className="card-footer">
    {error ? <Message appearance="danger" role="alert">{error} <button onClick={() => refresh('')}>Atualizar</button></Message>
      : <div className="actions">{actions.map(action => <button key={action} disabled={saving}
        className={action === 'pause' ? '' : 'primary'} onClick={() => punch(action)}>
        <Icon name="clock" />{punchLabels[action]}</button>)}</div>}
  </div>
}

function Attendance({ worker }: { worker: boolean }) {
  const canEdit = useCanEdit('ponto')
  const [day, setDay] = useState(today)
  const [search, setSearch] = useState('')
  const [edit, setEdit] = useState<Edit | null>(null)
  const [notice, setNotice] = useState('')
  const { rows, error, refresh } = useReport<WorkShift>('/api/time?day=' + day, 20)
  const visible = rows?.filter(s => matches(search, s.location, s.professional, s.id, ...s.periods.map(p => p.professional)))
  function saved(message: string) {
    setEdit(null)
    setNotice(message)
    setSearch('')
    refresh()
  }
  return <>
    <section className="card time-tools">
      <div className="card-header">
        <DateControl label="Data dos plantões" value={day} onChange={v => { if (v) { setDay(v); setNotice('') } }} />
        <button onClick={() => { setDay(today()); setNotice(''); refresh() }}>Hoje</button>
        <button className="square" aria-label="Atualizar" onClick={refresh}><Icon name="refresh" /></button>
        {!worker && <SearchField placeholder="Profissional, local ou nº do plantão" value={search} onChange={setSearch} />}
      </div>
      <p>Plantões do dia e jornadas ainda abertas de qualquer data. Horário de São Paulo.</p>
    </section>
    {notice && <Message appearance="success" role="status">{notice}</Message>}
    {error ? <Message appearance="danger" role="alert">Não foi possível carregar as jornadas. Tente atualizar.</Message>
      : !rows ? <Loading>Consultando jornadas…</Loading> : !rows.length ? <section className="card"><EmptyState icon="clock" title="Nenhum plantão nesta data" /></section>
      : !visible?.length ? <NoResults clear={() => setSearch('')} /> : visible.map(s => {
        const active = s.periods.filter(p => !p.voided_at)
        const open = active.find(p => !p.exited_at)
        return <section key={s.id} className="card time-record">
          <div className="card-header">
            <div><h2>{s.location} <small>#{s.id}</small></h2>
              <p>{s.professional} · {s.starts_at} até {s.ends_at}</p></div>
            <div className="actions">
              {s.needs_coverage && <Lozenge appearance="danger">Sem cobertura</Lozenge>}
              {!active.length && <Lozenge appearance={s.ended ? 'danger' : s.started ? 'warning' : 'neutral'}>
                {s.ended ? 'Sem registro' : s.started ? 'Sem entrada' : 'Previsto'}</Lozenge>}
              {canEdit && <button onClick={() => setEdit({ shift: s })}><Icon name="plus" />Lançar período</button>}
            </div>
          </div>
          {s.periods.map(p => <Markings key={p.id} period={p} worker={worker} refresh={refresh} edit={canEdit ? () => setEdit({ shift: s, period: p }) : undefined} />)}
          {worker && <PunchControls shift={s} open={open} refresh={saved} />}
        </section>
      })}
    {edit && <Adjustment edit={edit} close={() => { setEdit(null); refresh() }} saved={saved} />}
  </>
}

export type TimeTab = 'time' | 'alerts' | 'presence' | 'payroll'

export function TimePage({ worker, tab, setTab, pendingOnly }: { worker: boolean, pendingOnly?: boolean, tab: TimeTab, setTab: (tab: TimeTab) => void }) {
  const canManage = useCanEdit('ponto')
  return <>
    <div className="heading">
      <div><h1>{worker ? 'Meu ponto' : 'Ponto e pré-folha'}</h1>
        <p>{worker ? 'Registre a jornada no plantão correto. O horário vem do servidor.' :
          tab === 'payroll' ? 'Confira as horas por profissional antes do fechamento.' : tab === 'alerts' ?
          'Acompanhe atrasos e confira possíveis faltas.' : 'Compare os horários previstos com os períodos trabalhados.'}</p>
      </div>
      {!worker && <div className="coverage-tabs time-tabs" role="group" aria-label="Controle de jornada">
        <button aria-pressed={tab === 'time'} onClick={() => setTab('time')}><Icon name="clock" />Ponto</button>
        <button aria-pressed={tab === 'alerts'} onClick={() => setTab('alerts')}><Icon name="warning" />Alertas</button>
        {canManage && <button aria-pressed={tab === 'presence'} onClick={() => setTab('presence')}><Icon name="chat" />Presença</button>}
        <button aria-pressed={tab === 'payroll'} onClick={() => setTab('payroll')}><Icon name="list" />Pré-folha</button>
      </div>}
    </div>
    {tab === 'payroll' ? <Payroll /> : tab === 'presence' ? <Presence /> : tab === 'alerts' ? <AttendanceAlerts pendingOnly={pendingOnly} /> : <Attendance worker={worker} />}
  </>
}
