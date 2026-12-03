import { useLayoutEffect, type RefObject } from 'react'
import {
  syncLibraryFadeStyles,
  type LibraryFadeChrome,
} from '../lib/libraryViewportFadeDom'

interface FadeTarget {
  grid: HTMLElement
  workspace: Element | null
  fadeKey: string
}

const targets = new Set<FadeTarget>()
let sharedFrame = 0

/**
 * Batched two-phase rAF flush across all mounted grids: phase 1 performs all
 * DOM geometry reads, phase 2 applies all mask style writes so multiple grids
 * never interleave reads and writes (no layout thrashing). O(grids) per frame.
 */
function flushViewportFades() {
  sharedFrame = 0
  if (targets.size === 0) return
  const vh = window.innerHeight
  const footer = document.querySelector('.macos-console-footer')
  const bottomSolid = footer?.getBoundingClientRect().top ?? vh
  const toolbarRects = new Map<Element, DOMRect | null>()

  const reads: Array<{ target: FadeTarget; chrome: LibraryFadeChrome }> = []
  for (const target of targets) {
    let toolbarBox: DOMRect | null = null
    if (target.workspace) {
      if (toolbarRects.has(target.workspace)) {
        toolbarBox = toolbarRects.get(target.workspace) ?? null
      } else {
        const toolbar = target.workspace.querySelector('.library-toolbar')
        toolbarBox = toolbar ? toolbar.getBoundingClientRect() : null
        toolbarRects.set(target.workspace, toolbarBox)
      }
    }
    const gridBox = target.grid.getBoundingClientRect()
    reads.push({
      target,
      chrome: {
        topSolid: toolbarBox?.top ?? 0,
        fadeTop: toolbarBox ? Math.max(toolbarBox.height, 1) : 0,
        bottomSolid,
        gridTop: gridBox.top,
        innerHeight: vh,
      },
    })
  }

  for (const { target, chrome } of reads) {
    target.fadeKey = syncLibraryFadeStyles(target.grid, chrome, target.fadeKey)
  }
}

function scheduleViewportFadeFlush() {
  if (sharedFrame) return
  sharedFrame = requestAnimationFrame(flushViewportFades)
}

/** O(1) per grid per frame: shared rAF batcher, mask on the compositor, no React re-renders. */
export function useLibraryViewportFade(ref: RefObject<HTMLElement | null>) {
  useLayoutEffect(() => {
    const grid = ref.current
    if (!grid) return

    const scroller = grid.closest('.macos-main')
    const workspace = grid.closest('.library-workspace')
    const footer = document.querySelector('.macos-console-footer')
    const target: FadeTarget = { grid, workspace, fadeKey: '' }

    targets.add(target)
    scheduleViewportFadeFlush()
    scroller?.addEventListener('scroll', scheduleViewportFadeFlush, { passive: true })
    addEventListener('resize', scheduleViewportFadeFlush)
    const observer =
      typeof ResizeObserver === 'undefined'
        ? null
        : new ResizeObserver(scheduleViewportFadeFlush)
    observer?.observe(grid)
    // Collapsing or expanding another section moves this grid without
    // resizing it, so watch the workspace too or the mask stays stale.
    if (workspace) observer?.observe(workspace)
    const toolbar = workspace?.querySelector('.library-toolbar')
    if (toolbar) observer?.observe(toolbar)
    if (footer) observer?.observe(footer)

    return () => {
      targets.delete(target)
      if (targets.size === 0 && sharedFrame) {
        cancelAnimationFrame(sharedFrame)
        sharedFrame = 0
      }
      scroller?.removeEventListener('scroll', scheduleViewportFadeFlush)
      removeEventListener('resize', scheduleViewportFadeFlush)
      observer?.disconnect()
      grid.style.webkitMaskImage = ''
      grid.style.maskImage = ''
      grid.style.webkitMaskSize = ''
      grid.style.maskSize = ''
      grid.style.webkitMaskPosition = ''
      grid.style.maskPosition = ''
      grid.style.webkitMaskRepeat = ''
      grid.style.maskRepeat = ''
    }
  }, [ref])
}
