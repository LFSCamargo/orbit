import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createXcloudPeer } from '../xcloudPeer'

class FakeDataChannel {
  label: string
  readyState: RTCDataChannelState = 'open'
  binaryType: BinaryType = 'blob'
  onopen: ((ev: Event) => void) | null = null
  onmessage: ((ev: MessageEvent) => void) | null = null
  onclose: ((ev: Event) => void) | null = null
  onerror: ((ev: Event) => void) | null = null
  sent: Array<string | Uint8Array> = []

  constructor(label: string) {
    this.label = label
  }

  send(data: string | Uint8Array) {
    this.sent.push(data)
  }
}

class FakePeerConnection {
  static instances: FakePeerConnection[] = []
  connectionState: RTCPeerConnectionState = 'connected'
  iceGatheringState: RTCIceGatheringState = 'gathering'
  ontrack: ((ev: RTCTrackEvent) => void) | null = null
  onicecandidate: ((ev: RTCPeerConnectionIceEvent) => void) | null = null
  onconnectionstatechange: (() => void) | null = null
  channels = new Map<string, FakeDataChannel>()
  listeners = new Map<string, Set<EventListener>>()
  closed = false

  constructor() {
    FakePeerConnection.instances.push(this)
  }

  addTransceiver() {
    return {} as RTCRtpTransceiver
  }

  createDataChannel(label: string) {
    const channel = new FakeDataChannel(label)
    this.channels.set(label, channel)
    return channel as unknown as RTCDataChannel
  }

  addEventListener(type: string, listener: EventListener) {
    let set = this.listeners.get(type)
    if (!set) {
      set = new Set()
      this.listeners.set(type, set)
    }
    set.add(listener)
  }

  removeEventListener(type: string, listener: EventListener) {
    this.listeners.get(type)?.delete(listener)
  }

  close() {
    this.closed = true
    this.connectionState = 'closed'
    // Simulate browsers firing connectionstatechange synchronously/after close.
    this.onconnectionstatechange?.()
  }
}

class FakeMediaStream {
  getTracks() {
    return []
  }
  addTrack() {}
}

describe('createXcloudPeer lifecycle safety', () => {
  beforeEach(() => {
    vi.useFakeTimers()
    FakePeerConnection.instances = []
    vi.stubGlobal('RTCPeerConnection', FakePeerConnection)
    vi.stubGlobal('MediaStream', FakeMediaStream)
    vi.stubGlobal('RTCRtpReceiver', { getCapabilities: () => null })
  })

  afterEach(() => {
    vi.useRealTimers()
    vi.unstubAllGlobals()
    vi.restoreAllMocks()
  })

  it('guards HandshakeAck against duplicate acks so 60Hz input intervals do not leak', () => {
    const video = document.createElement('video')
    const setIntervalSpy = vi.spyOn(window, 'setInterval')
    const onEnded = vi.fn()
    const peer = createXcloudPeer(video, { onEnded })
    const pc = FakePeerConnection.instances[0]!
    const messages = pc.channels.get('message')!

    const ack = { data: JSON.stringify({ type: 'HandshakeAck' }) } as MessageEvent
    messages.onmessage?.(ack)
    const intervalsAfterFirst = setIntervalSpy.mock.calls.length
    expect(intervalsAfterFirst).toBe(2) // stall check + 60Hz input

    // Duplicate HandshakeAck must NOT start another pair of intervals.
    messages.onmessage?.(ack)
    expect(setIntervalSpy.mock.calls.length).toBe(intervalsAfterFirst)

    peer.close()
  })

  it('detaches handlers before pc.close(), cancels video frame callbacks, and cleans ICE gathering', async () => {
    const video = document.createElement('video') as HTMLVideoElement & {
      requestVideoFrameCallback: (cb: VideoFrameRequestCallback) => number
      cancelVideoFrameCallback: (handle: number) => void
    }
    const cancelFrame = vi.fn()
    video.requestVideoFrameCallback = vi.fn(() => 42)
    video.cancelVideoFrameCallback = cancelFrame

    const onEnded = vi.fn()
    const peer = createXcloudPeer(video, { onEnded })
    const pc = FakePeerConnection.instances[0]!
    const messages = pc.channels.get('message')!
    const input = pc.channels.get('input')!

    messages.onmessage?.({
      data: JSON.stringify({ type: 'HandshakeAck' }),
    } as MessageEvent)
    expect(video.requestVideoFrameCallback).toHaveBeenCalledTimes(1)

    const icePromise = peer.localCandidates()
    expect(pc.listeners.get('icegatheringstatechange')?.size).toBe(1)

    peer.close()

    // pc.close() triggered onconnectionstatechange only if still attached: must NOT fire onEnded.
    expect(onEnded).not.toHaveBeenCalled()
    expect(pc.onconnectionstatechange).toBeNull()
    expect(messages.onmessage).toBeNull()
    expect(input.onmessage).toBeNull()
    expect(cancelFrame).toHaveBeenCalledWith(42)
    expect(pc.listeners.get('icegatheringstatechange')?.size ?? 0).toBe(0)

    // Pending localCandidates promise settles cleanly when closed.
    await expect(icePromise).resolves.toEqual([])
  })
})
