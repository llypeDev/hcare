import { useEffect, useState } from 'react'

export type LocationCheck = {
  id: number, action: 'enter' | 'exit', radius_m: number, accuracy_m: number | null,
  state: 'pending' | 'inside' | 'outside' | 'uncertain' | 'denied' | 'unavailable' | 'skipped' | 'changed',
}
export type Period = {
  checks: LocationCheck[],
  id: number, professional_id: number, professional: string,
  entered_at: string, paused_at: string | null, resumed_at: string | null, exited_at: string | null,
  seconds: number | null, recorded_by: string, manual_reason: string | null,
  voided_at: string | null, voided_by: string | null, void_reason: string | null,
}
export type WorkShift = {
  id: number, version: number, professional_id: number, professional: string,
  location: string, starts_at: string, ends_at: string, started: boolean, ended: boolean,
  needs_coverage: boolean, can_enter: boolean, periods: Period[],
}
export type Line = {
  professional_id: number, professional: string, shift_id: number, location: string,
  starts_at: string, ends_at: string, planned: number, paused: number, worked: number,
  completed: number, pending: number, gap: number, ended: boolean,
}

export function duration(seconds: number) {
  return [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, seconds % 60]
    .map(n => String(n).padStart(2, '0')).join(':')
}

export const today = () => new Intl.DateTimeFormat('sv-SE', { timeZone: 'America/Sao_Paulo' }).format(new Date())

export function useReport<T>(url: string | null, refreshSeconds?: number) {
  const [data, setData] = useState<{ url: string, rows: T[] } | null>(null)
  const [error, setError] = useState(false)
  const [revision, setRevision] = useState(0)
  const refresh = () => { setData(null); setRevision(n => n + 1) }
  useEffect(() => {
    if (!url) return
    const controller = new AbortController()
    let timer: number
    setError(false)
    async function load(url: string) {
      try {
        const response = await fetch(url, { signal: controller.signal })
        if (!response.ok) throw new Error()
        const rows = await response.json()
        if (!controller.signal.aborted) { setData({ url, rows }); setError(false) }
      } catch { if (!controller.signal.aborted) setError(true) }
      finally {
        if (refreshSeconds && !controller.signal.aborted) timer = window.setTimeout(() => load(url), refreshSeconds * 1000)
      }
    }
    void load(url)
    return () => { controller.abort(); window.clearTimeout(timer) }
  }, [url, revision, refreshSeconds])
  return { rows: !error && data?.url === url ? data.rows : null, error, refresh }
}

export async function record(url: string, body: object) {
  try {
    const response = await fetch('/api/time/' + url, {
      method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body),
    })
    if (response.ok) return ''
    if ([403, 409, 412, 422].includes(response.status)) return await response.text()
    return 'Não foi possível salvar. Confira a jornada antes de tentar novamente.'
  } catch { return 'Falha de conexão. Atualize a jornada antes de tentar novamente.' }
}
