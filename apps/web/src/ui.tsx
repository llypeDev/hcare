import { useEffect, useRef, useState, type ReactNode } from 'react'
import {
  AlertCircle, AlertTriangle, ArrowRight, Calendar, CalendarCheck01, CalendarDate, CheckCircle,
  ChevronDown, ChevronLeft, ChevronRight, Clock, Copy01, Cube01, DotsVertical, Download01, Edit03, Home03,
  Hourglass01, InfoCircle, Key01, List, Lock01, LogOut01, MarkerPin01, Menu01, MessageChatCircle,
  Package, Plus, RefreshCw01, Repeat01, SearchLg, ShieldTick, Trash01, User01, UserCircle, Users01,
  Sun, Moon01, Monitor01, BarChart01, Bell01, Wallet01, X, LayoutLeft, FileCheck02, Settings01,
} from '@untitledui/icons'
import { Button } from '@/components/base/buttons/button'
import { BadgeWithDot } from '@/components/base/badges/badges'
import { Input } from '@/components/base/input/input'

const icons = {
  light: Sun, dark: Moon01, system: Monitor01, chart: BarChart01, bell: Bell01, user: User01, users: UserCircle, lock: Lock01, logout: LogOut01, key: Key01,
  arrow: ArrowRight, down: ChevronDown, close: X, search: SearchLg, menu: Menu01, shield: ShieldTick, list: List,
  calendar: Calendar, today: CalendarCheck01, week: CalendarDate, people: Users01, location: MarkerPin01,
  plus: Plus, refresh: RefreshCw01, left: ChevronLeft, right: ChevronRight, success: CheckCircle,
  warning: AlertTriangle, danger: AlertCircle, info: InfoCircle, edit: Edit03, copy: Copy01, repeat: Repeat01,
  trash: Trash01, chat: MessageChatCircle, clock: Clock, soon: Hourglass01, inbox: Package, billing: Wallet01,
  stock: Cube01, home: Home03, dots: DotsVertical, layout: LayoutLeft, payrun: FileCheck02, settings: Settings01,
}

export type IconName = keyof typeof icons

export function Icon({ name, size = 19 }: { name: IconName, size?: number }) {
  const Glyph = icons[name]
  return <Glyph className="icon" width={size} height={size} strokeWidth={1.7} aria-hidden="true" />
}

export type Appearance = 'neutral' | 'success' | 'information' | 'warning' | 'danger' | 'discovery'

const badgeColors = {
  neutral: 'gray', success: 'success', information: 'blue', warning: 'warning', danger: 'error', discovery: 'brand',
} as const

export function Lozenge({ appearance = 'neutral', title, children }: { appearance?: Appearance, title?: string, children: ReactNode }) {
  return <span className="lozenge" title={title}>
    <BadgeWithDot className="max-w-full whitespace-normal" color={badgeColors[appearance]} size="sm">{children}</BadgeWithDot>
  </span>
}

const avatarTones = ['blue', 'teal', 'purple', 'orange', 'magenta', 'green']

/** Without a seed, the colour comes from the name, so the same person keeps the same colour on every screen. */
export function Avatar({ name, photo, seed = Array.from(name).reduce((sum, letter) => sum + letter.charCodeAt(0), 0) }: { name: string, photo?: string, seed?: number }) {
  const [broken, setBroken] = useState<string>()
  if (photo && photo !== broken) return <img className="avatar" src={photo} alt="" loading="lazy" onError={() => setBroken(photo)} />
  const words = name.trim().split(/\s+/)
  const initials = ((words[0]?.[0] ?? '') + (words.length > 1 ? words[words.length - 1][0] : '')).toUpperCase()
  return <span className={'avatar avatar-' + avatarTones[Math.abs(seed) % avatarTones.length]} aria-hidden="true">{initials || '?'}</span>
}

const messageIcons: Record<Exclude<Appearance, 'neutral' | 'discovery'>, IconName> = {
  success: 'success', information: 'info', warning: 'warning', danger: 'danger',
}

/** Section message: feedback that stays next to the content it refers to. */
export function Message({ appearance, role, title, children }: {
  appearance: keyof typeof messageIcons, role: 'status' | 'alert', title?: string, children?: ReactNode
}) {
  return <div className={'message message-' + appearance} role={role}>
    <Icon name={messageIcons[appearance]} />
    <div className="message-body">{title && <strong>{title}</strong>}{children}</div>
  </div>
}

export function EmptyState({ icon, title, children, role }: { icon: IconName, title: string, children?: ReactNode, role?: 'status' | 'alert' }) {
  return <div className="empty-state" role={role}>
    <span className="empty-icon"><Icon name={icon} size={24} /></span>
    <strong>{title}</strong>
    {children}
  </div>
}

export function Loading({ children }: { children: ReactNode }) {
  return <div className="empty-state" role="status"><span className="spinner" aria-hidden="true" />{children}</div>
}

export function Brand({ subtitle }: { subtitle?: string }) {
  return <div className="brand"><img width="36" height="36" src="/homecare.svg?v=2" alt="" />
    <span>Homecare{subtitle && <small>{subtitle}</small>}</span>
  </div>
}

export function matches(query: string, ...values: (string | number | undefined)[]) {
  const normalize = (text: string) => text.toLowerCase().normalize('NFD').replace(/[\u0300-\u036f]/g, '')
  const source = normalize(values.join(' '))
  return normalize(query).trim().split(/\s+/).every(word => source.includes(word))
}

export function CreateButton({ children, onPress, disabled }: {
  children: ReactNode, onPress: () => void, disabled?: boolean
}) {
  return <Button size="md" iconLeading={Plus} isDisabled={disabled} onPress={onPress}>{children}</Button>
}

export function ExportButton({ onPress, disabled }: { onPress: () => void, disabled: boolean }) {
  return <Button size="md" className="export-csv" color="secondary" iconLeading={Download01}
    isDisabled={disabled} onPress={onPress}>Exportar CSV</Button>
}

export function SearchField({ placeholder, value, onChange }: {
  placeholder: string, value: string, onChange: (value: string) => void
}) {
  const input = useRef<HTMLInputElement>(null)
  return <div className="search">
    <Input size="md" wrapperClassName="search-field" type="search" ref={input} icon={SearchLg} aria-label={placeholder} placeholder={placeholder}
      inputClassName={value ? "pr-10" : undefined} value={value} onChange={onChange}
      onKeyDown={event => {
        if (event.key === 'Escape' && value) { event.preventDefault(); onChange('') }
      }} />
    {value && <button type="button" className="subtle" aria-label="Limpar busca" onClick={() => { onChange(''); input.current?.focus() }}><Icon name="close" /></button>}
  </div>
}

export function NoResults({ clear }: { clear: () => void }) {
  return <EmptyState icon="search" title="Nenhum resultado encontrado">
    <button onClick={clear}>Limpar filtros</button>
  </EmptyState>
}

export function FormDialog({ title, saving, onClose, children }: {
  title: string, saving: boolean, onClose: () => void, children: ReactNode
}) {
  const dialog = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    const element = dialog.current!
    element.showModal()
    element.querySelector<HTMLElement>('input:not(:disabled, [hidden], [type=hidden])')?.focus()
    return () => element.close()
  }, [])
  return <dialog ref={dialog} className="form-dialog" aria-labelledby="form-title"
    onCancel={e => { e.preventDefault(); if (!saving) onClose() }}>
    <div className="dialog-title"><h2 id="form-title">{title}</h2>
      <button type="button" className="subtle square" aria-label="Fechar" disabled={saving} onClick={onClose}><Icon name="close" size={23} /></button>
    </div>
    {children}
    <div className="dialog-popovers" />
  </dialog>
}

/** Previous and next over a list already in memory. Renders nothing for a single page. */
export function Pagination({ page, size, total, onChange }: { page: number, size: number, total: number, onChange: (page: number) => void }) {
  const pages = Math.ceil(total / size)
  if (pages <= 1) return null
  return <nav className="pagination" aria-label="Paginação">
    <small aria-live="polite">{page * size + 1}–{Math.min(total, (page + 1) * size)} de {total}</small>
    <button disabled={page === 0} onClick={() => onChange(page - 1)}><Icon name="left" size={17} />Anterior</button>
    <span>Página {page + 1} de {pages}</span>
    <button disabled={page >= pages - 1} onClick={() => onChange(page + 1)}>Próxima<Icon name="right" size={17} /></button>
  </nav>
}
