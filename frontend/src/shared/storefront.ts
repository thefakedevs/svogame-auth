import { createContext, useContext, useEffect, useState } from 'react'
import { request } from '../api/http'

// The backend is authoritative. Never render a purchase action before a successful check.
export const StorefrontContext = createContext(false)

export function useStorefront() {
  return useContext(StorefrontContext)
}

export function useStorefrontAvailability() {
  const [available, setAvailable] = useState<boolean | undefined>()
  useEffect(() => {
    const controller = new AbortController()
    const timer = window.setTimeout(() => controller.abort(), 5000)
    let active = true
    request<{ enabled: boolean }>('/api/meta/shop', { cache: 'no-store', signal: controller.signal })
      .then((config) => { if (active) setAvailable(config.enabled === true) })
      .catch(() => { if (active) setAvailable(false) })
      .finally(() => window.clearTimeout(timer))
    return () => {
      active = false
      window.clearTimeout(timer)
      controller.abort()
    }
  }, [])
  return available
}
