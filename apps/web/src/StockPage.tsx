import { Choice } from './Choice'
import { useState } from 'react'
import { exportCSV } from './csv'
import { LocationField, OperationForm } from './OperationForm'
import { today, useReport } from './time'
import { EmptyState, FormDialog, Icon, Loading, Lozenge, Message, NoResults, SearchField, matches, CreateButton, ExportButton } from './ui'

const units = { un: 'Unidade', cx: 'Caixa', pct: 'Pacote', par: 'Par', rolo: 'Rolo', frasco: 'Frasco', kit: 'Kit' }
export type Item = {
  id: number, name: string, unit: keyof typeof units, minimum: number, balance: number,
  revision: number, created_by: string, created_at: string,
}
type Movement = {
  revision: number, delta: number, balance: number, reason: string, location: string | null,
  recorded_at: string, recorded_by: string,
}
type Action = { type: 'new' } | { type: 'move' | 'history', item: Item }
function count(value: number, unit: Item['unit']) {
  const plural = { un: 'un', cx: 'cx', pct: 'pct', par: 'pares', rolo: 'rolos', frasco: 'frascos', kit: 'kits' }
  return value.toLocaleString('pt-BR') + ' ' + (Math.abs(value) === 1 ? unit : plural[unit])
}
function download(items: Item[]) {
  exportCSV('estoque-' + today() + '.csv', [
    ['Nº', 'Material', 'Unidade', 'Saldo', 'Mínimo', 'Situação'],
    ...items.map(i => [i.id, i.name, units[i.unit], i.balance, i.minimum,
      !i.balance ? 'Sem estoque' : i.balance <= i.minimum ? 'Repor' : 'Disponível']),
  ])
}
const quantity = { required: true, type: 'number', step: 1, min: 0, max: 1000000000, inputMode: 'numeric' } as const

function History({ item, close }: { item: Item, close: () => void }) {
  const { rows, error, refresh } = useReport<Movement>('/api/stock/' + item.id + '/movements')
  return <FormDialog title="Histórico de movimentações" saving={false} onClose={close}>
    <div className="summary-box"><strong>{item.name} · {units[item.unit]}</strong>
      <small>Cadastro por {item.created_by} em {item.created_at}</small></div>
    {error ? <EmptyState icon="danger" role="alert" title="Não foi possível consultar o histórico">
      <button onClick={refresh}>Tentar novamente</button></EmptyState>
      : !rows ? <Loading>Consultando movimentações…</Loading> : !rows.length
        ? <EmptyState icon="inbox" title="Nenhuma movimentação registrada" />
        : rows.map(m => <div className="movement-row" key={m.revision}>
          <strong className={m.delta > 0 ? 'op-positive' : 'op-negative'}>{m.delta > 0 ? '+' : ''}{count(m.delta, item.unit)}</strong>
          <strong>Saldo de {count(m.balance, item.unit)}</strong>
          <p>{m.reason}{m.location && ' · ' + m.location}</p>
          <small>{m.recorded_at} · {m.recorded_by}</small>
        </div>)}
    <small>Últimas 100 movimentações em horário de São Paulo.</small>
  </FormDialog>
}

function StockForm({ action, close, done }: { action: Action, close: () => void, done: (message: string) => void }) {
  const [direction, setDirection] = useState('in')
  const [amount, setAmount] = useState('')
  if (action.type === 'new') {
    return <OperationForm title="Novo material" button="Cadastrar material" url="/api/stock" close={close}
      saved={() => done('Material cadastrado.')} prepare={data => ({
        name: data.get('name'), unit: data.get('unit'), initial: Number(data.get('initial')), minimum: Number(data.get('minimum')),
      })}>
      <label>Nome do material<input name="name" required maxLength={120} placeholder="Ex. Luvas tamanho M" /></label>
      <label>Unidade de controle<Choice name="unit">{Object.entries(units).map(([key, name]) =>
        <option value={key} key={key}>{name} ({key})</option>)}</Choice></label>
      <div className="op-pair">
        <label>Saldo inicial<input {...quantity} name="initial" defaultValue={0} /></label>
        <label>Estoque mínimo<input {...quantity} name="minimum" defaultValue={0} /></label>
      </div>
      <small>Use quantidades inteiras. O aviso de reposição aparece quando o saldo fica igual ou abaixo do mínimo.</small>
    </OperationForm>
  }
  const item = action.item
  if (action.type === 'history') return <History item={item} close={close} />
  const incoming = direction === 'in'
  const balance = item.balance + (incoming ? 1 : -1) * Number(amount)
  return <OperationForm title="Movimentar estoque" button={incoming ? 'Registrar entrada' : 'Registrar saída'}
    url={'/api/stock/' + item.id + '/movements'} close={close}
    saved={() => done((incoming ? 'Entrada' : 'Saída') + ' registrada para ' + item.name + '.')}
    prepare={data => ({ revision: item.revision, direction, quantity: Number(amount), reason: data.get('reason'),
      location_id: Number(data.get('location_id')) || null })}>
    <div className="summary-box"><strong>{item.name}</strong><span>Saldo atual de {count(item.balance, item.unit)}</span></div>
    <div className="op-pair">
      <label>Movimento<Choice value={direction} onChange={v => setDirection(v)}>
        <option value="in">Entrada</option><option value="out" disabled={!item.balance}>Saída</option>
      </Choice></label>
      <label>Quantidade ({item.unit})<input {...quantity} min={1} max={incoming ? quantity.max - item.balance : item.balance}
        value={amount} onChange={e => setAmount(e.target.value)} /></label>
    </div>
    {Number(amount) > 0 && <Message appearance={balance < 0 || balance > quantity.max ? 'danger' : 'information'} role="status">
      {balance < 0 ? 'Saldo insuficiente para esta saída.' : balance > quantity.max ? 'Saldo acima do limite.' :
        'Novo saldo de ' + count(balance, item.unit)}</Message>}
    <label>Motivo<input name="reason" required maxLength={180} placeholder={incoming ? 'Ex. Compra de materiais' : 'Ex. Reposição no local'} /></label>
    <LocationField />
  </OperationForm>
}

export function StockPage({ create, pendingOnly }: { create?: boolean, pendingOnly?: boolean }) {
  const { rows, error, refresh } = useReport<Item>('/api/stock', 45)
  const [search, setSearch] = useState('')
  const [filter, setFilter] = useState(pendingOnly ? 'low' : '')
  const [notice, setNotice] = useState('')
  const [action, setAction] = useState<Action | null>(create ? { type: 'new' } : null)
  function clear() { setSearch(''); setFilter('') }
  function open(next: Action) { setNotice(''); setAction(next) }
  function close() { setAction(null); refresh() }
  const visible = rows?.filter(i => matches(search, i.name, units[i.unit], i.id)
    && (!filter || (filter === 'empty' ? !i.balance : i.balance <= i.minimum)))
  const empty = rows?.filter(i => !i.balance).length
  const low = rows?.filter(i => i.balance <= i.minimum).length
  return <>
    <div className="heading"><div><h1>Estoque</h1><p>Materiais, movimentações e reposição do estoque central.</p></div>
      <CreateButton onPress={() => open({ type: 'new' })}>Novo material</CreateButton>
    </div>
    {notice && <Message appearance="success" role="status">{notice}</Message>}
    <section className="card">
      <div className="card-header op-tools">
        <Choice aria-label="Situação do estoque" value={filter} onChange={v => setFilter(v)}>
          <option value="">Todos os materiais</option>
          <option value="low">Precisam de reposição</option><option value="empty">Sem estoque</option>
        </Choice>
        <button className="square" onClick={refresh} aria-label="Atualizar estoque"><Icon name="refresh" /></button>
        <ExportButton disabled={!visible?.length} onPress={() => download(visible ?? [])} />
        <SearchField placeholder="Nome, unidade ou nº do material" value={search} onChange={setSearch} />
      </div>
      {error ? <EmptyState icon="danger" title="Não foi possível consultar o estoque" role="alert"><button onClick={refresh}>Tentar novamente</button></EmptyState>
        : !rows ? <Loading>Consultando estoque…</Loading> : <>
          <div className="op-metrics">
            <div><span>Materiais</span><strong>{rows.length}</strong></div>
            <div className="op-positive"><span>Acima do mínimo</span><strong>{rows.length - (low ?? 0)}</strong></div>
            <div className="op-warning"><span>Para repor</span><strong>{low}</strong></div>
            <div className="op-negative"><span>Sem estoque</span><strong>{empty}</strong></div>
          </div>
          {!rows.length ? <EmptyState icon="stock" title="Nenhum material cadastrado"><p>Cadastre o primeiro item com a unidade, o saldo e o estoque mínimo.</p></EmptyState>
            : !visible?.length ? <NoResults clear={clear} /> : visible.map(i =>
              <article className="op-row" key={i.id}>
                <div><strong>{i.name}</strong><small>#{i.id} · {units[i.unit]}</small></div>
                <div><strong>{count(i.balance, i.unit)}</strong><small>Mínimo de {count(i.minimum, i.unit)}</small></div>
                <div>{!i.balance ? <Lozenge appearance="danger">Sem estoque</Lozenge> : i.balance <= i.minimum
                  ? <Lozenge appearance="warning">Repor</Lozenge> : <Lozenge appearance="success">Disponível</Lozenge>}</div>
                <div className="actions">
                  <button onClick={() => open({ type: 'move', item: i })}>Movimentar</button>
                  <button className="subtle" onClick={() => open({ type: 'history', item: i })}>Histórico</button>
                </div>
              </article>)}
          <div className="card-footer hint">“Para repor” inclui materiais sem estoque. Os totais consideram todo o cadastro e o CSV acompanha os filtros.</div>
        </>}
    </section>
    {action && <StockForm action={action} close={close} done={message => { clear(); setNotice(message); close() }} />}
  </>
}
