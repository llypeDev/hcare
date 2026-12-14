import { useState, type FormEvent } from 'react'
import { DateControl } from './DateControl'
import { today, duration } from './time'
import { Message, Icon, EmptyState, Lozenge } from './ui'
import { bases, brDate, contracts, kinds, money, cents, amount, paid, type Row, type Sheet, type Save } from './payrun'
import { Summary } from './PayEditor'

export type Action = 'close' | 'reopen' | 'pay' | 'reverse' | 'remove'
export const actionLabels = { close: 'Fechar competência', reopen: 'Reabrir competência', pay: 'Registrar pagamento', reverse: 'Estornar registro', remove: 'Remover lançamentos' }

export function ConfirmAction({ action, row, sheet, month, id, save, close, error, busy }: {
  action: Action, row?: Row, sheet: Sheet, month: string, id?: number, save: Save, close: () => void, error: string, busy: boolean,
}) {
  const [problem, setProblem] = useState('')
  const balance = row?.amounts ? row.amounts.net - paid(sheet, row.id) : 0
  const total = sheet.rows.reduce((n, r) => n + (r.amounts?.net ?? 0), 0)
  function confirm(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    const data = new FormData(event.currentTarget)
    const val = (name: string) => String(data.get(name) ?? '').trim()
    let payload: object
    if (action === 'pay') {
      const value = cents(val('value'))
      if (value <= 0 || value > balance) { setProblem('Confira o valor e o saldo disponível.'); return }
      payload = { action, person: row?.id, cents: value, day: val('day'), reference: val('reference') }
    } else if (action === 'close') payload = { action, company: val('company'), document: val('document'), approval: val('approval') }
    else if (action === 'remove') payload = { action, person: row?.id }
    else payload = { action, id, reason: val('reason') }
    setProblem('')
    void save(payload, { close: 'Competência fechada.', reopen: 'Competência reaberta para nova conferência.', pay: 'Pagamento registrado.', reverse: 'Registro estornado.', remove: 'Lançamentos removidos.' }[action])
  }
  return <form onSubmit={confirm}>
    <div className="summary-box">{brDate(month)} · {row?.name ?? sheet.rows.length + ' profissionais'}
      {action === 'pay' && <strong>Saldo de {money(balance)}</strong>}
      {action === 'close' && <strong>Líquido de {money(total)}</strong>}</div>
    {action === 'close' ? <>
      <label>Empresa<input name="company" required maxLength={180} defaultValue={sheet.company} /></label>
      <label>CNPJ da empresa<input name="document" required maxLength={18} placeholder="00.000.000/0000-00" pattern="(?:[0-9]{14}|[0-9]{2}\.[0-9]{3}\.[0-9]{3}&#47;[0-9]{4}-[0-9]{2})" defaultValue={sheet.document} /></label>
      <label>Referência da validação contábil<input required name="approval" maxLength={180} placeholder="Responsável e referência da conferência" /></label>
      <label className="run-check"><input type="checkbox" required />Conferi os vínculos, valores e encargos com a contabilidade.</label>
      <small>O fechamento preserva os valores e as horas atuais. Pagamentos e envio ao eSocial são operações separadas.</small>
    </> : action === 'pay' ? <>
      <label>Valor pago (R$)<input name="value" inputMode="decimal" required defaultValue={amount(balance)} /></label>
      <label>Data de pagamento<DateControl label="Data de pagamento" required name="day" max={today()} defaultValue={today()} /></label>
      <label>Referência do pagamento<input name="reference" required maxLength={180} placeholder="Identificador do comprovante" /></label>
      <small>Registre apenas valores já pagos. O Homecare não movimenta a conta bancária.</small>
    </> : action === 'remove' ? <p>Os valores desta pessoa serão removidos deste mês. Os registros de ponto serão preservados.</p> : <>
      <p>{action === 'reverse' ? 'O saldo será recomposto. O estorno só corrige o registro interno.' : 'Os valores voltarão para revisão. Todos os profissionais deverão ser conferidos de novo.'}</p>
      <label>Justificativa<input name="reason" required maxLength={180} /></label>
    </>}
    {(error || problem) && <Message role="alert" appearance="danger">{error || problem}</Message>}
    <div className="actions dialog-footer"><button type="button" disabled={busy} className="subtle" onClick={close}>Cancelar</button>
      <button className={action === 'reverse' || action === 'remove' ? 'danger' : 'primary'} disabled={busy}>{busy ? 'Salvando…' : actionLabels[action]}</button></div>
  </form>
}

export function Statement({ sheet, row, month }: { sheet: Sheet, row: Row, month: string }) {
  const a = row.amounts, t = row.terms
  if (!a || !t) return <EmptyState title="Valores ainda não calculados" icon="payrun" />
  return <>
    <article className="run-slip">
      <header><h2>{t.contract === 'clt' ? 'Holerite' : 'Demonstrativo de serviços'} · {brDate(month)}</h2>
        {sheet.closed ? <p>{sheet.company} · CNPJ {sheet.document}</p> : <strong>Prévia para conferência</strong>}</header>
      <div><strong>{row.name}</strong><p>{contracts[t.contract]} · {row.role || 'Profissional'} · {t.registration || '#' + row.id}</p></div>
      <div className="run-between"><span>{bases[t.basis]} · {money(t.rate)}
        <small>{duration(row.worked)} trabalhadas{t.basis === 'plantao' && ' · ' + t.units + ' plantões pagos na base'}</small></span><strong>{money(a.base)}</strong></div>
      {t.changes.map((c, i) => <div key={i} className="run-between"><span>{c.label}<small>{kinds[c.kind]}</small></span>{money(c.amount)}</div>)}
      <Summary a={a} />
      <div className="run-between"><span>Pago {money(paid(sheet, row.id))}</span><span>Saldo {money(a.net - paid(sheet, row.id))}</span></div>
      {sheet.payments.filter(p => p.person === row.id && !p.reversed).map(p =>
        <small key={p.id}>{brDate(p.day)} · {p.reference} · {money(p.cents)}</small>)}
      <small>{sheet.closed ? 'Fechamento interno em ' + sheet.closed_at : 'Valores sujeitos a alteração'}. Documento de conferência, sem comprovação de transferência ou transmissão fiscal.</small>
    </article>
    <div className="actions dialog-footer"><button className="primary" onClick={() => window.print()}>Imprimir ou salvar PDF</button></div>
  </>
}

export function SocialPanel({ sheet, canEdit, busy, save }: { sheet: Sheet, canEdit: boolean, busy: boolean, save: Save }) {
  const [problem, setProblem] = useState('')
  const test = sheet.environment === 2
  const confirm = test ? 'TESTAR' : 'TRANSMITIR'
  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    const form = event.currentTarget, data = new FormData(form)
    const file = data.get('xml') as File
    if (file.size > 700000 || !file.size || data.get('confirm') !== confirm) { setProblem('Confira o arquivo XML de até 700 KB e a confirmação.'); return }
    setProblem('')
    const xml = await file.text()
    await save({ xml, confirm }, 'Envio registrado. Confira a situação do lote e o recibo.', '/esocial')
    form.reset()
  }
  return <div className="run-panel">
    <div className="run-between"><h2>eSocial</h2><Lozenge appearance={test ? 'warning' : sheet.environment ? 'success' : 'neutral'}>
      {test ? 'Produção restrita' : sheet.environment ? 'Produção' : 'Sem configuração'}</Lozenge></div>
    <p>Envie um evento periódico por vez, em XML S-1.3 assinado e validado pela contabilidade. Confira a empresa, as rubricas e o período de apuração. O S-1210 segue o mês do pagamento.</p>
    <div className="run-steps"><span>S-1200 · Remuneração</span><span>S-1210 · Pagamentos</span><span>S-1299 · Fechamento</span></div>
    {!sheet.environment ? <Message appearance="information" role="status">O servidor precisa de certificado, transmissor e ambiente para habilitar o envio. Comece pela produção restrita.</Message>
      : !sheet.closed ? <small>Feche a competência para habilitar o envio.</small> : canEdit && <form onSubmit={submit}>
        <label>Evento XML assinado<input type="file" name="xml" accept=".xml" required /></label>
        <label>Digite {confirm} para confirmar o envio {test ? 'de teste' : 'oficial'}<input required name="confirm" autoComplete="off" /></label>
        {problem && <Message role="alert" appearance="danger">{problem}</Message>}
        <button className="primary" disabled={busy}>{test ? 'Enviar em produção restrita' : 'Transmitir ao eSocial'}</button>
      </form>}
    <h3>Lotes enviados</h3>
    {!sheet.batches.length && <small>Nenhum evento enviado nesta competência.</small>}
    {sheet.batches.map(b => <section key={b.id}>
      <strong>#{b.id} · {b.environment === 2 ? 'Teste' : 'Produção'} · {b.status === 'accepted' ? 'Com recibo' : b.status === 'rejected' ? 'Rejeitado' : b.status === 'processing' ? 'Processando' : 'A conferir'}</strong>
      <small>{b.event_ids.join(', ')} · {b.message}</small>
      {b.protocol && <p>Protocolo {b.protocol}</p>}{b.receipts && <p>Recibo {b.receipts}</p>}
      {canEdit && b.protocol && b.status === 'processing' && <button disabled={busy}
        onClick={() => void save({}, 'Consulta atualizada.', '/esocial/' + b.id)}><Icon name="refresh" />Consultar protocolo</button>}
    </section>)}
  </div>
}
