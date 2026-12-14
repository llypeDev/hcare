export type CatalogKind = 'professionals' | 'locations'
export type Entry = {
  id: number, name: string, phone?: string, role?: string, address?: string, photo_version?: number,
  latitude?: number, longitude?: number, radius_m?: number, late_minutes?: number, absence_minutes?: number,
}

export async function loadCatalog(kind: CatalogKind, signal: AbortSignal): Promise<Entry[]> {
  const response = await fetch('/api/catalog/' + kind, { signal })
  if (!response.ok) throw new Error('Não foi possível carregar os cadastros.')
  return response.json()
}

export function photoUrl({ id, photo_version }: Pick<Entry, 'id' | 'photo_version'>) {
  return photo_version == null ? undefined : '/api/catalog/professionals/' + id + '/photo?v=' + photo_version
}
