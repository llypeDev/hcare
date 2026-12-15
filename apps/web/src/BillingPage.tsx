import { Choice } from './Choice'
import { DateControl, MonthControl } from './DateControl'
import { useState } from 'react'
import { exportCSV } from './csv'
import { BillingIntegration, invoiceLabels, bankLabels } from './BillingIntegration'
import { LocationField, OperationForm } from './OperationForm'
import { today, useReport } from './time'
import { EmptyState, Icon, Loading, Lozenge, Message, NoResults, SearchField, matches, CreateButton, ExportButton } from './ui'

const labels = { open: 'A vencer', overdue: 'Vencida', paid: 'Recebida', cancelled: 'Cancelada' }
const tone = { open: 'information', overdue: 'danger', paid: 'success', cancelled: 'neutral' } as const
export type Charge = {
  sandbox: boolean, reference: string, bank_status: string | null, bank_settled: boolean,
  bank_payment_id: string | null, invoice_state: string | null, invoice_number: string | null,
  id: number, payer: string, description: string, location: string | null, due_on: string,
  cents: number, state: keyof typeof labels, created_at: string, created_by: string,
  closed_at: string | null, closed_by: string | null, received_on: string | null, cancellation: string | null,
}
type Action = { type: 'new' } | { type: 'receive' | 'cancel', charge: Charge }
const currency = new Intl.NumberFormat('pt-BR', { style: 'currency', currency: 'BRL' })
const money = (cents: number) => currency.format(cents / 100)
const day = (date: string) => date.split('-').reverse().join('/')

function download(month: string, charges: Charge[]) {
  exportCSV('faturamento-' + (charges[0]?.sandbox ? 'testes-' : '') + month + '.csv', [
    ['Nº', 'Pagador', 'Descrição', 'Local', 'Vencimento', 'Valor (R$)', 'Situação', 'Recebimento',
      'Motivo do cancelamento', 'Criada em', 'Criada por', 'Encerrada em', 'Encerrada por',
      'Ambiente', 'Baixa bancária', 'NFS-e', 'Número da nota'],
    ...charges.map(c => [c.id, c.payer, c.description, c.location ?? '', day(c.due_on),
      (c.cents / 100).toFixed(2).replace('.', ','), labels[c.state], c.received_on ? day(c.received_on) : '',
      c.cancellation ?? '', c.created_at, c.created_by, c.closed_at ?? '', c.bank_settled ? 'Asaas' : c.closed_by ?? '',
      c.sandbox ? 'Teste' : 'Operação', bankLabels[c.bank_status ?? ''] ?? '', invoiceLabels[c.invoice_state ?? ''] ?? '', c.invoice_number ?? '']),
  ])
}

function ChargeForm({ action, month, sandbox, close, done }: {
  action: Action, month: string, sandbox: boolean, close: () => void, done: (message: string, month?: string) => void
}) {
  const [due, setDue] = useState(month === today().slice(0, 7) ? today() : month + '-01')
  const [key] = useState(() => Array.from(crypto.getRandomValues(new Uint8Array(16)),
    n => n.toString(16).padStart(2, '0')).join(''))
  if (action.type === 'new') {
    return <OperationForm title={sandbox ? 'Nova cobrança de teste' : 'Nova cobrança'} button="Salvar cobrança" close={close} url="/api/billing"
      saved={() => done('Cobrança registrada.', due.slice(0, 7))}
      prepare={data => {
        const value = String(data.get('amount')).trim()
        if (!/^(?:\d{1,9}|\d{1,3}(?:\.\d{3}){1,2})(?:,\d{1,2})?$/.test(value))
          return 'Use vírgula para os centavos, como em 1.250,50.'
        const [whole, fraction = ''] = value.replaceAll('.', '').split(',')
        const cents = Number(whole + fraction.padEnd(2, '0'))
        if (!cents) return 'Informe um valor maior que zero.'
        return { sandbox, request_id: key, payer: data.get('payer'), description: data.get('description'),
          location_id: Number(data.get('location_id')) || null, cents, due_on: due }
      }}>
      <label>Pagador<input name="payer" maxLength={120} required placeholder="Empresa, convênio ou responsável" /></label>
      <label>Descrição<input name="description" required maxLength={180} placeholder="Ex. Plantões de dezembro" /></label>
      <LocationField />
      <div className="op-pair">
        <label>Valor (R$)<input name="amount" inputMode="decimal" required placeholder="0,00" maxLength={14} /></label>
        <label>Vencimento<DateControl label="Vencimento" required value={due} onChange={v => setDue(v)} /></label>
      </div>
      <small>Registro interno. Nenhum documento fiscal ou link de pagamento será emitido.</small>
    </OperationForm>
  }

  const charge = action.charge
  const receive = action.type === 'receive'
  return <OperationForm title={receive ? 'Registrar recebimento' : 'Cancelar cobrança'}
    button={receive ? 'Confirmar recebimento' : 'Confirmar cancelamento'} danger={!receive}
    url={'/api/billing/' + charge.id + '/close'} close={close}
    saved={() => done(receive ? 'Recebimento registrado.' : 'Cobrança cancelada.')}
    prepare={data => receive ? { action: 'receive', received_on: data.get('received_on') }
      : { action: 'cancel', reason: data.get('reason') }}>
    <div className="summary-box"><strong>#{charge.id} · {charge.payer}</strong>
      <span>{charge.description}</span><span>{money(charge.cents)} · Vencimento em {day(charge.due_on)}</span></div>
    {receive ? <label>Data do recebimento<DateControl label="Data do recebimento" required name="received_on" defaultValue={today()} max={today()} /></label>
      : <label>Motivo do cancelamento<input required maxLength={180} name="reason" /></label>}
    <small>{receive ? 'Confirme somente se o valor integral foi recebido.' : 'A cobrança continuará visível no histórico.'} Esta ação encerra o lançamento e não pode ser desfeita.</small>
  </OperationForm>
}

export function BillingPage({ create, pendingOnly }: { create?: boolean, pendingOnly?: boolean }) {
  const [month, setMonth] = useState(today().slice(0, 7))
  const [sandbox, setSandbox] = useState(false)
  const [selected, setSelected] = useState<Charge | null>(null)
  const { rows, error, refresh } = useReport<Charge>('/api/billing?month=' + month + '&sandbox=' + sandbox, 30)
  const [search, setSearch] = useState('')
  const [status, setStatus] = useState(pendingOnly ? 'overdue' : '')
  const [notice, setNotice] = useState('')
  const [action, setAction] = useState<Action | null>(create ? { type: 'new' } : null)
  const visible = rows?.filter(r => (!status || status === r.state || status === r.bank_status) &&
    matches(search, r.payer, r.location ?? '', r.description, r.id, r.invoice_number ?? '', r.bank_payment_id ?? ''))
  const sum = (state?: Charge['state']) => money((rows ?? []).reduce((s, r) =>
    s + ((state ? r.state === state : r.state !== 'cancelled') ? r.cents : 0), 0))
  function clear() { setSearch(''); setStatus('') }
  function open(value: Action) { setAction(value); setNotice('') }
  function close() { setAction(null); refresh() }

  return <>
    <div className="heading"><div><h1>Faturamento</h1><p>Contas a receber por mês de vencimento.</p></div>
      <div className="actions billing-actions"><CreateButton onPress={() => open({ type: 'new' })}>Nova cobrança</CreateButton>
        <button aria-pressed={sandbox} onClick={() => { setSandbox(!sandbox); setNotice(''); clear() }}>
          {sandbox ? 'Voltar à operação' : 'Área de testes'}</button>
      </div>
    </div>
    {sandbox && <Message appearance="warning" role="status" title="Ambiente de testes">
      Use dados fictícios. Os lançamentos desta área ficam fora do faturamento da operação.</Message>}
    {notice && <Message appearance="success" role="status">{notice}</Message>}
    <section className="card">
      <div className="card-header op-tools">
        <MonthControl label="Mês de vencimento" value={month} onChange={v => {
          if (v) { setMonth(v); setNotice(''); clear() }
        }} />
        <button className="square" onClick={refresh} aria-label="Atualizar cobranças"><Icon name="refresh" /></button>
        <Choice aria-label="Situação da cobrança" value={status} onChange={v => setStatus(v)}>
          <option value="">Todas as situações</option>
          <option value="review">Conferir baixa</option>
          {Object.entries(labels).map(([key, value]) => <option value={key} key={key}>{value}</option>)}
        </Choice>
        <ExportButton disabled={!visible?.length} onPress={() => download(month, visible ?? [])} />
        <SearchField placeholder="Pagador, descrição, local ou nº" value={search} onChange={setSearch} />
      </div>
      {error ? <EmptyState icon="danger" title="Não foi possível consultar as cobranças" role="alert"><button onClick={refresh}>Tentar novamente</button></EmptyState>
        : !rows ? <Loading>Consultando cobranças…</Loading> : <>
          <div className="op-metrics">
            <div><span>Total do mês</span><strong>{sum()}</strong></div>
            <div><span>A vencer</span><strong>{sum('open')}</strong></div>
            <div className="op-negative"><span>Vencido</span><strong>{sum('overdue')}</strong></div>
            <div className="op-positive"><span>Recebido</span><strong>{sum('paid')}</strong></div>
          </div>
          {!rows.length ? <EmptyState icon="billing" title="Nenhuma cobrança com vencimento neste mês">
            <p>Use “Nova cobrança” para lançar uma conta a receber.</p></EmptyState>
            : !visible?.length ? <NoResults clear={clear} /> : visible.map(r =>
              <article className="op-row" key={r.id}>
                <div><strong>{r.payer} · #{r.id}</strong><p>{r.description}</p>{r.location && <small>{r.location}</small>}
                  <details className="op-details"><summary>Histórico</summary>
                    <small>Criada por {r.created_by} em {r.created_at}</small>
                    {r.closed_at && <small>{labels[r.state]} por {r.bank_settled ? 'baixa automática' : r.closed_by} em {r.closed_at}</small>}
                    {r.cancellation && <small>Motivo · {r.cancellation}</small>}
                  </details>
                  <button className="subtle integration-link" onClick={() => { setSelected(r); setNotice('') }}>
                    <Icon name="billing" size={16} />NFS-e e baixa automática</button>
                </div>
                <div><strong>{money(r.cents)}</strong><small>Vencimento · {day(r.due_on)}</small></div>
                <div><Lozenge appearance={tone[r.state]}>{labels[r.state]}</Lozenge>
                  {r.invoice_state && <small>NFS-e · {invoiceLabels[r.invoice_state]} {r.invoice_state === 'authorized' && r.invoice_number}</small>}
                  {r.bank_status && <small className={r.bank_status === 'review' ? 'op-negative' : ''}>{bankLabels[r.bank_status]}</small>}
                  {r.received_on && <small>{day(r.received_on)}</small>}</div>
                {!r.closed_at && !r.bank_payment_id && <div className="actions">
                  <button onClick={() => open({ type: 'receive', charge: r })}>Dar baixa</button>
                  {(!r.invoice_state || ['draft', 'cancelled', 'error'].includes(r.invoice_state)) &&
                    <button className="subtle danger-text" onClick={() => open({ type: 'cancel', charge: r })}>Cancelar</button>}</div>}
              </article>)}
          <div className="card-footer hint">Os totais consideram o mês inteiro, sem cancelamentos. O CSV inclui as cobranças da lista filtrada.</div>
        </>}
    </section>
    {selected && <BillingIntegration charge={selected} close={message => { setSelected(null); setNotice(message || ''); refresh() }} />}
    {action && <ChargeForm action={action} sandbox={sandbox} month={month} close={close} done={(message, next) => {
      if (next) { setMonth(next); clear() }
      setNotice(message); close()
    }} />}
  </>
}
