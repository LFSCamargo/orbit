import { afterEach, expect, it } from 'vitest'
import { FocusManager } from '../FocusManager'

afterEach(() => {
  document.body.replaceChildren()
})

/** A button placed at a fixed viewport box (jsdom has no layout). */
function place(
  manager: FocusManager,
  id: string,
  box: { x: number; y: number; w?: number; h?: number },
  parent: HTMLElement = document.body,
) {
  const element = document.createElement('button')
  element.dataset.focusId = id
  const { x, y, w = 100, h = 40 } = box
  element.getBoundingClientRect = () =>
    ({
      left: x,
      top: y,
      right: x + w,
      bottom: y + h,
      width: w,
      height: h,
      x,
      y,
      toJSON: () => ({}),
    }) as DOMRect
  parent.append(element)
  manager.register({ id, element, group: 'page', order: 0 })
  return element
}

it('moves real DOM focus with the controller so screen readers follow it', () => {
  const manager = new FocusManager()
  const first = place(manager, 'first', { x: 0, y: 0 })
  const second = place(manager, 'second', { x: 0, y: 100 })
  manager.setFocus('first', { scroll: false })
  expect(document.activeElement).toBe(first)
  manager.move('down')
  expect(manager.getFocusedId()).toBe('second')
  expect(document.activeElement).toBe(second)
})

it('does not pull the caret out of a text field on a passive focus change', () => {
  const manager = new FocusManager()
  place(manager, 'card', { x: 0, y: 0 })
  const input = document.createElement('input')
  document.body.append(input)
  input.focus()
  manager.setFocus('card', { scroll: false })
  expect(manager.getFocusedId()).toBe('card')
  expect(document.activeElement).toBe(input)
})

it('skips controls that are hidden from assistive technology', () => {
  const manager = new FocusManager()
  place(manager, 'top', { x: 0, y: 0 })
  const hidden = document.createElement('div')
  hidden.setAttribute('aria-hidden', 'true')
  document.body.append(hidden)
  place(manager, 'behind-modal', { x: 0, y: 60 }, hidden)
  place(manager, 'below', { x: 0, y: 200 })
  manager.setFocus('top', { scroll: false })
  manager.move('down')
  expect(manager.getFocusedId()).toBe('below')
})

it('stays in the scrolled pane instead of jumping to the fixed toolbar', () => {
  // Regression: opening the details edit form scrolled Edit away and D-pad
  // down landed on the top navigation.
  const manager = new FocusManager()
  place(manager, 'toolbar-home', { x: 0, y: 10 })
  const main = document.createElement('div')
  main.style.overflowY = 'auto'
  main.getBoundingClientRect = () =>
    ({ left: 0, top: 80, right: 1024, bottom: 768, width: 1024, height: 688 }) as DOMRect
  document.body.append(main)
  place(manager, 'details-edit', { x: 0, y: -400 }, main)
  place(manager, 'form-field', { x: 0, y: 160 }, main)
  manager.setFocus('details-edit', { scroll: false })
  manager.move('down')
  expect(manager.getFocusedId()).toBe('form-field')
})

it('picks up from what is on screen after the stick scrolled focus away', () => {
  const manager = new FocusManager()
  place(manager, 'scrolled-away', { x: 0, y: -900 })
  place(manager, 'visible-top', { x: 0, y: 120 })
  place(manager, 'visible-bottom', { x: 0, y: 400 })
  manager.setFocus('scrolled-away', { scroll: false })
  manager.move('down')
  expect(manager.getFocusedId()).toBe('visible-top')
  manager.setFocus('scrolled-away', { scroll: false })
  manager.move('up')
  expect(manager.getFocusedId()).toBe('visible-bottom')
})

it('tells only the controls that gain or lose focus', () => {
  // Regression: every focusable was called on every move, O(n) per step.
  const manager = new FocusManager()
  place(manager, 'a', { x: 0, y: 0 })
  place(manager, 'b', { x: 0, y: 100 })
  place(manager, 'c', { x: 0, y: 200 })
  const calls: string[] = []
  for (const id of ['a', 'b', 'c']) {
    manager.subscribeId(id, (focused) => calls.push(`${id}:${focused}`))
  }
  expect(calls).toEqual(['a:true', 'b:false', 'c:false'])
  calls.length = 0

  manager.setFocus('b', { scroll: false })
  expect(calls).toEqual(['a:false', 'b:true'])
  calls.length = 0
  manager.setFocus('b', { scroll: false })
  expect(calls).toEqual([])

  // Losing the focused control to unregister still updates its fallback.
  manager.unregister('b')
  expect(calls).toEqual(['b:false', `${manager.getFocusedId()}:true`])
})

it('skips hidden controls without measuring every one in the wrong direction', () => {
  const manager = new FocusManager()
  place(manager, 'here', { x: 0, y: 100 })
  const above = place(manager, 'above', { x: 0, y: 0 })
  place(manager, 'below', { x: 0, y: 200 })
  let checks = 0
  above.checkVisibility = () => {
    checks += 1
    return true
  }
  manager.setFocus('here', { scroll: false })
  manager.move('down')
  expect(manager.getFocusedId()).toBe('below')
  expect(checks).toBe(0)
})

it('does not skip a two-column row between full-width buttons in an overlay', () => {
  // Regression: in the quick menu during cloud play, pressing down from Continue
  // or up from Quit Orbit skipped Stop game / Back to Orbit because center-to-center
  // horizontal distance penalized half-width columns more than the farther full-width button.
  const manager = new FocusManager()
  place(manager, 'continue', { x: 24, y: 0, w: 752, h: 78 })
  place(manager, 'stop', { x: 24, y: 88, w: 371, h: 78 })
  place(manager, 'back-to-orbit', { x: 405, y: 88, w: 371, h: 78 })
  place(manager, 'quit', { x: 24, y: 194, w: 752, h: 60 })

  manager.setFocus('continue', { scroll: false })
  manager.move('down')
  expect(manager.getFocusedId()).toBe('stop')

  manager.move('right')
  expect(manager.getFocusedId()).toBe('back-to-orbit')

  manager.move('down')
  expect(manager.getFocusedId()).toBe('quit')

  manager.move('up')
  expect(manager.getFocusedId()).toBe('stop')

  manager.move('up')
  expect(manager.getFocusedId()).toBe('continue')
})

it('falls back to first enabled node in popFocus when previous focus was removed or disabled', () => {
  const manager = new FocusManager()
  place(manager, 'first', { x: 0, y: 0 })
  const opener = place(manager, 'opener', { x: 0, y: 80 })
  place(manager, 'modal-btn', { x: 0, y: 160 })

  manager.setFocus('opener', { scroll: false })
  manager.pushFocus('modal-btn')
  expect(manager.getFocusedId()).toBe('modal-btn')

  // Opener unmounts while modal is open.
  manager.unregister('opener')
  opener.remove()
  manager.popFocus()
  expect(manager.getFocusedId()).toBe('first')

  // Disabled opener also falls back rather than leaving focus stuck.
  const disabledOpener = place(manager, 'disabled-opener', { x: 0, y: 240 })
  manager.setFocus('disabled-opener', { scroll: false })
  manager.pushFocus('modal-btn')
  manager.register({
    id: 'disabled-opener',
    element: disabledOpener,
    group: 'page',
    order: 2,
    disabled: true,
  })
  manager.popFocus()
  expect(manager.getFocusedId()).toBe('first')
})

it('picks the lowest-order remaining sibling in the same group when unregistering the focused node', () => {
  const manager = new FocusManager()
  const make = (id: string, group: string, order: number) => {
    const element = document.createElement('button')
    document.body.append(element)
    manager.register({ id, element, group, order })
  }
  make('other-0', 'nav', 0)
  make('grid-5', 'grid', 5)
  make('grid-2', 'grid', 2)
  make('grid-3', 'grid', 3)
  manager.setFocus('grid-2', { scroll: false })
  manager.unregister('grid-2')
  expect(manager.getFocusedId()).toBe('grid-3')
})
