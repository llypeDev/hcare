import { useState, type FormEvent } from 'react'
import type { EditableShift } from './ShiftForm'
import { Icon, Message, type Appearance } from './ui'

export const confirmationLabels = {
  pending: 'Envio pendente', sent: 'Aguardando resposta', delivered: 'Mensagem entregue',
  confirmed: 'Confirmado pelo profissional', declined: 'Recusado pelo profissional', failed: 'Falha no envio',
}

// Compact wording and colour for the weekly grid, where the full label does not fit.
export const confirmationBadges: Record<keyof typeof confirmationLabels, [string, Appearance]> = {
  pending: ['Envio pendente', 'neutral'], sent: ['Aguardando', 'information'], delivered: ['Entregue', 'information'],
  confirmed: ['Confirmado', 'success'], declined: ['Recusado', 'danger'], failed: ['Falha no envio', 'warning'],
}

type Props = {
  shift: EditableShift, name: string, phone?: string, period: string, saving: boolean,
  setSaving: (saving: boolean) => void, onBack: () => void, onSaved: (message: string) => void
}

export function WhatsAppConfirmation({ shift, name, phone, period, saving, setSaving, onBack, onSaved }: Props) {
  const [allowed, setAllowed] = useState(false)
  const [error, setError] = useState('')
  async function send(event: FormEvent) {
    event.preventDefault()
    if (!allowed || !phone || saving) return
    setError('')
    setSaving(true)
    try {
      const response = await fetch('/api/shifts/' + shift.id + '/confirmation', {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ version: shift.version, phone, authorized: allowed }),
      })
      if (!response.ok) {
        setError(await response.text() || 'Não foi possível solicitar a confirmação. Confira a situação do envio na escala.')
        return
      }
      onSaved('Solicitação aceita pelo WhatsApp. Acompanhe a resposta na escala.')
    } catch { setError('Falha de conexão. Confira a situação do envio na escala.') }
    finally { setSaving(false) }
  }
  return <form onSubmit={send}>
    <h2 id="whatsapp-title">Solicitar confirmação pelo WhatsApp</h2>
    <div className="summary-box"><strong>{name}</strong>{phone && <span>{phone}</span>}
      <span>Plantão de {period} (horário de São Paulo).</span></div>
    {phone ? <label className="recipient-permission">
      <input type="checkbox" autoFocus required checked={allowed} disabled={saving} onChange={e => setAllowed(e.target.checked)} />
      O profissional autorizou o recebimento de confirmações neste número.
    </label> : <Message appearance="warning" role="alert">Cadastre o telefone em Profissionais para enviar a solicitação.</Message>}
    {error && <Message appearance="danger" role="alert">{error}</Message>}
    <div className="actions dialog-footer"><button type="button" className="subtle" disabled={saving} onClick={onBack}>Voltar</button>
      <button className="primary" disabled={saving || !allowed || !phone}>{!saving && <Icon name="chat" />}{saving ? 'Enviando…' : 'Enviar solicitação'}</button></div>
  </form>
}
