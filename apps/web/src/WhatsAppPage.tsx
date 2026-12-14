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
  provider: 'meta' | 'wppconnect' | null, enabled: boolean, revision: number, key: string | null, suffix: string | null, template: string | null,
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
        <small>{channel.template ? `Modelo ${channel.template} · Português do Brasil` : 'Mensagem de texto enviada pelo número conectado'}</small>
      </div>
      {enable ? <>
        <p>O servidor avisará sobre novas etapas de atraso, possível falta, encerramento sem entrada e falta confirmada, mesmo com o painel fechado. Alertas anteriores à ativação ficam fora do envio.</p>
        <div className="summary-box"><small>Exemplo de mensagem</small>
          <p>Alerta de ponto do plantão 42, com início previsto em 14/12/2026 07:00 (São Paulo). Entrada pendente. Consulte Ponto → Alertas no Homecare.</p>
        </div>
        <label className="recipient-permission"><input type="checkbox" required checked={authorized} disabled={saving}
          onChange={e => setAuthorized(e.target.checked)} />Conferi o destino e confirmo que o responsável da coordenação autorizou o recebimento desses avisos.</label>
      </> : <p>Novos alertas continuarão aparecendo no painel. Mensagens já encaminhadas ao WhatsApp ainda podem chegar. A confirmação de plantões segue independente.</p>}
      {error && <Message appearance="danger" role="alert">{error}</Message>}
      <div className="actions dialog-footer">
        <button className="subtle" type="button" disabled={saving} onClick={() => close('')}>Cancelar</button>
        <button className="primary" disabled={saving || (enable && !authorized)}>{saving ? 'Salvando…' : action}</button>
      </div>
    </form>
  </FormDialog>
}

const sessionEndpoint = '/api/whatsapp/session'
type Session = { provider: 'meta' | 'wppconnect', status: string | null, qrcode: string | null }
const sessionStates: Record<string, [string, Appearance]> = {
  CONNECTED: ['Conectado', 'success'], QRCODE: ['Aguardando leitura do código', 'information'],
  INITIALIZING: ['Iniciando…', 'information'], OFFLINE: ['Serviço fora do ar', 'danger'],
}

// Pairing for the unofficial provider: the server drives a WhatsApp Web session,
// linked to the sender's phone like any other connected device.
function WhatsAppSession() {
  const [session, setSession] = useState<Session | null>(null)
  const [starting, setStarting] = useState(false)
  const [error, setError] = useState(false)
  const status = session?.status ?? 'CLOSED'
  const busy = starting || status === 'INITIALIZING' || status === 'QRCODE'
  useEffect(() => {
    const controller = new AbortController()
    let timer: number
    async function load() {
      try {
        const response = await fetch(sessionEndpoint, { signal: controller.signal })
        // Without a configured provider there is nothing to pair. Keep the card hidden.
        if (!response.ok) return
        const result = await response.json()
        if (!controller.signal.aborted) setSession(result)
      } catch { /* the next cycle tries again */ }
      // The code changes every few seconds while pairing.
      finally { if (!controller.signal.aborted) timer = window.setTimeout(load, busy ? 3000 : 20000) }
    }
    void load()
    return () => { controller.abort(); window.clearTimeout(timer) }
  }, [busy])
  async function connect() {
    setStarting(true)
    setError(false)
    try {
      const response = await fetch(sessionEndpoint, { method: 'POST' })
      if (!response.ok) throw new Error()
      setSession(await response.json())
    } catch { setError(true) }
    finally { setStarting(false) }
  }
  if (session?.provider !== 'wppconnect') return null
  const [label, appearance] = sessionStates[status] ?? ['Desconectado', 'warning']
  return <section className="card alert-channel" aria-label="Conexão do WhatsApp">
    <div className="card-header">
      <Icon name="chat" size={24} /><h2>Conexão do WhatsApp</h2>
      <Lozenge appearance={appearance}>{label}</Lozenge>
      {status !== 'CONNECTED' && status !== 'OFFLINE' && <div className="actions">
        <button className="primary" disabled={busy} onClick={connect}>{busy ? 'Conectando…' : 'Conectar número'}</button>
      </div>}
    </div>
    {status !== 'CONNECTED' && <div className="alert-channel-details">
      {error && <Message appearance="danger" role="alert">Não foi possível iniciar a conexão. Tente novamente.</Message>}
      {status === 'OFFLINE' ? <p>O serviço wppconnect-server não respondeu. Confira se ele está em execução e as variáveis <code>WPPCONNECT_*</code> no servidor.</p>
        : session.qrcode ? <>
          <p>No celular do número remetente, abra o WhatsApp, entre em <strong>Dispositivos conectados → Conectar dispositivo</strong> e aponte a câmera para o código.</p>
          <img className="whatsapp-qrcode" src={session.qrcode} width={264} height={264} alt="Código QR para conectar o WhatsApp" />
          <small>O código é renovado sozinho. Se expirar, selecione Conectar número de novo.</small>
        </> : status === 'QRCODE' || status === 'INITIALIZING' ? <p role="status">Preparando o código de conexão…</p>
          : <p>Confirmações e avisos só saem com um número conectado. Use um chip dedicado da empresa.</p>}
    </div>}
  </section>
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
    <WhatsAppSession />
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
        {channel.key ? <p>{channel.template && <>Modelo <code>{channel.template}</code>. </>}Os avisos levam o número do plantão, o início previsto e a situação. A conferência é feita no painel.</p>
          : <p>Configure o provedor do WhatsApp, o webhook e o número da coordenação no servidor. Depois, ative os avisos aqui.</p>}
        <strong>Últimas 20 tentativas · horário de São Paulo</strong>
        {!channel.history.length ? <small>Nenhum envio registrado.</small> :
          <ul className="removal-list">{channel.history.map((item, index) => <li key={index} className="time-between">
            <span>#{item.shift_id} · {stages[item.kind]}<br /><small>{item.reserved_at} · Final {item.suffix} · Tentativa {item.attempt}</small></span>
            <DeliveryBadge state={item.state} />
          </li>)}</ul>}
        <small>Em caso de envio incerto, confira {channel.provider === 'wppconnect' ? 'a conversa no celular conectado' : 'a conta da Meta'}. O sistema não repete automaticamente uma tentativa sem confirmação.</small>
      </div>}
    </section>
    {editing && <Configure channel={editing} close={msg => { setEditing(null); setChannel(null); setNotice(msg); refresh() }} />}
  </>
}
