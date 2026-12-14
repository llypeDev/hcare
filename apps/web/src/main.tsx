import { useEffect, useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { CatalogPage } from './CatalogPage'
import { CoveragePage } from './CoveragePage'
import { BillingPage } from './BillingPage'
import { StockPage } from './StockPage'
import { WeeklySchedule } from './WeeklySchedule'
import { UsersPage } from './UsersPage'
import { Today } from './Today'
import { TimePage } from './TimePage'
import { WhatsAppPage } from './WhatsAppPage'
import type { CatalogKind } from './catalog'
import { AuthGate, UserMenu, useCanEdit, useSession } from './auth'
import { Brand, Icon, type IconName } from './ui'
import './style.css'

type Page = 'shifts' | 'week' | 'coverage' | 'time' | 'users' | 'stock' | 'billing' | 'whatsapp' | CatalogKind
type Section = 'Operação' | 'Gestão' | 'Cadastros'
type Link = { page: Page, title: string, section: Section, icon: IconName }
const navigation: Link[] = [
  { page: 'shifts', title: 'Plantões de hoje', section: 'Operação', icon: 'today' },
  { page: 'week', title: 'Escala semanal', section: 'Operação', icon: 'week' },
  { page: 'coverage', title: 'Coberturas', section: 'Operação', icon: 'repeat' },
  { page: 'time', title: 'Ponto e pré-folha', section: 'Operação', icon: 'clock' },
  { page: 'billing', title: 'Faturamento', section: 'Gestão', icon: 'billing' },
  { page: 'stock', title: 'Estoque', section: 'Gestão', icon: 'stock' },
  { page: 'whatsapp', title: 'WhatsApp', section: 'Gestão', icon: 'chat' },
  { page: 'professionals', title: 'Profissionais', section: 'Cadastros', icon: 'people' },
  { page: 'locations', title: 'Locais de atendimento', section: 'Cadastros', icon: 'location' },
  { page: 'users', title: 'Usuários', section: 'Cadastros', icon: 'users' },
]

function Navigation({ page, links, navigate }: { page: Page, links: Link[], navigate: (page: Page) => void }) {
  return <nav aria-label="Navegação principal">
    {Array.from(new Set(links.map(item => item.section))).map(section =>
      <section key={section} aria-label={section}>
        <h2>{section}</h2>
        {links.filter(item => item.section === section).map(item =>
          <button key={item.page} className="nav-item" aria-current={page === item.page ? 'page' : undefined}
            onClick={() => navigate(item.page)}>
            <Icon name={item.icon} size={20} />{item.title}
          </button>)}
      </section>)}
  </nav>
}

function App() {
  const worker = useSession()?.user.role === 'profissional'
  const [page, setPage] = useState<Page>(worker ? 'time' : 'shifts')
  const [startAlerts, setStartAlerts] = useState(false)
  const canEdit = useCanEdit()
  const drawer = useRef<HTMLDialogElement>(null)
  const links = worker ? [] : navigation.filter(item => canEdit || !['users', 'stock', 'billing', 'whatsapp'].includes(item.page))
  const current = links.find(item => item.page === page)
  function navigate(next: Page) {
    drawer.current?.close()
    setStartAlerts(false)
    setPage(next)
  }
  useEffect(() => {
    const desktop = window.matchMedia('(min-width: 1001px)')
    function closeDrawer() { if (desktop.matches) drawer.current?.close() }
    desktop.addEventListener('change', closeDrawer)
    return () => desktop.removeEventListener('change', closeDrawer)
  }, [])
  useEffect(() => {
    document.title = (current?.title ?? 'Meu ponto') + ' · Homecare'
    window.scrollTo(0, 0)
    return () => { document.title = 'Homecare · Gestão de escalas' }
  }, [current])

  const menu = <Navigation page={page} links={links} navigate={navigate} />
  return <div className={worker ? 'app worker' : 'app'}>
    <header className="sidebar">
      <div className="sidebar-header">
        {!worker && <button className="open-menu subtle square" aria-label="Abrir menu"
          aria-haspopup="dialog" onClick={() => drawer.current?.showModal()}><Icon name="menu" size={23} /></button>}
        <Brand />
      </div>
      {!worker && menu}
      <UserMenu />
    </header>
    {!worker && <dialog ref={drawer} className="drawer" aria-label="Menu" onClick={e => {
      if (e.target === drawer.current && e.clientX > drawer.current.getBoundingClientRect().right) drawer.current.close()
    }}>
      <div className="sidebar-header">
        <Brand />
        <button className="subtle square" aria-label="Fechar menu" onClick={() => drawer.current?.close()}><Icon name="close" /></button>
      </div>
      {menu}
    </dialog>}
    <main key={page} className="workspace">
      {current && <div className="breadcrumb" aria-hidden="true">
        <Icon name="home" size={17} /><Icon name="right" size={14} />{current.section}
        <Icon name="right" size={14} /><strong>{current.title}</strong>
      </div>}
      {page === 'billing' ? <BillingPage /> : page === 'stock' ? <StockPage /> :
        page === 'time' ? <TimePage worker={worker} startAlerts={startAlerts} /> : page === 'shifts' ? <Today openCoverage={() => setPage('coverage')}
        openAlerts={() => { setStartAlerts(true); setPage('time') }} /> : page === 'week' ? <WeeklySchedule /> :
        page === 'coverage' ? <CoveragePage /> : page === 'users' ? <UsersPage /> : page === 'whatsapp' ? <WhatsAppPage /> : <CatalogPage key={page} kind={page} />}
    </main>
  </div>
}

createRoot(document.getElementById('root')!).render(<AuthGate><App /></AuthGate>)
