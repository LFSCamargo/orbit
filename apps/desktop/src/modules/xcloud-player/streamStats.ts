// Reads a WebRTC stats report into the diagnostics overlay's numbers.
// Complexity: one pass over the report (a few dozen entries) per second.

type StatEntry = { id: string; type: string } & Record<string, unknown>

/** What `RTCPeerConnection.getStats()` resolves; a Map in tests. */
export interface StatsReportLike {
  forEach(callback: (entry: StatEntry) => void): void
  get(id: string): unknown
}

export interface StreamStats {
  fps: number | null
  width: number | null
  height: number | null
  bitrateMbps: number | null
  framesDropped: number | null
  freezes: number | null
  jitterMs: number | null
  /** Average time a frame waited in the jitter buffer over the last second. */
  bufferMs: number | null
  packetLossPercent: number | null
  roundTripMs: number | null
  codec: string | null
  decoder: string | null
}

/** Counters from the previous read, for per-second rates. */
export interface StatsSample {
  at: number
  bytes: number
  framesDecoded: number
  packetsLost: number
  packetsReceived: number
  bufferDelay: number
  bufferEmitted: number
}

function num(entry: StatEntry | undefined, key: string): number | null {
  const value = entry?.[key]
  return typeof value === 'number' && Number.isFinite(value) ? value : null
}

function str(entry: StatEntry | undefined, key: string): string | null {
  const value = entry?.[key]
  return typeof value === 'string' && value ? value : null
}

const round = (value: number, digits = 1) => {
  const scale = 10 ** digits
  return Math.round(value * scale) / scale
}

/** The video stream's stats, with rates against `previous` (null on the first read). */
export function readStreamStats(
  report: StatsReportLike,
  previous: StatsSample | null,
  now: number,
): { stats: StreamStats; sample: StatsSample } {
  let video: StatEntry | undefined
  let pair: StatEntry | undefined
  let selectedPairId: string | null = null
  report.forEach((entry) => {
    if (entry.type === 'inbound-rtp' && (entry.kind ?? entry.mediaType) === 'video')
      video = entry
    if (entry.type === 'transport') selectedPairId = str(entry, 'selectedCandidatePairId')
    if (entry.type === 'candidate-pair' && entry.nominated && entry.state === 'succeeded')
      pair = entry
  })
  if (selectedPairId) pair = (report.get(selectedPairId) as StatEntry | undefined) ?? pair
  const codecId = str(video, 'codecId')
  const codec = codecId ? (report.get(codecId) as StatEntry | undefined) : undefined

  const sample: StatsSample = {
    at: now,
    bytes: num(video, 'bytesReceived') ?? 0,
    framesDecoded: num(video, 'framesDecoded') ?? 0,
    packetsLost: Math.max(0, num(video, 'packetsLost') ?? 0),
    packetsReceived: num(video, 'packetsReceived') ?? 0,
    bufferDelay: num(video, 'jitterBufferDelay') ?? 0,
    bufferEmitted: num(video, 'jitterBufferEmittedCount') ?? 0,
  }
  const seconds = previous ? (now - previous.at) / 1000 : 0
  const since = previous && seconds > 0 ? previous : null

  const fps =
    num(video, 'framesPerSecond') ??
    (since ? (sample.framesDecoded - since.framesDecoded) / seconds : null)
  const bitrateMbps = since ? ((sample.bytes - since.bytes) * 8) / seconds / 1e6 : null
  const lost = since ? sample.packetsLost - since.packetsLost : 0
  const received = since ? sample.packetsReceived - since.packetsReceived : 0
  const emitted = since ? sample.bufferEmitted - since.bufferEmitted : 0
  const jitter = num(video, 'jitter')
  const rtt = num(pair, 'currentRoundTripTime')
  const mime = str(codec, 'mimeType')

  return {
    sample,
    stats: {
      fps: fps === null ? null : round(Math.max(0, fps)),
      width: num(video, 'frameWidth'),
      height: num(video, 'frameHeight'),
      bitrateMbps: bitrateMbps === null ? null : round(Math.max(0, bitrateMbps)),
      framesDropped: num(video, 'framesDropped'),
      freezes: num(video, 'freezeCount'),
      jitterMs: jitter === null ? null : Math.round(jitter * 1000),
      bufferMs:
        emitted > 0 && since
          ? Math.round(((sample.bufferDelay - since.bufferDelay) / emitted) * 1000)
          : null,
      packetLossPercent:
        since && lost + received > 0
          ? round((Math.max(0, lost) / (lost + received)) * 100)
          : since
            ? 0
            : null,
      roundTripMs: rtt === null ? null : Math.round(rtt * 1000),
      codec: mime ? mime.replace(/^video\//, '') : null,
      decoder: str(video, 'decoderImplementation'),
    },
  }
}

export type StatRating = 'good' | 'warn' | 'bad'

/** How healthy a number is, for the overlay's colours. */
export function rateStat(
  key: 'fps' | 'packetLossPercent' | 'jitterMs' | 'roundTripMs',
  value: number | null,
): StatRating {
  if (value === null) return 'good'
  switch (key) {
    case 'fps':
      return value >= 55 ? 'good' : value >= 40 ? 'warn' : 'bad'
    case 'packetLossPercent':
      return value <= 0.5 ? 'good' : value <= 2 ? 'warn' : 'bad'
    case 'jitterMs':
      return value <= 10 ? 'good' : value <= 30 ? 'warn' : 'bad'
    case 'roundTripMs':
      return value <= 50 ? 'good' : value <= 100 ? 'warn' : 'bad'
  }
}
