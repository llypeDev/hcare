import { Choice } from './Choice'
import { useEffect, useState, type FormEvent } from 'react'
import { defaultAccess, roleLabels, useManages, useSession, type Access, type Role } from './auth'
import { loadCatalog, type Entry } from './catalog'
import { Avatar, EmptyState, FormDialog, Icon, Loading, Lozenge, Message, NoResults, SearchField, matches, CreateButton } from './ui'

type Account = { id: number, login: string, name: string, role: Role, active: boolean, locked: boolean, professional_id: number | null, access: Access }

/** User management, shown only to the coordination profile. The API enforces the same rule. */
export function UsersPage({ create }: { create?: boolean }) {
  const me = useSession()?.user
  const manages = useManages()
  const firstRole = manages(defaultAccess('dp')) ? 'dp' : 'profissional'
  const [accounts, setAccounts] = useState<Account[]>([])
  const [revision, setRevision] = useState(0)
  const [loading, setLoading] = useState(true)
  const [loadError, setLoadError] = useState(false)
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')
  const [editing, setEditing] = useState<Account | null>(null)
  const [open, setOpen] = useState(create ?? false)
  const [search, setSearch] = useState('')
  const [role, setRole] = useState<Role>(firstRole)
  const [people, setPeople] = useState<Entry[] | null>(null)
  const visible = accounts.filter(account => matches(search, account.name, account.login, roleLabels[account.role]))

  function showForm(account: Account | null) {
    setRole(account?.role ?? firstRole)
    setEditing(account)
    setError('')
    setNotice('')
    setOpen(true)
  }

  useEffect(() => {
    if (!open || role !== 'profissional') return
    const controller = new AbortController()
    setPeople(null)
    loadCatalog('professionals', controller.signal).then(setPeople)
      .catch(() => { if (!controller.signal.aborted) setError('Não foi possível carregar os profissionais. Reabra o formulário.') })
    return () => controller.abort()
  }, [open, role])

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

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (saving) return
    setNotice('')
    setError('')
    const form = event.currentTarget
    const fields = new FormData(form)
    const text = (key: string) => String(fields.get(key) ?? '')
    const password = text('password')
    if (password && password.length < 10) { setError('A senha precisa ter pelo menos 10 caracteres.'); return }
    setSaving(true)
    try {
      const response = await fetch('/api/users' + (editing ? '/' + editing.id : ''), {
        method: editing ? 'PUT' : 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          name: text('name'), role, professional_id: role === 'profissional' ? Number(text('professional_id')) : null,
          ...(editing ? { active: fields.has('active'), password: password || null } : { login: text('login'), password }),
        }),
      })
      if (!response.ok) {
        setError([403, 404, 409, 422].includes(response.status) ? await response.text() : 'Não foi possível salvar o usuário. Tente novamente.')
        return
      }
      const account: Account = await response.json()
      setNotice('Usuário ' + account.login + (editing ? ' atualizado.' : ' criado.') + (editing && password ? ' A senha foi trocada e as sessões dele foram encerradas.' : ''))
      setOpen(false)
      setSearch('')
      setRevision(n => n + 1)
    } catch { setError('Falha de conexão. Confira a lista antes de tentar novamente.') }
    finally { setSaving(false) }
  }

  const own = editing?.id === me?.id
  const offers = (role: Role) => role === editing?.role || manages(defaultAccess(role))
  return <>
    <section className="heading">
      <div>
        <h1>Usuários</h1>
        <p>Gerencie os perfis e o acesso da equipe ao Homecare.</p>
      </div>
      <CreateButton onPress={() => showForm(null)}>Novo usuário</CreateButton>
    </section>
    {notice && <Message appearance="success" role="status">{notice}</Message>}
    {open && <FormDialog title={editing ? 'Editar usuário' : 'Novo usuário'} saving={saving} onClose={() => setOpen(false)}>
      <form onSubmit={submit} autoComplete="off">
        {editing && <div className="summary-box">Login <strong>{editing.login}</strong></div>}
        {!editing && <label><span>Login <b className="required" aria-hidden="true">*</b></span>
          <input name="login" required autoCapitalize="none" autoComplete="off" pattern="[A-Za-z0-9._\-]+" placeholder="nome.sobrenome" disabled={saving} />
          <small>Letras sem acento, números, ponto, hífen ou sublinhado.</small></label>}
        <label><span>Nome <b className="required" aria-hidden="true">*</b></span>
          <input name="name" required defaultValue={editing?.name} disabled={saving} /></label>
        <label>Perfil<Choice name="role" value={role} onChange={v => setRole(v as Role)} disabled={saving || own}>
          {offers('coordenacao') && <option value="coordenacao">Coordenação: consulta e altera</option>}
          {offers('dp') && <option value="dp">DP: somente consulta</option>}
          <option value="profissional">Profissional: meu ponto</option>
        </Choice>
          {!own && !offers('coordenacao') && <small>Só aparecem os perfis com acesso igual ou menor que o seu.</small>}</label>
        {role === 'profissional' && <label>Profissional vinculado
          <Choice key={people ? 'ready' : 'loading'} required icon="user" name="professional_id" defaultValue={editing?.professional_id ?? ''} disabled={saving}>
            <option value="" disabled>{!people ? 'Carregando…' : people.length ? 'Selecionar profissional' : 'Cadastre um profissional primeiro'}</option>
            {people?.map(p => <option value={p.id} key={p.id}>{p.name} · #{p.id}</option>)}
          </Choice>
          <small>Este login terá acesso apenas aos plantões e ao ponto do profissional escolhido.</small>
        </label>}
        {!own && <label><span>{editing ? 'Nova senha' : 'Senha'} {!editing && <b className="required" aria-hidden="true">*</b>}</span>
          <input name="password" type="password" autoComplete="new-password" required={!editing} minLength={10} disabled={saving} />
          <small>{editing?.professional_id ? 'Ao trocar ou remover o vínculo, defina uma nova senha. ' : editing ? 'Deixe em branco para manter a senha atual. ' : ''}Pelo menos 10 caracteres.</small></label>}
        {editing && (own
          ? <><input type="hidden" name="active" value="on" /><small>Você não pode desativar o seu próprio usuário nem mudar o seu perfil. Para trocar a sua senha, use Alterar senha no menu da sua conta.</small></>
          : <label className="recipient-permission"><input type="checkbox" name="active" defaultChecked={editing.active} disabled={saving} />
              Usuário ativo. Desmarque para bloquear o acesso.</label>)}
        {error && <Message appearance="danger" role="alert">{error}</Message>}
        <div className="actions dialog-footer">
          <button type="button" className="subtle" disabled={saving} onClick={() => setOpen(false)}>Cancelar</button>
          <button className="primary" disabled={saving}>{saving ? 'Salvando…' : editing ? 'Salvar alterações' : 'Criar usuário'}</button>
        </div>
      </form>
    </FormDialog>}
    <section className="card" aria-label="Usuários">
      <div className="card-header"><Icon name="users" /><h2>Usuários cadastrados</h2>
        {!loading && !loadError && <span className="badge" aria-live="polite">{visible.length}</span>}
        <SearchField placeholder="Buscar usuário ou perfil" value={search} onChange={setSearch} />
      </div>
      {loading ? <Loading>Carregando usuários…</Loading> : loadError ?
        <EmptyState icon="danger" title="Não foi possível carregar os usuários" role="alert">
          <button onClick={() => setRevision(n => n + 1)}><Icon name="refresh" />Tentar novamente</button>
        </EmptyState>
        : !visible.length ? <NoResults clear={() => setSearch('')} />
        : <div className="table-scroll directory"><table><thead><tr><th>Nome</th><th>Login</th><th>Perfil</th><th>Situação</th><th><span className="visually-hidden">Ações</span></th></tr></thead>
          <tbody>{visible.map(account => <tr key={account.id} className={account.active ? undefined : 'row-muted'}>
            <td><span className="person"><Avatar name={account.name} />{account.name}{account.id === me?.id && <small> (você)</small>}</span></td>
            <td><code>{account.login}</code></td>
            <td>{roleLabels[account.role]}</td>
            <td>{!account.active ? <Lozenge>Inativo</Lozenge>
              : account.locked ? <Lozenge appearance="warning" title="Muitas senhas erradas, vindas de vários endereços. Libera sozinho em até 15 minutos, ou ao definir uma nova senha.">Bloqueado</Lozenge>
              : <Lozenge appearance="success">Ativo</Lozenge>}</td>
            <td className="cell-action">{manages(account.access)
              ? <button className="subtle edit" disabled={saving} aria-label={'Editar usuário ' + account.login}
                  onClick={() => showForm(account)}><Icon name="edit" /><span>Editar</span></button>
              : <Lozenge title="Só quem tem acesso igual ou maior pode alterar este usuário.">Acesso maior</Lozenge>}</td>
          </tr>)}</tbody></table></div>}
    </section>
  </>
}
