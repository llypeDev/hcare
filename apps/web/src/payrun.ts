import type { Line } from './time'
import { duration } from './time'
import { exportCSV } from './csv'

export const contracts = { clt: 'CLT', pj: 'Pessoa jurídica', autonomo: 'Autônomo' }
export const bases = { hora: 'Por hora', plantao: 'Por plantão', mensal: 'Mensal' }
export const kinds = { provento: 'Provento', desconto: 'Desconto', encargo: 'Encargo da empresa' }
export type Adjustment = { kind: keyof typeof kinds, label: string, amount: number }
export type Taxes = { inss: number, irrf: number, fgts: number }
export type Terms = {
  contract: keyof typeof contracts, basis: keyof typeof bases, rate: number, units: number, registration: string,
  dependents: number, changes: Adjustment[], manual: Taxes | null, note: string,
}
export type Amounts = { base: number, gross: number, deductions: number, net: number, employer: number, taxes: Taxes, ir_base: number | null }
export type Person = { id: number, name: string, role: string | null }
export type Row = Person & { lines: Line[], worked: number, terms: Terms | null, amounts: Amounts | null, reviewed: boolean, source: string }
export type Payment = { id: number, person: number, day: string, cents: number, reference: string, reversed: boolean }
export type Sheet = {
  revision: number, closed: boolean, rows: Row[], people: Person[], payments: Payment[],
  company: string, document: string, approval: string, closed_at: string,
  events: { name: string, at: string, description: string }[], environment: number | null,
  batches: { id: number, environment: number, status: string, message: string, protocol?: string, receipts?: string, event_ids: string[] }[],
}
export type Save = (data: object, message: string, suffix?: string) => Promise<void>

const brl = new Intl.NumberFormat('pt-BR', { style: 'currency', currency: 'BRL' })
export const money = (cents: number) => brl.format(cents / 100)
export const amount = (cents: number) => (cents / 100).toFixed(2).replace('.', ',')
export const brDate = (date: string) => date.split('-').reverse().join('/')
export function cents(value: string) {
  const raw = value.trim()
  if (!/^(?:\d+|\d{1,3}(?:\.\d{3})+)(?:,\d{1,2})?$/.test(raw) && !/^\d+\.\d{1,2}$/.test(raw)) return -1
  const text = /^\d+\.\d{1,2}$/.test(raw) ? raw : raw.replaceAll('.', '').replace(',', '.')
  return Math.round(Number(text) * 100)
}
export function paid(sheet: Sheet, person: number) {
  return sheet.payments.reduce((sum, p) => sum + (!p.reversed && p.person === person ? p.cents : 0), 0)
}
export function status(sheet: Sheet, r: Row) {
  if (!sheet.closed) return r.reviewed ? 'Conferido' : r.terms ? 'Revisar' : 'Sem valores'
  const value = paid(sheet, r.id)
  return !r.amounts?.net ? 'Sem saldo' : value >= r.amounts.net ? 'Pago' : value ? 'Parcial' : 'A pagar'
}
export function download(month: string, sheet: Sheet, rows: Row[]) {
  const lines: (string | number)[][] = [['Competência', 'Folha', 'Empresa', 'Documento', 'ID', 'Profissional', 'Matrícula', 'Vínculo', 'Regra',
    'Horas', 'Plantões informados', 'Valor unitário', 'Base', 'Proventos', 'INSS', 'IRRF', 'Descontos totais', 'Líquido', 'FGTS',
    'Encargos totais', 'Pago', 'Saldo', 'Situação', 'Origem dos tributos', 'Lançamentos', 'Observação']]
  for (const r of rows) {
    const t = r.terms, a = r.amounts, p = paid(sheet, r.id)
    const val = (n?: number) => n === undefined ? '' : amount(n)
    lines.push([month, sheet.closed ? 'Fechada' : 'Prévia', sheet.company, sheet.document, r.id, r.name, t?.registration ?? '',
      t ? contracts[t.contract] : '', t ? bases[t.basis] : '', duration(r.worked), t?.basis === 'plantao' ? t.units : '',
      val(t?.rate), val(a?.base), val(a?.gross), val(a?.taxes.inss), val(a?.taxes.irrf), val(a?.deductions), val(a?.net), val(a?.taxes.fgts),
      val(a?.employer), val(p), a ? val(a.net - p) : '', status(sheet, r), t ? t.manual ? 'Informados' : 'Cálculo 2026' : '',
      t?.changes.map(c => [kinds[c.kind], c.label, amount(c.amount)].join(' · ')).join(' | ') ?? '', t?.note ?? ''])
  }
  exportCSV('folha-' + (sheet.closed ? '' : 'previa-') + month + '.csv', lines)
}
