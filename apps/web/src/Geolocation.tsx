import { lazy, Suspense, useEffect, useRef, useState } from 'react'
import { type Entry } from './catalog'
import { type LocationCheck, record } from './time'
import { Icon, Lozenge, Message } from './ui'

const MapCanvas = lazy(() => import('./LocationMap').then(module => ({ default: module.MapCanvas })))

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

export function LocationSettings({ entry, reference, saving, startPin, busy, onBusy }: {
  startPin: boolean, entry: Entry | null, reference?: Entry, saving: boolean,
  busy: boolean, onBusy: (busy: boolean) => void,
}) {
  const [enabled, setEnabled] = useState(entry?.radius_m !== undefined)
  const [showPin, setShowPin] = useState(startPin || entry?.latitude != null)
  const [radius, setRadius] = useState(String(entry?.radius_m ?? 150))
  const [lat, setLat] = useState(String(entry?.latitude ?? ''))
  const [lon, setLon] = useState(String(entry?.longitude ?? ''))
  const mounted = useRef(true)
  useEffect(() => {
    mounted.current = true
    return () => { mounted.current = false }
  }, [])
  const [info, setInfo] = useState('')
  const [search, setSearch] = useState('')
  const fields = useRef<HTMLFieldSetElement>(null)
  // Sends the typed address to Nominatim only when the button is pressed.
  async function findAddress() {
    const input = fields.current?.form?.elements.namedItem('address')
    const address = input instanceof HTMLInputElement ? input.value.trim() : ''
    if (!address) { setSearch('Preencha o endereço para localizar no mapa.'); return }
    onBusy(true)
    setSearch('')
    try {
      const query = new URLSearchParams({ q: address, format: 'jsonv2', limit: '1', countrycodes: 'br', 'accept-language': 'pt-BR' })
      if (reference?.latitude != null && reference.longitude != null) {
        const { latitude: y, longitude: x } = reference
        query.set('viewbox', [x - .5, y + .5, x + .5, y - .5].join(','))
      }
      const response = await fetch('https://nominatim.openstreetmap.org/search?' + query, { referrerPolicy: 'origin', signal: AbortSignal.timeout(15000) })
      if (!response.ok) throw new Error()
      const [place]: { lat: string, lon: string, display_name: string }[] = await response.json()
      if (!mounted.current) return
      if (place) {
        setLat(Number(place.lat).toFixed(6))
        setLon(Number(place.lon).toFixed(6))
        setShowPin(true)
        setInfo('')
        setSearch('Encontrado: ' + place.display_name + '. Confira o marcador e clique no mapa para ajustar.')
      } else setSearch('Endereço não encontrado. Inclua número, bairro e cidade ou marque a posição no mapa.')
    } catch {
      if (mounted.current) setSearch('Não foi possível consultar o endereço agora. Tente de novo ou marque a posição no mapa.')
    }
    onBusy(false)
  }
  const valid = lat !== '' && lon !== '' && Math.abs(Number(lat)) <= 90 && Math.abs(Number(lon)) <= 180
  const pins = valid ? [{ id: 0, name: entry?.name ?? 'Novo local', latitude: Number(lat), longitude: Number(lon),
    radius_m: enabled && Number(radius) > 0 && Number(radius) <= 10000 ? Number(radius) : undefined }] : []
  async function useHere() {
    onBusy(true)
    const result = await locate()
    if (!mounted.current) return
    if (result.status === 'located') {
      setLat(result.latitude.toFixed(6))
      setLon(result.longitude.toFixed(6))
      setInfo('Precisão estimada de ' + Math.ceil(result.accuracy) + ' m. Confira a posição antes de salvar.')
    } else setInfo('Localização indisponível. Confira a permissão ou preencha as coordenadas manualmente.')
    onBusy(false)
  }
  return <fieldset disabled={saving} ref={fields}>
    <button type="button" disabled={busy} onClick={findAddress}><Icon name="location" />Localizar endereço no mapa</button>
    {search && <small role="status">{search}</small>}
    <div className="geo-pair">
      <label>Atraso (min)<input type="number" name="late_minutes" required min="1" max="1439" defaultValue={entry?.late_minutes ?? 10} /></label>
      <label>Possível falta (min)<input type="number" name="absence_minutes" required min="2" max="1440" defaultValue={entry?.absence_minutes ?? 60} /></label>
    </div>
    <small>Minutos após o início previsto. A mudança recalcula os alertas deste local, inclusive em datas anteriores.</small>
    <label className="recipient-permission"><input name="pin" type="checkbox" checked={showPin} disabled={busy}
      onChange={e => { setShowPin(e.target.checked); if (!e.target.checked) setEnabled(false) }} />Marcar no mapa</label>
    {showPin && <>
      <small>Clique no mapa para posicionar o marcador ou informe as coordenadas.</small>
      <Suspense fallback={<small>Carregando mapa…</small>}>
        <MapCanvas pins={pins} selected={0} reference={reference} onPosition={({ latitude, longitude }) => {
          if (saving || busy) return
          setLat(latitude.toFixed(6)); setLon(longitude.toFixed(6)); setInfo('')
        }} />
      </Suspense>
      <div className="geo-pair">
        <label>Latitude<input name="latitude" type="number" step="any" required min="-90" max="90" readOnly={busy} value={lat} onChange={e => { setLat(e.target.value); setInfo('') }} /></label>
        <label>Longitude<input name="longitude" type="number" step="any" required min="-180" max="180" readOnly={busy} value={lon} onChange={e => { setLon(e.target.value); setInfo('') }} /></label>
      </div>
      <button type="button" disabled={busy} onClick={useHere}><Icon name="location" />{busy ? 'Localizando…' : 'Usar minha posição atual'}</button>
      <small role="status">{info || 'Use sua posição somente se estiver no local de atendimento.'}</small>
      <label className="recipient-permission"><input name="geo" type="checkbox" checked={enabled}
        onChange={e => setEnabled(e.target.checked)} />Conferir localização na entrada e na saída</label>
      {enabled && <label>Raio de referência (m)<input name="radius_m" required type="number" min="1" max="10000"
        value={radius} onChange={e => setRadius(e.target.value)} /></label>}
    </>}
    {entry?.radius_m && !enabled && <Message appearance="warning" role="status">
      Ao salvar, a conferência de localização deste local será desativada.
    </Message>}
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
