import { Choice } from './Choice'
import { useEffect, useState, type FormEvent } from 'react'
import { useCanEdit } from './auth'
import { Avatar, EmptyState, FormDialog, Icon, Loading, Lozenge, Message, NoResults, SearchField, matches } from './ui'

type Period = {
  id: number, version: number, location: string, professional: string,
  starts_at: string, ends_at: string, requested_by: string | null,
}
type Opening = Period & { role: string | null, started: boolean }
type Change = Period & { replacement: string, assigned_at: string, assigned_by: string }
type Candidate = { id: number, name: string, role: string | null }

function period(item: Period) {
  const sameDay = item.starts_at.slice(0, 10) === item.ends_at.slice(0, 10)
  return item.starts_at + ' – ' + (sameDay ? item.ends_at.slice(11) : item.ends_at)
}

function AssignDialog({ shift, close, saved }: {
  shift: Opening, close: () => void, saved: (message: string) => void
}) {
  const [options, setOptions] = useState<Candidate[] | null>(null)
  const [sameRole, setSameRole] = useState(Boolean(shift.role))
  const [query, setQuery] = useState('')
  const [selection, setSelection] = useState('')
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState('')
  const [blocked, setBlocked] = useState(false)
  const url = '/api/coverage/' + shift.id
  useEffect(() => {
    const controller = new AbortController()
    async function load() {
      try {
        const res = await fetch(url + '/candidates?version=' + shift.version, { signal: controller.signal })
        if (res.status === 412) { setError(await res.text()); return }
        if (!res.ok) throw new Error()
        setOptions(await res.json())
      } catch {
        if (!controller.signal.aborted) setError('Não foi possível carregar os profissionais. Feche e tente novamente.')
      }
    }
    void load()
    return () => controller.abort()
  }, [url, shift.version])

  const choices = options?.filter(p => (!sameRole || p.role?.trim().toLowerCase() === shift.role?.trim().toLowerCase())
    && matches(query, p.name, p.role ?? '', p.id))
  const selected = choices?.find(p => String(p.id) === selection)

  async function assign(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (saving || !selected || blocked) return
    setSaving(true)
    setError('')
    try {
      const res = await fetch(url + '/assign', {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ version: shift.version, professional_id: selected.id }),
      })
      if (!res.ok) {
        setBlocked(true)
        setError([409, 412, 422].includes(res.status) ? await res.text() : 'Não foi possível registrar a troca. Confira a escala.')
        return
      }
      saved(selected.name + ' substituiu ' + shift.professional + ' na escala de ' + shift.location + '. Nenhuma mensagem foi enviada.')
    } catch {
      setBlocked(true)
      setError('Falha de conexão. Confira o histórico antes de tentar novamente.')
    } finally { setSaving(false) }
  }

  return <FormDialog title="Escolher substituto" saving={saving} onClose={close}>
    <form onSubmit={assign}>
      <div className="summary-box"><strong>{shift.location} · #{shift.id}</strong>
        <span>{period(shift)}</span><span>{shift.professional} · {shift.role || 'Função não informada'}</span>
      </div>
      {error && <Message appearance="danger" role="alert">{error}</Message>}
      {!options && !error && <Loading>Consultando a escala…</Loading>}
      {options && !blocked && (options.length === 0
        ? <Message appearance="warning" role="status">Nenhum outro profissional cadastrado está livre na escala nesse período.</Message>
        : <fieldset disabled={saving} className="candidate-fields">
          {shift.role && <label className="recipient-permission"><input type="checkbox" checked={sameRole}
            onChange={e => { setSameRole(e.target.checked); setSelection('') }} />Somente a mesma função</label>}
          <SearchField placeholder="Buscar por nome, função ou número" value={query} onChange={v => { setQuery(v); setSelection('') }} />
          {choices?.length ? <label>Sem conflito na escala ({choices.length})
            <Choice icon="user" required value={selection} onChange={v => setSelection(v)}>
              <option value="" disabled>Selecionar profissional</option>
              {choices.map(p => <option key={p.id} value={p.id}>{p.name} · {p.role || 'Sem função'} · #{p.id}</option>)}
            </Choice>
          </label> : <p role="status">Nenhum resultado com os filtros atuais.</p>}
          <small>Verifique a função e a disponibilidade com o profissional. A troca altera apenas esta ocorrência inteira, sem registrar ponto nem enviar mensagem.</small>
        </fieldset>)}
      <div className="actions dialog-footer">
        <button type="button" className="subtle" disabled={saving} onClick={close}>{error ? 'Fechar e atualizar' : 'Cancelar'}</button>
        {!blocked && <button className="primary" disabled={saving || !selected}>{saving ? 'Salvando…' : 'Registrar substituição'}</button>}
      </div>
    </form>
  </FormDialog>
}

export function CoveragePage() {
  const canEdit = useCanEdit('coberturas')
  const [history, setHistory] = useState(false)
  const [items, setItems] = useState<(Opening | Change)[] | null>(null)
  const [revision, setRevision] = useState(0)
  const [error, setError] = useState(false)
  const [search, setSearch] = useState('')
  const [shift, setShift] = useState<Opening | null>(null)
  const [notice, setNotice] = useState('')
  const refresh = () => setRevision(n => n + 1)
  useEffect(() => {
    const controller = new AbortController()
    async function load() {
      try {
        const response = await fetch('/api/coverage' + (history ? '/history' : ''), { signal: controller.signal })
        if (!response.ok) throw new Error()
        const data = await response.json()
        if (!controller.signal.aborted) { setItems(data); setError(false) }
      } catch { if (!controller.signal.aborted) setError(true) }
    }
    void load()
    const timer = history ? undefined : window.setInterval(refresh, 20000)
    return () => { controller.abort(); window.clearInterval(timer) }
  }, [history, revision])

  function switchTab(value: boolean) {
    if (history === value) return
    setSearch('')
    setItems(null)
    setError(false)
    setHistory(value)
  }

  const visible = items?.filter(item => matches(search, item.id, item.professional, item.location,
    'replacement' in item ? item.replacement : undefined))
  return <>
    <div className="heading"><div><h1>Coberturas</h1>
      <p>Recusas pelo WhatsApp e pedidos da coordenação até o fim do plantão.</p>
    </div><button onClick={refresh}><Icon name="refresh" />Atualizar</button></div>
    {notice && <Message appearance="success" role="status">{notice}</Message>}
    <section className="card">
      <div className="card-header">
        <div className="coverage-tabs" role="group" aria-label="Exibir coberturas">
          <button aria-pressed={!history} onClick={() => switchTab(false)}>Pendentes
            {!history && items && !error && <span className="badge">{items.length}</span>}</button>
          <button aria-pressed={history} onClick={() => switchTab(true)}>Histórico</button>
        </div>
        <SearchField placeholder="Profissional, local ou nº do plantão" value={search} onChange={setSearch} />
      </div>
      {error ? <EmptyState icon="danger" title="Não foi possível consultar as coberturas" role="alert">
        <button onClick={refresh}>Tentar novamente</button></EmptyState>
        : !items ? <Loading>Carregando coberturas…</Loading>
        : !items.length ? <EmptyState icon={history ? 'inbox' : 'success'} role="status"
          title={history ? 'Nenhuma substituição registrada' : 'Nenhuma cobertura pendente'}>
          {canEdit && !history && <p>Para registrar uma desistência, abra o plantão na escala e selecione “Solicitar cobertura”.</p>}
        </EmptyState>
        : !visible?.length ? <NoResults clear={() => setSearch('')} />
        : <div className="table-scroll directory coverage-list"><table>
          <thead><tr><th>Plantão</th><th>Profissional previsto</th><th>Origem</th>
            {history ? <><th>Substituto</th><th>Registrado por</th></> : canEdit && <th><span className="visually-hidden">Ação</span></th>}</tr></thead>
          <tbody>{visible.map(item => <tr key={item.id + '-' + item.version}>
            <td><strong>{item.location} · #{item.id}</strong><br />{period(item)}</td>
            <td><span className="person"><Avatar name={item.professional} /><span>{item.professional}
              {'role' in item && <small>{item.role || 'Função não informada'}</small>}</span></span></td>
            <td>{item.requested_by ? <>Pedido manual<br /><small>{item.requested_by}</small></> : 'Recusa pelo WhatsApp'}
              {'started' in item && item.started && <div><Lozenge appearance="danger">Horário já iniciado</Lozenge></div>}</td>
            {'replacement' in item ? <><td><span className="mobile-label">Substituto · </span><strong>{item.replacement}</strong></td>
              <td><span className="mobile-label">Registrado por </span>{item.assigned_by}<br /><small>{item.assigned_at}</small></td></>
              : canEdit && <td className="cell-action"><button className="primary" onClick={() => { setShift(item); setNotice('') }}>
                <Icon name="repeat" size={16} />Substituir</button></td>}
          </tr>)}</tbody>
        </table></div>}
      <div className="card-footer hint">{history ? 'Últimas 100 substituições registradas nesta tela.' : 'Em ordem de início. Atualização a cada 20 segundos.'} Horários de São Paulo.</div>
    </section>
    {shift && <AssignDialog shift={shift} close={() => { setShift(null); refresh() }}
      saved={message => { setShift(null); setNotice(message); refresh() }} />}
  </>
}
