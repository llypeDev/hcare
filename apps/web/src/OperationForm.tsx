import { Choice } from './Choice'
import { Button } from '@/components/base/buttons/button'
import { useState, type FormEvent, type ReactNode } from 'react'
import { FormDialog, Message } from './ui'
import { useReport } from './time'
import type { Entry } from './catalog'

export function LocationField() {
  const { rows, error } = useReport<Entry>('/api/catalog/locations')
  return <label>Local de atendimento (opcional)
    <Choice icon="location" name="location_id" defaultValue="">
      <option value="">{!rows && !error ? 'Carregando…' : 'Sem vínculo'}</option>
      {rows?.map(l => <option key={l.id} value={l.id}>{l.name} · #{l.id}</option>)}
    </Choice>
    {error && <small>Não foi possível carregar os locais. Reabra para tentar novamente.</small>}
  </label>
}

export function OperationForm({ title, button, url, prepare, close, saved, children, danger }: {
  title: string, button: string, url: string, prepare: (data: FormData) => object | string,
  close: () => void, saved: () => void, children: ReactNode, danger?: boolean
}) {
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState('')
  const [blocked, setBlocked] = useState(false)
  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (saving || blocked) return
    const payload = prepare(new FormData(event.currentTarget))
    if (typeof payload === 'string') { setError(payload); return }
    setSaving(true)
    setError('')
    try {
      const response = await fetch(url, {
        method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(payload),
      })
      if (response.ok) { saved(); return }
      const message = response.headers.get('content-type')?.includes('text/plain') && [409, 422].includes(response.status)
        ? await response.text() : ''
      setError(message || 'Não foi possível confirmar o registro. Confira a lista antes de tentar novamente.')
      setBlocked(response.status !== 422)
    } catch {
      setError('Falha de conexão. Confira a lista antes de tentar novamente.')
      setBlocked(true)
    } finally { setSaving(false) }
  }
  return <FormDialog title={title} saving={saving} onClose={close}>
    <form onSubmit={submit}>
      <fieldset disabled={saving || blocked}>{children}</fieldset>
      {error && <Message appearance="danger" role="alert">{error}</Message>}
      <div className="actions dialog-footer">
        <Button size="md" color="secondary" isDisabled={saving} onPress={close}>{blocked ? 'Fechar e atualizar' : 'Voltar'}</Button>
        {!blocked && <Button type="submit" size="md" color={danger ? 'primary-destructive' : 'primary'} isLoading={saving}>{button}</Button>}
      </div>
    </form>
  </FormDialog>
}
