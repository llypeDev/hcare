import { useState } from 'react'
import { CalendarDate, parseDate, parseTime, today } from '@internationalized/date'
import {
  Button, Calendar, CalendarCell, CalendarGrid, DateInput, DatePicker, DateSegment,
  Dialog, DialogTrigger, Group, Heading, I18nProvider, Popover, TimeField,
} from 'react-aria-components'
import { Icon } from './ui'

type Props = {
  label: string, name?: string, value?: string, defaultValue?: string, onChange?: (date: string) => void,
  min?: string, max?: string, required?: boolean, autoFocus?: boolean, disabled?: boolean,
}

function Segments() {
  return <DateInput className="segments">{segment => <DateSegment segment={segment} />}</DateInput>
}

export function DateControl({ label, name, value, defaultValue, onChange, required, min, max, autoFocus, disabled }: Props) {
  const [host, setHost] = useState<HTMLDivElement | null>(null)
  const [local, setLocal] = useState(defaultValue ?? '')
  const [open, setOpen] = useState(false)
  const date = value ?? local
  const current = today('America/Sao_Paulo')
  function select(next: CalendarDate | null) {
    const text = next?.toString() ?? ''
    setLocal(text)
    onChange?.(text)
  }
  return <I18nProvider locale="pt-BR">
    <DatePicker ref={setHost} aria-label={label} className="date-control" name={name}
      value={date ? parseDate(date) : null} onChange={select} isOpen={open} onOpenChange={setOpen}
      minValue={min ? parseDate(min) : undefined} maxValue={max ? parseDate(max) : undefined}
      isRequired={required} isDisabled={disabled} autoFocus={autoFocus} shouldForceLeadingZeros>
      <Group className="date-group">
        <Segments />
        <Button className="date-trigger" aria-label={'Abrir calendário de ' + label.toLowerCase()}><Icon name="calendar" size={18} /></Button>
      </Group>
      <Popover className="date-popup" placement="bottom start" offset={6}
        UNSTABLE_portalContainer={host?.closest('dialog')?.querySelector<HTMLElement>('.dialog-popovers') ?? undefined}>
        <Dialog aria-label={label}>
          <Calendar aria-label={label} className="month-calendar">
            <header>
              <Button slot="previous" aria-label="Mês anterior"><Icon name="left" /></Button>
              <Heading />
              <Button slot="next" aria-label="Próximo mês"><Icon name="right" /></Button>
            </header>
            <CalendarGrid weekdayStyle="short">{day => <CalendarCell date={day} />}</CalendarGrid>
          </Calendar>
          <footer>
            <Button onPress={() => setOpen(false)}>Fechar</Button>
            <Button isDisabled={!!((min && current.toString() < min) || (max && current.toString() > max))}
              onPress={() => { select(current); setOpen(false) }}>Hoje</Button>
          </footer>
        </Dialog>
      </Popover>
    </DatePicker>
  </I18nProvider>
}

export function TimeControl({ label, name, value = '', onChange, disabled, seconds }: Props & { seconds?: boolean }) {
  return <I18nProvider locale="pt-BR">
    <TimeField aria-label={label} className="date-group" name={name} hourCycle={24} isRequired
      granularity={seconds ? 'second' : 'minute'} isDisabled={disabled}
      value={value ? parseTime(value) : null} onChange={time => onChange?.(time?.toString().slice(0, seconds ? 8 : 5) ?? '')}>
      <Segments /><Icon name="clock" size={17} />
    </TimeField>
  </I18nProvider>
}

export function DateTimeControl({ label, name, disabled }: Props) {
  const [day, setDay] = useState('')
  const [time, setTime] = useState('')
  return <div className="date-time-control">
    <span>{label}</span>
    <DateControl label={'Data de ' + label} value={day} onChange={setDay} disabled={disabled} required />
    <TimeControl label={'Hora de ' + label} seconds value={time} onChange={setTime} disabled={disabled} />
    <input type="hidden" name={name} value={day && time ? day + 'T' + time : ''} />
  </div>
}

const months = Array.from({ length: 12 }, (_, i) => new Date(2026, i, 1).toLocaleDateString('pt-BR', { month: 'long' }))
export function MonthControl({ label, value, onChange }: { label: string, value: string, onChange: (value: string) => void }) {
  const [y, month] = value.split('-').map(Number)
  const [year, setYear] = useState(y)
  return <DialogTrigger onOpenChange={() => setYear(y)}>
    <Button className="month-trigger" aria-label={label + ', ' + months[month - 1] + ' de ' + y}>
      <Icon name="calendar" size={18} /><span>{months[month - 1]} de {y}</span><Icon name="down" size={16} />
    </Button>
    <Popover className="date-popup" placement="bottom start" offset={6}>
      <Dialog aria-label={label}>{({ close }) => <>
        <header>
          <Button aria-label="Ano anterior" isDisabled={year <= 1} onPress={() => setYear(year - 1)}><Icon name="left" /></Button>
          <strong>{year}</strong>
          <Button aria-label="Próximo ano" isDisabled={year >= 9999} onPress={() => setYear(year + 1)}><Icon name="right" /></Button>
        </header>
        <div className="month-grid">{months.map((m, i) =>
          <Button key={m} aria-pressed={year === y && month === i + 1} onPress={() => {
            onChange(String(year).padStart(4, '0') + '-' + String(i + 1).padStart(2, '0')); close()
          }}>{m}</Button>)}</div>
      </>}</Dialog>
    </Popover>
  </DialogTrigger>
}
