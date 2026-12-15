import { useEffect, useRef, useState } from 'react'
import { UserMenu, roleLabels, useSession, type Module } from './auth'
import type { CatalogKind } from './catalog'
import { Brand, FormDialog, Icon, SearchField, matches, type IconName } from './ui'

export type Page = 'home' | 'integrations' | 'payrun' | 'shifts' | 'week' | 'coverage' | 'time' | 'users' | 'access' | 'stock' | 'billing' | 'whatsapp' | CatalogKind
type Section = 'Início' | 'Configurações' | 'Operação' | 'Gestão' | 'Cadastros'
export type Link = { page: Page, module: Module | 'home', title: string, short?: string, section: Section, icon: IconName }
export const navigation: Link[] = [
  { page: 'home', module: 'home', title: 'Início', section: 'Início', icon: 'home' },
  { page: 'shifts', module: 'escala', title: 'Plantões de hoje', short: 'Hoje', section: 'Operação', icon: 'today' },
  { page: 'week', module: 'escala', title: 'Escala semanal', short: 'Semana', section: 'Operação', icon: 'week' },
  { page: 'coverage', module: 'coberturas', title: 'Coberturas', section: 'Operação', icon: 'repeat' },
  { page: 'time', module: 'ponto', title: 'Ponto e pré-folha', short: 'Ponto', section: 'Operação', icon: 'clock' },
  { page: 'payrun', module: 'folha', title: 'Folha', section: 'Gestão', icon: 'payrun' },
  { page: 'billing', module: 'faturamento', title: 'Faturamento', section: 'Gestão', icon: 'billing' },
  { page: 'stock', module: 'estoque', title: 'Estoque', section: 'Gestão', icon: 'stock' },
  { page: 'whatsapp', module: 'whatsapp', title: 'WhatsApp', section: 'Gestão', icon: 'chat' },
  { page: 'professionals', module: 'profissionais', title: 'Profissionais', short: 'Equipe', section: 'Cadastros', icon: 'people' },
  { page: 'locations', module: 'locais', title: 'Locais de atendimento', short: 'Locais', section: 'Cadastros', icon: 'location' },
  { page: 'users', module: 'usuarios', title: 'Usuários', section: 'Cadastros', icon: 'users' },
  { page: 'access', module: 'usuarios', title: 'Acessos', section: 'Cadastros', icon: 'shield' },
  { page: 'integrations', module: 'integracoes', title: 'Integrações', section: 'Configurações', icon: 'settings' },
]

const sectionIcons: Record<Section, IconName> = {
  Início: 'home', Operação: 'calendar', Gestão: 'layout', Cadastros: 'people', Configurações: 'settings',
}

const creationLabels: Partial<Record<Page, string>> = {
  shifts: 'Novo plantão', professionals: 'Novo profissional', locations: 'Novo local',
  users: 'Novo usuário', billing: 'Nova cobrança', stock: 'Novo material',
}

type NavigationProps = {
  current?: Link
  links: Link[]
  navigate: (page: Page) => void
  openAlerts: () => void
  create: (page: Page) => void
}

function ModuleSearch({ links, navigate }: Pick<NavigationProps, 'links' | 'navigate'>) {
  const [open, setOpen] = useState(false)
  const [query, setQuery] = useState('')
  function show() {
    setQuery('')
    setOpen(true)
  }
  useEffect(() => {
    function shortcut(event: KeyboardEvent) {
      if (!(event.metaKey || event.ctrlKey) || event.key.toLowerCase() !== 'k' || document.querySelector('dialog[open]')) return
      event.preventDefault()
      show()
    }
    window.addEventListener('keydown', shortcut)
    return () => window.removeEventListener('keydown', shortcut)
  }, [])
  const results = links.filter(link => matches(query, link.title, link.section, link.short))
  function choose(page: Page) {
    setOpen(false)
    navigate(page)
  }
  return <>
    <button className="header-action" aria-label="Buscar módulo" title="Buscar módulo (Ctrl + K)"
      aria-haspopup="dialog" onClick={show}><Icon name="search" size={18} /></button>
    {open && <FormDialog title="Buscar módulo" saving={false} onClose={() => setOpen(false)}>
      <form className="module-search" onSubmit={e => {
        e.preventDefault()
        if (results.length) choose(results[0].page)
      }}>
        <SearchField placeholder="Nome do módulo ou seção" value={query} onChange={setQuery} />
        <div className="module-results">
          {results.map(link => <button type="button" key={link.page} onClick={() => choose(link.page)}>
            <Icon name={link.icon} size={17} />{link.title}<small>{link.section}</small>
          </button>)}
          {!results.length && <p role="status">Nenhum módulo encontrado.</p>}
        </div>
      </form>
    </FormDialog>}
  </>
}

function QuickCreate({ links, create }: Pick<NavigationProps, 'links' | 'create'>) {
  const user = useSession()?.user
  const [open, setOpen] = useState(false)
  const actions = links.filter(link => creationLabels[link.page] && link.module !== 'home' && user?.access[link.module] === 'write')
  if (!actions.length) return null
  return <>
    <button className="header-action quick-create" aria-label="Criar" title="Criar" aria-haspopup="dialog"
      onClick={() => setOpen(true)}><Icon name="plus" size={18} /></button>
    {open && <FormDialog title="Criar" saving={false} onClose={() => setOpen(false)}>
      <div className="module-results">
        {actions.map(link => <button key={link.page} onClick={() => { setOpen(false); create(link.page) }}>
          <Icon name={link.icon} size={17} />{creationLabels[link.page]}<Icon name="right" size={16} />
        </button>)}
      </div>
    </FormDialog>}
  </>
}

export function Navigation({ current, links, navigate, openAlerts, create }: NavigationProps) {
  const user = useSession()?.user
  const [scrolled, setScrolled] = useState(false)
  const header = useRef<HTMLElement>(null)
  // A section always opens its first permitted module.
  const groups = new Map<Section, Page>()
  for (const link of links) {
    if (link.section !== 'Configurações' && !groups.has(link.section)) groups.set(link.section, link.page)
  }
  const children = links.filter(link => link.section === current?.section)
  const settings = links.find(link => link.page === 'integrations')

  useEffect(() => {
    const onScroll = () => setScrolled(window.scrollY > 4)
    onScroll()
    window.addEventListener('scroll', onScroll, { passive: true })
    return () => window.removeEventListener('scroll', onScroll)
  }, [])
  useEffect(() => {
    // Keep the active module visible in the horizontally scrolling mobile navigation.
    header.current?.querySelectorAll('nav [aria-current]').forEach(item =>
      item.scrollIntoView({ inline: 'nearest', block: 'nearest' }))
  }, [current])

  return <header className="app-header" ref={header} data-scrolled={scrolled}>
    <div className="header-row">
      <Brand subtitle={user && roleLabels[user.role]} />
      {groups.size > 0 && <nav className="primary-nav" aria-label="Navegação principal">
        {Array.from(groups, ([section, page]) =>
          <button key={section} aria-current={current?.section === section ? 'true' : undefined}
            onClick={() => navigate(page)}>
            <Icon name={sectionIcons[section]} size={18} />{section}
          </button>)}
      </nav>}
      <div className="header-actions">
        <QuickCreate links={links} create={create} />
        {links.length > 2 && <ModuleSearch links={links} navigate={navigate} />}
        {settings && <button className="header-action" aria-label={settings.title} title="Configurações · Integrações"
          aria-current={current === settings ? 'page' : undefined} onClick={() => navigate(settings.page)}>
          <Icon name="settings" size={18} />
        </button>}
        {links.some(link => link.page === 'time') && <button className="header-action" aria-label="Alertas de ponto"
          title="Alertas de ponto" onClick={openAlerts}><Icon name="bell" size={18} /></button>}
        <UserMenu />
      </div>
    </div>
    {current && children.length > 1 && <div className="section-row">
      <strong><Icon name={sectionIcons[current.section]} size={16} />{current.section}</strong>
      <nav className="section-nav" aria-label={current.section}>
        {children.map(link => <button key={link.page} aria-current={current === link ? 'page' : undefined}
          aria-label={link.title} onClick={() => navigate(link.page)}>
          <Icon name={link.icon} size={16} />
          {link.short ? <><span className="nav-full">{link.title}</span><span className="nav-short">{link.short}</span></> : link.title}
        </button>)}
      </nav>
    </div>}
  </header>
}
