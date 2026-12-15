import { useEffect, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { IntegrationsPage } from './IntegrationsPage'
import { CatalogPage } from './CatalogPage'
import { PayRunPage } from './PayRunPage'
import { CoveragePage } from './CoveragePage'
import { BillingPage } from './BillingPage'
import { StockPage } from './StockPage'
import { WeeklySchedule } from './WeeklySchedule'
import { UsersPage } from './UsersPage'
import { AccessPage } from './AccessPage'
import { Home, type HomeOptions } from './Home'
import { Today } from './Today'
import { TimePage, type TimeTab } from './TimePage'
import { WhatsAppPage } from './WhatsAppPage'
import { AuthGate, useSession } from './auth'
import { Navigation, navigation, type Page } from './Navigation'
import { EmptyState } from './ui'
import './style.css'

function App() {
  const user = useSession()?.user
  const worker = user?.role === 'profissional'
  // The menu only lists the areas this user reaches. The API enforces the same rule.
  const links = worker ? [] : navigation.filter(item => item.module === 'home' || (user && ['read', 'write'].includes(user.access[item.module])))
  const [page, setPage] = useState<Page>(worker ? 'time' : 'home')
  const [options, setOptions] = useState<HomeOptions>({})
  const [creation, setCreation] = useState(0)
  const [timeTab, setTimeTab] = useState<TimeTab>('time')
  const current = links.find(item => item.page === page)
  const reaches = (target: Page) => links.some(item => item.page === target)
  function navigate(next: Page, options: HomeOptions = {}) {
    if (!reaches(next)) return
    if (options.create) setCreation(n => n + 1)
    setOptions(options)
    setTimeTab(next === 'time' && options.pendingOnly ? 'alerts' : 'time')
    setPage(next)
    window.scrollTo(0, 0)
  }
  function openAlerts() {
    navigate('time', { pendingOnly: true })
  }
  useEffect(() => {
    document.title = (current?.title ?? 'Meu ponto') + ' · Homecare'
    window.scrollTo(0, 0)
    return () => { document.title = 'Homecare · Gestão de escalas' }
  }, [current])

  function content() {
    const { create, pendingOnly } = options
    if (!worker && (!current || links.length === 1)) return <EmptyState icon="lock" title="Nenhuma área liberada">
      <p>Peça à coordenação para liberar o seu acesso.</p>
    </EmptyState>
    switch (page) {
      case 'home': return <Home links={links} navigate={navigate} />
      case 'payrun': return <PayRunPage />
      case 'billing': return <BillingPage create={create} pendingOnly={pendingOnly} />
      case 'stock': return <StockPage create={create} pendingOnly={pendingOnly} />
      case 'time': return <TimePage worker={worker} tab={timeTab} setTab={setTimeTab} pendingOnly={pendingOnly} />
      case 'shifts': return <Today create={create} initialFilter={options.filter} initialSearch={options.search}
        openCoverage={reaches('coverage') ? () => navigate('coverage') : undefined}
        openAlerts={reaches('time') ? openAlerts : undefined} />
      case 'week': return <WeeklySchedule />
      case 'coverage': return <CoveragePage />
      case 'users': return <UsersPage create={create} />
      case 'access': return <AccessPage />
      case 'integrations': return <IntegrationsPage open={navigate} reaches={reaches} />
      case 'whatsapp': return <WhatsAppPage />
      default: return <CatalogPage kind={page} create={create} />
    }
  }

  return <div className={worker ? 'app worker' : 'app'}>
    <Navigation current={current} links={links} navigate={navigate} openAlerts={openAlerts}
      create={next => navigate(next, { create: true })} />
    <main key={page + creation} className="workspace">{content()}</main>
  </div>
}

createRoot(document.getElementById('root')!).render(<AuthGate><App /></AuthGate>)
