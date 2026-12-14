import { useEffect, useState, type FormEvent } from 'react'
import { FormDialog, Icon, Loading, Lozenge, Message, type Appearance } from './ui'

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
type Overview = { provider: 'meta' | 'wppconnect', configured: boolean, status: string | null, qrcode: string | null }
const sessionStates: Record<string, [string, Appearance]> = {
  CONNECTED: ['Conectado', 'success'], QRCODE: ['Aguardando leitura do código', 'information'],
  INITIALIZING: ['Iniciando…', 'information'], OFFLINE: ['Serviço fora do ar', 'danger'],
}
const providers = [
  { id: 'meta', name: 'API oficial da Meta', summary: 'Modelos aprovados, botões Confirmar e Recusar e retorno assinado. Exige conta Meta e número registrado.' },
  { id: 'wppconnect', name: 'WPPConnect', summary: 'Número pareado por código QR, texto livre e resposta digitada (1 confirma, 2 recusa). Não oficial: o número pode ser bloqueado.' },
] as const

function Providers({ overview }: { overview: Overview }) {
  return <section className="card alert-channel" aria-label="Provedor">
    <div className="card-header"><Icon name="layout" size={24} /><h2>Provedor</h2>
      <Lozenge appearance={overview.configured ? 'success' : 'warning'}>{overview.configured ? 'Configurado' : 'Configuração pendente'}</Lozenge>
    </div>
    <div className="alert-channel-details">
      <ul className="removal-list">{providers.map(item => <li key={item.id} className="time-between">
        <span><strong>{item.name}</strong><br /><small>{item.summary}</small></span>
        <Lozenge appearance={item.id === overview.provider ? 'success' : 'neutral'}>{item.id === overview.provider ? 'Em uso' : 'Disponível'}</Lozenge>
      </li>)}</ul>
      <small>Confirmações de plantão e avisos de ponto saem pelo provedor em uso. A troca é feita no servidor, na variável <code>WHATSAPP_PROVIDER</code>, seguida de reinício da API.</small>
      {!overview.configured && <Message appearance="warning" role="status">Faltam variáveis {overview.provider === 'meta' ? <code>WHATSAPP_*</code> : <code>WPPCONNECT_*</code>} no servidor. Confira com <code>homecare-api check-whatsapp</code>.</Message>}
    </div>
  </section>
}

// Pairing for the unofficial provider: the server drives a WhatsApp Web session,
// linked to the sender's phone like any other connected device.
function Session({ overview, refresh }: { overview: Overview, refresh: () => void }) {
  const [starting, setStarting] = useState(false)
  const [error, setError] = useState('')
  const status = overview.status ?? 'CLOSED'
  const busy = starting || status === 'INITIALIZING' || status === 'QRCODE'
  async function connect() {
    setStarting(true)
    setError('')
    try {
      const response = await fetch(sessionEndpoint, { method: 'POST' })
      if (!response.ok) { setError(await response.text() || 'Não foi possível iniciar a conexão. Tente novamente.'); return }
      refresh()
      // The service takes a few seconds to open its browser and report the new state.
      await new Promise(resolve => window.setTimeout(resolve, 4000))
      refresh()
    } catch { setError('Falha de conexão. Tente novamente.') }
    finally { setStarting(false) }
  }
  const [label, appearance] = sessionStates[status] ?? ['Desconectado', 'warning']
  return <section className="card alert-channel" aria-label="Conexão do número">
    <div className="card-header">
      <Icon name="chat" size={24} /><h2>Conexão do número</h2>
      <Lozenge appearance={appearance}>{label}</Lozenge>
      {status !== 'CONNECTED' && status !== 'OFFLINE' && <div className="actions">
        <button className="primary" disabled={busy} onClick={connect}>{busy ? 'Conectando…' : 'Conectar número'}</button>
      </div>}
    </div>
    <div className="alert-channel-details">
      {error && <Message appearance="danger" role="alert">{error}</Message>}
      {status === 'CONNECTED' ? <p>O número remetente está pareado. Para trocar de número ou encerrar, remova o dispositivo em <strong>Dispositivos conectados</strong> no celular.</p>
        : status === 'OFFLINE' ? <p>O serviço wppconnect-server não respondeu. Confira se ele está em execução e as variáveis <code>WPPCONNECT_*</code> no servidor.</p>
        : overview.qrcode ? <>
          <p>No celular do número remetente, abra o WhatsApp, entre em <strong>Dispositivos conectados → Conectar dispositivo</strong> e aponte a câmera para o código.</p>
          <img className="whatsapp-qrcode" src={overview.qrcode} width={264} height={264} alt="Código QR para conectar o WhatsApp" />
          <small>O código é renovado sozinho. Se expirar, selecione Conectar número de novo.</small>
        </> : busy ? <p role="status">Preparando o código de conexão…</p>
          : <p>Confirmações e avisos só saem com um número conectado. Use um chip dedicado da empresa.</p>}
    </div>
  </section>
}

type PresenceSettings = { available: boolean, automatic: boolean, revision: number }

// The server asks for a photo and the location when a shift begins.
function AutomaticPresence() {
  const [settings, setSettings] = useState<PresenceSettings | null>(null)
  const [authorized, setAuthorized] = useState(false)
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState('')
  const [revision, setRevision] = useState(0)
  useEffect(() => {
    const controller = new AbortController()
    fetch('/api/whatsapp/presence', { signal: controller.signal })
      .then(response => response.ok ? response.json() : Promise.reject())
      .then(setSettings).catch(() => { if (!controller.signal.aborted) setError('Não foi possível consultar o pedido automático.') })
    return () => controller.abort()
  }, [revision])
  async function change(enabled: boolean) {
    if (!settings || saving) return
    setSaving(true)
    setError('')
    try {
      const response = await fetch('/api/whatsapp/presence', {
        method: 'PUT', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ enabled, authorized, revision: settings.revision }),
      })
      if (!response.ok) setError(await response.text() || 'Não foi possível salvar.')
      setAuthorized(false)
      setRevision(n => n + 1)
    } catch { setError('Falha de conexão. Tente novamente.') }
    finally { setSaving(false) }
  }
  return <section className="card alert-channel" aria-label="Presença pelo WhatsApp">
    <div className="card-header"><Icon name="location" size={24} /><h2>Presença pelo WhatsApp</h2>
      {settings && <Lozenge appearance={settings.automatic ? 'success' : 'neutral'}>{settings.automatic ? 'Pedido automático ativo' : 'Pedido automático pausado'}</Lozenge>}
      {settings?.automatic && <div className="actions"><button disabled={saving} onClick={() => change(false)}>Pausar pedido automático</button></div>}
    </div>
    <div className="alert-channel-details">
      <p>No início de cada plantão, o servidor pede ao profissional uma foto no local e a localização em tempo real. Dentro do raio cadastrado no local, a entrada é registrada sozinha. Fora dele, a coordenação confere em <strong>Ponto e pré-folha → Presença</strong>, onde também dá para pedir manualmente.</p>
      {error && <Message appearance="danger" role="alert">{error}</Message>}
      {settings && !settings.available && <Message appearance="warning" role="status">Disponível apenas com o provedor WPPConnect configurado.</Message>}
      {settings?.available && !settings.automatic && <>
        <label className="recipient-permission"><input type="checkbox" checked={authorized} disabled={saving}
          onChange={e => setAuthorized(e.target.checked)} />Os profissionais com telefone cadastrado autorizaram o contato e o envio de foto e localização pelo WhatsApp.</label>
        <div className="actions"><button className="primary" disabled={saving || !authorized} onClick={() => change(true)}>Ativar pedido automático</button></div>
        <small>Vale para plantões que começarem depois da ativação e que ainda não tenham entrada no ponto.</small>
      </>}
    </div>
  </section>
}

export function WhatsAppPage() {
  const [overview, setOverview] = useState<Overview | null>(null)
  const [error, setError] = useState(false)
  const [revision, setRevision] = useState(0)
  const pairing = overview?.status === 'INITIALIZING' || overview?.status === 'QRCODE'
  useEffect(() => {
    const controller = new AbortController()
    let timer: number
    async function load() {
      try {
        const response = await fetch(sessionEndpoint, { signal: controller.signal })
        if (!response.ok) throw new Error()
        const result = await response.json()
        if (!controller.signal.aborted) { setOverview(result); setError(false) }
      } catch { if (!controller.signal.aborted) setError(true) }
      // The code changes every few seconds while pairing.
      finally { if (!controller.signal.aborted) timer = window.setTimeout(load, pairing ? 3000 : 20000) }
    }
    void load()
    return () => { controller.abort(); window.clearTimeout(timer) }
  }, [pairing, revision])
  return <>
    <div className="heading"><div><h1>WhatsApp</h1><p>Provedor de envio, conexão do número e avisos automáticos para a coordenação.</p></div></div>
    {error && !overview ? <Message appearance="danger" role="alert">Não foi possível consultar o WhatsApp. Confira o valor de <code>WHATSAPP_PROVIDER</code> no servidor.</Message>
      : !overview ? <Loading>Consultando o WhatsApp…</Loading> : <>
        <Providers overview={overview} />
        {overview.provider === 'wppconnect' && overview.configured && <Session overview={overview} refresh={() => setRevision(n => n + 1)} />}
      </>}
    <AutomaticPresence />
    <AlertChannel />
  </>
}

function AlertChannel() {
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
    <section className="card alert-channel" aria-label="Avisos de ponto para a coordenação">
      <div className="card-header">
        <Icon name="chat" size={24} /><h2>Avisos de ponto para a coordenação</h2>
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
