import { useEffect, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { CatalogPage } from './CatalogPage'
import { CoveragePage } from './CoveragePage'
import { BillingPage } from './BillingPage'
import { StockPage } from './StockPage'
import { WeeklySchedule } from './WeeklySchedule'
import { UsersPage } from './UsersPage'
import { Today } from './Today'
import { TimePage } from './TimePage'
import type { CatalogKind } from './catalog'
import { AuthGate, UserMenu, useCanEdit, useSession } from './auth'
import { Brand, FormDialog, Icon, type IconName } from './ui'
import './style.css'
import './operations.css'

type Page = 'shifts' | 'week' | 'coverage' | 'time' | 'users' | 'stock' | 'billing' | CatalogKind
const navigation: { page: Page, title: string, label: string, compact?: string, icon: IconName }[] = [
  { page: 'shifts', title: 'Plantões de hoje', label: 'Hoje', icon: 'today' },
  { page: 'week', title: 'Escala semanal', label: 'Escala', icon: 'week' },
  { page: 'coverage', title: 'Coberturas', label: 'Coberturas', icon: 'repeat' },
  { page: 'time', title: 'Ponto e pré-folha', label: 'Ponto', icon: 'clock' },
  { page: 'billing', title: 'Faturamento', label: 'Faturamento', icon: 'billing' },
  { page: 'stock', title: 'Estoque', label: 'Estoque', icon: 'stock' },
  { page: 'professionals', title: 'Profissionais', label: 'Profissionais', compact: 'Equipe', icon: 'people' },
  { page: 'locations', title: 'Locais de atendimento', label: 'Locais', icon: 'location' },
  { page: 'users', title: 'Usuários', label: 'Usuários', icon: 'users' },
]

function App() {
  const worker = useSession()?.user.role === 'profissional'
  const [page, setPage] = useState<Page>(worker ? 'time' : 'shifts')
  const [startAlerts, setStartAlerts] = useState(false)
  const canEdit = useCanEdit()
  const [more, setMore] = useState(false)
  const links = navigation.filter(item => canEdit || !['users', 'stock', 'billing'].includes(item.page))
  const extras = links.slice(4)
  function navigate(next: Page) {
    setMore(false)
    setStartAlerts(false)
    setPage(next)
  }
  useEffect(() => {
    document.title = (worker ? 'Meu ponto' : navigation.find(item => item.page === page)?.title) + ' · Homecare'
    window.scrollTo(0, 0)
    return () => { document.title = 'Homecare · Gestão de escalas' }
  }, [page, worker])

  return <>
    <header className="topbar">
      <div className="container">
        <Brand />
        {!worker && <nav aria-label="Navegação principal" className={canEdit ? 'nav-coordination' : undefined}>
          {links.map(item =>
            <button key={item.page} className="nav-item" aria-label={item.title} title={item.title}
              aria-current={page === item.page ? 'page' : undefined} onClick={() => navigate(item.page)}>
              <Icon name={item.icon} size={20} />
              <span className={item.compact ? 'full-nav' : undefined}>{item.label}{item.page === 'week' && <span className="long-label"> semanal</span>}</span>
              {item.compact && <span className="compact-nav">{item.compact}</span>}
            </button>)}
          {canEdit && <button className="nav-item nav-more" aria-haspopup="dialog"
            aria-current={extras.some(e => e.page === page) ? 'true' : undefined} onClick={() => setMore(true)}>
            <Icon name="menu" size={20} />Mais
          </button>}
        </nav>}
        <UserMenu />
      </div>
    </header>
    {more && <FormDialog title="Mais opções" saving={false} onClose={() => setMore(false)}>
      <div className="more-links">{extras.map(item =>
        <button key={item.page} className="nav-item" aria-current={page === item.page ? 'page' : undefined}
          onClick={() => navigate(item.page)}><Icon name={item.icon} />{item.label}</button>)}</div>
    </FormDialog>}
    <main key={page} className="container workspace">
      {page === 'billing' ? <BillingPage /> : page === 'stock' ? <StockPage /> :
        page === 'time' ? <TimePage worker={worker} startAlerts={startAlerts} /> : page === 'shifts' ? <Today openCoverage={() => setPage('coverage')}
        openAlerts={() => { setStartAlerts(true); setPage('time') }} /> : page === 'week' ? <WeeklySchedule /> :
        page === 'coverage' ? <CoveragePage /> : page === 'users' ? <UsersPage /> : <CatalogPage kind={page} />}
    </main>
  </>
}

createRoot(document.getElementById('root')!).render(<AuthGate><App /></AuthGate>)
