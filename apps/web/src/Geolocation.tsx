import { LocationServices } from './locationServices'
import { lazy, Suspense, useContext, useEffect, useRef, useState } from 'react'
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
  const services = useContext(LocationServices)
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
  const [cep, setCep] = useState('')
  const [number, setNumber] = useState('')
  const address = useRef<HTMLInputElement>(null)
  const lastQuery = useRef(0)
  // Nominatim allows one request per second. A street can have several segments,
  // so with a CEP the match with the nearest postcode wins. Otherwise the first.
  async function geocode(params: Record<string, string>, cep?: string) {
    const wait = lastQuery.current + 1100 - Date.now()
    if (wait > 0) await new Promise(done => setTimeout(done, wait))
    lastQuery.current = Date.now()
    const query = new URLSearchParams({ ...params, format: 'jsonv2', limit: cep ? '20' : '1', countrycodes: 'br', 'accept-language': 'pt-BR' })
    if (reference?.latitude != null && reference.longitude != null) {
      const { latitude: y, longitude: x } = reference
      query.set('viewbox', [x - .5, y + .5, x + .5, y - .5].join(','))
    }
    const response = await fetch('https://nominatim.openstreetmap.org/search?' + query, { referrerPolicy: 'origin', signal: AbortSignal.timeout(15000) })
    if (!response.ok) throw new Error()
    const places: { lat: string, lon: string, display_name: string }[] = await response.json()
    const gap = (text: string) => {
      const code = /\b(\d{5})-(\d{3})\b/.exec(text)
      return code ? Math.abs(Number(code[1] + code[2]) - Number(cep)) : Infinity
    }
    return cep ? places.sort((a, b) => gap(a.display_name) - gap(b.display_name))[0] : places[0]
  }
  function place(found: { lat: string, lon: string, display_name: string }, note: string) {
    setLat(Number(found.lat).toFixed(6))
    setLon(Number(found.lon).toFixed(6))
    setShowPin(true)
    setInfo('')
    setSearch(note + found.display_name + '. Confira o marcador e clique no mapa para ajustar.')
  }
  const offline = 'Não foi possível consultar agora. Tente de novo ou marque a posição no mapa.'
  // External lookups run only when a button is pressed.
  async function findAddress() {
    const text = address.current?.value.trim()
    if (!text) { setSearch('Preencha o endereço ou o CEP para localizar no mapa.'); return }
    onBusy(true)
    setSearch('')
    try {
      const found = await geocode({ q: text })
      if (!mounted.current) return
      if (found) place(found, 'Encontrado: ')
      else setSearch('Endereço não encontrado. Informe o CEP ou marque a posição no mapa.')
    } catch { if (mounted.current) setSearch(offline) }
    onBusy(false)
  }
  async function findCep() {
    const digits = cep.replace(/\D/g, '')
    if (digits.length !== 8) { setSearch('Informe um CEP com 8 dígitos.'); return }
    onBusy(true)
    setSearch('')
    try {
      const response = await fetch('https://viacep.com.br/ws/' + digits + '/json/', { referrerPolicy: 'no-referrer', signal: AbortSignal.timeout(15000) })
      if (!response.ok) throw new Error()
      const data: { erro?: unknown, logradouro?: string, bairro?: string, localidade?: string, uf?: string } = await response.json()
      if (!mounted.current) return
      if (data.erro || !data.localidade || !data.uf) { setSearch('CEP não encontrado. Confira os números.'); onBusy(false); return }
      const street = [data.logradouro, number.trim()].filter(Boolean).join(', ')
      const city = data.localidade + ' - ' + data.uf
      if (address.current) {
        address.current.value = [[street, data.bairro].filter(Boolean).join(' - '), city, digits.slice(0, 5) + '-' + digits.slice(5)].filter(Boolean).join(', ')
      }
      if (!services.search) { setSearch('Endereço preenchido pelo CEP.'); onBusy(false); return }
      const area = { city: data.localidade, state: data.uf, country: 'Brasil' }
      let exact = true
      let found = data.logradouro ? await geocode({ ...area, street: [number.trim(), data.logradouro].filter(Boolean).join(' ') }, digits) : undefined
      if (!found && data.logradouro && number.trim()) found = await geocode({ ...area, street: data.logradouro }, digits)
      if (!found) { exact = false; found = await geocode(area) }
      if (!mounted.current) return
      if (found) place(found, exact ? 'Endereço preenchido. Marcador em: ' : 'Endereço preenchido, mas a rua não está no mapa. Marcador aproximado em: ')
      else setSearch('Endereço preenchido pelo CEP. Confira as coordenadas.')
    } catch { if (mounted.current) setSearch(offline) }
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
  return <fieldset disabled={saving}>
    {services.cep && <div className="cep-row">
      <label>CEP<input inputMode="numeric" autoComplete="postal-code" placeholder="00000-000" maxLength={9} readOnly={busy} value={cep}
        onChange={e => setCep(e.target.value.replace(/\D/g, '').slice(0, 8).replace(/^(\d{5})(\d)/, '$1-$2'))}
        onKeyDown={e => { if (e.key === 'Enter') { e.preventDefault(); if (!busy) void findCep() } }} /></label>
      <label>Número<input inputMode="numeric" maxLength={10} readOnly={busy} value={number} onChange={e => setNumber(e.target.value)}
        onKeyDown={e => { if (e.key === 'Enter') { e.preventDefault(); if (!busy) void findCep() } }} /></label>
      <button type="button" disabled={busy} onClick={findCep}><Icon name="search" />{busy ? 'Buscando…' : 'Buscar CEP'}</button>
    </div>}
    <label>Endereço<input name="address" ref={address} defaultValue={entry?.address} readOnly={busy} /></label>
    {services.search && <button type="button" disabled={busy} onClick={findAddress}><Icon name="location" />Localizar endereço{services.map && ' no mapa'}</button>}
    {search && <small role="status">{search}</small>}
    <div className="geo-pair">
      <label>Atraso (min)<input type="number" name="late_minutes" required min="1" max="1439" defaultValue={entry?.late_minutes ?? 10} /></label>
      <label>Possível falta (min)<input type="number" name="absence_minutes" required min="2" max="1440" defaultValue={entry?.absence_minutes ?? 60} /></label>
    </div>
    <small>Minutos após o início previsto. A mudança recalcula os alertas deste local, inclusive em datas anteriores.</small>
    <label className="recipient-permission"><input name="pin" type="checkbox" checked={showPin} disabled={busy}
      onChange={e => { setShowPin(e.target.checked); if (!e.target.checked) setEnabled(false) }} />{services.map ? 'Marcar no mapa' : 'Informar coordenadas'}</label>
    {showPin && <>
      {services.map && <><small>Clique no mapa para posicionar o marcador ou informe as coordenadas.</small>
      <Suspense fallback={<small>Carregando mapa…</small>}>
        <MapCanvas pins={pins} selected={0} reference={reference} onPosition={({ latitude, longitude }) => {
          if (saving || busy) return
          setLat(latitude.toFixed(6)); setLon(longitude.toFixed(6)); setInfo('')
        }} />
      </Suspense></>}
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
