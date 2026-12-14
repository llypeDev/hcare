import { useRef, useState } from 'react'
import { Camera01, Phone, UploadCloud01 } from '@untitledui/icons'
import { Avatar, Icon } from './ui'
import { photoUrl, type Entry } from './catalog'

function PhoneLink({ phone }: { phone?: string }) {
  return phone ? <a href={'tel:' + phone.replace(/[^+\d]/g, '')}><Phone width={16} height={16} />{phone}</a>
    : <span className="no-phone">Telefone não informado</span>
}

export function ProfessionalCards({ entries, onEdit }: { entries: Entry[], onEdit?: (entry: Entry) => void }) {
  return <ul className="people-cards">
    {entries.map(entry => <li key={entry.id}>
      <div className="profile-summary">
        <Avatar name={entry.name} photo={photoUrl(entry)} />
        <div>
          <h3>{entry.name}</h3>
          <p>{entry.role || 'Função não informada'}</p>
        </div>
      </div>
      <PhoneLink phone={entry.phone} />
      <footer><code>#{entry.id}</code>
        {onEdit && <button type="button" className="subtle" aria-label={'Editar ' + entry.name + ', código ' + entry.id}
          onClick={() => onEdit(entry)}><Icon name="edit" size={16} />Editar</button>}
      </footer>
    </li>)}
  </ul>
}

// Only a small, square JPEG leaves the browser. The original file is never uploaded.
async function preparePhoto(file: File) {
  if (!['image/jpeg', 'image/png', 'image/webp'].includes(file.type)) throw new Error('Selecione uma foto JPG, PNG ou WebP.')
  if (file.size > 10 * 1024 ** 2) throw new Error('A foto deve ter até 10 MB.')
  const image = await createImageBitmap(file)
  try {
    const side = Math.min(image.width, image.height)
    const canvas = document.createElement('canvas')
    const size = Math.min(side, 384)
    canvas.width = canvas.height = size
    const context = canvas.getContext('2d')!
    context.fillStyle = 'white'
    context.fillRect(0, 0, size, size)
    context.drawImage(image, (image.width - side) / 2, (image.height - side) / 2, side, side, 0, 0, size, size)
    return canvas.toDataURL('image/jpeg', .9)
  } finally { image.close() }
}

export function PhotoPicker({ entry, disabled, onBusy }: {
  entry: Entry | null, disabled: boolean, onBusy: (busy: boolean) => void
}) {
  const file = useRef<HTMLInputElement>(null)
  const [draft, setDraft] = useState<string>()
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const preview = draft ?? (entry && photoUrl(entry))
  async function change(image: File) {
    setBusy(true)
    onBusy(true)
    setError('')
    try { setDraft(await preparePhoto(image)) }
    catch (e) { setError(e instanceof DOMException ? 'Não foi possível ler a foto.' : (e as Error).message) }
    finally { setBusy(false); onBusy(false) }
  }
  return <section className="photo-picker" aria-label="Foto do profissional">
    {preview ? <img src={preview} alt="Prévia da foto" /> : <span><Camera01 width={24} height={24} /></span>}
    <div>
      <input hidden type="file" ref={file} accept="image/jpeg,image/png,image/webp" aria-label="Selecionar foto"
        disabled={disabled || busy} onChange={e => {
          const image = e.target.files?.[0]
          if (image) void change(image)
          e.target.value = ''
        }} />
      {draft !== undefined && <input type="hidden" name="photo" value={draft.split(',')[1] ?? ''} />}
      <div className="actions">
        <button type="button" disabled={disabled || busy} onClick={() => file.current?.click()}>
          <UploadCloud01 width={17} height={17} />{busy ? 'Preparando…' : preview ? 'Trocar foto' : 'Adicionar foto'}
        </button>
        {preview && <button type="button" disabled={disabled || busy} className="subtle danger-text"
          onClick={() => { setDraft(''); setError('') }}>Remover foto</button>}
      </div>
      {error ? <small role="alert">{error}</small> : <small>JPG, PNG ou WebP de até 10 MB.</small>}
    </div>
  </section>
}
