import { expect, test } from './fixtures'

test('compatibility settings keep setup simple and advanced options optional', async ({
  page,
}) => {
  await page.goto('/')
  await page.locator('[data-focus-id="macos-nav-settings"]').click()
  await page.getByRole('button', { name: 'Compatibility', exact: true }).click()
  await expect(page.getByRole('heading', { name: 'Windows compatibility' })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Install compatibility' })).toBeVisible()
  await expect(
    page.getByText(/No terminal, Homebrew, or separate launcher needed/),
  ).toBeVisible()
  await page.getByText('Advanced runtime options').click()
  await expect(page.getByText('No Wine runtime detected.', { exact: true })).toBeVisible()
  await page.getByRole('button', { name: 'Detect again' }).click()
  await expect(page.getByText('No Wine runtime detected.', { exact: true })).toBeVisible()
  await page.getByRole('button', { name: 'General', exact: true }).click()
  await expect(
    page.getByRole('heading', { name: 'Scan for new games on startup', exact: true }),
  ).toBeVisible()
  await page.getByRole('button', { name: 'Compatibility', exact: true }).click()
  await expect(page.getByRole('button', { name: 'Install compatibility' })).toBeVisible()
})

test('graphics defaults save explicitly and drafts survive section navigation', async ({
  page,
}) => {
  await page.goto('/')
  await page.locator('[data-focus-id="macos-nav-settings"]').click()
  await page.getByRole('button', { name: 'Game graphics', exact: true }).click()
  // A fresh install ships with MSync, AVX, and MetalFX on; Automatic picks
  // GPTK once the Apple package is imported.
  await expect(page.getByLabel('Default synchronization')).toHaveText(
    'MSync · Recommended',
  )
  await expect(
    page.getByRole('switch', { name: 'AVX instructions', exact: true }),
  ).toBeChecked()
  await page.getByLabel('Default synchronization').click()
  await page.getByRole('option', { name: 'ESync', exact: true }).click()
  await expect(page.getByText('You have unsaved changes')).toBeVisible()
  await page.getByRole('button', { name: 'General', exact: true }).click()
  await page.getByRole('button', { name: 'Game graphics', exact: true }).click()
  await expect(page.getByLabel('Default synchronization')).toHaveText('ESync')
  await page.getByRole('button', { name: 'Discard changes' }).click()
  await expect(page.getByLabel('Default synchronization')).toHaveText(
    'MSync · Recommended',
  )
  await page.getByRole('switch', { name: 'AVX instructions', exact: true }).click()
  await page.getByRole('button', { name: 'Save changes' }).click()
  await expect(page.getByText('Changes saved.')).toBeVisible()
  await page.getByRole('button', { name: 'General', exact: true }).click()
  await page.getByRole('button', { name: 'Game graphics', exact: true }).click()
  await expect(
    page.getByRole('switch', { name: 'AVX instructions', exact: true }),
  ).not.toBeChecked()
})

test('one graphics selector lists engines with version status and replaces the selection', async ({
  page,
}) => {
  await page.goto('/')
  await page.locator('[data-focus-id="macos-nav-settings"]').click()
  await page.getByRole('button', { name: 'Compatibility', exact: true }).click()
  const selector = page.getByRole('combobox', { name: 'Graphics engine version' })
  await expect(selector).toHaveCount(1)
  await selector.click()
  const options = page.getByRole('listbox')
  await expect(options).toBeVisible()
  await expect(
    options.getByRole('option').filter({ hasText: 'DXMT' }).first(),
  ).toContainText('Not installed')
  await options.getByRole('option').filter({ hasText: 'DXMT' }).first().click()
  await expect(selector).toContainText('DXMT')
  await selector.press('Enter')
  await page.getByRole('option').filter({ hasText: 'DXVK' }).first().click()
  await expect(selector).toContainText('DXVK')
  await expect(selector).not.toContainText('DXMT')
  await selector.press('Enter')
  await page.keyboard.press('Escape')
  await expect(selector).toBeFocused()
  await expect(page.getByRole('listbox')).not.toBeVisible()
})

test('a browsed component version survives switching settings tabs', async ({ page }) => {
  await page.goto('/')
  await page.locator('[data-focus-id="macos-nav-settings"]').click()
  await page.getByRole('button', { name: 'Compatibility', exact: true }).click()
  await page.getByText('Compatibility components').waitFor()
  const picker = page.getByRole('combobox', { name: 'Graphics engine version' })
  await picker.click()
  await page.getByRole('option').filter({ hasText: 'DXVK' }).first().click()
  await expect(picker).toContainText('DXVK')
  await page.getByRole('button', { name: 'General', exact: true }).click()
  await page.getByRole('button', { name: 'Compatibility', exact: true }).click()
  await expect(
    page.getByRole('combobox', { name: 'Graphics engine version' }),
  ).toContainText('DXVK')
})

test('component rows expose a per-row install action and honest preview errors', async ({
  page,
}) => {
  await page.goto('/')
  await page.locator('[data-focus-id="macos-nav-settings"]').click()
  await page.getByRole('button', { name: 'Compatibility', exact: true }).click()
  await page.getByText('Compatibility components').waitFor()
  const runtime = page.getByRole('combobox', { name: 'Windows games runtime version' })
  await expect(runtime).toContainText('Orbit Wine 26.3.0-2')
  await runtime.click()
  await page.getByRole('option').filter({ hasText: 'Not installed' }).click()
  const install = page.locator('[data-focus-id="runtime-install-orbit-wine"]')
  await expect(install).toBeVisible()
  await expect(install).toContainText('Install')
  await install.click()
  const toast = page.getByTestId('toast-error')
  await expect(toast).toBeInViewport()
  await expect(toast).toContainText('Managed downloads require the Orbit desktop app')
  await expect(
    page.locator('[data-focus-id="runtime-install-orbit-wine"]'),
  ).toContainText('Retry')
})

test('the saved Windows display preset survives settings navigation', async ({
  page,
}) => {
  await page.goto('/')
  await page.locator('[data-focus-id="macos-nav-settings"]').click()
  await page.getByRole('button', { name: 'Game graphics', exact: true }).click()
  const display = page.getByLabel('Default display mode')
  await expect(display).toHaveText('1080p · 1920 × 1080')
  await display.click()
  await expect(page.getByRole('option', { name: '900p · 1600 × 900' })).toBeVisible()
  await page.getByRole('option', { name: '720p · 1280 × 720' }).click()
  await page.getByRole('button', { name: 'Save changes' }).click()
  await expect(page.getByText('Changes saved.')).toBeVisible()
  await page.getByRole('button', { name: 'General', exact: true }).click()
  await page.getByRole('button', { name: 'Game graphics', exact: true }).click()
  await expect(display).toHaveText('720p · 1280 × 720')
  await expect(
    page.getByRole('switch', { name: 'High Resolution Mode', exact: true }),
  ).toHaveCount(0)
  await page.getByText('Advanced graphics options', { exact: true }).click()
  await expect(
    page.getByRole('switch', { name: 'D3DMetal DLSS support', exact: true }),
  ).toBeVisible()
  await expect(
    page.getByText(/enable DLSS Frame Generation and VSync in the game/i),
  ).toBeVisible()
  await expect(
    page.getByRole('switch', { name: 'Frame generation', exact: true }),
  ).toHaveCount(0)
})
