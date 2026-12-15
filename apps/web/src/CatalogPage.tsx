import { LocationServices, offline } from './locationServices'
import { lazy, Suspense, useEffect, useState, type FormEvent } from 'react'
import { Grid01, Map01 } from '@untitledui/icons'
import { Choice } from './Choice'
import { PhotoPicker, ProfessionalCards } from './Professionals'
import { photoUrl, loadCatalog, type CatalogKind, type Entry } from './catalog'
import { useCanEdit } from './auth'
import { LocationSettings } from './Geolocation'
import { Avatar, EmptyState, FormDialog, Icon, Loading, Message, NoResults, SearchField, matches, CreateButton } from './ui'

const LocationMap = lazy(() => import('./LocationMap'))

export function CatalogPage({ kind, create }: { kind: CatalogKind, create?: boolean }) {
  const isProfessional = kind === 'professionals'
  const canEdit = useCanEdit(isProfessional ? 'profissionais' : 'locais')
  const [entries, setEntries] = useState<Entry[]>([])
  const [revision, setRevision] = useState(0)
  const [loading, setLoading] = useState(true)
  const [loadError, setLoadError] = useState(false)
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')
  const [editing, setEditing] = useState<Entry | null>(null)
  const [open, setOpen] = useState(create ?? false)
  const [search, setSearch] = useState('')
  const [preferred, setAlternate] = useState(true)
  const [services, setServices] = useState(offline)
  const [unavailable, setUnavailable] = useState(false)
  useEffect(() => {
    if (isProfessional) return
    fetch('/api/locations/services').then(res => {
      if (!res.ok) throw Error()
      return res.json()
    }).then(setServices).catch(() => setUnavailable(true))
  }, [isProfessional])
  const alternate = preferred && (isProfessional || services.map)
  const [role, setRole] = useState('')
  const [busy, setBusy] = useState(false)
  const reference = entries.find(site => site.latitude != null && site.longitude != null)
  const roles = [...new Set(entries.map(entry => entry.role).filter((role): role is string => !!role))].sort((a, b) => a.localeCompare(b, 'pt-BR'))
  const visible = entries.filter(entry => (!role || role === entry.role) && matches(search, entry.name, '#' + entry.id, entry.phone,
    entry.phone?.replace(/\D/g, ''), entry.role, entry.address))

  function showForm(entry: Entry | null) {
    setBusy(false)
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
    if (saving || busy) return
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
          ? { phone: value('phone'), role: value('role'), photo: fields.has('photo') ? value('photo') : undefined }
          : {
            address: value('address'), late_minutes: Number(value('late_minutes')), absence_minutes: Number(value('absence_minutes')),
            ...(fields.has('pin') ? { latitude: Number(value('latitude')), longitude: Number(value('longitude')),
              ...(fields.has('geo') ? { radius_m: Number(value('radius_m')) } : { map_only: true }) }
              : { clear_geofence: true }),
          }) }),
      })
      if (response.status === 422) { setError(await response.text()); return }
      if (!response.ok) throw new Error()
      const entry: Entry = await response.json()
      setNotice('Cadastro de ' + entry.name + (editing ? ' atualizado.' : ' salvo.'))
      setOpen(false)
      setSearch('')
      setRole('')
      setRevision(n => n + 1)
    } catch { setError('Falha ao salvar. Confira a lista antes de tentar novamente.') }
    finally { setSaving(false) }
  }

  const noun = isProfessional ? 'profissional' : 'local'
  return <LocationServices.Provider value={services}>
    {unavailable && <Message role="alert" appearance="warning">Serviços de localização indisponíveis. Você pode usar o cadastro manual.</Message>}
    <section className="heading">
      <div>
        <h1>{isProfessional ? 'Profissionais' : 'Locais de atendimento'}</h1>
        <p>{isProfessional ? 'Equipe e contatos para confirmação de plantões.' : 'Nomes e endereços dos locais da escala.'}</p>
      </div>
      {canEdit && <CreateButton onPress={() => showForm(null)}>Novo {noun}</CreateButton>}
    </section>
    {notice && <Message appearance="success" role="status">{notice}</Message>}
    {canEdit && open && <FormDialog title={(editing ? 'Editar ' : 'Novo ') + noun} saving={saving} onClose={() => setOpen(false)}>
      <form onSubmit={submit}>
        {isProfessional && <PhotoPicker entry={editing} disabled={saving} onBusy={setBusy} />}
        <label><span>{isProfessional ? 'Nome do profissional' : 'Nome do local'} <b className="required" aria-hidden="true">*</b></span>
          <input required name="name" defaultValue={editing?.name} disabled={saving} />
        </label>
        {isProfessional ? <>
          <label>Telefone<input name="phone" type="tel" placeholder="(51) 99999-0000" defaultValue={editing?.phone} disabled={saving} />
            <small>Usado para pedir a confirmação do plantão pelo WhatsApp.</small></label>
          <label>Função<input name="role" placeholder="Ex.: Técnico de enfermagem" defaultValue={editing?.role} disabled={saving} /></label>
        </> : null}
        {!isProfessional && <LocationSettings startPin={alternate} entry={editing} reference={reference}
          saving={saving} busy={busy} onBusy={setBusy} />}
        {error && <Message appearance="danger" role="alert">{error}</Message>}
        <div className="actions dialog-footer">
          <button type="button" className="subtle" disabled={saving} onClick={() => setOpen(false)}>Cancelar</button>
          <button className="primary" disabled={saving || busy}>{saving ? 'Salvando…' : editing ? 'Salvar alterações' : 'Cadastrar'}</button>
        </div>
      </form>
    </FormDialog>}
    <section className={'card catalog' + (isProfessional && alternate ? ' grid-view' : '')} aria-label="Cadastros">
      <div className="card-header"><Icon name={isProfessional ? 'people' : 'location'} /><h2>{isProfessional ? 'Equipe' : 'Locais cadastrados'}</h2>
        {!loading && !loadError && <span className="badge" aria-live="polite">{visible.length}</span>}
        {isProfessional && roles.length > 0 && <Choice aria-label="Filtrar por função" value={role} onChange={setRole}>
          <option value="">Todas as funções</option>
          {roles.map(r => <option key={r} value={r}>{r}</option>)}
        </Choice>}
        <SearchField placeholder={isProfessional ? 'Buscar profissional' : 'Buscar local ou endereço'} value={search} onChange={setSearch} />
        {(isProfessional || (canEdit && services.map)) && <div className="switcher catalog-views" role="group" aria-label="Visualização">
          <button aria-pressed={!alternate} onClick={() => setAlternate(false)}><Icon name="list" size={17} />Lista</button>
          <button aria-pressed={alternate} onClick={() => setAlternate(true)}>
            {isProfessional ? <Grid01 width={17} height={17} /> : <Map01 width={17} height={17} />}{isProfessional ? 'Cards' : 'Mapa'}
          </button>
        </div>}
      </div>
      {loading ? <Loading>Carregando cadastros…</Loading> : loadError ?
        <EmptyState icon="danger" title="Não foi possível carregar os cadastros" role="alert">
          <button onClick={() => setRevision(n => n + 1)}><Icon name="refresh" />Tentar novamente</button>
        </EmptyState>
        : entries.length === 0 ? <EmptyState icon={isProfessional ? 'people' : 'location'} title={isProfessional ? 'Nenhum profissional cadastrado' : 'Nenhum local cadastrado'}>
            {canEdit && <button onClick={() => showForm(null)}><Icon name="plus" />Cadastrar {noun}</button>}
          </EmptyState>
        : !visible.length ? <NoResults clear={() => { setSearch(''); setRole('') }} />
        : alternate && isProfessional ? <ProfessionalCards entries={visible} onEdit={canEdit ? showForm : undefined} />
        : alternate && canEdit ? <Suspense fallback={<Loading>Carregando mapa…</Loading>}>
            <LocationMap entries={visible} onEdit={showForm} />
          </Suspense>
        : <div className="table-scroll directory"><table><thead><tr><th>Nome</th>{isProfessional ? <><th>Telefone</th><th>Função</th></> : <th>Endereço</th>}<th>Código</th>{canEdit && <th><span className="visually-hidden">Ações</span></th>}</tr></thead>
          <tbody>{visible.map(entry => <tr key={entry.id}>
            <td><span className="person">{isProfessional ? <Avatar name={entry.name} photo={photoUrl(entry)} /> : <span className="avatar avatar-square" aria-hidden="true"><Icon name="location" /></span>}{entry.name}</span></td>
            {isProfessional ? <><td>{entry.phone || <span className="blank">—</span>}</td><td>{entry.role || <span className="blank">—</span>}</td></> : <td>
              {entry.address || <span className="blank">—</span>}<br />
              <small>Alertas em {entry.late_minutes} e {entry.absence_minutes} min{entry.radius_m ? ' · Raio de ' + entry.radius_m + ' m' : entry.latitude != null && ' · No mapa'}</small>
            </td>}
            <td><code>#{entry.id}</code></td>
            {canEdit && <td className="cell-action"><button className="subtle edit" disabled={saving} aria-label={`Editar ${entry.name}, código ${entry.id}`}
              onClick={() => showForm(entry)}><Icon name="edit" /><span>Editar</span></button></td>}
          </tr>)}</tbody></table></div>}
    </section>
  </LocationServices.Provider>
}
