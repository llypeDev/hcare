import { useEffect, useState, type FormEvent } from 'react'
import { loadCatalog, type CatalogKind, type Entry } from './catalog'
import { useCanEdit } from './auth'
import { LocationSettings } from './Geolocation'
import { Avatar, EmptyState, FormDialog, Icon, Loading, Message, NoResults, SearchField, matches } from './ui'

export function CatalogPage({ kind }: { kind: CatalogKind }) {
  const isProfessional = kind === 'professionals'
  const canEdit = useCanEdit()
  const [entries, setEntries] = useState<Entry[]>([])
  const [revision, setRevision] = useState(0)
  const [loading, setLoading] = useState(true)
  const [loadError, setLoadError] = useState(false)
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')
  const [editing, setEditing] = useState<Entry | null>(null)
  const [open, setOpen] = useState(false)
  const [search, setSearch] = useState('')
  const visible = entries.filter(entry => matches(search, entry.name, '#' + entry.id, entry.phone,
    entry.phone?.replace(/\D/g, ''), entry.role, entry.address))

  function showForm(entry: Entry | null) {
    setEditing(entry)
    setError('')
    setNotice('')
    setOpen(true)
  }

  useEffect(() => {
    const controller = new AbortController()
    setLoading(true)
    setLoadError(false)
    loadCatalog(kind, controller.signal).then(setEntries).catch(() => {
      if (!controller.signal.aborted) setLoadError(true)
    }).finally(() => { if (!controller.signal.aborted) setLoading(false) })
    return () => controller.abort()
  }, [kind, revision])

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (saving) return
    setNotice('')
    setError('')
    const form = event.currentTarget
    const fields = new FormData(form)
    const value = (key: string) => String(fields.get(key) ?? '').trim()
    if (!value('name')) { setError('Informe um nome.'); return }
    setSaving(true)
    try {
      const response = await fetch('/api/catalog/' + kind + (editing ? '/' + editing.id : ''), {
        method: editing ? 'PUT' : 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ name: value('name'), ...(isProfessional
          ? { phone: value('phone'), role: value('role') }
          : {
            address: value('address'), late_minutes: Number(value('late_minutes')), absence_minutes: Number(value('absence_minutes')),
            ...(fields.has('geo') ? { latitude: Number(value('latitude')), longitude: Number(value('longitude')), radius_m: Number(value('radius_m')) }
              : { clear_geofence: true }),
          }) }),
      })
      if (response.status === 422) { setError(await response.text()); return }
      if (!response.ok) throw new Error()
      const entry: Entry = await response.json()
      setNotice('Cadastro de ' + entry.name + (editing ? ' atualizado.' : ' salvo.'))
      setOpen(false)
      setSearch('')
      setRevision(n => n + 1)
    } catch { setError('Falha ao salvar. Confira a lista antes de tentar novamente.') }
    finally { setSaving(false) }
  }

  const noun = isProfessional ? 'profissional' : 'local'
  return <>
    <section className="heading">
      <div>
        <h1>{isProfessional ? 'Profissionais' : 'Locais de atendimento'}</h1>
        <p>{isProfessional ? 'Equipe e contatos para confirmação de plantões.' : 'Nomes e endereços dos locais da escala.'}</p>
      </div>
      {canEdit && <button className="primary" onClick={() => showForm(null)}><Icon name="plus" />Novo {noun}</button>}
    </section>
    {notice && <Message appearance="success" role="status">{notice}</Message>}
    {canEdit && open && <FormDialog title={(editing ? 'Editar ' : 'Novo ') + noun} saving={saving} onClose={() => setOpen(false)}>
      <form onSubmit={submit}>
        <label><span>{isProfessional ? 'Nome do profissional' : 'Nome do local'} <b className="required" aria-hidden="true">*</b></span>
          <input required name="name" defaultValue={editing?.name} disabled={saving} />
        </label>
        {isProfessional ? <>
          <label>Telefone<input name="phone" type="tel" placeholder="(51) 99999-0000" defaultValue={editing?.phone} disabled={saving} />
            <small>Usado para pedir a confirmação do plantão pelo WhatsApp.</small></label>
          <label>Função<input name="role" placeholder="Ex.: Técnico de enfermagem" defaultValue={editing?.role} disabled={saving} /></label>
        </> : <label>Endereço<input name="address" defaultValue={editing?.address} disabled={saving} /></label>}
        {!isProfessional && <LocationSettings entry={editing} saving={saving} />}
        {error && <Message appearance="danger" role="alert">{error}</Message>}
        <div className="actions dialog-footer">
          <button type="button" className="subtle" disabled={saving} onClick={() => setOpen(false)}>Cancelar</button>
          <button className="primary" disabled={saving}>{saving ? 'Salvando…' : editing ? 'Salvar alterações' : 'Cadastrar'}</button>
        </div>
      </form>
    </FormDialog>}
    <section className="card" aria-label="Cadastros">
      <div className="card-header"><h2>{isProfessional ? 'Equipe' : 'Locais cadastrados'}</h2>
        {!loading && !loadError && <span className="badge" aria-live="polite">{visible.length}</span>}
        <SearchField placeholder={isProfessional ? 'Buscar profissional' : 'Buscar local ou endereço'} value={search} onChange={setSearch} />
      </div>
      {loading ? <Loading>Carregando cadastros…</Loading> : loadError ?
        <EmptyState icon="danger" title="Não foi possível carregar os cadastros" role="alert">
          <button onClick={() => setRevision(n => n + 1)}><Icon name="refresh" />Tentar novamente</button>
        </EmptyState>
        : entries.length === 0 ? <EmptyState icon={isProfessional ? 'people' : 'location'} title={isProfessional ? 'Nenhum profissional cadastrado' : 'Nenhum local cadastrado'}>
            {canEdit && <button onClick={() => showForm(null)}><Icon name="plus" />Cadastrar {noun}</button>}
          </EmptyState>
        : !visible.length ? <NoResults clear={() => setSearch('')} />
        : <div className="table-scroll directory"><table><thead><tr><th>Nome</th>{isProfessional ? <><th>Telefone</th><th>Função</th></> : <th>Endereço</th>}<th>Código</th>{canEdit && <th><span className="visually-hidden">Ações</span></th>}</tr></thead>
          <tbody>{visible.map(entry => <tr key={entry.id}>
            <td><span className="person">{isProfessional ? <Avatar name={entry.name} /> : <span className="avatar avatar-square" aria-hidden="true"><Icon name="location" /></span>}{entry.name}</span></td>
            {isProfessional ? <><td>{entry.phone || <span className="blank">—</span>}</td><td>{entry.role || <span className="blank">—</span>}</td></> : <td>
              {entry.address || <span className="blank">—</span>}<br />
              <small>Alertas em {entry.late_minutes} e {entry.absence_minutes} min{entry.radius_m && ' · Raio de ' + entry.radius_m + ' m'}</small>
            </td>}
            <td><code>#{entry.id}</code></td>
            {canEdit && <td className="cell-action"><button className="subtle edit" disabled={saving} aria-label={`Editar ${entry.name}, código ${entry.id}`}
              onClick={() => showForm(entry)}><Icon name="edit" /><span>Editar</span></button></td>}
          </tr>)}</tbody></table></div>}
    </section>
  </>
}
