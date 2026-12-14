import { useEffect, useState } from 'react'
import { useCanEdit } from './auth'
import { Avatar, EmptyState, ExportButton, FormDialog, Icon, Loading, Lozenge, matches, Message, NoResults, SearchField } from './ui'
import { Choice } from './Choice'
import { MonthControl } from './DateControl'
import { duration, today } from './time'
import { brDate, contracts, download, money, paid, status, type Person, type Row, type Save, type Sheet } from './payrun'
import { ConfirmAction, SocialPanel, Statement, actionLabels, type Action } from './PayRunActions'
import { PayEditor, ShiftLines } from './PayEditor'
import './payrun.css'

type Modal = { type: Action | 'edit' | 'statement' | 'add', row?: Row, id?: number }
const labels = { ...actionLabels, edit: 'Remuneração', statement: 'Demonstrativo individual', add: 'Incluir profissional' }
const tabs = ['Profissionais', 'Pagamentos', 'eSocial', 'Histórico']
const blank = (p: Person): Row => ({ ...p, terms: null, amounts: null, reviewed: false, worked: 0, lines: [], source: '' })

function Metrics({ sheet }: { sheet: Sheet }) {
  const all = sheet.rows.reduce((s, row) => {
    const a = row.amounts
    return { gross: s.gross + (a?.gross ?? 0), net: s.net + (a?.net ?? 0), employer: s.employer + (a?.employer ?? 0),
      paid: s.paid + paid(sheet, row.id), reviewed: s.reviewed + Number(row.reviewed) }
  }, { gross: 0, net: 0, employer: 0, paid: 0, reviewed: 0 })
  const completed = sheet.closed ? all.paid : all.reviewed
  const total = sheet.closed ? all.net : sheet.rows.length
  return <section className="card run-metrics" aria-label="Totais da competência">
    <div className="run-highlight"><span>{sheet.closed ? 'Líquido da folha' : 'Líquido previsto'}</span><strong>{money(all.net)}</strong>
      <small>{sheet.closed ? 'Pago ' + money(all.paid) : all.reviewed + ' de ' + sheet.rows.length + ' conferidos'}</small>
      <progress aria-label={sheet.closed ? 'Total pago' : 'Conferências'} value={completed} max={total || 1} /></div>
    <div><span>Proventos</span><strong>{money(all.gross)}</strong><small>Descontos de {money(all.gross - all.net)}</small></div>
    <div><span>Encargos</span><strong>{money(all.employer)}</strong><small>Custo total de {money(all.gross + all.employer)}</small></div>
    <div><span>Saldo a pagar</span><strong>{money(all.net - all.paid)}</strong><small>{sheet.closed ? 'Pagamentos registrados' : 'Sujeito à conferência'}</small></div>
  </section>
}

export function PayRunPage() {
  const edit = useCanEdit('folha')
  const [month, setMonth] = useState(() => today().slice(0, 7))
  const [revision, setRevision] = useState(0)
  const [sheet, setSheet] = useState<Sheet>()
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')
  const [busy, setBusy] = useState(false)
  const [dialog, setDialog] = useState<Modal>()
  const [search, setSearch] = useState('')
  const [filter, setFilter] = useState('')
  const [tab, setTab] = useState(0)
  const url = '/api/folha/' + month
  useEffect(() => {
    const controller = new AbortController()
    fetch(url, { signal: controller.signal }).then(async response => {
      if (!response.ok) throw new Error()
      const data = await response.json()
      if (!controller.signal.aborted) setSheet(data)
    }).catch(() => { if (!controller.signal.aborted) setError('Falha ao abrir a competência. Confira o acesso e atualize.') })
    return () => controller.abort()
  }, [url, revision])
  function open(modal?: Modal) { setError(''); setNotice(''); setDialog(modal) }
  function refresh(message = '') {
    open(); setSheet(undefined); setNotice(message); setRevision(r => r + 1)
  }
  const save: Save = async (payload, message, suffix = '') => {
    if (!sheet || busy) return
    setBusy(true); setError('')
    try {
      const response = await fetch(url + suffix, { method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ revision: sheet.revision, ...payload }) })
      if (response.ok) { setFilter(''); setSearch(''); refresh(message) }
      else setError([403,409,422,502,503].includes(response.status) ? await response.text() : 'Falha ao salvar. Atualize antes de tentar de novo.')
    } catch { setError('Conexão interrompida. Confira o histórico antes de repetir.') }
    finally { setBusy(false) }
  }
  const visible = sheet?.rows.filter(r => (!filter || status(sheet, r) === filter) && matches(search, r.name, r.role ?? '', r.id, r.terms?.registration))
  const remaining = sheet?.rows.filter(r => !r.reviewed).length
  const row = dialog?.row
  const close = () => open()
  return <>
    <section className="heading run-heading">
      <div><div className="actions"><h1>Folha</h1>{sheet && <Lozenge appearance={sheet.closed ? 'success' : 'discovery'}>{sheet.closed ? 'Fechada' : 'Em conferência'}</Lozenge>}</div>
        <p>Remuneração, encargos e pagamentos da equipe.</p></div>
      <div className="actions">
        <MonthControl label="Competência" value={month} onChange={m => { if (!busy) { setMonth(m); setFilter(''); setSearch(''); refresh() } }} />
        <button className="square" disabled={busy} aria-label="Atualizar folha" onClick={() => refresh()}><Icon name="refresh" /></button>
        {sheet && edit && (sheet.closed ?
          <button disabled={busy} onClick={() => open({ type: 'reopen' })}>Reabrir</button>
          : <button className="primary" disabled={!sheet.rows.length || !!remaining || busy} onClick={() => open({ type: 'close' })}><Icon name="lock" size={16} />Fechar competência</button>)}
      </div>
    </section>
    {!dialog && error && <Message role="alert" appearance="danger">{error}</Message>}
    {notice && <Message role="status" appearance="success">{notice}</Message>}
    {!sheet ? !error && <Loading>Apurando competência…</Loading> : <>
      <Metrics sheet={sheet} />
      <div className="run-tabs" role="group" aria-label="Seção da folha">
        {tabs.map((label, i) => <button key={label} aria-pressed={tab === i} onClick={() => { setTab(i); setNotice(''); setError('') }}>{label}</button>)}
      </div>
      <section className="card run-card">
        {tab === 0 && <>
          <div className="card-header">
            <SearchField value={search} onChange={setSearch} placeholder="Buscar profissional" />
            <Choice aria-label="Filtrar situação" value={filter} onChange={setFilter}>
              <option value="">Todas as situações</option>
              {Array.from(new Set(sheet.rows.map(r => status(sheet, r)))).map(s => <option key={s} value={s}>{s}</option>)}
            </Choice>
            <ExportButton disabled={!visible?.length} onPress={() => download(month, sheet, visible ?? [])} />
            {edit && !sheet.closed && !!sheet.people.length && <button onClick={() => open({ type: 'add' })}><Icon name="plus" size={17} />Incluir profissional</button>}
          </div>
          {!sheet.rows.length ? <EmptyState icon="payrun" title="Nenhum profissional nesta competência">
            <p>Os plantões do mês aparecem aqui. Também é possível incluir quem recebe sem escala.</p></EmptyState> :
            !visible?.length ? <NoResults clear={() => { setSearch(''); setFilter('') }} /> :
            <div className="run-list">
              <div className="run-grid run-labels"><span>Profissional</span><span>Horas</span><span>Proventos</span><span>Líquido</span><span>Situação</span><span /></div>
              {visible.map(r => {
                const title = status(sheet, r)
                const s = r.amounts
                return <div className="run-entry" key={r.id}>
                  <div className="run-grid">
                    <div className="run-identity"><Avatar name={r.name} /><div><strong>{r.name}</strong><small>{r.terms ? contracts[r.terms.contract] : r.role || 'Vínculo pendente'} · #{r.id}</small></div></div>
                    <span data-label="Horas">{duration(r.worked)}</span>
                    <span data-label="Proventos">{s ? money(s.gross) : '—'}</span>
                    <strong data-label="Líquido">{s ? money(s.net) : '—'}</strong>
                    <span><Lozenge appearance={['Pago', 'Conferido'].includes(title) ? 'success' : title === 'Sem valores' ? 'neutral' : 'warning'}>{title}</Lozenge></span>
                    {edit && !sheet.closed ? <button className="subtle" onClick={() => open({ type: 'edit', row: r })}>{r.terms ? 'Editar' : 'Definir valores'}</button>
                      : <button className="subtle" disabled={!s} onClick={() => open({ type: 'statement', row: r })}>Ver valores</button>}
                  </div>
                  <details className="run-detail">
                    <summary>Detalhes e plantões <Icon name="down" size={15} /></summary>
                    {r.terms?.note && <p>{r.terms.note}</p>}
                    <ShiftLines person={r} />
                    {!r.lines.length && <small>Sem plantão no mês.</small>}
                    <div className="actions">
                      {s && <button onClick={() => open({ type: 'statement', row: r })}>Demonstrativo</button>}
                      {edit && !sheet.closed && r.terms && <button className="subtle danger-text" onClick={() => open({ type: 'remove', row: r })}>Remover lançamentos</button>}
                    </div>
                  </details>
                </div>
              })}
            </div>}
          <p className="card-footer hint">{sheet.closed ? 'Fechada em ' + sheet.closed_at + ' · ' + sheet.approval :
            'Confira todos os profissionais antes de fechar. Os totais incluem rascunhos e o CSV respeita os filtros.'}</p>
        </>}
        {tab === 1 && (!sheet.closed ? <EmptyState icon="billing" title="Pagamentos após o fechamento"><p>Confira os valores e feche a competência para registrar pagamentos.</p></EmptyState> :
          <div className="run-panel"><h2>Controle de pagamentos</h2>{sheet.rows.map(r => {
            const p = paid(sheet, r.id), balance = (r.amounts?.net ?? 0) - p
            return <section key={r.id}>
              <div className="run-between"><div><strong>{r.name}</strong><small>Pago {money(p)} · Saldo {money(balance)}</small></div>
                {edit && balance > 0 ? <button onClick={() => open({ type: 'pay', row: r })}>Registrar pagamento</button> :
                  <Lozenge appearance={balance > 0 ? 'warning' : 'success'}>{status(sheet, r)}</Lozenge>}</div>
              {sheet.payments.filter(v => v.person === r.id).map(v =>
                <div key={v.id} className="run-between"><span>#{v.id} · {brDate(v.day)} · {v.reference} · {money(v.cents)}</span>
                  {v.reversed ? <small>Estornado</small> : edit && <button className="subtle" onClick={() => open({ type: 'reverse', id: v.id, row: r })}>Estornar</button>}</div>)}
            </section>
          })}</div>)}
        {tab === 2 && <SocialPanel sheet={sheet} canEdit={edit} busy={busy} save={save} />}
        {tab === 3 && <div className="run-panel"><h2>Histórico de {brDate(month)}</h2>
          {!sheet.events.length && <small>Nenhuma alteração registrada.</small>}
          {sheet.events.map((e, i) => <section key={i}><strong>{e.description}</strong><small>{e.at} · {e.name}</small></section>)}</div>}
      </section>
      {dialog && <FormDialog title={labels[dialog.type]} saving={busy} onClose={close}>
        {dialog.type === 'add' ? <div className="run-add">
          <p>Inclua um profissional sem plantão nesta competência.</p>
          <Choice aria-label="Profissional" icon="user" entries={sheet.people.map(p => ({ ...p, role: p.role ?? undefined }))} value="" onChange={v => {
            const person = sheet.people.find(p => p.id === Number(v))
            if (person) open({ type: 'edit', row: blank(person) })
          }}><option value="" disabled>Selecionar profissional</option></Choice></div>
          : dialog.type === 'edit' ? row && <PayEditor month={month} person={row} save={save} error={error} busy={busy} close={close} />
          : dialog.type === 'statement' ? row && <Statement sheet={sheet} row={row} month={month} />
          : <ConfirmAction action={dialog.type} month={month} id={dialog.id} row={row} sheet={sheet} busy={busy} error={error} save={save} close={close} />}
      </FormDialog>}
    </>}
  </>
}
