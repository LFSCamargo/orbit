import { describe, expect, it } from 'vitest'
import { rateStat, readStreamStats } from '../streamStats'

type Entry = { id: string; type: string } & Record<string, unknown>

function report(entries: Entry[]) {
  return new Map(entries.map((entry) => [entry.id, entry]))
}

function sample(overrides: Record<string, unknown>) {
  return report([
    {
      id: 'video',
      type: 'inbound-rtp',
      kind: 'video',
      codecId: 'codec',
      frameWidth: 1920,
      frameHeight: 1080,
      framesDropped: 3,
      freezeCount: 1,
      jitter: 0.004,
      decoderImplementation: 'VideoToolbox',
      ...overrides,
    },
    { id: 'codec', type: 'codec', mimeType: 'video/H264' },
    { id: 'transport', type: 'transport', selectedCandidatePairId: 'pair' },
    { id: 'pair', type: 'candidate-pair', currentRoundTripTime: 0.024 },
    {
      id: 'stale',
      type: 'candidate-pair',
      nominated: true,
      state: 'succeeded',
      currentRoundTripTime: 0.5,
    },
    { id: 'audio', type: 'inbound-rtp', kind: 'audio', bytesReceived: 999_999 },
  ])
}

describe('readStreamStats', () => {
  it('reads the video stream, its codec and the selected candidate pair', () => {
    const { stats } = readStreamStats(sample({ framesPerSecond: 59.94 }), null, 0)
    expect(stats).toMatchObject({
      fps: 59.9,
      width: 1920,
      height: 1080,
      framesDropped: 3,
      freezes: 1,
      jitterMs: 4,
      roundTripMs: 24,
      codec: 'H264',
      decoder: 'VideoToolbox',
    })
    // Rates need a second read.
    expect(stats.bitrateMbps).toBeNull()
    expect(stats.packetLossPercent).toBeNull()
    expect(stats.bufferMs).toBeNull()
  })

  it('works out bitrate, loss, buffer and frame rate between two reads', () => {
    const first = readStreamStats(
      sample({
        bytesReceived: 1_000_000,
        framesDecoded: 100,
        packetsReceived: 1000,
        packetsLost: 0,
        jitterBufferDelay: 2,
        jitterBufferEmittedCount: 100,
      }),
      null,
      1000,
    )
    const { stats } = readStreamStats(
      sample({
        bytesReceived: 3_500_000,
        framesDecoded: 160,
        packetsReceived: 1990,
        packetsLost: 10,
        jitterBufferDelay: 4.4,
        jitterBufferEmittedCount: 160,
      }),
      first.sample,
      2000,
    )
    expect(stats.bitrateMbps).toBe(20)
    expect(stats.fps).toBe(60)
    expect(stats.packetLossPercent).toBe(1)
    expect(stats.bufferMs).toBe(40)
  })

  it('falls back to a nominated pair and leaves what WebKit omits empty', () => {
    const { stats } = readStreamStats(
      report([
        { id: 'video', type: 'inbound-rtp', mediaType: 'video' },
        {
          id: 'pair',
          type: 'candidate-pair',
          nominated: true,
          state: 'succeeded',
          currentRoundTripTime: 0.031,
        },
      ]),
      null,
      0,
    )
    expect(stats).toMatchObject({
      roundTripMs: 31,
      fps: null,
      width: null,
      freezes: null,
      codec: null,
      decoder: null,
    })
  })

  it('reads nothing from a report without video', () => {
    const { stats } = readStreamStats(report([]), null, 0)
    expect(Object.values(stats).every((value) => value === null)).toBe(true)
  })
})

describe('rateStat', () => {
  it('colours the numbers that make a stream stutter', () => {
    expect(rateStat('fps', 60)).toBe('good')
    expect(rateStat('fps', 45)).toBe('warn')
    expect(rateStat('fps', 30)).toBe('bad')
    expect(rateStat('packetLossPercent', 3)).toBe('bad')
    expect(rateStat('jitterMs', 20)).toBe('warn')
    expect(rateStat('roundTripMs', 40)).toBe('good')
    expect(rateStat('roundTripMs', null)).toBe('good')
  })
})
