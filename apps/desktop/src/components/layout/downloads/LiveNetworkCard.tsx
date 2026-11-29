import { useNetworkStats } from '@/hooks/useNetworkStats'
import { NetworkCard } from './NetworkCard'

/** Isolates 1Hz `network-stats` updates so the surrounding downloads sidebar does not re-render. */
export function LiveNetworkCard() {
  const { stats, samples } = useNetworkStats()
  return <NetworkCard stats={stats} samples={samples} />
}
