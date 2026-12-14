import { DateControl } from './DateControl'
import { useState, type FormEvent } from 'react'
import type { EditableShift } from './ShiftForm'
import { Icon, Message } from './ui'

type Props = {
  weekly: boolean
  shift: EditableShift
  summary: string
  saving: boolean
  setSaving: (value: boolean) => void
  onBack: () => void
  onSaved: (message: string) => void
}

const weekMs = 7 * 24 * 60 * 60 * 1000
// Two years of weekly repetitions. The API applies the same limit.
const maxCopies = 104

export function DuplicateShift({ weekly, shift, summary, saving, setSaving, onBack, onSaved }: Props) {
  const [until, setUntil] = useState('')
  const originalDay = shift.starts_at.slice(0, 10)
  const originalMs = Date.parse(originalDay + 'T00:00:00Z')
  const occurrence = (week: number) => new Date(originalMs + week * weekMs).toISOString().slice(0, 10)
  const count = until ? Math.max(0, Math.floor((Date.parse(until + 'T00:00:00Z') - originalMs) / weekMs)) : 0
  const [dates, setDates] = useState([{ key: 0, value: '' }])
  const [warnings, setWarnings] = useState<{key: string, message: string}[]>([])
  const [error, setError] = useState('')
  function updateDates(next: typeof dates) {
    setDates(next)
    setWarnings([])
    setError('')
  }
  async function submit(event: FormEvent) {
    event.preventDefault()
    if (saving) return
    if (weekly && !count) { setError('Escolha uma data que inclua pelo menos uma repetição.'); return }
    if (weekly && count > maxCopies) { setError('Crie no máximo ' + maxCopies + ' plantões por vez.'); return }
    const values = weekly ? Array.from({ length: count }, (_, i) => occurrence(i + 1)) : dates.map(d => d.value)
    if (values.length > maxCopies) { setError('Crie no máximo ' + maxCopies + ' plantões por vez.'); return }
    if (values.includes(shift.starts_at.slice(0, 10)) || new Set(values).size !== values.length) {
      setError('Escolha datas diferentes entre si e da data de início do original.')
      return
    }
    setSaving(true)
    setError('')
    try {
      const response = await fetch('/api/shifts/' + shift.id + '/copies', {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ dates: values, weekly, version: shift.version, acknowledged: warnings.map(w => w.key) }),
      })
      if (response.status === 409) { setWarnings(await response.json()); return }
      if (!response.ok) {
        setError([412, 422].includes(response.status) ? await response.text() : 'Não foi possível duplicar o plantão.')
        return
      }
      if (weekly) onSaved(count === 1 ? 'Uma repetição criada na escala.' : count + ' repetições criadas na escala.')
      else onSaved(values.length === 1 ? 'Uma cópia criada na escala.' : values.length + ' cópias criadas na escala.')
    } catch { setError('Falha de conexão. Confira a escala antes de tentar novamente.') }
    finally { setSaving(false) }
  }
  return <form onSubmit={submit}>
    <h2 id="copy-title">{weekly ? 'Repetir semanalmente' : 'Duplicar plantão'}</h2>
    <div className="summary-box"><span>{summary}</span></div>
    <fieldset disabled={saving}>
      {weekly ? <>
        <label>Repetir até<DateControl label="Repetir até" autoFocus required min={occurrence(1)} max={occurrence(maxCopies)} value={until}
          onChange={v => { setUntil(v); setWarnings([]); setError('') }} /></label>
        <small>Primeira repetição em {occurrence(1).split('-').reverse().join('/')}.</small>
        {count > 0 && count <= maxCopies && <Message appearance="information" role="status">{count === 1 ? '1 novo plantão' : count + ' novos plantões'} · Último início em {occurrence(count).split('-').reverse().join('/')}.</Message>}
      </> : <>{dates.map((d, i) => <div className="copy-date" key={d.key}>
        <label>Data de início da cópia {i + 1}<DateControl label="Data de início da cópia" autoFocus={i === 0} required value={d.value}
          onChange={v => updateDates(dates.map(row => row.key === d.key ? { ...row, value: v } : row))} /></label>
        {dates.length > 1 && <button type="button" className="subtle" aria-label={'Remover data ' + (i + 1)}
          onClick={() => updateDates(dates.filter(row => row.key !== d.key))}>Remover</button>}
      </div>)}
      <button className="add-date" type="button" onClick={() => updateDates([...dates, { key: dates[dates.length - 1].key + 1, value: '' }])}><Icon name="plus" />Adicionar data</button>
      </>}
    </fieldset>
    {warnings.length > 0 && <Message appearance="warning" role="alert" title="Conflito de horário">
      <ul>{warnings.map(w => <li key={w.key}>{w.message}</li>)}</ul></Message>}
    {error && <Message appearance="danger" role="alert">{error}</Message>}
    <div className="actions dialog-footer"><button disabled={saving} className="subtle" type="button" onClick={onBack}>Voltar</button>
      <button className="primary" disabled={saving} type="submit">{saving ? 'Salvando…' : weekly
        ? (warnings.length ? 'Repetir com sobreposição' : 'Confirmar repetição')
        : (warnings.length ? 'Duplicar com sobreposição' : 'Confirmar duplicação')}</button>
    </div>
  </form>
}
