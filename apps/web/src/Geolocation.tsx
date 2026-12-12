import { useEffect, useRef, useState } from 'react'
import { type Entry } from './catalog'
import { type LocationCheck, record } from './time'
import { Icon, Lozenge, Message } from './ui'

type Reading = { status: 'located', latitude: number, longitude: number, accuracy: number }
  | { status: 'denied' | 'unavailable' }

// One request per button click. No background watching or local storage.
function locate(): Promise<Reading> {
  return new Promise(resolve => {
    if (!window.isSecureContext || !navigator.geolocation) { resolve({ status: 'unavailable' }); return }
    const timer = window.setTimeout(() => resolve({ status: 'unavailable' }), 25000)
    function done(result: Reading) { window.clearTimeout(timer); resolve(result) }
    try {
      navigator.geolocation.getCurrentPosition(
        ({ coords }) => done({ status: 'located', latitude: coords.latitude, longitude: coords.longitude, accuracy: coords.accuracy }),
        error => done({ status: error.code === 1 ? 'denied' : 'unavailable' }),
        { timeout: 15000, enableHighAccuracy: true, maximumAge: 0 },
      )
    } catch { done({ status: 'unavailable' }) }
  })
}

export function LocationSettings({ entry, saving }: { entry: Entry | null, saving: boolean }) {
  const [enabled, setEnabled] = useState(entry?.radius_m !== undefined)
  const [lat, setLat] = useState(String(entry?.latitude ?? ''))
  const [lon, setLon] = useState(String(entry?.longitude ?? ''))
  const [busy, setBusy] = useState(false)
  const [info, setInfo] = useState('')
  async function useHere() {
    setBusy(true)
    const result = await locate()
    if (result.status === 'located') {
      setLat(result.latitude.toFixed(6))
      setLon(result.longitude.toFixed(6))
      setInfo('Precisão estimada de ' + Math.ceil(result.accuracy) + ' m. Confira a posição antes de salvar.')
    } else setInfo('Localização indisponível. Confira a permissão ou preencha as coordenadas manualmente.')
    setBusy(false)
  }
  return <fieldset disabled={saving}>
    <div className="geo-pair">
      <label>Atraso (min)<input type="number" name="late_minutes" required min="1" max="1439" defaultValue={entry?.late_minutes ?? 10} /></label>
      <label>Possível falta (min)<input type="number" name="absence_minutes" required min="2" max="1440" defaultValue={entry?.absence_minutes ?? 60} /></label>
    </div>
    <small>Minutos após o início previsto. A mudança recalcula os alertas deste local, inclusive em datas anteriores.</small>
    <label className="recipient-permission"><input name="geo" type="checkbox" checked={enabled}
      onChange={e => setEnabled(e.target.checked)} />Conferir localização na entrada e na saída</label>
    {enabled && <>
      <div className="geo-pair">
        <label>Latitude<input name="latitude" type="number" step="any" required min="-90" max="90" value={lat} onChange={e => setLat(e.target.value)} /></label>
        <label>Longitude<input name="longitude" type="number" step="any" required min="-180" max="180" value={lon} onChange={e => setLon(e.target.value)} /></label>
      </div>
      <label>Raio de referência (m)<input name="radius_m" required type="number" min="1" max="10000" defaultValue={entry?.radius_m ?? 150} /></label>
      <button type="button" disabled={busy} onClick={useHere}><Icon name="location" />{busy ? 'Localizando…' : 'Usar minha posição atual'}</button>
      <small role="status">{info || 'Use sua posição apenas se estiver no local de atendimento. Ao salvar, as coordenadas passam a ser a referência deste local.'}</small>
    </>}
  </fieldset>
}

const states = {
  pending: 'Aguardando', inside: 'Dentro do raio', outside: 'Fora do raio', uncertain: 'Precisão insuficiente',
  denied: 'Permissão negada', unavailable: 'Indisponível', skipped: 'Sem verificação', changed: 'Local alterado',
}

export function CheckLocation({ check, worker, refresh }: {
  check: LocationCheck, worker: boolean, refresh: () => void
}) {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const mounted = useRef(true)
  useEffect(() => {
    mounted.current = true
    return () => { mounted.current = false }
  }, [])
  async function verify() {
    setError('')
    setBusy(true)
    const result = await locate()
    if (!mounted.current) return
    const problem = await record('checks/' + check.id, result)
    if (problem) setError(problem)
    else refresh()
    setBusy(false)
  }
  const action = check.action === 'enter' ? 'entrada' : 'saída'
  return <div className="geo-check">
    <div className="time-between">
      <span className="geo-label"><Icon name="location" size={16} />Localização na {action}</span>
      <Lozenge appearance={check.state === 'inside' ? 'success' : check.state === 'outside' || check.state === 'uncertain' ? 'warning' : 'neutral'}>
        {states[check.state]}</Lozenge>
      <small>Raio de {check.radius_m} m{check.accuracy_m !== null && ' · Precisão de ' + check.accuracy_m + ' m'}</small>
    </div>
    {worker && check.state === 'pending' && <>
      <p>Seu ponto já foi salvo. Por 2 minutos, você pode enviar sua posição uma vez para comparação. Guardamos o resultado e a precisão, sem as suas coordenadas.</p>
      <button disabled={busy} onClick={verify}><Icon name="location" />{busy ? 'Verificando…' : 'Verificar localização da ' + action}</button>
    </>}
    {error && <Message appearance="warning" role="alert">{error}</Message>}
  </div>
}
