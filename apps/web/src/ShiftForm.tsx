import { Choice } from './Choice'
import { DateControl, TimeControl } from './DateControl'
import { useEffect, useRef, useState, type FormEvent } from 'react'
import { loadCatalog, type Entry } from './catalog'
import { DuplicateShift } from './DuplicateShift'
import { WhatsAppConfirmation, confirmationLabels } from './WhatsAppConfirmation'
import { Icon, Loading, Message } from './ui'

export type NewShift = { day?: string, professional?: number, location?: number }

type Props = {
  defaults?: NewShift
  initial?: EditableShift
  onClose: () => void
  onSaved: (message: string) => void
}

export type EditableShift = {
  manual_coverage: boolean
  confirmation_state: keyof typeof confirmationLabels | null
  weekly_series_id: number | null
  id: number, version: number, professional_id: number, location_id: number,
  starts_at: string, ends_at: string
}

type Conflict = { id: number, location: string, starts_at: string, ends_at: string }
type RemovalItem = Conflict & { version: number, professional: string }

function displayTime(value: string) {
  const [date, time] = value.split('T')
  return date.split('-').reverse().join('/') + ' às ' + time
}

function localNow() {
  return new Intl.DateTimeFormat('sv-SE', { timeZone: 'America/Sao_Paulo', dateStyle: 'short', timeStyle: 'short' })
    .format(new Date()).replace(' ', 'T')
}

export function ShiftForm({ initial, defaults, onClose, onSaved }: Props) {
  const day = defaults?.day ?? localNow().slice(0, 10)
  const [startDate, setStartDate] = useState(initial?.starts_at.slice(0, 10) ?? day)
  const [endDate, setEndDate] = useState(initial?.ends_at.slice(0, 10) ?? day)
  const [startTime, setStartTime] = useState(initial?.starts_at.slice(11) ?? '')
  const [endTime, setEndTime] = useState(initial?.ends_at.slice(11) ?? '')
  const start = startDate + 'T' + startTime
  const end = endDate + 'T' + endTime
  const duration = (Date.parse(end + 'Z') - Date.parse(start + 'Z')) / 60000

  function resetWarnings() {
    setConflicts([])
    setPreview(null)
    setError('')
  }

  function setDuration(hours: number) {
    if (!startDate || !startTime) return
    const until = new Date(Date.parse(start + 'Z') + hours * 3600000).toISOString()
    setEndDate(until.slice(0, 10))
    setEndTime(until.slice(11, 16))
    resetWarnings()
  }
  const dialog = useRef<HTMLDialogElement>(null)
  const [saving, setSaving] = useState(false)
  const [confirmDelete, setConfirmDelete] = useState(false)
  const [confirmCoverage, setConfirmCoverage] = useState(false)
  const coverageTrigger = useRef<HTMLButtonElement>(null)
  const [requesting, setRequesting] = useState(false)
  const whatsappTrigger = useRef<HTMLButtonElement>(null)
  const [removals, setRemovals] = useState<RemovalItem[] | null>(null)
  const [copyMode, setCopyMode] = useState<'dates' | 'weekly' | null>(null)
  const copying = copyMode !== null
  const copyTrigger = useRef<HTMLButtonElement>(null)
  const deleteTrigger = useRef<HTMLButtonElement>(null)
  const cancelDelete = useRef<HTMLButtonElement>(null)
  const [error, setError] = useState('')
  const [conflicts, setConflicts] = useState<Conflict[]>([])
  const [future, setFuture] = useState(false)
  const [preview, setPreview] = useState<{members: [number, number][], conflicts: string[]} | null>(null)
  const [catalogs, setCatalogs] = useState<{ professionals: Entry[], locations: Entry[] } | null>(null)
  const [catalogError, setCatalogError] = useState(false)
  const [attempt, setAttempt] = useState(0)
  useEffect(() => {
    const controller = new AbortController()
    setCatalogError(false)
    Promise.all([loadCatalog('professionals', controller.signal), loadCatalog('locations', controller.signal)])
      .then(([professionals, locations]) => setCatalogs({ professionals, locations }))
      .catch(() => { if (!controller.signal.aborted) setCatalogError(true) })
    return () => controller.abort()
  }, [attempt])
  useEffect(() => {
    const element = dialog.current!
    element.showModal()
    return () => element.close()
  }, [])

  function returnToEdit() {
    const trigger = confirmCoverage ? coverageTrigger : requesting ? whatsappTrigger : copying ? copyTrigger : deleteTrigger
    setConfirmCoverage(false)
    setRequesting(false)
    setCopyMode(null)
    setConfirmDelete(false)
    setRemovals(null)
    setError('')
    requestAnimationFrame(() => trigger.current?.focus())
  }

  async function toggleCoverage() {
    if (!initial || saving) return
    setSaving(true)
    setError('')
    try {
      const response = await fetch('/api/coverage/' + initial.id, {
        method: 'PUT', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ version: initial.version, open: !initial.manual_coverage }),
      })
      if (!response.ok) {
        setError(response.status === 412 ? await response.text() : 'Não foi possível alterar a cobertura.')
        return
      }
      onSaved(initial.manual_coverage ? 'Pedido de cobertura cancelado.' : 'Pedido registrado. Escolha o substituto em Coberturas.')
    } catch {
      setError('Falha de conexão. Confira a escala antes de tentar novamente.')
    } finally { setSaving(false) }
  }

  async function remove(reviewOnly = false) {
    if (!initial || saving || (!reviewOnly && !confirmDelete)) return
    setSaving(true)
    setError('')
    try {
      const response = future
        ? await fetch('/api/shifts/' + initial.id + '/future', {
            method: 'DELETE', headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ version: initial.version, confirmation: reviewOnly ? null : removals }),
          })
        : await fetch('/api/shifts/' + initial.id + '?version=' + initial.version, { method: 'DELETE' })
      if (future && response.status === 409) {
        setRemovals(await response.json())
        if (!reviewOnly) setError('A série mudou. Confira a lista atualizada antes de confirmar novamente.')
        return
      }
      if (!response.ok) {
        if (future) setRemovals(null)
        setError([412, 422].includes(response.status) ? await response.text() : 'Não foi possível excluir o plantão.')
        return
      }
      onSaved(future ? 'Plantões futuros excluídos da série: ' + removals?.length + '.' : 'Plantão excluído da escala.')
    } catch {
      setError('Falha de conexão. Confira a escala antes de tentar novamente.')
    } finally {
      setSaving(false)
    }
  }

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (saving) return
    const fields = new FormData(event.currentTarget)
    const value = (name: string) => String(fields.get(name) ?? '').trim()
    const shift = {
      professional_id: Number(value('professional_id')), location_id: Number(value('location_id')),
      starts_at: start, ends_at: end,
    }
    const professional = catalogs?.professionals.find(entry => entry.id === shift.professional_id)
    if (!professional || !shift.location_id) {
      setError('Informe o profissional e o local de atendimento.')
      return
    }
    if (shift.ends_at <= shift.starts_at) {
      setError('O término precisa ser posterior ao início. Para plantões noturnos, confira a data de saída.')
      return
    }
    setSaving(true)
    setError('')
    try {
      const response = await fetch(initial ? '/api/shifts/' + initial.id + (future ? '/future' : '') : '/api/shifts', {
        method: initial ? 'PUT' : 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ ...shift, version: initial?.version, acknowledged_conflicts: conflicts.map(c => c.id), confirmation: preview }),
      })
      if (response.status === 409) {
        if (future) {
          setPreview(await response.json())
          if (preview) setError('A série mudou. Confira a prévia atualizada antes de confirmar novamente.')
        } else setConflicts(await response.json())
        return
      }
      if (!response.ok) {
        setError([404, 412, 422].includes(response.status) ? await response.text() : 'Não foi possível salvar o plantão.')
        return
      }
      if (future) onSaved('Edição da série concluída. Plantões atualizados: ' + preview?.members.length + '.')
      else onSaved('Plantão de ' + professional.name + (initial ? ' atualizado.' : ' cadastrado.') + ' Início em ' + displayTime(shift.starts_at) + '.')
    } catch {
      setError('Falha de conexão. Confira a escala antes de tentar novamente.')
    } finally {
      setSaving(false)
    }
  }

  const assigned = catalogs?.professionals.find(p => p.id === initial?.professional_id)
  const answer = initial?.confirmation_state && initial.confirmation_state !== 'failed' ? initial.confirmation_state : null
  const notStarted = Boolean(initial && initial.starts_at > localNow())
  const coverageAction = initial?.manual_coverage ? 'Cancelar pedido de cobertura' : 'Solicitar cobertura'
  const canCover = initial && initial.ends_at > localNow() && answer !== 'declined'
  return <dialog ref={dialog} aria-labelledby={confirmCoverage ? 'coverage-title' : requesting ? 'whatsapp-title' : copying ? 'copy-title' : confirmDelete ? 'delete-title' : 'shift-title'}
    onCancel={event => { event.preventDefault(); if (!saving) { if (confirmDelete || copying || requesting || confirmCoverage) returnToEdit(); else onClose() } }}>
    {confirmCoverage && initial && <section>
      <h2 id="coverage-title">{coverageAction}?</h2>
      <div className="summary-box"><strong>{assigned?.name} · {catalogs?.locations.find(l => l.id === initial.location_id)?.name}</strong>
        <span>{displayTime(initial.starts_at)} até {displayTime(initial.ends_at)}</span></div>
      <p>{initial.manual_coverage
        ? 'O plantão sairá da fila e continuará com o profissional original. O cancelamento não confirma a presença.'
        : 'Este plantão entrará na fila de Coberturas. O nome atual fica na escala até a substituição. Qualquer confirmação anterior perde a validade.'}</p>
      <small>A ação vale só para a ocorrência salva. Alterações no formulário serão descartadas. Nenhuma mensagem será enviada.</small>
      {error && <Message appearance="danger" role="alert">{error}</Message>}
      <div className="actions dialog-footer"><button disabled={saving} onClick={returnToEdit}>Voltar</button>
        <button className="primary" disabled={saving} onClick={toggleCoverage}>{saving ? 'Salvando…' : coverageAction}</button>
      </div>
    </section>}
    {requesting && initial && assigned && <WhatsAppConfirmation shift={initial} name={assigned.name} phone={assigned.phone}
      period={displayTime(initial.starts_at) + ' até ' + displayTime(initial.ends_at)} saving={saving} setSaving={setSaving} onBack={returnToEdit} onSaved={onSaved} />}
    {copyMode && initial && <DuplicateShift weekly={copyMode === 'weekly'} shift={initial} saving={saving} setSaving={setSaving} onBack={returnToEdit} onSaved={onSaved}
      summary={`${catalogs?.professionals.find(p => p.id === initial.professional_id)?.name} · ${catalogs?.locations.find(l => l.id === initial.location_id)?.name} · ${displayTime(initial.starts_at)} até ${displayTime(initial.ends_at)}`} />}
    {confirmDelete && initial && <section>
      <h2 id="delete-title">{future ? 'Excluir os plantões futuros desta série?' : 'Excluir este plantão?'}</h2>
      {future ? <>
        {removals ? <>
          <p>Plantões que serão excluídos: <strong>{removals.length}</strong></p>
          <ul className="removal-list">{removals.map(item => <li key={item.id}>
            <strong>{item.professional}</strong> · {item.location}<br />
            {displayTime(item.starts_at)} até {displayTime(item.ends_at)}
          </li>)}</ul>
        </> : saving && <Loading>Consultando os plantões futuros…</Loading>}
      </> : <div className="summary-box"><strong>{catalogs?.professionals.find(p => p.id === initial.professional_id)?.name}</strong>
        <span>{catalogs?.locations.find(l => l.id === initial.location_id)?.name}</span>
        <span>De {displayTime(initial.starts_at)} até {displayTime(initial.ends_at)}.</span></div>}
      <p className="hint">A exclusão é definitiva e não pode ser desfeita.</p>
      {error && <Message appearance="danger" role="alert">{error}</Message>}
      <div className="actions dialog-footer"><button ref={cancelDelete} className="subtle" disabled={saving} onClick={returnToEdit}>Voltar</button>
        <button className="danger" disabled={saving || (future && !removals)} onClick={() => remove()}>{saving && (!future || removals) ? 'Excluindo…' : 'Confirmar exclusão'}</button>
      </div>
    </section>}
    <form hidden={confirmCoverage || confirmDelete || copying || requesting} onSubmit={submit} onChange={resetWarnings}>
      <div className="dialog-title">
        <h2 id="shift-title">{initial ? 'Editar plantão' : 'Novo plantão'}</h2>
        <button type="button" className="subtle square" aria-label="Fechar" disabled={saving} onClick={onClose}><Icon name="close" size={23} /></button>
      </div>
      {catalogError ? <Message appearance="danger" role="alert">Falha ao carregar as opções. <button type="button" onClick={() => setAttempt(n => n + 1)}>Tentar novamente</button></Message>
        : !catalogs ? <p role="status" className="hint">Carregando opções…</p>
        : (!catalogs.professionals.length || !catalogs.locations.length) && <Message appearance="information" role="status">Antes de criar o plantão, cadastre {[
          !catalogs.professionals.length && 'um profissional em Profissionais',
          !catalogs.locations.length && 'um local em Locais de atendimento',
        ].filter(Boolean).join(' e ')}.</Message>}
      <fieldset key={catalogs ? 'ready' : 'loading'} disabled={saving || !catalogs}>
        {initial?.weekly_series_id && <label>Aplicar alterações a
          <Choice disabled={saving || !catalogs} value={future ? 'future' : 'one'} onChange={v => { setFuture(v === 'future'); resetWarnings() }}>
            <option value="one">Somente este plantão</option>
            <option value="future">Todos os plantões futuros desta série</option>
          </Choice>
        </label>}
        {future && <small>Todos os plantões que ainda não começaram receberão o profissional, o local e os horários abaixo. Mudar a data desloca as ocorrências pelo mesmo número de dias.</small>}
        <label>Profissional<Choice disabled={saving || !catalogs} autoFocus onChange={resetWarnings} icon="user" name="professional_id" required defaultValue={initial?.professional_id ?? defaults?.professional ?? ''}>
          <option value="" disabled>Selecionar profissional</option>
          {catalogs?.professionals.map(p => <option key={p.id} value={p.id}>{p.name} · #{p.id}</option>)}
        </Choice></label>
        <label>Local de atendimento<Choice disabled={saving || !catalogs} onChange={resetWarnings} icon="location" name="location_id" required defaultValue={initial?.location_id ?? defaults?.location ?? ''}>
          <option value="" disabled>Selecionar local</option>
          {catalogs?.locations.map(l => <option key={l.id} value={l.id}>{l.name} · #{l.id}</option>)}
        </Choice></label>
        <div className="time-fields">
          <label>Data de início<DateControl label="Data de início" name="start_date" disabled={saving || !catalogs} value={startDate} required onChange={date => {
            if (startDate === endDate) setEndDate(date)
            setStartDate(date)
            resetWarnings()
          }} /></label>
          <label>Hora de início<TimeControl label="Hora de início" name="start_time" disabled={saving || !catalogs} value={startTime}
            onChange={v => { setStartTime(v); resetWarnings() }} /></label>
          <label>Data de término<DateControl label="Data de término" name="end_date" disabled={saving || !catalogs} value={endDate} required
            onChange={v => { setEndDate(v); resetWarnings() }} /></label>
          <label>Hora de término<TimeControl label="Hora de término" name="end_time" disabled={saving || !catalogs} value={endTime}
            onChange={v => { setEndTime(v); resetWarnings() }} /></label>
        </div>
        <div className="duration">
          <span>Duração{duration > 0 && <strong> · {Math.floor(duration / 60)}h {duration % 60 || ''}{duration % 60 ? 'min' : ''}</strong>}</span>
          {[6, 12, 24].map(h => <button key={h} type="button" disabled={!startDate || !startTime} aria-pressed={duration === h * 60}
            onClick={() => setDuration(h)}>{h}h</button>)}
        </div>
        <small>Horários de São Paulo. {(!startTime || !startDate) && 'Informe o início para usar os atalhos de duração.'}</small>
        {(initial?.manual_coverage || answer === 'declined') && initial && initial.ends_at > localNow() &&
          <Message appearance="warning" role="status">Registre a troca em Coberturas para manter o histórico de substituições. {answer === 'declined'
            ? 'Salvar aqui invalida a recusa e retira o plantão da fila.' : 'Trocar o profissional aqui encerra o pedido manual.'}</Message>}
        {answer && <Message appearance="information" role="status">WhatsApp: {confirmationLabels[answer].toLowerCase()}. Salvar alterações gera uma nova versão do plantão, que precisará de outra solicitação.</Message>}
      </fieldset>
      {error && <Message appearance="danger" role="alert">{error}</Message>}
      {future && preview && <Message appearance={preview.conflicts.length ? 'warning' : 'information'} role="status"
        title={'Plantões futuros que serão alterados: ' + preview.members.length}>
        {preview.conflicts.length > 0 && <ul>{preview.conflicts.map(c => <li key={c}>{c}</li>)}</ul>}
      </Message>}
      {conflicts.length > 0 && <Message appearance="warning" role="alert" title="Conflito de horário">
        <p>O profissional já está escalado neste período. Ajuste os horários ou confirme a sobreposição.</p>
        <ul>{conflicts.map(c => <li key={c.id}>{c.location} · {c.starts_at} até {c.ends_at}</li>)}</ul>
      </Message>}
      {initial && <div className="shift-tools" role="group" aria-label="Outras ações do plantão">
        <span className="shift-tools-title">Outras ações</span>
        {canCover && !future && <button ref={coverageTrigger} type="button" className="subtle" disabled={saving || !assigned}
          onClick={() => { setError(''); setConfirmCoverage(true) }}><Icon name="repeat" />{coverageAction}</button>}
        {!answer && notStarted && !initial.manual_coverage &&
          <button type="button" className="subtle" ref={whatsappTrigger} disabled={saving || !assigned}
            onClick={() => setRequesting(true)}><Icon name="chat" />Solicitar confirmação pelo WhatsApp</button>}
        <button type="button" className="subtle" disabled={saving || !catalogs}
          onClick={e => { copyTrigger.current = e.currentTarget; setError(''); setCopyMode('dates') }}><Icon name="copy" />Duplicar plantão</button>
        <button type="button" className="subtle" disabled={saving || !catalogs}
          onClick={e => { copyTrigger.current = e.currentTarget; setError(''); setCopyMode('weekly') }}><Icon name="repeat" />Repetir semanalmente</button>
        <button ref={deleteTrigger} type="button" className="subtle danger-text" disabled={saving || !catalogs}
          onClick={() => { setError(''); setConfirmDelete(true); if (future) void remove(true); requestAnimationFrame(() => cancelDelete.current?.focus()) }}>
          <Icon name="trash" />{future ? 'Excluir plantões futuros' : 'Excluir plantão'}</button>
      </div>}
      <div className="actions dialog-footer">
        <button type="button" className="subtle" disabled={saving} onClick={onClose}>Cancelar</button>
        <button type="submit" className="primary" disabled={saving || !catalogs?.professionals.length || !catalogs.locations.length}>{saving ? 'Salvando…' : future
          ? (preview ? (preview.conflicts.length ? 'Confirmar com sobreposição' : 'Confirmar edição da série') : 'Revisar edição da série')
          : conflicts.length ? 'Salvar com sobreposição' : initial ? 'Salvar alterações' : 'Salvar plantão'}</button>
      </div>
    </form>
    <div className="dialog-popovers" />
  </dialog>
}
