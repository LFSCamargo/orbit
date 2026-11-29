import { afterEach, describe, expect, it, vi } from 'vitest'
import { applySmoothing, SMOOTHING_TARGET_MS, smoothingSupported } from '../smoothing'

afterEach(() => vi.unstubAllGlobals())

describe('smoothing', () => {
  it('leaves Low latency to WebRTC and buffers more for Balanced and Smooth', () => {
    expect(SMOOTHING_TARGET_MS).toEqual({ lowLatency: null, balanced: 40, smooth: 80 })
  })

  it('sets the receiver buffer when the WebView supports it', () => {
    const receiver = { jitterBufferTarget: null as number | null } as RTCRtpReceiver
    expect(applySmoothing(receiver, 'smooth')).toBe(true)
    expect(receiver.jitterBufferTarget).toBe(80)
    expect(applySmoothing(receiver, 'lowLatency')).toBe(true)
    expect(receiver.jitterBufferTarget).toBeNull()
  })

  it('reports a WebView without a buffer setting', () => {
    expect(applySmoothing({} as RTCRtpReceiver, 'smooth')).toBe(false)
    vi.stubGlobal('RTCRtpReceiver', class {})
    expect(smoothingSupported()).toBe(false)
    vi.stubGlobal(
      'RTCRtpReceiver',
      class {
        jitterBufferTarget = null
        static {
          Object.defineProperty(this.prototype, 'jitterBufferTarget', {
            value: null,
            writable: true,
          })
        }
      },
    )
    expect(smoothingSupported()).toBe(true)
  })

  it('survives a receiver that refuses the value', () => {
    const receiver = {} as RTCRtpReceiver
    Object.defineProperty(receiver, 'jitterBufferTarget', {
      get: () => null,
      set: () => {
        throw new RangeError('out of range')
      },
    })
    expect(applySmoothing(receiver, 'balanced')).toBe(false)
  })
})
