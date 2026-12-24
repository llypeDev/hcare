import { useEffect, useState } from 'react'
import { defaultAccess, modules, roleLabels, useManages, useSession, type Access, type Level, type Role } from './auth'
import { Avatar, EmptyState, FormDialog, Icon, Loading, Lozenge, Message, NoResults, SearchField, matches } from './ui'
import './access.css'

type Account = { id: number, login: string, name: string, role: Role, active: boolean, access: Access, custom: boolean }

const levels: { level: Level, label: string }[] = [
  { level: 'none', label: 'Sem acesso' }, { level: 'read', label: 'Consulta' }, { level: 'write', label: 'Edição' },
]
const marks: Record<Level, string> = { none: 'Sem acesso', read: 'Consulta', write: 'Edição' }
const short = (m: typeof modules[number]) => 'short' in m ? m.short : m.title

function AccessForm({ account, onClose, onSaved }: { account: Account, onClose: () => void, onSaved: (account: Account) => void }) {
  const [access, setAccess] = useState(account.access)
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState('')
  const manages = useManages()
  const standard = defaultAccess(account.role)
  const full = defaultAccess('coordenacao')
  const custom = modules.some(m => access[m.id] !== standard[m.id])
  async function save() {
    if (saving) return
    setSaving(true)
    setError('')
    try {
      const response = await fetch('/api/users/' + account.id + '/access', {
        method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ access: custom ? access : null }),
      })
      if (response.ok) { onSaved(await response.json()); return }
      setError([403, 404, 422].includes(response.status) ? await response.text() : 'Não foi possível salvar os acessos. Tente novamente.')
    } catch { setError('Falha de conexão. Confira o painel antes de tentar novamente.') }
    setSaving(false)
  }
  return <FormDialog title={'Acessos de ' + account.name} saving={saving} onClose={onClose}>
    <form onSubmit={event => { event.preventDefault(); void save() }}>
      <div className="summary-box access-summary">
        <span>Perfil <strong>{roleLabels[account.role]}</strong> · {custom ? 'acesso personalizado' : 'acesso padrão do perfil'}</span>
        <span className="access-shortcuts">
          <button type="button" className="subtle" disabled={saving || !custom || !manages(standard)} onClick={() => setAccess(standard)}>Padrão do perfil</button>
          <button type="button" className="subtle" disabled={saving || !manages(full)} onClick={() => setAccess(full)}>Liberar tudo</button>
        </span>
      </div>
      <ul className="access-list">
        {modules.map(m => <li key={m.id}>
          <span><span id={'access-' + m.id}>{m.title}</span><small>{m.hint}</small></span>
          <span className="level-picker" role="group" aria-labelledby={'access-' + m.id}>
            {levels.filter(({ level }) => m.readable || level !== 'read').map(({ level, label }) =>
              <button type="button" key={level} className={level} aria-pressed={access[m.id] === level}
                disabled={saving || !manages({ ...access, [m.id]: level })}
                onClick={() => setAccess({ ...access, [m.id]: level })}>{label}</button>)}
          </span>
        </li>)}
      </ul>
      <small>Em Consulta a pessoa vê a tela sem os botões de alteração. Faturamento, Estoque, WhatsApp, Usuários e Integrações não têm modo de consulta.{!manages(full) && ' Você só pode liberar níveis iguais ou menores que os seus.'}</small>
      {error && <Message appearance="danger" role="alert">{error}</Message>}
      <div className="actions dialog-footer">
        <button type="button" className="subtle" disabled={saving} onClick={onClose}>Cancelar</button>
        <button className="primary" disabled={saving}>{saving ? 'Salvando…' : 'Salvar acessos'}</button>
      </div>
    </form>
  </FormDialog>
}

/** Who reaches each area of the panel. Shown to who manages users. */
export function AccessPage() {
  const me = useSession()?.user
  const manages = useManages()
  const [accounts, setAccounts] = useState<Account[]>([])
  const [revision, setRevision] = useState(0)
  const [loading, setLoading] = useState(true)
  const [loadError, setLoadError] = useState(false)
  const [editing, setEditing] = useState<Account | null>(null)
  const [notice, setNotice] = useState('')
  const [search, setSearch] = useState('')

  useEffect(() => {
    const controller = new AbortController()
    setLoadError(false)
    fetch('/api/users', { signal: controller.signal }).then(async response => {
      if (!response.ok) throw new Error()
      setAccounts(await response.json())
    }).catch(() => { if (!controller.signal.aborted) setLoadError(true) })
      .finally(() => { if (!controller.signal.aborted) setLoading(false) })
    return () => controller.abort()
  }, [revision])

  const team = accounts.filter(account => account.role !== 'profissional' && account.active)
  const workers = accounts.filter(account => account.role === 'profissional' && account.active).length
  const visible = team.filter(account => matches(search, account.name, account.login, roleLabels[account.role]))
  return <>
    <section className="heading">
      <div>
        <h1>Acessos</h1>
        <p>Defina quais áreas cada pessoa vê e onde ela pode alterar dados.</p>
      </div>
    </section>
    {notice && <Message appearance="success" role="status">{notice}</Message>}
    {editing && <AccessForm account={editing} onClose={() => setEditing(null)} onSaved={saved => {
      setAccounts(list => list.map(account => account.id === saved.id ? saved : account))
      setEditing(null)
      setNotice('Acessos de ' + saved.name + ' salvos. Já estão valendo, e o menu da pessoa muda quando ela recarregar a página.')
    }} />}
    <section className="card" aria-label="Acessos por pessoa">
      <div className="card-header"><Icon name="shield" /><h2>Equipe administrativa</h2>
        {!loading && !loadError && <span className="badge" aria-live="polite">{visible.length}</span>}
        <SearchField placeholder="Buscar pessoa ou perfil" value={search} onChange={setSearch} />
      </div>
      {loading ? <Loading>Carregando acessos…</Loading> : loadError ?
        <EmptyState icon="danger" title="Não foi possível carregar os acessos" role="alert">
          <button onClick={() => setRevision(n => n + 1)}><Icon name="refresh" />Tentar novamente</button>
        </EmptyState>
        : !visible.length ? <NoResults clear={() => setSearch('')} />
        : <div className="table-scroll access-matrix"><table>
          <thead><tr><th>Pessoa</th>{modules.map(m => <th key={m.id} title={m.title + ': ' + m.hint}>{short(m)}</th>)}
            <th><span className="visually-hidden">Ações</span></th></tr></thead>
          <tbody>{visible.map(account => <tr key={account.id}>
            <th scope="row"><span className="person"><Avatar name={account.name} />
              <span>{account.name}{account.id === me?.id && <small> (você)</small>}
                <small>{roleLabels[account.role]}{account.custom && ' · personalizado'}</small></span></span></th>
            {modules.map(m => <td key={m.id} data-label={m.title}>
              <span className={'level ' + account.access[m.id]}>{marks[account.access[m.id]]}</span></td>)}
            <td className="cell-action">{account.id === me?.id
              ? <Lozenge title="Só outra pessoa, com acesso igual ou maior, pode alterar o seu.">Seu acesso</Lozenge>
              : !manages(account.access) ? <Lozenge title="Só quem tem acesso igual ou maior pode alterar.">Acesso maior</Lozenge>
              : <button className="subtle edit" aria-label={'Alterar acessos de ' + account.name}
                  onClick={() => { setNotice(''); setEditing(account) }}><Icon name="edit" /><span>Alterar</span></button>}</td>
          </tr>)}</tbody></table></div>}
      {!loading && !loadError && <div className="card-footer access-notes">
        <small>{workers > 0 && (workers === 1 ? '1 profissional com login acessa' : workers + ' profissionais com login acessam') + ' apenas o próprio ponto, sem áreas administrativas. '}
          Usuários inativos não aparecem aqui.</small>
      </div>}
    </section>
  </>
}
