'use client'

import { useEffect, useState } from 'react'
import { EyeIcon } from '@/components/ui/icons'
import { formatCount } from './PostStats'

const CACHE_TTL_MS = 30_000

let cached: {
  promise: Promise<Record<string, number> | null>
  expiresAt: number
} | null = null

/** One request for every card on the page, refreshed after a short TTL and cleared on failure. */
function loadViews(): Promise<Record<string, number> | null> {
  const now = Date.now()
  if (cached && cached.expiresAt > now) return cached.promise

  const promise = fetch('/api/blog/stats')
    .then((response) => {
      if (!response.ok) throw new Error(`HTTP ${response.status}`)
      return response.json() as Promise<Record<string, number>>
    })
    .catch(() => {
      if (cached?.promise === promise) cached = null
      return null
    })

  cached = { promise, expiresAt: now + CACHE_TTL_MS }
  return promise
}

export function BlogViewCount({ slug }: { slug: string }) {
  const [views, setViews] = useState<number | null>(null)
  useEffect(() => {
    let active = true
    loadViews().then((all) => {
      if (active && all) setViews(all[slug] ?? 0)
    })
    return () => {
      active = false
    }
  }, [slug])
  return (
    <span className="inline-flex items-center gap-1.5">
      <EyeIcon className="h-3.5 w-3.5" />
      {views === null ? '—' : formatCount(views)}
      <span className="sr-only"> views</span>
    </span>
  )
}
