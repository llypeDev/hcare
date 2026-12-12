import { createContext, useContext, useEffect, useRef, useState, type FormEvent, type ReactNode } from 'react'
import { Avatar, Brand, FormDialog, Icon, Loading, Message } from './ui'
import './auth.css'

export type Role = 'coordenacao' | 'dp'
type User = { id: number, name: string, role: Role }
export const roleLabels: Record<Role, string> = { coordenacao: 'Coordenação', dp: 'DP' }

const Session = createContext<{ user: User, logout: () => Promise<boolean> } | null>(null)

export function useSession() {
  return useContext(Session)
}

/** Only the coordination profile changes data. The API enforces the same rule. */
export function useCanEdit() {
  return useContext(Session)?.user.role === 'coordenacao'
}

// Any API call answered with 401 means the session ended: go back to the login screen.
const nativeFetch = window.fetch.bind(window)
window.fetch = async (input, init) => {
  const response = await nativeFetch(input, init)
  const url = typeof input === 'string' ? input : input instanceof URL ? input.pathname : input.url
  if (response.status === 401 && !url.includes('/api/auth/')) window.dispatchEvent(new Event('session-ended'))
  return response
}

function DayClock() {
  const [date, setDate] = useState(() => new Date())
  useEffect(() => {
    const interval = setInterval(() => setDate(new Date()), 15000)
    return () => clearInterval(interval)
  }, [])
  const timeZone = 'America/Sao_Paulo'
  const time = date.toLocaleTimeString('pt-BR', { timeZone, hour: '2-digit', minute: '2-digit', hourCycle: 'h23' })
  const [hour, minute] = time.split(':').map(Number)
  return <footer className="day-clock container">
    <div className="clock-caption">
      <span>{date.toLocaleDateString('pt-BR', { timeZone, dateStyle: 'full' })}</span>
      <span>São Paulo <time>{time}</time></span>
    </div>
    <div className="ruler" aria-hidden="true">
      {Array.from({ length: 25 }, (_, h) => <span key={h}>{String(h).padStart(2, '0')}</span>)}
      <i style={{ left: (hour + minute / 60) * 100 / 24 + '%' }} />
    </div>
  </footer>
}

function Login({ ended, onLogin, retry }: { ended: boolean, retry?: () => void, onLogin: (user: User) => void }) {
  const [visible, setVisible] = useState(false)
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
    <header className="topbar"><div className="container"><Brand /><span className="app-name">Gestão de escalas</span></div></header>
    <div className="login-content">
      <form onSubmit={submit}>
        <h1>Acesso ao sistema</h1>
        {retry && !error && <Message appearance="warning" role="alert">
          Não foi possível verificar sua sessão.
          <button type="button" disabled={sending} onClick={retry}><Icon name="refresh" />Tentar novamente</button>
        </Message>}
        {ended && !error && <Message appearance="information" role="status">Sua sessão terminou. Entre novamente.</Message>}
        <label>Usuário
          <input name="login" autoComplete="username" autoCapitalize="none" autoFocus required disabled={sending} />
        </label>
        <div className="login-password">
          <label htmlFor="password">Senha</label>
          <div className="input-icon">
            <input id="password" name="password" type={visible ? 'text' : 'password'} autoComplete="current-password" required disabled={sending} />
            <button type="button" className="subtle" aria-label={visible ? 'Ocultar senha' : 'Mostrar senha'} onClick={() => setVisible(v => !v)}>
              <Icon name={visible ? 'hide' : 'eye'} size={21} />
            </button>
          </div>
        </div>
        {error && <Message appearance="danger" role="alert">{error}</Message>}
        <button className="primary" disabled={sending}>{sending ? 'Entrando…' : 'Entrar'}</button>
      </form>
    </div>
    <DayClock />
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
      else setError(response.status === 422 ? await response.text() : 'Não foi possível alterar a senha. Tente novamente.')
    } catch { setError('Falha de conexão. Tente novamente.') }
    finally { setSaving(false) }
  }
  return <FormDialog title="Alterar senha" saving={saving} onClose={() => onClose(false)}>
    <form onSubmit={submit}>
      <label>Senha atual<input name="current" type="password" autoComplete="current-password" autoFocus required disabled={saving} /></label>
      <label>Nova senha<input name="new" type="password" autoComplete="new-password" required minLength={10} disabled={saving} />
        <small>Pelo menos 10 caracteres. As suas outras sessões serão encerradas.</small></label>
      <label>Confirmar nova senha<input name="repeat" type="password" autoComplete="new-password" required disabled={saving} /></label>
      {error && <Message appearance="danger" role="alert">{error}</Message>}
      <div className="actions dialog-footer">
        <button type="button" className="subtle" disabled={saving} onClick={() => onClose(false)}>Cancelar</button>
        <button className="primary" disabled={saving}>{saving ? 'Salvando…' : 'Alterar senha'}</button>
      </div>
    </form>
  </FormDialog>
}

/** Signed-in user, profile, password change and the exit button, for the top bar. */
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
        <span className="profile-name">{user.name}<small>{roleLabels[user.role]}</small></span>
        <Icon name="down" size={16} />
      </button>
      {open && <div className="profile-options card">
        <p>{user.name}<small>{user.role === 'dp' ? 'DP · Somente consulta' : roleLabels[user.role]}</small></p>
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
