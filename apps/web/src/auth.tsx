import { createContext, useContext, useEffect, useRef, useState, type FormEvent, type ReactNode } from 'react'
import { Avatar, Brand, FormDialog, Icon, Loading, Message } from './ui'
import { Button } from '@/components/base/buttons/button'
import { Input } from '@/components/base/input/input'

export type Role = 'coordenacao' | 'dp' | 'profissional'
export type Level = 'none' | 'read' | 'write'
/** Areas of the panel. `readable` screens have a read-only mode. The API uses the same list. */
export const modules = [
  { id: 'escala', title: 'Escala', hint: 'Plantões de hoje e escala semanal', readable: true },
  { id: 'coberturas', title: 'Coberturas', hint: 'Fila e histórico de coberturas', readable: true },
  { id: 'ponto', title: 'Ponto e pré-folha', short: 'Ponto', hint: 'Marcações, alertas e pré-folha', readable: true },
  { id: 'folha', title: 'Folha', hint: 'Remuneração, holerites, pagamentos e eSocial', readable: true },
  { id: 'faturamento', title: 'Faturamento', hint: 'Cobranças, boletos e notas', readable: false },
  { id: 'estoque', title: 'Estoque', hint: 'Itens e movimentações', readable: false },
  { id: 'whatsapp', title: 'WhatsApp', hint: 'Conexão e avisos automáticos', readable: false },
  { id: 'profissionais', title: 'Profissionais', hint: 'Cadastro, contatos e fotos', readable: true },
  { id: 'locais', title: 'Locais de atendimento', short: 'Locais', hint: 'Endereços, mapa e conferência de ponto', readable: true },
  { id: 'usuarios', title: 'Usuários e acessos', short: 'Usuários', hint: 'Logins, perfis e este painel', readable: false },
  { id: 'integracoes', title: 'Integrações', hint: 'Credenciais, certificados, ambientes e testes', readable: false },
] as const
export type Module = typeof modules[number]['id']
export type Access = Record<Module, Level>
type User = { id: number, name: string, role: Role, access: Access }
export const roleLabels: Record<Role, string> = { coordenacao: 'Coordenação', dp: 'DP', profissional: 'Profissional' }

const Session = createContext<{ user: User, logout: () => Promise<boolean> } | null>(null)

export function useSession() {
  return useContext(Session)
}

/** Level of the signed-in user in a module. The API enforces the same rule. */
export function useAccess(module: Module): Level {
  return useContext(Session)?.user.access[module] ?? 'none'
}

export function useCanEdit(module: Module) {
  return useAccess(module) === 'write'
}

/** Same defaults as the API: coordination edits everything and DP reads the operation. */
export function defaultAccess(role: Role) {
  return Object.fromEntries(modules.map(m =>
    [m.id, role === 'coordenacao' ? 'write' : role === 'dp' && m.readable ? 'read' : 'none'])) as Access
}

const ranks: Level[] = ['none', 'read', 'write']

/** Tells whether an access stays within the signed-in user's own. The API refuses to manage or grant more. */
export function useManages() {
  const own = useSession()?.user.access
  return (access: Access) => modules.every(({ id }) => ranks.indexOf(access[id]) <= ranks.indexOf(own?.[id] ?? 'none'))
}

// Any API call answered with 401 means the session ended: go back to the login screen.
const nativeFetch = window.fetch.bind(window)
window.fetch = async (input, init) => {
  const response = await nativeFetch(input, init)
  const url = typeof input === 'string' ? input : input instanceof URL ? input.pathname : input.url
  if (response.status === 401 && !url.includes('/api/auth/')) window.dispatchEvent(new Event('session-ended'))
  return response
}

const themes = { light: 'Claro', dark: 'Escuro', system: 'Sistema' } as const
type Theme = keyof typeof themes

function ThemePicker() {
  const [theme, setTheme] = useState(document.documentElement.dataset.preference)
  function choose(next: Theme) {
    document.documentElement.dataset.preference = next
    setTheme(next)
    try { localStorage.setItem('homecare-theme', next) } catch { /* Private browsing may disable storage. */ }
  }
  return <div className="theme-picker" role="group" aria-label="Tema">
    {(Object.keys(themes) as Theme[]).map(key =>
      <button type="button" key={key} aria-pressed={theme === key} onClick={() => choose(key)}
        aria-label={themes[key]} title={themes[key]}>
        <Icon name={key} size={16} /><span>{themes[key]}</span>
      </button>)}
  </div>
}

function Login({ ended, onLogin, retry }: { ended: boolean, retry?: () => void, onLogin: (user: User) => void }) {
  const [sending, setSending] = useState(false)
  const [error, setError] = useState('')
  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (sending) return
    const fields = new FormData(event.currentTarget)
    setSending(true)
    setError('')
    try {
      const response = await fetch('/api/auth/login', {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ login: fields.get('login'), password: fields.get('password') }),
      })
      if (response.ok) onLogin(await response.json())
      else setError([401, 429].includes(response.status) ? await response.text() : 'Não foi possível entrar. Tente novamente.')
    } catch { setError('Falha de conexão. Tente novamente.') }
    finally { setSending(false) }
  }
  return <main className="login">
    <Brand />
    <ThemePicker />
    <div className="login-content">
      <form onSubmit={submit} autoCapitalize="none">
        <div>
          <h1>Acesse sua conta</h1>
          <p>Informe seu usuário e senha do Homecare.</p>
        </div>
        {retry && !error && <Message appearance="warning" role="alert">
          Não foi possível verificar sua sessão.
          <button type="button" disabled={sending} onClick={retry}><Icon name="refresh" />Tentar novamente</button>
        </Message>}
        {ended && !error && <Message appearance="information" role="status">Sua sessão terminou. Entre novamente.</Message>}
        <Input size="lg" wrapperClassName="login-field" label="Usuário" name="login" placeholder="Digite seu usuário"
          autoComplete="username" autoFocus isRequired hideRequiredIndicator isDisabled={sending} />
        <Input size="lg" wrapperClassName="login-field" label="Senha" name="password" placeholder="Digite sua senha" type="password"
          autoComplete="current-password" isRequired hideRequiredIndicator isDisabled={sending} />
        {error && <Message appearance="danger" role="alert">{error}</Message>}
        <Button type="submit" size="lg" isLoading={sending}>Entrar</Button>
      </form>
      <p className="login-note"><Icon name="shield" />Acesso restrito à equipe Homecare</p>
    </div>
  </main>
}

/** Shows the panel only to a signed-in user and gives it the session. */
export function AuthGate({ children }: { children: ReactNode }) {
  const [user, setUser] = useState<User | null>()
  const [failed, setFailed] = useState(false)
  const [attempt, setAttempt] = useState(0)
  const [ended, setEnded] = useState(false)
  useEffect(() => {
    let cancelled = false
    setFailed(false)
    fetch('/api/auth/me').then(async response => {
      if (cancelled) return
      if (response.status === 401) setUser(null)
      else if (response.ok) setUser(await response.json())
      else setFailed(true)
    }).catch(() => { if (!cancelled) setFailed(true) })
    return () => { cancelled = true }
  }, [attempt])
  useEffect(() => {
    const end = () => { setEnded(true); setUser(null) }
    window.addEventListener('session-ended', end)
    return () => window.removeEventListener('session-ended', end)
  }, [])
  async function logout() {
    try {
      const response = await fetch('/api/auth/logout', { method: 'POST' })
      if (!response.ok) return false
    } catch { return false }
    setEnded(false)
    setUser(null)
    return true
  }
  if (!failed && user === undefined) return <main className="login-loading"><Loading>Verificando o acesso…</Loading></main>
  if (!user) return <Login retry={failed ? () => setAttempt(n => n + 1) : undefined} ended={ended}
    onLogin={signed => { setFailed(false); setEnded(false); setUser(signed) }} />
  return <Session.Provider value={{ user, logout }}>{children}</Session.Provider>
}

function PasswordDialog({ onClose }: { onClose: (changed: boolean) => void }) {
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState('')
  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (saving) return
    const fields = new FormData(event.currentTarget)
    const next = String(fields.get('new'))
    if (next !== fields.get('repeat')) { setError('A confirmação não confere com a nova senha.'); return }
    setSaving(true)
    setError('')
    try {
      const response = await fetch('/api/auth/password', {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ current: fields.get('current'), new: next }),
      })
      if (response.ok) onClose(true)
      else setError([422, 429].includes(response.status) ? await response.text() : 'Não foi possível alterar a senha. Tente novamente.')
    } catch { setError('Falha de conexão. Tente novamente.') }
    finally { setSaving(false) }
  }
  return <FormDialog title="Alterar senha" saving={saving} onClose={() => onClose(false)}>
    <form onSubmit={submit}>
      <Input label="Senha atual" name="current" type="password" autoComplete="current-password"
        autoFocus isRequired hideRequiredIndicator isDisabled={saving} />
      <Input label="Nova senha" name="new" type="password" autoComplete="new-password" minLength={10}
        isRequired hideRequiredIndicator isDisabled={saving}
        hint="Pelo menos 10 caracteres. As suas outras sessões serão encerradas." />
      <Input label="Confirmar nova senha" name="repeat" type="password" autoComplete="new-password"
        isRequired hideRequiredIndicator isDisabled={saving} />
      {error && <Message appearance="danger" role="alert">{error}</Message>}
      <div className="actions dialog-footer">
        <button type="button" className="subtle" disabled={saving} onClick={() => onClose(false)}>Cancelar</button>
        <Button type="submit" size="md" isLoading={saving}>Alterar senha</Button>
      </div>
    </form>
  </FormDialog>
}

/** Signed-in user, profile, password change and the exit button, for the account menu. */
export function UserMenu() {
  const session = useContext(Session)
  const [failed, setFailed] = useState(false)
  const [changing, setChanging] = useState(false)
  const [changed, setChanged] = useState(false)
  const [open, setOpen] = useState(false)
  const menu = useRef<HTMLDivElement>(null)
  const trigger = useRef<HTMLButtonElement>(null)
  useEffect(() => {
    if (!open) return
    function dismiss(event: Event) {
      if (!menu.current?.contains(event.target as Node)) setOpen(false)
    }
    document.addEventListener('pointerdown', dismiss)
    document.addEventListener('focusin', dismiss)
    return () => {
      document.removeEventListener('pointerdown', dismiss)
      document.removeEventListener('focusin', dismiss)
    }
  }, [open])
  useEffect(() => {
    if (!changed) return
    const timer = setTimeout(() => setChanged(false), 4000)
    return () => clearTimeout(timer)
  }, [changed])
  if (!session) return null
  const { user, logout } = session
  return <>
    <div className="profile" ref={menu} onKeyDown={e => {
      if (e.key === 'Escape') { setOpen(false); trigger.current?.focus() }
    }}>
      <button ref={trigger} className="profile-button subtle" aria-label={'Minha conta, ' + user.name} aria-expanded={open} onClick={() => setOpen(!open)}>
        <Avatar name={user.name} />
      </button>
      {open && <div className="profile-options card">
        <div className="profile-identity"><Avatar name={user.name} />
          <div>{user.name}<small>Homecare</small></div><span className="badge">{roleLabels[user.role]}</span>
        </div>
        <div className="profile-theme"><strong>Tema</strong><ThemePicker /></div>
        <button className="subtle" onClick={() => {
          setChanged(false); setOpen(false); trigger.current?.focus(); setChanging(true)
        }}><Icon name="key" />Alterar senha</button>
        <button className="subtle danger-text" onClick={async () => setFailed(!await logout())}><Icon name="logout" />Sair</button>
        {failed && <Message role="alert" appearance="danger">Não foi possível sair. Tente novamente.</Message>}
      </div>}
    </div>
    {changed && <div className="toast"><Message appearance="success" role="status">Senha alterada.</Message></div>}
    {changing && <PasswordDialog onClose={done => { setChanging(false); setChanged(done) }} />}
  </>
}
