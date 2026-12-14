import { LocationServices } from './locationServices'
import { useContext, useEffect, useRef, useState } from 'react'
import L from 'leaflet'
import 'leaflet/dist/leaflet.css'
import type { Entry } from './catalog'
import { Icon } from './ui'

type Position = { latitude: number, longitude: number }
type Site = Entry & Position
type Pin = Position & { id: number, name: string, radius_m?: number }
const hasPosition = (e: Entry): e is Site => e.latitude != null && e.longitude != null

function pinIcon(selected: boolean) {
  return L.divIcon({
    className: selected ? 'site-pin selected' : 'site-pin',
    iconSize: [30, 36], iconAnchor: [15, 35], tooltipAnchor: [0, -32],
    html: '<svg viewBox="0 0 32 38" aria-hidden="true"><path d="M16 36C14 34 2 23 2 16a14 14 0 1 1 28 0c0 7-12 18-14 20Z" stroke="white" stroke-width="2" fill="currentColor"/><circle cx="16" cy="16" r="5" fill="white"/></svg>',
  })
}

export function MapCanvas({ pins, selected, onSelect, onPosition, reference }: {
  pins: Pin[], selected?: number, onSelect?: (id: number) => void, onPosition?: (point: Position) => void, reference?: Entry,
}) {
  const { zoom } = useContext(LocationServices)
  const canvas = useRef<HTMLDivElement>(null)
  const map = useRef<L.Map | null>(null)
  const [failed, setFailed] = useState(false)
  const [retry, setRetry] = useState(0)
  const [reset, setReset] = useState(0)
  const prevBounds = useRef('')
  const mapClick = useRef(false)
  const pick = useRef(onPosition)
  pick.current = onPosition

  useEffect(() => {
    const element = canvas.current!
    // A zoom transition can outlive the map when switching back to the list.
    const view = L.map(element, { zoomAnimation: false, scrollWheelZoom: false, attributionControl: false, minZoom: 2, maxZoom: 19 })
    map.current = view
    L.control.attribution({ prefix: false }).addTo(view)
    L.tileLayer('https://tile.openstreetmap.org/{z}/{x}/{y}.png', {
      attribution: '&copy; <a href="https://www.openstreetmap.org/copyright" target="_blank" rel="noopener noreferrer">OpenStreetMap</a>',
      maxZoom: 19,
    }).on('tileerror', () => setFailed(true)).addTo(view)
    view.on('click', e => {
      if (!pick.current) return
      mapClick.current = true
      pick.current({ latitude: e.latlng.lat, longitude: e.latlng.wrap().lng })
    })
    const observer = new ResizeObserver(() => view.invalidateSize())
    observer.observe(element)
    return () => { observer.disconnect(); view.remove(); map.current = null; prevBounds.current = '' }
  }, [retry])

  useEffect(() => {
    const view = map.current!
    const layer = L.layerGroup().addTo(view)
    const bounds = L.latLngBounds([])
    for (const pin of pins) {
      const point = L.latLng(pin.latitude, pin.longitude)
      bounds.extend(point)
      const focus = selected === pin.id
      if (focus && pin.radius_m) {
        L.circle(point, { radius: pin.radius_m, color: '#6941c6', weight: 1.5, fillOpacity: .12, interactive: false }).addTo(layer)
      }
      const label = document.createElement('span')
      label.textContent = pin.name
      const marker = L.marker(point, { icon: pinIcon(focus), title: pin.name, alt: pin.name,
        keyboard: !!onSelect, zIndexOffset: focus ? 500 : 0 }).addTo(layer)
      if (onSelect) {
        marker.bindTooltip(label, { direction: 'top' }).on('click', () => onSelect(pin.id))
        if (focus) marker.openTooltip()
      }
    }
    const target = pins.find(p => p.id === selected)
    const key = [reset, selected, bounds.isValid() ? bounds.toBBoxString() : ''].join(':')
    if (key !== prevBounds.current) {
      if (!bounds.isValid()) {
        if (reference && hasPosition(reference)) view.setView([reference.latitude, reference.longitude], zoom)
        else view.setView([-14.2, -51.9], 4)
      } else if (target) {
        if (!mapClick.current) view.setView([target.latitude, target.longitude], zoom)
      } else {
        // Keep the full pin above its anchor and clear of the top controls.
        view.fitBounds(bounds, { paddingTopLeft: [40, 90], paddingBottomRight: [40, 26], maxZoom: zoom })
      }
    }
    mapClick.current = false
    prevBounds.current = key
    return () => { layer.remove() }
  }, [pins, selected, onSelect, reset, retry, reference, zoom])

  return <div className={'map-frame' + (onPosition ? ' placement' : '')}>
    <div ref={canvas} className="map-canvas" role="region" aria-label={onPosition ? 'Marcar posição' : 'Mapa dos locais de atendimento'} />
    {!onPosition && pins.length > 0 && <button type="button" className="fit-sites" onClick={() => {
      onSelect?.(-1); setReset(n => n + 1)
    }}>Ver todos</button>}
    {failed && <div className="map-error" role="status">Falha ao carregar o mapa.
      <button type="button" onClick={() => { setFailed(false); setRetry(n => n + 1) }}>Tentar novamente</button>
    </div>}
  </div>
}

export default function LocationMap({ entries, onEdit }: { entries: Entry[], onEdit: (entry: Entry) => void }) {
  const [picked, setPicked] = useState(-1)
  const pins = entries.filter(hasPosition)
  const selected = pins.find(p => p.id === picked)
  const list = useRef<HTMLDivElement>(null)
  useEffect(() => {
    list.current?.querySelector('[aria-pressed=true]')?.scrollIntoView({ block: 'nearest' })
  }, [selected])
  return <div className="site-browser">
    <div className="site-index">
      <strong>{pins.length} de {entries.length} no mapa</strong>
      <div ref={list}>
        {entries.map(site => <div key={site.id} className="site-row">
          <button type="button" className="site-link" aria-pressed={selected?.id === site.id}
            onClick={() => hasPosition(site) ? setPicked(site.id) : onEdit(site)}>
            <Icon name="location" size={18} />
            <span>{site.name}<small>{site.address || 'Sem endereço'}</small>
              {!hasPosition(site) && <span className="unplaced">Marcar no mapa</span>}
              {selected?.id === site.id && site.radius_m && <small>Raio de {site.radius_m} m</small>}
            </span>
          </button>
          <button type="button" className="subtle square" aria-label={'Editar ' + site.name} onClick={() => onEdit(site)}><Icon name="edit" size={17} /></button>
        </div>)}
      </div>
    </div>
    <MapCanvas pins={pins} selected={selected?.id} onSelect={setPicked} />
  </div>
}
