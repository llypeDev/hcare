import { createContext } from 'react'

export const offline = { cep: false, search: false, map: false, zoom: 13 }
export const LocationServices = createContext(offline)
