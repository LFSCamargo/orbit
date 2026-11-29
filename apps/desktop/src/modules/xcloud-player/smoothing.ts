import type { StreamSmoothing } from '@/types/xcloud'

/** Extra video buffering per mode, in ms; `null` leaves WebRTC's own target. */
export const SMOOTHING_TARGET_MS: Record<StreamSmoothing, number | null> = {
  lowLatency: null,
  balanced: 40,
  smooth: 80,
}

/** This WebView can set a receiver's jitter buffer target. */
export function smoothingSupported(): boolean {
  return (
    typeof RTCRtpReceiver !== 'undefined' &&
    'jitterBufferTarget' in RTCRtpReceiver.prototype
  )
}

/** Sets the video receiver's buffer for `mode`; false when it cannot. */
export function applySmoothing(receiver: RTCRtpReceiver, mode: StreamSmoothing): boolean {
  if (!('jitterBufferTarget' in receiver)) return false
  try {
    receiver.jitterBufferTarget = SMOOTHING_TARGET_MS[mode]
    return true
  } catch {
    return false
  }
}
