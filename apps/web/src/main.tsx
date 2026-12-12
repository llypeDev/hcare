import { useEffect, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { CatalogPage } from './CatalogPage'
import { WeeklySchedule } from './WeeklySchedule'
import { UsersPage } from './UsersPage'
import { Today } from './Today'
import type { CatalogKind } from './catalog'
import { AuthGate, UserMenu, useCanEdit } from './auth'
import { Brand, Icon, type IconName } from './ui'
import './style.css'

type Page = 'shifts' | 'week' | 'users' | CatalogKind
const navigation: { page: Page, title: string, label: string, icon: IconName }[] = [
  { page: 'shifts', title: 'Plantões de hoje', label: 'Hoje', icon: 'today' },
  { page: 'week', title: 'Escala semanal', label: 'Escala', icon: 'week' },
  { page: 'professionals', title: 'Profissionais', label: 'Profissionais', icon: 'people' },
  { page: 'locations', title: 'Locais de atendimento', label: 'Locais', icon: 'location' },
  { page: 'users', title: 'Usuários', label: 'Usuários', icon: 'users' },
]

function App() {
  const [page, setPage] = useState<Page>('shifts')
  const canEdit = useCanEdit()
  useEffect(() => {
    document.title = navigation.find(item => item.page === page)?.title + ' · Homecare'
    window.scrollTo(0, 0)
    return () => { document.title = 'Homecare · Gestão de escalas' }
  }, [page])

  return <>
    <header className="topbar">
      <div className="container">
        <Brand />
        <nav aria-label="Navegação principal">
          {navigation.filter(item => canEdit || item.page !== 'users').map(item =>
            <button key={item.page} className="nav-item" aria-label={item.title} title={item.title}
              aria-current={page === item.page ? 'page' : undefined} onClick={() => setPage(item.page)}>
              <Icon name={item.icon} size={20} />
              <span>{item.label}{item.page === 'week' && <span className="long-label"> semanal</span>}</span>
            </button>)}
        </nav>
        <UserMenu />
      </div>
    </header>
    <main key={page} className="container workspace">
      {page === 'shifts' ? <Today /> : page === 'week' ? <WeeklySchedule /> :
        page === 'users' ? <UsersPage /> : <CatalogPage kind={page} />}
    </main>
  </>
}

createRoot(document.getElementById('root')!).render(<AuthGate><App /></AuthGate>)
