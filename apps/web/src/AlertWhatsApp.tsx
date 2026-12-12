import { useEffect, useState, type FormEvent } from 'react'
import { FormDialog, Icon, Lozenge, Message, type Appearance } from './ui'

const endpoint = '/api/time/alerts/whatsapp'
const delivery = {
  pending: 'Enviando', sent: 'Enviado', delivered: 'Entregue',
  failed: 'Falha no envio', unknown: 'Envio incerto', cancelled: 'Cancelado',
}
export type Delivery = keyof typeof delivery
const colors: Record<Delivery, Appearance> = {
  pending: 'information', sent: 'information', delivered: 'success',
  failed: 'danger', unknown: 'warning', cancelled: 'neutral',
}
const stages = { waiting: 'Entrada pendente', possible: 'Possível falta', late: 'Entrada em atraso', missing: 'Encerrado sem entrada', confirmed: 'Falta confirmada' }
type Attempt = {
  shift_id: number, suffix: string, kind: keyof typeof stages, state: Delivery, attempt: number, reserved_at: string,
}
type Channel = {
  enabled: boolean, revision: number, key: string | null, suffix: string | null, template: string | null,
  history: Attempt[],
}

export function DeliveryBadge({ state }: { state: Delivery }) {
  return <Lozenge appearance={colors[state]}>WhatsApp · {delivery[state]}</Lozenge>
}

function Configure({ channel, close }: { channel: Channel, close: (message: string) => void }) {
  const [authorized, setAuthorized] = useState(false)
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState('')
  const enable = !channel.enabled
  const action = enable ? 'Ativar avisos' : 'Pausar avisos'
  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (saving || (enable && !authorized)) return
    setSaving(true)
    setError('')
    try {
      const response = await fetch(endpoint, {
        method: 'PUT', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ enabled: enable, authorized, key: channel.key, revision: channel.revision }),
      })
      if (!response.ok) {
        setError([412, 422].includes(response.status) ? await response.text() : 'Não foi possível atualizar o WhatsApp.')
        return
      }
      close(enable ? 'Avisos automáticos ativados para novos alertas.' : 'Avisos automáticos pausados.')
    } catch { setError('Falha de conexão. Feche para verificar a configuração atual.') }
    finally { setSaving(false) }
  }
  return <FormDialog title={action + ' pelo WhatsApp?'} saving={saving} onClose={() => close('')}>
    <form onSubmit={submit}>
      <div className="summary-box">
        <strong>Coordenação · número final {channel.suffix}</strong>
        <small>Modelo {channel.template} · Português do Brasil</small>
      </div>
      {enable ? <>
        <p>O servidor avisará sobre novas etapas de atraso, possível falta, encerramento sem entrada e falta confirmada, mesmo com o painel fechado. Alertas anteriores à ativação ficam fora do envio.</p>
        <div className="summary-box"><small>Exemplo de mensagem</small>
          <p>Alerta de ponto do plantão 42, com início previsto em 14/12/2026 07:00 (São Paulo). Entrada pendente. Consulte Ponto → Alertas no Homecare.</p>
        </div>
        <label className="recipient-permission"><input type="checkbox" required checked={authorized} disabled={saving}
          onChange={e => setAuthorized(e.target.checked)} />Conferi o destino e confirmo que o responsável da coordenação autorizou o recebimento desses avisos.</label>
      </> : <p>Novos alertas continuarão aparecendo no painel. Mensagens já encaminhadas à Meta ainda podem chegar. A confirmação de plantões segue independente.</p>}
      {error && <Message appearance="danger" role="alert">{error}</Message>}
      <div className="actions dialog-footer">
        <button className="subtle" type="button" disabled={saving} onClick={() => close('')}>Cancelar</button>
        <button className="primary" disabled={saving || (enable && !authorized)}>{saving ? 'Salvando…' : action}</button>
      </div>
    </form>
  </FormDialog>
}

export function AlertWhatsApp() {
  const [channel, setChannel] = useState<Channel | null>(null)
  const [editing, setEditing] = useState<Channel | null>(null)
  const [error, setError] = useState(false)
  const [expanded, setExpanded] = useState(false)
  const [notice, setNotice] = useState('')
  const [revision, setRevision] = useState(0)
  function refresh() { setRevision(n => n + 1) }
  useEffect(() => {
    const controller = new AbortController()
    let timer: number
    async function load() {
      try {
        const response = await fetch(endpoint, { signal: controller.signal })
        if (!response.ok) throw new Error()
        const result = await response.json()
        if (!controller.signal.aborted) { setChannel(result); setError(false) }
      } catch { if (!controller.signal.aborted) setError(true) }
      finally { if (!controller.signal.aborted) timer = window.setTimeout(load, 20000) }
    }
    void load()
    return () => { controller.abort(); window.clearTimeout(timer) }
  }, [revision])

  return <>
    {notice && <Message appearance="success" role="status">{notice}</Message>}
    <section className="card alert-channel" aria-label="WhatsApp da coordenação">
      <div className="card-header">
        <Icon name="chat" size={24} /><h2>WhatsApp da coordenação</h2>
        {error ? <><small>Falha ao consultar avisos.</small><button onClick={refresh}>Atualizar</button></>
          : !channel ? <small>Consultando…</small> : <>
            <Lozenge appearance={channel.enabled ? 'success' : 'neutral'}>
              {channel.enabled ? 'Ativo' : channel.key ? 'Pausado' : 'Configuração pendente'}
            </Lozenge>
            {channel.suffix && <small>Número final {channel.suffix}</small>}
            <div className="actions">
              <button className="subtle" aria-expanded={expanded} onClick={() => setExpanded(!expanded)}>
                {expanded ? 'Ocultar detalhes' : 'Ver detalhes'}<Icon name="down" size={16} /></button>
              {channel.key && <button className={channel.enabled ? '' : 'primary'}
                onClick={() => { setNotice(''); setEditing(channel) }}>{channel.enabled ? 'Pausar avisos' : 'Ativar avisos'}</button>}
            </div>
          </>}
      </div>
      {channel && expanded && !error && <div className="alert-channel-details">
        {channel.key ? <p>Modelo <code>{channel.template}</code>. Os avisos levam o número do plantão, o início previsto e a situação. A conferência é feita no painel.</p>
          : <p>Configure a conta da Meta, o webhook, o número da coordenação e o modelo de alertas no servidor. Depois, ative os avisos aqui.</p>}
        <strong>Últimas 20 tentativas · horário de São Paulo</strong>
        {!channel.history.length ? <small>Nenhum envio registrado.</small> :
          <ul className="removal-list">{channel.history.map((item, index) => <li key={index} className="time-between">
            <span>#{item.shift_id} · {stages[item.kind]}<br /><small>{item.reserved_at} · Final {item.suffix} · Tentativa {item.attempt}</small></span>
            <DeliveryBadge state={item.state} />
          </li>)}</ul>}
        <small>Em caso de envio incerto, confira a conta da Meta. O sistema não repete automaticamente uma tentativa sem confirmação.</small>
      </div>}
    </section>
    {editing && <Configure channel={editing} close={msg => { setEditing(null); setChannel(null); setNotice(msg); refresh() }} />}
  </>
}
