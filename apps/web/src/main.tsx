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
  const links = worker ? [] : navigation.filter(item => user && user.access[item.module] !== 'none')
  const [page, setPage] = useState<Page>(worker ? 'time' : links[0]?.page ?? 'shifts')
  const [timeTab, setTimeTab] = useState<TimeTab>('time')
  const current = links.find(item => item.page === page)
  const reaches = (target: Page) => links.some(item => item.page === target)
  function navigate(next: Page) {
    setTimeTab('time')
    setPage(next)
  }
  function openAlerts() {
    setTimeTab('alerts')
    setPage('time')
    window.scrollTo(0, 0)
  }
  useEffect(() => {
    document.title = (current?.title ?? 'Meu ponto') + ' · Homecare'
    window.scrollTo(0, 0)
    return () => { document.title = 'Homecare · Gestão de escalas' }
  }, [current])

  return <div className={worker ? 'app worker' : 'app'}>
    <Navigation current={current} links={links} navigate={navigate} openAlerts={openAlerts} />
    <main key={page} className="workspace">
      {!worker && !current ? <EmptyState icon="lock" title="Nenhuma área liberada">
          <p>Peça à coordenação para liberar o seu acesso.</p>
        </EmptyState> : page === 'payrun' ? <PayRunPage /> : page === 'billing' ? <BillingPage /> : page === 'stock' ? <StockPage /> :
        page === 'time' ? <TimePage worker={worker} tab={timeTab} setTab={setTimeTab} /> : page === 'shifts' ? <Today
        openCoverage={reaches('coverage') ? () => setPage('coverage') : undefined}
        openAlerts={reaches('time') ? openAlerts : undefined} /> : page === 'week' ? <WeeklySchedule /> :
        page === 'coverage' ? <CoveragePage /> : page === 'users' ? <UsersPage /> : page === 'access' ? <AccessPage /> :
        page === 'integrations' ? <IntegrationsPage open={navigate} reaches={reaches} /> : page === 'whatsapp' ? <WhatsAppPage /> : <CatalogPage key={page} kind={page} />}
    </main>
  </div>
}

createRoot(document.getElementById('root')!).render(<AuthGate><App /></AuthGate>)
