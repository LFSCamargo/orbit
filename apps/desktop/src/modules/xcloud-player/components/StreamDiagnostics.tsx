import { useEffect, useRef, useState } from 'react'
import { clsx } from 'clsx'
import {
  rateStat,
  readStreamStats,
  type StatRating,
  type StatsReportLike,
  type StatsSample,
  type StreamStats,
} from '../streamStats'

const POLL_MS = 1000
const TONE: Record<StatRating, string> = {
  good: 'text-emerald-300',
  warn: 'text-amber-200',
  bad: 'text-rose-300',
}

const dash = (value: number | null, unit = '') =>
  value === null ? '—' : `${value}${unit}`

/** Settings → Xbox → Cloud settings → Diagnostics overlay: the stream's
 * numbers, read once a second. No blur behind it: it sits over the video,
 * and a backdrop filter would cost a GPU pass every frame. */
export function StreamDiagnostics({
  read,
}: {
  read: () => Promise<StatsReportLike | null>
}) {
  const [stats, setStats] = useState<StreamStats | null>(null)
  const readRef = useRef(read)
  readRef.current = read

  useEffect(() => {
    let previous: StatsSample | null = null
    let cancelled = false
    const tick = async () => {
      const report = await readRef.current().catch(() => null)
      if (cancelled || !report) return
      const next = readStreamStats(report, previous, performance.now())
      previous = next.sample
      setStats(next.stats)
    }
    void tick()
    const timer = window.setInterval(() => void tick(), POLL_MS)
    return () => {
      cancelled = true
      window.clearInterval(timer)
    }
  }, [])

  const rows: [string, string, StatRating][] = stats
    ? [
        ['Frame rate', dash(stats.fps, ' fps'), rateStat('fps', stats.fps)],
        [
          'Resolution',
          stats.width && stats.height ? `${stats.width}×${stats.height}` : '—',
          'good',
        ],
        ['Bitrate', dash(stats.bitrateMbps, ' Mb/s'), 'good'],
        ['Dropped frames', dash(stats.framesDropped), 'good'],
        ['Freezes', dash(stats.freezes), stats.freezes ? 'warn' : 'good'],
        ['Jitter', dash(stats.jitterMs, ' ms'), rateStat('jitterMs', stats.jitterMs)],
        ['Buffer', dash(stats.bufferMs, ' ms'), 'good'],
        [
          'Packet loss',
          dash(stats.packetLossPercent, '%'),
          rateStat('packetLossPercent', stats.packetLossPercent),
        ],
        [
          'Round trip',
          dash(stats.roundTripMs, ' ms'),
          rateStat('roundTripMs', stats.roundTripMs),
        ],
        [
          'Codec',
          stats.decoder
            ? `${stats.codec ?? '—'} · ${stats.decoder}`
            : (stats.codec ?? '—'),
          'good',
        ],
      ]
    : []

  return (
    <dl
      aria-label="Stream diagnostics"
      className="pointer-events-none absolute left-4 top-4 z-10 m-0 grid grid-cols-[auto_auto] gap-x-4 gap-y-0.5 rounded-xl bg-black/70 px-3.5 py-2.5 font-mono text-[12px] leading-5 text-white/70"
    >
      {stats ? (
        rows.map(([label, value, rating]) => (
          <div key={label} className="contents">
            <dt>{label}</dt>
            <dd className={clsx('m-0 text-right tabular-nums', TONE[rating])}>{value}</dd>
          </div>
        ))
      ) : (
        <div className="contents">
          <dt>Diagnostics</dt>
          <dd className="m-0 text-right">waiting for video</dd>
        </div>
      )}
    </dl>
  )
}
