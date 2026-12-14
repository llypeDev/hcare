import { useEffect, useState, type FormEvent } from 'react'
import { Choice } from './Choice'
import { EmptyState, FormDialog, Icon, Loading, Lozenge, Message } from './ui'
import './integrations.css'

const services = {
  whatsapp: { title: 'WhatsApp', icon: 'chat', summary: 'Confirmações de plantão, presença e avisos de ponto.', page: 'whatsapp', link: 'Conexão e avisos' },
  asaas: { title: 'Asaas', icon: 'billing', summary: 'Baixa de Pix e boletos, emissão e consulta de NFS-e.', page: 'billing', link: 'Faturamento' },
  esocial: { title: 'eSocial', icon: 'payrun', summary: 'Transmissão de eventos assinados e consulta de protocolos.', page: 'payrun', link: 'Folha' },
  places: { title: 'Mapas e endereços', icon: 'location', summary: 'Mapa interativo, consulta de CEP e localização por endereço.', page: 'locations', link: 'Locais de atendimento' },
} as const
type Kind = keyof typeof services
type Page = typeof services[Kind]['page']
type Item = {
  kind: Kind, fields: Record<string, string>, secrets: string[], revision: number,
  ready: boolean, locked: boolean, enabled: boolean, managed: boolean
}
type Event = { id: number, kind: Kind, operation: string, revision: number, actor: string, at: string, detail: string, ok: boolean }
type Hub = { vault: 'new' | 'locked' | 'invalid' | 'ready', managed_key: boolean, items: Item[], history: Event[], activity: Activity[] }
type Action = 'save' | 'reset' | 'pause' | 'resume'
type Request = { path: string, body: object, method?: 'PUT' | 'POST' }
type DialogProps = { close: () => void, submit: (req: Request) => Promise<void> }
const date = (at: string) => new Date(at).toLocaleString('pt-BR', { dateStyle: 'short', timeStyle: 'short', timeZone: 'America/Sao_Paulo' })
const production = (fields: Item['fields']) => fields.ESOCIAL_AMBIENTE === 'producao' || fields.ASAAS_ENVIRONMENT === 'production'
const randomKey = () => Array.from(crypto.getRandomValues(new Uint8Array(32)), b => b.toString(16).padStart(2, '0')).join('')

function environment({ kind, fields, locked }: Item) {
  if (locked) return 'Aguardando chave'
  if (kind === 'whatsapp') return fields.WHATSAPP_PROVIDER === 'wppconnect' ? 'WPPConnect' : 'Meta Cloud API'
  if (kind === 'places') return ['MAP_ENABLED', 'CEP_ENABLED', 'SEARCH_ENABLED'].filter(k => fields[k] === 'true').length + ' de 3 serviços'
  if (production(fields)) return 'Produção'
  return kind === 'asaas' ? 'Sandbox' : 'Produção restrita'
}

async function request({ path, body, method = 'POST' }: Request) {
  const res = await fetch('/api/integrations/' + path, {
    method, headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body),
  })
  if (!res.ok) throw Error([403, 409, 422, 423].includes(res.status) ? await res.text() : 'Não foi possível concluir. Confira a conexão e atualize a Central.')
  return res.status === 204 ? null : await res.json()
}

export function IntegrationsPage({ open, reaches }: { open: (page: Page) => void, reaches: (page: Page) => boolean }) {
  const [data, setData] = useState<Hub>()
  const [log, setLog] = useState<'services' | 'history' | 'activity'>('services')
  const [filter, setFilter] = useState('')
  const [editor, edit] = useState<{ item: Item, action: Action }>()
  const [vault, showVault] = useState(false)
  const [testing, test] = useState<Kind>()
  const [notice, notify] = useState<{ ok: boolean, text: string }>()
  async function load() {
    try {
      const res = await fetch('/api/integrations', { cache: 'no-store' })
      if (!res.ok) throw Error()
      setData(await res.json())
    } catch {
      notify({ ok: false, text: 'Não foi possível atualizar a Central. Tente novamente.' })
    }
  }
  useEffect(() => { void load() }, [])
  const close = () => { showVault(false); edit(undefined) }
  async function submit(req: Request) {
    await request(req)
    close()
    notify({ ok: true, text: vault ? 'Credenciais desbloqueadas nesta instância.' : 'Configurações atualizadas.' })
    await load()
  }
  async function check(item: Item) {
    test(item.kind)
    notify(undefined)
    try {
      const result = await request({ path: item.kind + '/check', body: { revision: item.revision } })
      notify({ ok: result.ok, text: services[item.kind].title + ' · ' + result.detail })
    } catch (err) {
      notify({ ok: false, text: (err as Error).message })
    } finally {
      await load()
      test(undefined)
    }
  }
  const history = data?.history.filter(h => !filter || filter === h.kind) ?? []
  return <>
    <div className="heading"><div><h1>Central de Integrações</h1>
      <p>Gerencie conexões, credenciais e ambientes de envio.</p></div>
      <button onClick={() => { notify(undefined); void load() }} disabled={!!testing}><Icon name="refresh" size={17} />Atualizar</button>
    </div>
    {notice && <Message role={notice.ok ? 'status' : 'alert'} appearance={notice.ok ? 'success' : 'danger'}>{notice.text}</Message>}
    {!data ? !notice && <Loading>Carregando integrações…</Loading> : <>
      <div className="hub-tabs">
        <button aria-pressed={log === 'services'} onClick={() => setLog('services')}>Conexões</button>
        <button aria-pressed={log === 'activity'} onClick={() => setLog('activity')}>Envios</button>
        <button aria-pressed={log === 'history'} onClick={() => setLog('history')}>Histórico</button>
      </div>
      {log === 'activity' ? <ActivityList data={data} reload={load} /> : log === 'history' ? <section className="hub-log">
        <div className="hub-row">
          <div><h2>Atividade da Central</h2><small>Últimos 100 registros de alterações e testes · Horário de São Paulo</small></div>
          <Choice aria-label="Filtrar integração" value={filter} onChange={setFilter}>
            <option value="">Todas as integrações</option>
            {Object.entries(services).map(([key, v]) => <option value={key} key={key}>{v.title}</option>)}
          </Choice>
        </div>
        {history.length ? history.map(h => <article className="hub-event" key={h.id}>
          <ServiceIcon kind={h.kind} />
          <div><strong>{services[h.kind].title}</strong> · {h.operation === 'check' ? 'Teste de conexão' : 'Ajuste'} · v{h.revision}
            <p className={h.ok ? '' : 'hub-danger'}>{h.detail}</p></div>
          <div><time dateTime={h.at}>{date(h.at)}</time><small>{h.actor}</small></div>
        </article>) : <EmptyState icon="clock" title="Nenhuma atividade registrada" />}
      </section> : <>
        <section className={'hub-key ' + (data.vault === 'ready' ? 'protected' : '')}>
          <Icon name={data.vault === 'ready' ? 'shield' : 'key'} size={22} />
          <div><strong>{{ new: 'Proteja suas credenciais', locked: 'Credenciais bloqueadas', invalid: 'Chave do servidor inválida', ready: 'Credenciais protegidas' }[data.vault]}</strong>
            <p>{{ new: 'Crie uma chave antes de salvar tokens ou certificados. Você já pode configurar os mapas.',
              locked: 'Informe a chave de proteção para reativar as conexões salvas neste painel.',
              invalid: 'Confira a chave de proteção configurada no servidor.',
              ready: data.managed_key ? 'Desbloqueio automático pelo servidor.' : 'Guarde sua chave. Será necessário informá-la quando o servidor reiniciar.' }[data.vault]}</p></div>
          {(data.vault === 'new' || data.vault === 'locked') && <button className="primary" onClick={() => showVault(true)}>
            {data.vault === 'new' ? 'Criar chave' : 'Desbloquear'}</button>}
        </section>
        <div className="hub-grid">
          {(Object.keys(services) as Kind[]).map(kind => {
            const item = data.items.find(i => i.kind === kind)!
            const service = services[kind]
            const last = data.history.find(h => h.kind === kind && h.revision === item.revision && h.operation === 'check')
            const status = item.locked ? 'Bloqueada' : !item.enabled ? 'Pausada' : !item.ready ? 'Pendente' :
              last ? last.ok ? 'Teste concluído' : 'Falha no teste' : 'Configurada'
            return <article key={kind} className="hub-card">
              <div className="hub-row"><ServiceIcon kind={kind} />
                <div><h2>{service.title}</h2><small>{environment(item)}</small></div>
                <Lozenge appearance={item.locked || !item.enabled || !item.ready ? 'neutral' :
                  last ? last.ok ? 'success' : 'danger' : 'information'}>{status}</Lozenge>
              </div>
              <p>{service.summary}</p>
              <div className="hub-note">
                <span>{item.managed ? 'Painel' : 'Padrão do servidor'}{last && ' · ' + date(last.at)}</span>
                {reaches(service.page) && <button className="subtle" onClick={() => open(service.page)}>{service.link}<Icon name="arrow" size={15} /></button>}
              </div>
              <footer>
                <button disabled={!!testing || item.locked} onClick={() => edit({ item, action: 'save' })}><Icon name="settings" size={16} />Configurar</button>
                {item.enabled && <button className="subtle" disabled={!!testing || !item.ready} onClick={() => void check(item)}>
                  {testing === kind ? 'Testando…' : 'Testar conexão'}</button>}
                {(item.ready || !item.enabled) && <button className="subtle" disabled={item.locked || !!testing}
                  onClick={() => edit({ item, action: item.enabled ? 'pause' : 'resume' })}>{item.enabled ? 'Pausar' : 'Retomar'}</button>}
              </footer>
            </article>
          })}
        </div>
      </>}
      {vault && <KeyForm create={data.vault === 'new'} submit={submit} close={close} />}
      {editor && <ServiceForm key={editor.action} {...editor} unsealed={data.vault === 'ready'} close={close}
        submit={submit} reset={() => edit({ item: editor.item, action: 'reset' })}
        setup={() => { edit(undefined); showVault(true) }} invalid={data.vault === 'invalid'} />}
    </>}
  </>
}

function ServiceIcon({ kind }: { kind: Kind }) {
  return <span className={'hub-symbol ' + kind}><Icon name={services[kind].icon} size={24} /></span>
}

function KeyForm({ create, submit, close }: DialogProps & { create: boolean }) {
  const [key, setKey] = useState(() => create ? randomKey() : '')
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState('')
  return <FormDialog title={create ? 'Criar chave de proteção' : 'Desbloquear credenciais'} saving={saving} onClose={close}>
    <form className="hub-form" onSubmit={async e => {
      e.preventDefault()
      setSaving(true)
      try { await submit({ path: 'unlock', body: { key, create } }) }
      catch (err) { setError((err as Error).message); setSaving(false) }
    }}>
      <p>{create ? 'Guarde esta chave em um gerenciador de senhas. Ela aparece só agora e será necessária após reiniciar o servidor. Sem ela não é possível recuperar os segredos salvos.' :
        'Use a chave criada na primeira configuração. Ela permanecerá apenas na memória do servidor.'}</p>
      <label>Chave de proteção
        {create ? <textarea value={key} readOnly onFocus={e => e.target.select()} rows={3} /> :
          <input type="password" required autoComplete="off" value={key} onChange={e => setKey(e.target.value.trim())} pattern="[a-fA-F0-9]{64}" />}
      </label>
      {create && <label className="hub-check"><input type="checkbox" required />Guardei a chave em um local seguro.</label>}
      {error && <Message appearance="danger" role="alert">{error}</Message>}
      <div className="actions dialog-footer"><button className="subtle" type="button" disabled={saving} onClick={close}>Cancelar</button>
        <button className="primary" disabled={saving}>{create ? 'Ativar proteção' : 'Desbloquear'}</button></div>
    </form>
  </FormDialog>
}

function encode(file: File): Promise<string> {
  if (file.size > 512000) throw Error('Escolha um certificado de até 500 KB.')
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onerror = () => reject(Error('Não foi possível ler o certificado.'))
    reader.onload = () => resolve(String(reader.result).split(',')[1])
    reader.readAsDataURL(file)
  })
}
const rates = ['iss', 'cofins', 'csll', 'inss', 'ir', 'pis']
function taxConfig(value: string) {
  try { return JSON.parse(value) ?? {} } catch { return {} }
}

function ServiceForm({ item, action, submit, close, reset, unsealed, setup, invalid }: DialogProps & {
  item: Item, action: Action, reset: () => void, unsealed: boolean, setup: () => void, invalid: boolean
}) {
  const { kind, secrets, revision } = item
  const [values, set] = useState(item.fields)
  const [taxes, toggleTaxes] = useState(!!item.fields.ASAAS_NFSE_TAXES)
  const [certificate, choose] = useState<File>()
  const [saving, save] = useState(false)
  const [error, fail] = useState('')
  const editing = action === 'save'
  const confirm = (editing || action === 'resume') && production(values)
  const needsKey = editing && !unsealed && kind !== 'places'
  const tax = taxConfig(item.fields.ASAAS_NFSE_TAXES)
  const update = (name: string, value: string) => set(previous => ({ ...previous, [name]: value }))
  const heading = { save: 'Configurar', pause: 'Pausar', resume: 'Retomar', reset: 'Restaurar' }[action]
  const field = (key: string, label: string, placeholder = '', optional = false, secret = false) =>
    <label key={key}>{label}{optional && ' (opcional)'}
      <input autoComplete={secret ? 'new-password' : 'off'} type={secret ? 'password' : 'text'} maxLength={secret ? 8192 : 512}
        value={values[key] ?? ''} onChange={e => update(key, e.target.value)}
        required={!optional && !secrets.includes(key)}
        placeholder={secrets.includes(key) ? 'Salvo · preencha apenas para trocar' : placeholder} />
    </label>
  const token = (key: string, label: string, placeholder = '') => field(key, label, placeholder, false, true)
  const selector = (key: string, title: string, choices: string[][]) =>
    <div className="hub-select"><strong>{title}</strong><div className="switcher" role="group" aria-label={title}>
      {choices.map(([id, name]) => <button key={id} type="button" aria-pressed={values[key] === id} onClick={() => update(key, id)}>{name}</button>)}
    </div></div>
  async function send(e: FormEvent<HTMLFormElement>) {
    e.preventDefault()
    if (saving) return
    const form = new FormData(e.currentTarget)
    const fields = Object.fromEntries(Object.entries(values).filter(([k, v]) => v !== item.fields[k] && (v || !secrets.includes(k))))
    if (editing && kind === 'asaas') {
      fields.ASAAS_NFSE_TAXES = taxes ? JSON.stringify({
        ...Object.fromEntries(rates.map(k => [k, Number(form.get(k))])), retainIss: form.has('retainIss'),
      }) : ''
    }
    fail('')
    save(true)
    try {
      await submit({ path: kind, method: 'PUT', body: {
        revision, action, fields, production: form.get('production') === 'PRODUÇÃO',
        certificate: certificate && await encode(certificate),
        password: certificate ? form.get('password') : undefined,
      } })
    } catch (err) {
      fail((err as Error).message)
      save(false)
    }
  }
  return <FormDialog title={heading + ' · ' + services[kind].title} saving={saving} onClose={close}>
    <form className="hub-form" onSubmit={send} autoComplete="off">
      {action === 'reset' && <p>As credenciais e configurações deste serviço serão removidas do painel. A integração ficará pausada até você revisar e retomar os padrões do servidor.</p>}
      {action === 'pause' && <p>Novas chamadas e webhooks deste serviço ficarão suspensos. Os dados de conexão serão mantidos.</p>}
      {action === 'resume' && <p>Retomar a integração em <strong>{environment(item)}</strong> com as configurações {item.managed ? 'do painel' : 'do servidor'}?</p>}
      {editing && !item.enabled && <Message role="status" appearance="information">Após salvar, use Retomar para ativar a integração.</Message>}
      {needsKey && <Message role="status" appearance="warning">{invalid ? 'Confira a chave do servidor.' : 'Ative a proteção antes de preencher as credenciais.'}</Message>}
      {editing && !needsKey && kind === 'whatsapp' && <>
        {selector('WHATSAPP_PROVIDER', 'Provedor', [['meta', 'Meta Cloud API'], ['wppconnect', 'WPPConnect']])}
        {values.WHATSAPP_PROVIDER === 'meta' ? <>
          <div className="hub-pair">{field('WHATSAPP_PHONE_NUMBER_ID', 'ID do telefone')}{field('WHATSAPP_GRAPH_VERSION', 'Versão da Graph API')}</div>
          {token('WHATSAPP_ACCESS_TOKEN', 'Token de acesso')}
          <div className="hub-pair">{token('WHATSAPP_APP_SECRET', 'Segredo do aplicativo')}{token('WHATSAPP_VERIFY_TOKEN', 'Token de verificação')}</div>
          <Callback path="/webhooks/whatsapp" />
          <div className="hub-pair">{field('WHATSAPP_TEMPLATE', 'Modelo de confirmação')}{field('WHATSAPP_ALERT_TEMPLATE', 'Modelo de alerta')}</div>
          <div className="hub-pair">{field('WHATSAPP_BUSINESS_ACCOUNT_ID', 'ID da conta', '', true)}{field('WHATSAPP_APP_ID', 'ID do app', '', true)}</div>
        </> : <>
          <p>Use uma instância do WPPConnect Server já instalada. O pareamento por QR Code fica na tela WhatsApp.</p>
          {field('WPPCONNECT_URL', 'URL do servidor')}
          <small>Use o serviço local na porta 21465 ou uma URL autorizada pelo administrador do servidor.</small>
          {field('WPPCONNECT_SESSION', 'Nome da sessão')}
          {token('WPPCONNECT_SECRET_KEY', 'Chave do servidor')}
          {token('WPPCONNECT_WEBHOOK_TOKEN', 'Token do webhook', 'Pelo menos 24 caracteres')}
          <Callback path="/webhooks/wppconnect/{seu-token}" />
        </>}
        {field('WHATSAPP_ALERT_PHONE', 'Telefone da coordenação', '+55 DDD e número', true)}
      </>}
      {kind === 'whatsapp' && !needsKey && action !== 'resume' && <small>Ao pausar, restaurar ou trocar de conexão, revise e reative os avisos e pedidos de presença na tela WhatsApp.</small>}
      {editing && !needsKey && kind === 'asaas' && <>
        {selector('ASAAS_ENVIRONMENT', 'Ambiente', [['sandbox', 'Sandbox'], ['production', 'Produção']])}
        {token('ASAAS_API_KEY', 'Chave de API', production(values) ? '$aact_prod_…' : '$aact_hmlg_…')}
        {token('ASAAS_WEBHOOK_TOKEN', 'Token do webhook', 'De 32 a 255 caracteres')}
        <Callback path="/webhooks/asaas" />
        <label className="hub-check"><input type="checkbox" checked={taxes} onChange={e => toggleTaxes(e.target.checked)} />Configurar tributos da NFS-e</label>
        {taxes && <>
          <small>Informe os percentuais validados pela contabilidade. Todos os campos são obrigatórios para emissão.</small>
          <div className="hub-rates">{rates.map(k => <label key={k}>{k.toUpperCase()} (%)
            <input type="number" required min="0" max="100" step="any" name={k} defaultValue={tax[k]} />
          </label>)}</div>
          <label className="hub-check"><input type="checkbox" name="retainIss" defaultChecked={tax.retainIss} />Reter ISS</label>
        </>}
      </>}
      {editing && !needsKey && kind === 'esocial' && <>
        {selector('ESOCIAL_AMBIENTE', 'Ambiente', [['restrita', 'Produção restrita'], ['producao', 'Produção']])}
        {field('ESOCIAL_TRANSMISSOR', 'CPF ou CNPJ do transmissor', 'Somente números')}
        <label>Certificado A1 {secrets.includes('ESOCIAL_CERT') ? '· já salvo, escolha para trocar' : ''}
          <input type="file" accept=".pfx,.p12,.pem" required={!secrets.includes('ESOCIAL_CERT')} onChange={e => choose(e.target.files?.[0])} />
          <small>PFX, P12 ou PEM com chave privada · Até 500 KB</small>
        </label>
        {certificate && !/\.pem$/i.test(certificate.name) && <label>Senha do certificado<input type="password" name="password" autoComplete="new-password" />
          <small>A senha é usada apenas na importação.</small></label>}
        <p>O certificado autentica a transmissão. Em Folha, envie o XML já assinado pela contabilidade.</p>
      </>}
      {editing && kind === 'places' && <>
        <p>Escolha os serviços disponíveis em Locais de atendimento. A conferência do ponto por coordenadas continua independente.</p>
        {[['MAP_ENABLED', 'Mapa interativo', 'OpenStreetMap'], ['CEP_ENABLED', 'Busca de CEP', 'ViaCEP'],
          ['SEARCH_ENABLED', 'Localização por endereço', 'Nominatim']].map(([k, label, vendor]) =>
          <label className="hub-check" key={k}><input type="checkbox" checked={values[k] === 'true'} onChange={e => update(k, String(e.target.checked))} />
            <span>{label}<small>{vendor}</small></span></label>)}
        {values.MAP_ENABLED === 'true' && <label>Zoom ao abrir um local · {values.MAP_ZOOM}
          <input type="range" min="2" max="19" value={values.MAP_ZOOM} onChange={e => update('MAP_ZOOM', e.target.value)} /></label>}
      </>}
      {confirm && !needsKey && <Message role="status" appearance="warning" title="Ambiente de produção">
        <label>As operações terão efeito real. Digite PRODUÇÃO para confirmar.
          <input name="production" pattern="PRODUÇÃO" required autoComplete="off" />
        </label>
      </Message>}
      {editing && item.managed && <button className="subtle hub-danger" type="button" disabled={saving} onClick={reset}>Restaurar padrões do servidor</button>}
      {error && <Message appearance="danger" role="alert">{error}</Message>}
      <div className="actions dialog-footer">
        <button type="button" className="subtle" disabled={saving} onClick={close}>Cancelar</button>
        {needsKey ? <button type="button" className="primary" disabled={invalid} onClick={setup}>Proteger credenciais</button> :
          <button className="primary" disabled={saving}>{saving ? 'Salvando…' : editing ? 'Salvar configuração' : heading}</button>}
      </div>
    </form>
  </FormDialog>
}

function Callback({ path }: { path: string }) {
  return <label>Webhook no provedor
    <input readOnly onFocus={e => e.target.select()} value={window.location.origin + path} />
    <small>Cadastre o endereço público HTTPS no serviço externo.{path.includes('{') && ' Substitua {seu-token} pelo token definido acima.'}</small>
  </label>
}
type Activity = {
  kind: Kind, operation: string, at: string, reference: number, state: string, sandbox: boolean | null, month: string | null, refresh: boolean
}
const activities: Record<string, string> = {
  confirmation: 'Confirmação de plantão', alert: 'Aviso de ponto', presence: 'Pedido de presença',
  batch: 'Lote', bank: 'Baixa', invoice: 'NFS-e',
}
const states: Record<string, string> = {
  pending: 'Pendente', sent: 'Enviado', delivered: 'Entregue', failed: 'Falha', unknown: 'Conferir envio', cancelled: 'Cancelado',
  accepted: 'Aceito', confirmed: 'Confirmado', declined: 'Recusado', sending: 'Envio iniciado', processing: 'Processando',
  rejected: 'Rejeitado', authorized: 'Autorizada', scheduled: 'Agendada', denied: 'Negado', error: 'Erro na emissão',
  cancelling: 'Cancelamento solicitado', settled: 'Baixa automática', review: 'Conferir baixa',
}
function ActivityList({ data, reload }: { data: Hub, reload: () => Promise<void> }) {
  const [filter, setFilter] = useState('')
  const [selected, select] = useState<Activity>()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')
  const entries = data.activity.filter(a => !filter || a.kind === filter)
  async function refresh(event: Activity) {
    setBusy(true)
    setError('')
    setNotice('')
    try {
      const url = event.kind === 'esocial' ? '/api/folha/' + event.month + '/esocial/' + event.reference :
        '/api/billing/' + event.reference + '/refresh'
      const r = await fetch(url, {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(event.kind === 'esocial' ? {} : { kind: event.operation }),
      })
      if (!r.ok) throw Error([403, 409, 422, 502, 503].includes(r.status) ? await r.text() : 'Não foi possível consultar o serviço.')
      select(undefined)
      setNotice('Consulta concluída. Confira o registro atualizado.')
      await reload()
    } catch (err) { setError((err as Error).message) }
    finally { setBusy(false) }
  }
  return <section className="hub-log">
    <div className="hub-row">
      <div><h2>Envios e retornos</h2><small>Últimos 100 registros dos módulos liberados para você · Horário de São Paulo</small></div>
      <Choice aria-label="Filtrar envios" value={filter} onChange={setFilter}>
        <option value="">Todos os serviços</option>
        {(['whatsapp', 'asaas', 'esocial'] as const).map(k => <option key={k} value={k}>{services[k].title}</option>)}
      </Choice>
    </div>
    {notice && <Message appearance="success" role="status">{notice}</Message>}
    {!entries.length && <EmptyState icon="inbox" title="Nenhum envio para exibir" />}
    {entries.map((event, i) => {
      const { kind, operation, at, reference, state, sandbox } = event
      const service = data.items.find(it => it.kind === kind)!
      const canRefresh = event.refresh && service.ready && service.enabled && production(service.fields) === !sandbox
      return <article className="hub-event" key={i}>
        <ServiceIcon kind={kind} />
        <div><strong>{activities[operation]} #{reference}</strong> · {services[kind].title}
          {sandbox !== null && (sandbox ? ' · Teste' : ' · Produção')}
          <p className={['failed', 'unknown', 'rejected', 'error', 'review'].includes(state) ? 'hub-danger' : ''}>
            {states[state] ?? 'Conferir no módulo'}{state === 'unknown' && ' · Confirme no provedor antes de repetir o envio.'}</p>
        </div>
        <div><time dateTime={at}>{date(at)}</time>
          {canRefresh && <button className="subtle" onClick={() => { setError(''); select(event) }}>Consultar situação</button>}</div>
      </article>
    })}
    {selected && <FormDialog title="Consultar situação" saving={busy} onClose={() => select(undefined)}>
      <section>
        <strong>{activities[selected.operation]} #{selected.reference} · {selected.sandbox ? 'Teste' : 'Produção'}</strong>
        <p>A consulta atualiza o registro pelo identificador existente, sem repetir o envio.
          {selected.operation === 'bank' && ' Se o pagamento integral estiver confirmado, a cobrança será baixada.'}</p>
        {error && <Message role="alert" appearance="danger">{error}</Message>}
        <div className="actions dialog-footer"><button className="subtle" disabled={busy} onClick={() => select(undefined)}>Cancelar</button>
          <button className="primary" disabled={busy} onClick={() => void refresh(selected)}>{busy ? 'Consultando…' : 'Consultar'}</button></div>
      </section>
    </FormDialog>}
  </section>
}
