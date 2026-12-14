import { DateControl } from './DateControl'
import { useEffect, useState, type FormEvent } from 'react'
import type { Charge } from './BillingPage'
import { FormDialog, Loading, Lozenge, Message } from './ui'
import { today } from './time'

export const invoiceLabels: Record<string, string> = {
  draft: 'Rascunho', sending: 'Envio iniciado', scheduled: 'Agendada', processing: 'Em processamento',
  authorized: 'Autorizada', unknown: 'Conferir envio', error: 'Erro na emissão', cancelled: 'Cancelada',
  cancelling: 'Cancelamento em análise', denied: 'Cancelamento negado', rejected: 'Solicitação rejeitada',
}
export const bankLabels: Record<string, string> = {
  pending: 'Aguardando recebimento', settled: 'Baixa automática', review: 'Conferir baixa',
}
const sources: Record<string, string> = { webhook: 'Aviso do Asaas', link: 'Vínculo', refresh: 'Consulta', issue: 'Solicitação' }
type Document = {
  state: string, revision: number, service_code: string, service_name: string, nbs_code: string,
  customer: string, description: string, notes: string, effective_date: string, updated_by: string,
  external_id: string | null, number: string | null,
}
type Details = {
  enabled: boolean, taxes: Record<string, number | boolean | string> | null, bank_customer: string | null,
  document: Document | null,
  events: { source: string, kind: string, actor: string | null, result: string, at: string }[],
}
type Tab = 'invoice' | 'bank' | 'events'

export function BillingIntegration({ charge, close }: { charge: Charge, close: (message?: string) => void }) {
  const [tab, setTab] = useState<Tab>('invoice')
  const [info, setInfo] = useState<Details | null>(null)
  const [editing, setEditing] = useState(false)
  const [saving, setSaving] = useState(false)
  const [notice, setNotice] = useState('')
  const [error, setError] = useState('')
  const [revision, setRevision] = useState(0)
  const base = '/api/billing/' + charge.id
  useEffect(() => {
    const controller = new AbortController()
    async function load() {
      try {
        const response = await fetch(base + '/integration', { signal: controller.signal })
        if (!response.ok) throw new Error()
        const data: Details = await response.json()
        if (!controller.signal.aborted) {
          setInfo(data)
          setEditing(!data.document && !charge.cancellation)
        }
      } catch { if (!controller.signal.aborted) setError('Falha ao consultar dados da integração. Feche e tente novamente.') }
    }
    void load()
    return () => controller.abort()
  }, [base, revision, charge.cancellation])

  function reload() { setInfo(null); setRevision(v => v + 1) }
  async function send(route: string, body: object, success: string) {
    if (saving) return
    setSaving(true); setError(''); setNotice('')
    try {
      const res = await fetch(base + route, { method: route === '/invoice' ? 'PUT' : 'POST',
        headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) })
      if (!res.ok) {
        setError([409, 422, 502, 503].includes(res.status) && res.headers.get('content-type')?.includes('text/plain')
          ? await res.text() : 'Não foi possível confirmar a operação. Consulte o histórico antes de continuar.')
        if (route !== '/invoice') reload()
        return
      }
      if (route === '/bank' || (route === '/refresh' && tab === 'bank')) { close(success); return }
      setNotice(success)
      reload()
    } catch {
      setError('Conexão interrompida. Confira o histórico antes de repetir a operação.')
      if (route !== '/invoice') reload()
    } finally { setSaving(false) }
  }
  const doc = info?.document
  const editable = !charge.cancellation && (!doc || doc.state === 'draft')
  const uncertain = doc && ['sending', 'unknown'].includes(doc.state) && !doc.external_id

  function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault()
    if (!info || saving) return
    const fields: Record<string, string> = {}
    new FormData(e.currentTarget).forEach((value, key) => { fields[key] = String(value) })
    if (tab === 'bank') {
      if (charge.bank_payment_id) return void send('/refresh', { kind: 'bank' }, 'Consulta concluída. Confira a situação da cobrança.')
      return void send('/bank', { payment_id: fields.payment_id, customer: fields.customer, sandbox: charge.sandbox },
        'Pagamento vinculado. Confira a situação da baixa.')
    }
    if (editing && editable) return void send('/invoice', { ...fields, revision: doc?.revision ?? 0 }, 'Rascunho salvo no HOMECARE.')
    if (doc?.state === 'draft' && editable && fields.confirmed === 'on')
      return void send('/invoice/issue', { revision: doc.revision, taxes: info.taxes, confirmed: true, production: fields.production, sandbox: charge.sandbox },
        'Solicitação recebida. Acompanhe a situação da NFS-e.')
    if (doc && !editable) void send('/refresh', { kind: 'invoice', invoice_id: fields.invoice_id }, 'Situação consultada no Asaas.')
  }
  return <FormDialog title="NFS-e e baixa automática" saving={saving} onClose={() => close()}>
    <section className="integration-panel">
      <div className="summary-box">
        <strong>{charge.payer} · #{charge.id}</strong>
        <span>{(charge.cents / 100).toLocaleString('pt-BR', { style: 'currency', currency: 'BRL' })} · Vencimento em {charge.due_on.split('-').reverse().join('/')}</span>
        <span><Lozenge appearance="warning">{charge.sandbox ? 'Teste · Sem valor fiscal' : 'Produção · Valor fiscal real'}</Lozenge></span>
      </div>
      <div className="coverage-tabs" role="group" aria-label="Integração">
        {([['invoice', 'NFS-e'], ['bank', 'Baixa bancária'], ['events', 'Histórico']] as const).map(([value, label]) =>
          <button key={value} aria-pressed={tab === value} disabled={saving} onClick={() => {
            if (value !== tab) { setTab(value); setNotice(''); setError('') }
          }}>{label}</button>)}
      </div>
      {notice && <Message role="status" appearance="success">{notice}</Message>}
      {error && <Message role="alert" appearance="danger">{error}</Message>}
      {!info && !error && <Loading>Consultando integração…</Loading>}
      {info && <form onSubmit={submit}>
        <fieldset disabled={saving}>
          {tab === 'invoice' && <>
            <div><strong>Porto Alegre · RS</strong><p>NFS-e padrão nacional · Asaas {charge.sandbox && 'Sandbox'}</p></div>
            {charge.cancellation && <Message role="status" appearance="warning">Cobrança cancelada. Emissão bloqueada.</Message>}
            {!charge.sandbox && !info.enabled && !doc ? <Message role="status" appearance="information">
              Para criar uma nota em produção, configure e ative o Asaas nesse ambiente na Central de Integrações.
            </Message> : editing && editable ? <>
              <label>Cliente no Asaas<input name="customer" maxLength={100} defaultValue={info.bank_customer ?? doc?.customer}
                readOnly={!!info.bank_customer} placeholder="cus_… (opcional no rascunho)" /></label>
              <div className="op-pair">
                <label>Código do serviço<input required name="service_code" maxLength={50} defaultValue={doc?.service_code} placeholder="XX.XX.XX ou XX.XX.XX.XXX" /></label>
                <label>NBS, se aplicável<input name="nbs_code" maxLength={20} defaultValue={doc?.nbs_code} /></label>
              </div>
              <label>Nome do serviço<input required name="service_name" maxLength={160} defaultValue={doc?.service_name} /></label>
              <label>Descrição na nota<input required name="description" maxLength={1000} defaultValue={doc?.description ?? charge.description} /></label>
              <label>Observações<input required name="notes" maxLength={500} defaultValue={doc?.notes} /></label>
              <label>Data de emissão<DateControl label="Data de emissão" required name="effective_date" defaultValue={doc?.effective_date ?? today()} /></label>
              <small>{charge.sandbox && 'Use dados fictícios. '}Não inclua informações clínicas. Salvar mantém o rascunho local.</small>
              <button className="primary">{saving ? 'Salvando…' : 'Salvar rascunho'}</button>
            </> : doc && <>
              <div className="summary-box">
                <strong>{invoiceLabels[doc.state]} {doc.number && '· Nº ' + doc.number}</strong>
                <span>{doc.service_code} · {doc.service_name}</span>
                <span>{doc.description}</span><span>{doc.notes}</span>
                {doc.nbs_code && <span>NBS · {doc.nbs_code}</span>}
                <span>Tomador · {doc.customer || 'ID pendente'}</span>
                <span>Emissão prevista em {doc.effective_date.split('-').reverse().join('/')}</span>
                <small>Rascunho de {doc.updated_by} · {doc.external_id ?? 'Sem ID de nota'}</small>
              </div>
              {editable ? <>
                <button type="button" onClick={() => { setEditing(true); setNotice(''); setError('') }}>Editar rascunho</button>
                {(!info.enabled || !info.taxes || !doc.customer) ?
                  <Message role="status" appearance="information" title="Envio pendente">
                    {!info.enabled && <p>Verifique o ambiente e as credenciais do Asaas na Central de Integrações.</p>}
                    {!info.taxes && <p>Faltam os tributos validados pela contabilidade.</p>}
                    {!doc.customer && <p>Inclua o ID do cliente no rascunho.</p>}
                  </Message> : <>
                    <div><strong>Tributos configurados</strong>
                      <p>{Object.entries(info.taxes).map(([k, v]) => k === 'retainIss' ? 'Retenção de ISS ' + (v ? 'sim' : 'não') :
                        k.toUpperCase() + ' ' + v + (typeof v === 'number' ? '%' : '')).join(' · ')}</p></div>
                    <label className="recipient-permission"><input type="checkbox" name="confirmed" required />
                      Conferi o tomador, o serviço, o valor integral sem deduções e os tributos.</label>
                    {!charge.sandbox && <label>Digite EMITIR para solicitar a nota fiscal em produção<input name="production" required pattern="EMITIR" autoComplete="off" /></label>}
                    <button className="primary">{saving ? 'Enviando…' : charge.sandbox ? 'Solicitar emissão de teste' : 'Emitir nota em produção'}</button>
                  </>}
              </> : doc.state !== 'draft' && <>
                {uncertain && <label>ID da nota para recuperar o envio<input required name="invoice_id" placeholder="inv_…" maxLength={100} />
                  <small>Consulte o painel do Asaas. A recuperação apenas consulta a nota indicada.</small></label>}
                <button disabled={!info.enabled}>{saving ? 'Consultando…' : 'Consultar nota no Asaas'}</button>
              </>}
            </>}
          </>}
          {tab === 'bank' && <>
            <strong>Pix e boleto · Asaas {charge.sandbox && 'Sandbox'}</strong>
            {charge.bank_payment_id ? <>
              <div className="summary-box"><strong>{bankLabels[charge.bank_status ?? '']}</strong>
                <span>{charge.bank_payment_id} · {info.bank_customer}</span></div>
              {charge.bank_status === 'review' && <Message role="status" appearance="warning">Confira o pagamento no Asaas. Divergências ou estornos exigem revisão.</Message>}
              <button disabled={!info.enabled}>Consultar pagamento</button>
            </> : charge.closed_at ? <p>Cobrança já encerrada.</p> : <>
              <p>No Asaas, use o mesmo cliente, valor e vencimento. Copie a referência abaixo para o campo externalReference da cobrança.</p>
              <label>Referência do HOMECARE<input readOnly value={charge.reference} onFocus={e => e.target.select()} /></label>
              <label>ID do cliente<input name="customer" required placeholder="cus_…" readOnly={!!doc?.customer} defaultValue={doc?.customer} maxLength={100} /></label>
              <label>ID do pagamento<input name="payment_id" required placeholder="pay_…" maxLength={100} /></label>
              <small>Ao vincular, o HOMECARE consulta o pagamento e passa a acompanhar os avisos. A baixa manual fica bloqueada. Nada será debitado ou enviado ao pagador.</small>
              {!info.enabled && <Message role="status" appearance="information">Configure a chave e o token do webhook do Asaas na Central de Integrações para habilitar o vínculo.</Message>}
              <button className="primary" disabled={!info.enabled}>{saving ? 'Conferindo…' : 'Vincular e conferir pagamento'}</button>
            </>}
          </>}
          {tab === 'events' && (!info.events.length ? <p>Nenhuma solicitação ou atualização externa registrada.</p> :
            info.events.map((e, index) => <div className="summary-box" key={index}>
              <strong>{e.kind === 'invoice' ? 'NFS-e · ' + invoiceLabels[e.result] : bankLabels[e.result]}</strong>
              <span>{sources[e.source]} · {e.actor || 'Automático'}</span><small>{e.at} · São Paulo</small>
            </div>))}
        </fieldset>
      </form>}
    </section>
  </FormDialog>
}
