import { useEffect, useState, type FormEvent } from 'react'
import { Choice } from './Choice'
import { Avatar, Icon, Message } from './ui'
import { duration } from './time'
import { amount, bases, cents, contracts, kinds, money, type Adjustment, type Amounts, type Row, type Save, type Sheet, type Terms } from './payrun'

function field(n?: number) { return n == null ? '' : amount(n) }

export function PayEditor({ month, person, save, busy, error, close }: {
  month: string, person: Row, save: Save, busy: boolean, error: string, close: () => void,
}) {
  const initial = person.terms
  const [contract, setContract] = useState(initial?.contract ?? '')
  const [basis, setBasis] = useState(initial?.basis ?? '')
  const [rate, setRate] = useState(field(initial?.rate))
  const [units, setUnits] = useState(initial?.basis === 'plantao' ? String(initial.units) : '')
  const [dependents, setDependents] = useState(String(initial?.dependents ?? 0))
  const [override, setOverride] = useState(!!initial?.manual)
  const [tax, setTax] = useState({ inss: field(initial?.manual?.inss), irrf: field(initial?.manual?.irrf), fgts: field(initial?.manual?.fgts) })
  const [changes, setChanges] = useState(initial?.changes.map(c => ({ ...c, amount: field(c.amount) })) ?? [])
  const [problem, setProblem] = useState('')
  const [last, setLast] = useState<Terms>()
  const [registration, setRegistration] = useState(initial?.registration ?? '')
  useEffect(() => {
    if (initial) return
    const controller = new AbortController()
    const previous = new Date(month + '-01T00:00:00Z')
    previous.setUTCMonth(previous.getUTCMonth() - 1)
    fetch('/api/folha/' + previous.toISOString().slice(0, 7), { signal: controller.signal })
      .then(async res => {
        if (!res.ok) return
        const prior: Sheet = await res.json()
        const terms = prior.closed && prior.rows.find(r => r.id === person.id)?.terms
        if (terms && !controller.signal.aborted) setLast(terms)
      }).catch(() => { /* The optional shortcut must not block a new entry. */ })
    return () => controller.abort()
  }, [month, person.id, initial])
  const [preview, setPreview] = useState<{ key: string, result?: Amounts, message?: string }>()
  const allowed = month.startsWith('2026-') && contract !== 'pj'
  const manual = !allowed || override
  const terms = {
    contract: contract as Terms['contract'], basis: basis as Terms['basis'], rate: cents(rate), units: basis === 'plantao' ? Number(units) : 0,
    dependents: manual ? 0 : Number(dependents), changes: changes.map(c => ({ ...c, amount: cents(c.amount) })),
    manual: manual ? { inss: cents(tax.inss), irrf: cents(tax.irrf), fgts: cents(tax.fgts) } : null,
    note: '', registration: '',
  }
  const valid = contract && basis && terms.rate >= 0 && (basis !== 'plantao' || units !== '') &&
    changes.every(c => c.label.trim() && cents(c.amount) > 0) && (!terms.manual || Object.values(terms.manual).every(n => n >= 0))
  const key = valid ? JSON.stringify({ person: person.id, terms }) : ''
  const totals = preview?.key === key ? preview : undefined
  useEffect(() => {
    if (!key) return
    const controller = new AbortController()
    const timer = setTimeout(async () => {
      try {
        const response = await fetch('/api/folha/' + month + '/preview', {
          method: 'POST', headers: { 'Content-Type': 'application/json' }, body: key, signal: controller.signal,
        })
        if (response.ok) setPreview({ key, result: await response.json() })
        else setPreview({ key, message: response.status === 422 ? await response.text() : 'Não foi possível calcular.' })
      } catch { if (!controller.signal.aborted) setPreview({ key, message: 'Falha de conexão.' }) }
    }, 350)
    return () => { controller.abort(); clearTimeout(timer) }
  }, [key, month])
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (!totals?.result || busy) return
    const form = new FormData(event.currentTarget)
    const review = (event.nativeEvent as SubmitEvent).submitter?.getAttribute('value') === 'review'
    const note = String(form.get('note')).trim()
    if (review && !note && (gap || !totals.result.gross || (!person.worked && totals.result.base))) {
      setProblem('Justifique na observação as lacunas, o valor zerado ou a remuneração sem horas.')
      return
    }
    setProblem('')
    void save({ action: 'save', person: person.id, source: person.source, review,
      terms: { ...terms, note, registration: String(form.get('registration')).trim() } },
    review ? 'Valores conferidos.' : 'Rascunho salvo.')
  }
  const gap = person.lines.reduce((s, l) => s + l.gap, 0)
  const pending = person.lines.some(l => l.pending)
  const a = totals?.result
  return <form className="run-editor" onSubmit={submit}>
    <div className="run-identity"><Avatar name={person.name} /><div><strong>{person.name}</strong>
      <small>#{person.id} · {duration(person.worked)} trabalhadas · {month.split('-').reverse().join('/')}</small></div></div>
    {last && !contract && !basis && !rate && <button type="button" onClick={() => {
      setContract(last.contract); setBasis(last.basis); setRate(field(last.rate)); setRegistration(last.registration)
      setDependents(String(last.dependents)); setOverride(!!last.manual)
    }}>Usar vínculo e valor do mês anterior</button>}
    {!!person.lines.length && <details className="run-shifts"><summary>Conferir {person.lines.length === 1 ? '1 plantão' : person.lines.length + ' plantões'}</summary>
      <ShiftLines person={person} /></details>}
    {pending ? <Message appearance="warning" role="status">Há jornada aberta. Encerre o ponto antes de conferir.</Message> :
      gap > 0 && <Message appearance="warning" role="status">{duration(gap)} sem registro. Explique o tratamento na observação.</Message>}
    <fieldset disabled={busy}>
      <div className="run-pair">
        <label>Vínculo<Choice disabled={busy} required value={contract} onChange={v => {
          setContract(v); setTax({ inss: '', irrf: '', fgts: '' }); setOverride(false)
        }}>
          <option value="" disabled>Selecionar</option>
          {Object.entries(contracts).map(([id, name]) => <option value={id} key={id}>{name}</option>)}
        </Choice></label>
        <label>Remuneração<Choice disabled={busy} required value={basis} onChange={setBasis}>
          <option value="" disabled>Selecionar</option>
          {Object.entries(bases).map(([id, name]) => <option value={id} key={id}>{name}</option>)}
        </Choice></label>
        <label>Valor {basis === 'mensal' ? 'mensal' : basis === 'hora' ? 'por hora' : basis === 'plantao' ? 'por plantão' : ''} (R$)
          <input required inputMode="decimal" placeholder="0,00" value={rate} onChange={e => setRate(e.target.value)} /></label>
        {basis === 'plantao' && <label>Plantões a pagar<input required type="number" min="0" max="1000" value={units} onChange={e => setUnits(e.target.value)} /></label>}
        <label>Matrícula ou referência<input name="registration" maxLength={64} value={registration} onChange={e => setRegistration(e.target.value)} /></label>
      </div>
      {basis === 'plantao' && <small>Confira trocas e viradas de mês. Informe só as unidades devidas nesta competência.</small>}
      <div className="run-between"><strong>Lançamentos</strong><button type="button" className="subtle"
        onClick={() => setChanges([...changes, { kind: 'provento', amount: '', label: '' }])}><Icon name="plus" size={16} />Adicionar</button></div>
      {changes.map((c, i) => {
        const update = (patch: Partial<typeof c>) => setChanges(changes.map((x, k) => k === i ? { ...x, ...patch } : x))
        return <div className="run-change" key={i}>
          <Choice aria-label="Tipo de lançamento" value={c.kind} disabled={busy} onChange={v => update({ kind: v as Adjustment['kind'] })}>
            {Object.entries(kinds).map(([id, name]) => <option value={id} key={id}>{name}</option>)}
          </Choice>
          <input required maxLength={80} placeholder="Descrição" aria-label="Descrição" value={c.label} onChange={e => update({ label: e.target.value })} />
          <input required inputMode="decimal" aria-label="Valor do lançamento" placeholder="Valor (R$)" value={c.amount} onChange={e => update({ amount: e.target.value })} />
          <button className="subtle square" type="button" aria-label="Excluir lançamento" onClick={() => setChanges(changes.filter((_, k) => k !== i))}><Icon name="trash" size={17} /></button>
        </div>
      })}
      {!changes.length && <small>Inclua adicionais, descontos, retenções e encargos patronais conforme o vínculo.</small>}
      {contract && <section className="run-tax">
        <strong>Tributos e encargos</strong>
        {allowed && <label className="run-check"><input type="checkbox" checked={override} onChange={e => setOverride(e.target.checked)} />Informar valores da contabilidade</label>}
        {manual ? <>
          <small>Preencha com os valores conferidos. Informe zero onde não houver incidência.</small>
          <div className="run-pair">{(['inss', 'irrf', 'fgts'] as const).map(k => <label key={k}>{k.toUpperCase()} (R$)
            <input required inputMode="decimal" placeholder="0,00" value={tax[k]} onChange={e => setTax({ ...tax, [k]: e.target.value })} /></label>)}</div>
        </> : <>
          <small>Estimativa mensal de 2026 para um único vínculo. Todos os proventos entram nas bases. {contract === 'clt' ? 'INSS progressivo e FGTS de 8%.' : 'INSS de 11% limitado ao teto, sem FGTS.'} IRRF com a dedução mais favorável entre simplificada e INSS mais dependentes. Valide com a contabilidade.</small>
          <label>Dependentes para IRRF<input type="number" min="0" max="50" required value={dependents} onChange={e => setDependents(e.target.value)} /></label>
        </>}
      </section>}
      <label>Observação<input name="note" maxLength={500} defaultValue={initial?.note} placeholder="Justificativa ou referência da conferência" /></label>
    </fieldset>
    {a ? <Summary a={a} /> : <small role="status">{totals?.message || (key ? 'Calculando…' : 'Preencha os valores para calcular a prévia.')}</small>}
    {(error || problem) && <Message role="alert" appearance="danger">{error || problem}</Message>}
    <div className="actions dialog-footer">
      <button type="button" disabled={busy} className="subtle" onClick={close}>Cancelar</button>
      <button type="submit" value="draft" disabled={busy || !a}>Salvar rascunho</button>
      <button type="submit" className="primary" value="review" disabled={busy || !a || pending}>Conferir valores</button>
    </div>
  </form>
}

export function ShiftLines({ person }: { person: Row }) {
  return <div>{person.lines.map(l => <div key={l.shift_id} className="run-between">
    <span>{l.location} · #{l.shift_id}<small>{l.starts_at} até {l.ends_at}</small></span>
    <span>{duration(l.worked)}<small>{l.pending ? 'Em aberto' : l.gap ? duration(l.gap) + ' sem ponto' : 'Trabalhadas'}</small></span>
  </div>)}</div>
}

export function Summary({ a }: { a: Amounts }) {
  return <div className="run-summary" aria-live="polite">
    <div className="run-between"><span>Total de proventos</span><strong>{money(a.gross)}</strong></div>
    <small>INSS {money(a.taxes.inss)} · IRRF {money(a.taxes.irrf)}{a.ir_base !== null && ' · Base IRRF ' + money(a.ir_base)}</small>
    <div className="run-between"><span>Descontos</span><strong>{money(a.deductions)}</strong></div>
    <div className="run-between run-net"><strong>Líquido</strong><strong>{money(a.net)}</strong></div>
    <small>Encargos da empresa {money(a.employer)}, incluindo FGTS de {money(a.taxes.fgts)}.</small>
  </div>
}
