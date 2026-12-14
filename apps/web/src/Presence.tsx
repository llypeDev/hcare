import { useRef, useState, type FormEvent } from 'react'
import { Choice } from './Choice'
import { DateControl } from './DateControl'
import { today, useReport } from './time'
import { Avatar, EmptyState, FormDialog, Icon, Loading, Lozenge, Message, NoResults, Pagination, SearchField, matches, type Appearance } from './ui'

const states = {
  waiting: ['Aguardando foto e localização', 'information'], confirmed: ['Presença confirmada', 'success'],
  review: ['Conferir', 'warning'], rejected: ['Recusada', 'danger'], failed: ['Falha no envio', 'danger'],
  expired: ['Sem resposta', 'neutral'],
} satisfies Record<string, [string, Appearance]>
type Request = {
  id: number, origin: 'auto' | 'manual', state: keyof typeof states, requested_at: string, photo: boolean,
  latitude: number | null, longitude: number | null, evidence_at: string | null,
  distance_m: number | null, radius_m: number | null, entered: boolean, note: string | null, decided_by: string | null,
}
type Line = {
  shift_id: number, version: number, professional: string, phone: string | null, location: string,
  starts_at: string, ends_at: string, open: boolean, has_radius: boolean, request: Request | null,
}
type Action = { type: 'ask', line: Line } | { type: 'decide', line: Line, confirm: boolean } | { type: 'photo', line: Line }

function metres(value: number) {
  return value >= 1000 ? (value / 1000).toLocaleString('pt-BR', { maximumFractionDigits: 1 }) + ' km' : value + ' m'
}

function Ask({ line, close }: { line: Line, close: (message: string) => void }) {
  const [authorized, setAuthorized] = useState(false)
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState('')
  async function submit(event: FormEvent) {
    event.preventDefault()
    if (saving || !authorized) return
    setSaving(true)
    setError('')
    try {
      const response = await fetch('/api/shifts/' + line.shift_id + '/presence', {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ version: line.version, authorized }),
      })
      if (!response.ok) { setError(await response.text() || 'Não foi possível enviar o pedido.'); return }
      close('Pedido de presença enviado para ' + line.professional + '.')
    } catch { setError('Falha de conexão. Atualize para conferir se o pedido saiu.') }
    finally { setSaving(false) }
  }
  return <FormDialog title="Solicitar presença pelo WhatsApp" saving={saving} onClose={() => close('')}>
    <form onSubmit={submit}>
      <div className="summary-box"><strong>{line.professional}</strong><span>{line.phone}</span>
        <span>{line.location} · {line.starts_at} até {line.ends_at}</span></div>
      <p>O profissional recebe uma mensagem pedindo uma foto no local e a localização em tempo real. {line.has_radius
        ? 'Dentro do raio do local, a entrada é registrada sozinha. Fora dele, o pedido fica para conferência.'
        : 'Este local não tem raio cadastrado, então a resposta sempre fica para conferência.'}</p>
      <label className="recipient-permission"><input type="checkbox" autoFocus required checked={authorized} disabled={saving}
        onChange={e => setAuthorized(e.target.checked)} />O profissional autorizou o contato e o envio de foto e localização neste número.</label>
      {error && <Message appearance="danger" role="alert">{error}</Message>}
      <div className="actions dialog-footer"><button type="button" className="subtle" disabled={saving} onClick={() => close('')}>Cancelar</button>
        <button className="primary" disabled={saving || !authorized}>{saving ? 'Enviando…' : 'Enviar pedido'}</button></div>
    </form>
  </FormDialog>
}

function Decide({ line, confirm, close }: { line: Line, confirm: boolean, close: (message: string) => void }) {
  const [note, setNote] = useState('')
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState('')
  const request = line.request!
  async function submit(event: FormEvent) {
    event.preventDefault()
    if (saving) return
    setSaving(true)
    setError('')
    try {
      const response = await fetch('/api/presence/' + request.id + '/decision', {
        method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ confirm, note }),
      })
      if (!response.ok) { setError(await response.text() || 'Não foi possível registrar a decisão.'); return }
      close(confirm ? 'Presença confirmada. A entrada foi registrada no ponto.' : 'Presença recusada.')
    } catch { setError('Falha de conexão. Atualize para conferir a situação.') }
    finally { setSaving(false) }
  }
  return <FormDialog title={confirm ? 'Confirmar presença' : 'Recusar presença'} saving={saving} onClose={() => close('')}>
    <form onSubmit={submit}>
      <div className="summary-box"><strong>{line.professional}</strong>
        <span>{line.location} · {line.starts_at} até {line.ends_at}</span>
        {request.evidence_at && <span>Última evidência em {request.evidence_at}</span>}</div>
      <p>{confirm ? 'A entrada será registrada no ponto com o horário da última evidência recebida.'
        : 'O pedido é encerrado sem registrar entrada. O alerta de ponto do plantão continua valendo.'}</p>
      <label>Justificativa<textarea required maxLength={500} rows={3} autoFocus value={note} disabled={saving}
        onChange={e => setNote(e.target.value)} /></label>
      {error && <Message appearance="danger" role="alert">{error}</Message>}
      <div className="actions dialog-footer"><button type="button" className="subtle" disabled={saving} onClick={() => close('')}>Cancelar</button>
        <button className="primary" disabled={saving || !note.trim()}>{saving ? 'Salvando…' : confirm ? 'Confirmar presença' : 'Recusar presença'}</button></div>
    </form>
  </FormDialog>
}

function Evidence({ line, act }: { line: Line, act: (action: Action) => void }) {
  const request = line.request!
  const located = request.latitude !== null && request.longitude !== null
  const inside = request.distance_m !== null && request.radius_m !== null && request.distance_m <= request.radius_m
  return <div className="presence-evidence">
    {request.photo ? <button className="presence-photo" aria-label={'Ampliar a foto de ' + line.professional} onClick={() => act({ type: 'photo', line })}>
      <img src={'/api/presence/' + request.id + '/photo'} alt="" loading="lazy" /></button>
      : <div className="presence-photo empty"><Icon name="soon" size={22} /><small>Sem foto</small></div>}
    <ul className="presence-facts">
      <li><Icon name="chat" size={16} /><span>{request.origin === 'auto' ? 'Pedido automático' : 'Pedido da coordenação'} em {request.requested_at}</span></li>
      <li><Icon name="location" size={16} />{located ? <span>
        {request.distance_m !== null && <><strong className={inside ? 'inside' : request.radius_m !== null ? 'outside' : undefined}>{metres(request.distance_m)} do local</strong>
          {request.radius_m !== null && <> · raio de {metres(request.radius_m)}</>} · </>}
        <a href={'https://www.google.com/maps?q=' + request.latitude + ',' + request.longitude} target="_blank" rel="noreferrer">Ver no mapa</a></span>
        : <span className="blank">Sem localização</span>}</li>
      {request.evidence_at && <li><Icon name="clock" size={16} /><span>Última evidência em {request.evidence_at}</span></li>}
      {request.state === 'review' && request.distance_m === null && <li><Icon name="info" size={16} /><span>O local não tem posição cadastrada para comparar.</span></li>}
      {request.state === 'review' && request.distance_m !== null && request.radius_m === null && <li><Icon name="info" size={16} /><span>O local não tem raio de conferência.</span></li>}
      {request.note && <li><Icon name="edit" size={16} /><span>{request.decided_by}: {request.note}</span></li>}
      {request.entered && <li className="entered"><Icon name="success" size={16} /><span>Entrada registrada no ponto</span></li>}
    </ul>
  </div>
}

const PAGE = 9

export function Presence() {
  const [day, setDay] = useState(today)
  const [search, setSearch] = useState('')
  const [filter, setFilter] = useState('')
  const [page, setPage] = useState(0)
  const [action, setAction] = useState<Action | null>(null)
  const [notice, setNotice] = useState('')
  const list = useRef<HTMLDivElement>(null)
  const { rows, error, refresh } = useReport<Line>('/api/presence?day=' + day, 20)
  const visible = rows?.filter(line => (!filter || (line.request?.state ?? 'none') === filter)
    && matches(search, line.professional, line.location, line.shift_id))
  const pending = rows?.filter(line => line.request?.state === 'review').length ?? 0
  // The list refreshes by itself and may shrink under the current page.
  const current = Math.min(page, Math.max(0, Math.ceil((visible?.length ?? 0) / PAGE) - 1))
  function close(message: string) { setAction(null); if (message) { setNotice(message); refresh() } }
  return <>
    <div className="card time-tools">
      <div className="card-header">
        <DateControl label="Data dos plantões" value={day} onChange={v => { setDay(v); setPage(0); setNotice('') }} />
        <button onClick={() => { setDay(today()); setPage(0) }}>Hoje</button>
        <button aria-label="Atualizar presenças" className="square" onClick={refresh}><Icon name="refresh" /></button>
        <Choice aria-label="Filtrar por situação" value={filter} onChange={v => { setFilter(v); setPage(0) }}>
          <option value="">Todas as situações</option>
          {Object.entries(states).map(([key, [label]]) => <option key={key} value={key}>{label}</option>)}
          <option value="none">Sem pedido</option>
        </Choice>
        <SearchField placeholder="Profissional, local ou nº do plantão" value={search} onChange={v => { setSearch(v); setPage(0) }} />
        {rows && <Lozenge appearance={pending ? 'warning' : 'success'}>{pending} para conferir</Lozenge>}
      </div>
      <p>O profissional responde ao pedido com uma foto e a localização em tempo real pelo WhatsApp. Dentro do raio do local a entrada é registrada sozinha. O pedido automático é ativado na página WhatsApp.</p>
    </div>
    {notice && <Message appearance="success" role="status">{notice}</Message>}
    {error ? <Message appearance="danger" role="alert">Não foi possível consultar as presenças. <button onClick={refresh}>Atualizar</button></Message>
      : !visible ? <Loading>Consultando presenças…</Loading>
      : !rows?.length ? <section className="card"><EmptyState icon="chat" title="Nenhum plantão nesta data" /></section>
      : !visible.length ? <section className="card"><NoResults clear={() => { setSearch(''); setFilter('') }} /></section>
      : <>
        <div className="presence-grid" ref={list}>
          {visible.slice(current * PAGE, (current + 1) * PAGE).map(line => {
            const request = line.request
            const [label, appearance] = request ? states[request.state] : ['Sem pedido', 'neutral'] as const
            const review = request?.state === 'review' || (request?.state === 'waiting' && (request.photo || request.latitude !== null))
            const ask = line.open && request?.state !== 'confirmed'
            return <article key={line.shift_id} className="card presence-card">
              <header>
                <Avatar name={line.professional} />
                <div><h2>{line.professional}</h2><small>Plantão #{line.shift_id} · {line.location}</small></div>
                <Lozenge appearance={appearance}>{label}</Lozenge>
              </header>
              <p className="presence-when"><Icon name="calendar" size={16} />{line.starts_at} até {line.ends_at}</p>
              {request ? <Evidence line={line} act={setAction} />
                : <p className="presence-none">Nenhum pedido de presença enviado para este plantão.</p>}
              {(review || ask) && <footer className="actions">
                {review && <>
                  <button className="primary" onClick={() => setAction({ type: 'decide', line, confirm: true })}>Confirmar presença</button>
                  <button onClick={() => setAction({ type: 'decide', line, confirm: false })}>Recusar</button>
                </>}
                {ask && (line.phone ? <button className={review ? 'subtle' : undefined} onClick={() => { setNotice(''); setAction({ type: 'ask', line }) }}>
                  <Icon name="chat" />{request ? 'Pedir de novo' : 'Solicitar presença'}</button>
                  : <small>Profissional sem telefone</small>)}
              </footer>}
            </article>
          })}
        </div>
        <Pagination page={current} size={PAGE} total={visible.length} onChange={next => {
          setPage(next)
          list.current?.scrollIntoView({ block: 'start', behavior: 'smooth' })
        }} />
      </>}
    {action?.type === 'ask' && <Ask line={action.line} close={close} />}
    {action?.type === 'decide' && <Decide line={action.line} confirm={action.confirm} close={close} />}
    {action?.type === 'photo' && <FormDialog title={'Foto enviada por ' + action.line.professional} saving={false} onClose={() => setAction(null)}>
      <img className="presence-full" src={'/api/presence/' + action.line.request!.id + '/photo'} alt={'Foto enviada por ' + action.line.professional} />
      <div className="actions dialog-footer"><button className="primary" onClick={() => setAction(null)}>Fechar</button></div>
    </FormDialog>}
  </>
}
