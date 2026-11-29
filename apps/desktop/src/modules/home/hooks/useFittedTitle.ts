import { useLayoutEffect, useRef } from 'react'

/** Measure at the viewport-relative preferred size; shrink only when needed. */
export function useFittedTitle(title: string) {
  const ref = useRef<HTMLHeadingElement>(null)
  useLayoutEffect(() => {
    const element = ref.current
    if (!element) return
    let disposed = false
    let lastParentWidth = element.parentElement?.clientWidth ?? -1

    const fit = () => {
      if (disposed) return
      element.style.fontSize = 'max(36px, 4.2vw)'
      const preferred = parseFloat(getComputedStyle(element).fontSize)
      const clientWidth = element.clientWidth
      const scrollWidth = element.scrollWidth
      if (!clientWidth || scrollWidth <= clientWidth) return

      // Seed binary search with a proportional estimate to cut layout reflows
      // from 12 probes down to ~4-6 while preserving kerning accuracy.
      const estimate = preferred * (clientWidth / scrollWidth)
      let low = 0
      let high = preferred
      element.style.fontSize = `${estimate}px`
      if (element.scrollWidth <= element.clientWidth) {
        low = estimate
        const upperProbe = Math.min(preferred, estimate * 1.15)
        element.style.fontSize = `${upperProbe}px`
        if (element.scrollWidth <= element.clientWidth) low = upperProbe
        else high = upperProbe
      } else {
        high = estimate
        const lowerProbe = Math.max(0, estimate * 0.85)
        element.style.fontSize = `${lowerProbe}px`
        if (element.scrollWidth <= element.clientWidth) low = lowerProbe
        else high = lowerProbe
      }

      for (let step = 0; step < 8 && high - low > 0.5; step++) {
        const size = (low + high) / 2
        element.style.fontSize = `${size}px`
        if (element.scrollWidth <= element.clientWidth) low = size
        else high = size
      }
      element.style.fontSize = `${low}px`
    }

    const fitIfResized = () => {
      const nextWidth = element.parentElement?.clientWidth ?? -1
      if (nextWidth === lastParentWidth) return
      lastParentWidth = nextWidth
      fit()
    }

    fit()
    const observer =
      typeof ResizeObserver !== 'undefined' ? new ResizeObserver(fitIfResized) : null
    if (element.parentElement) observer?.observe(element.parentElement)
    window.addEventListener('resize', fitIfResized)
    if (document.fonts && document.fonts.status !== 'loaded') {
      void document.fonts.ready.then(fit)
    }
    return () => {
      disposed = true
      observer?.disconnect()
      window.removeEventListener('resize', fitIfResized)
    }
  }, [title])
  return ref
}
