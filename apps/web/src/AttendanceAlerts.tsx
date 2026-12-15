import { Choice } from './Choice'
import { DateControl } from './DateControl'
import { useState, type FormEvent } from 'react'
import { useCanEdit } from './auth'
import { DeliveryBadge, type Delivery } from './WhatsAppPage'
import { record, today, useReport } from './time'
import { EmptyState, FormDialog, Icon, Loading, Lozenge, matches, Message, NoResults, SearchField, type Appearance } from './ui'

const labels = {
  waiting: 'Entrada pendente', possible: 'Possível falta', missing: 'Encerrado sem entrada', late: 'Entrada em atraso',
}
const tones: Record<keyof typeof labels, Appearance> = {
  waiting: 'warning', possible: 'danger', missing: 'danger', late: 'information',
}
export type Alert = {
  id: number, version: number, entry_id: number, kind: keyof typeof labels,
  professional: string, location: string, starts_at: string, ends_at: string,
  replacement: string | null,
  whatsapp_state: Delivery | null,
  first_entry: string | null, minutes: number, late_minutes: number, absence_minutes: number,
  reviewed_at: string | null, reviewed_by: string | null, note: string | null, absence: boolean | null,
}

function useAlerts(day: string) {
  return useReport<Alert>('/api/time/alerts?day=' + day, 20)
}

export function AlertBanner({ open }: { open: () => void }) {
  const { rows, error } = useAlerts(today())
  const pending = rows?.filter(a => !a.reviewed_at) ?? []
  if (error) return <Message appearance="warning" role="alert">Alertas de ponto indisponíveis. <button onClick={open}>Verificar</button></Message>
  if (!pending.length) return null
  const urgent = pending.filter(a => a.kind === 'possible' || a.kind === 'missing').length
  return <button className={'coverage-alert' + (urgent ? ' urgent-time' : '')} onClick={open}>
    <Icon name="clock" /><span>{pending.length} {pending.length === 1 ? 'alerta de ponto pendente' : 'alertas de ponto pendentes'}
      {urgent > 0 && ' · ' + urgent + ' sem entrada após o limite ou término'}</span>
    <strong>Ver alertas <Icon name="arrow" size={17} /></strong>
  </button>
}

function ReviewDialog({ item, close }: { item: Alert, close: (saved: boolean) => void }) {
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState('')
  async function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault()
    if (saving) return
    const fields = new FormData(e.currentTarget)
    setSaving(true)
    const problem = await record('alerts/' + item.id + '/review', {
      version: item.version, kind: item.kind, entry_id: item.entry_id,
      absence: fields.has('absence'), note: fields.get('note'),
    })
    if (problem) { setError(problem); setSaving(false) }
    else close(true)
  }
  return <FormDialog title="Conferir alerta" saving={saving} onClose={() => close(false)}>
    <form onSubmit={submit}>
      <div className="summary-box">
        <strong>{item.replacement ?? item.professional} · {item.location}</strong>
        {item.replacement && <span>Em substituição a {item.professional}</span>}
        <span>#{item.id} · {item.starts_at} até {item.ends_at}</span>
        <span>{labels[item.kind]}</span>
      </div>
      <label>Conclusão da conferência
        <input name="note" required maxLength={500} disabled={saving} placeholder="Informe a providência, sem dados clínicos" />
      </label>
      {item.kind === 'missing' && <label className="recipient-permission">
        <input name="absence" type="checkbox" disabled={saving} />Verifiquei com a equipe e confirmo a falta neste plantão.
      </label>}
      {item.kind === 'missing' && <small>Se os avisos estiverem ativos, a confirmação pode gerar uma mensagem para a coordenação até uma hora após o término previsto.</small>}
      <small>A conferência registra seu nome e a data. Não altera horas nem gera descontos. Se a situação mudar, o plantão será reavaliado.</small>
      {error && <Message appearance="danger" role="alert">{error}</Message>}
      <div className="actions dialog-footer">
        <button type="button" disabled={saving} className="subtle" onClick={() => close(false)}>Cancelar</button>
        <button className="primary" disabled={saving}>{saving ? 'Salvando…' : 'Salvar conferência'}</button>
      </div>
    </form>
  </FormDialog>
}

export function AttendanceAlerts({ pendingOnly = false }: { pendingOnly?: boolean }) {
  const canEdit = useCanEdit('ponto')
  const [selectedDay, setSelectedDay] = useState('')
  const date = selectedDay || today()
  const [query, setQuery] = useState('')
  const [filter, setFilter] = useState(pendingOnly ? 'pending' : 'all')
  const [item, setItem] = useState<Alert | null>(null)
  const [saved, setSaved] = useState(false)
  const { rows, refresh, error } = useAlerts(date)
  const pending = (rows ?? []).filter(a => !a.reviewed_at)
  const visible = (rows ?? []).filter(a => {
    const status = filter === 'all' || (filter === 'reviewed' ? a.reviewed_at : filter === 'pending' ? !a.reviewed_at : a.kind === filter)
    return status && matches(query, a.professional, a.replacement ?? '', a.location, a.id)
  })
  function selectDay(value: string) {
    if (!value) return
    setSelectedDay(value === today() ? '' : value)
    setSaved(false)
  }
  return <>
    <div className="card time-tools">
      <div className="card-header">
        <DateControl label="Data dos alertas" value={date} onChange={v => selectDay(v)} />
        <button onClick={() => { selectDay(today()); refresh() }}>Hoje</button>
        <button aria-label="Atualizar alertas" className="square" onClick={refresh}><Icon name="refresh" /></button>
        <Choice className="alert-filter" aria-label="Filtrar alertas" value={filter} onChange={v => setFilter(v)}>
          <option value="all">Todos os alertas</option><option value="pending">Pendentes</option><option value="reviewed">Conferidos</option>
          {Object.entries(labels).map(([value, label]) => <option key={value} value={value}>{label}</option>)}
        </Choice>
        <SearchField placeholder="Profissional, local ou nº do plantão" value={query} onChange={setQuery} />
      </div>
      <p>Limites definidos em Locais. A primeira entrada válida inclui substitutos. Plantões sem cobertura ficam na fila de Coberturas até o término. Os avisos automáticos são ativados na página WhatsApp.</p>
    </div>
    {saved && <Message appearance="success" role="status">Conferência registrada.</Message>}
    <section className="card">
      <div className="card-header"><Icon name="bell" /><h2>Alertas do dia</h2>
        {rows && <Lozenge appearance={pending.length ? 'warning' : 'success'}>{pending.length} pendentes</Lozenge>}
        <span className="card-hint">Atualização a cada 20 segundos · São Paulo</span>
      </div>
      {error ? <Message appearance="danger" role="alert">Falha ao consultar os alertas. Tente atualizar.</Message>
        : !rows ? <Loading>Conferindo entradas…</Loading>
        : !rows.length ? <EmptyState title="Nenhum alerta nesta data" icon="success" />
        : !visible.length ? <NoResults clear={() => { setQuery(''); setFilter('all') }} />
        : visible.map(a => <article className="attendance-alert" key={a.id}>
          <div><strong>{a.replacement ?? a.professional}</strong>
            {a.replacement && <p>Em substituição a {a.professional}</p>}
            <p>{a.location} · #{a.id}</p>
            <small>{a.starts_at} até {a.ends_at}</small></div>
          <div>
            <Lozenge appearance={a.absence ? 'danger' : tones[a.kind]}>{a.absence ? 'Falta confirmada' : labels[a.kind]}</Lozenge>
            <p>{a.first_entry ? 'Entrada em ' + a.first_entry + ' · ' + a.minutes + ' min de atraso' :
              a.kind === 'missing' ? 'Sem marcação válida durante o plantão' : a.minutes + ' min desde o início previsto'}</p>
            <small>Limites de {a.late_minutes} e {a.absence_minutes} min</small>
            {a.whatsapp_state && <div className="alert-delivery"><DeliveryBadge state={a.whatsapp_state} /></div>}
          </div>
          <div>{a.reviewed_at ? <><strong>Conferido por {a.reviewed_by}</strong><p>{a.note}</p><small>{a.reviewed_at}</small></>
            : canEdit ? <button onClick={() => { setItem(a); setSaved(false) }}>Conferir</button> : <small>Aguardando conferência</small>}</div>
        </article>)}
    </section>
    {item && <ReviewDialog item={item} close={ok => { setItem(null); setSaved(ok); refresh() }} />}
  </>
}
