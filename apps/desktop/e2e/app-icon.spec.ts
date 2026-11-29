import { expect, test } from './fixtures'

test('Settings → General offers every app icon, the original first', async ({ page }) => {
  await page.goto('/')
  await expect(page.locator('[data-macos-shell]')).toBeVisible({ timeout: 15_000 })
  await page.locator('[data-focus-id="macos-nav-settings"]').click()
  await page.locator('[data-focus-id="settings-tab-general"]').click()

  const picker = page
    .getByTestId('settings-app-icon-view')
    .getByRole('radiogroup', { name: 'App icon' })
  const icons = picker.getByRole('radio')
  await expect(icons).toHaveCount(11)
  await expect(icons.first()).toHaveAccessibleName('Classic')
  await expect(picker.getByRole('radio', { name: 'Classic' })).toHaveAttribute(
    'aria-checked',
    'true',
  )

  await picker.getByRole('radio', { name: 'Crimson' }).click()
  await expect(picker.getByRole('radio', { name: 'Crimson' })).toHaveAttribute(
    'aria-checked',
    'true',
  )
  await expect(picker.getByRole('radio', { name: 'Classic' })).toHaveAttribute(
    'aria-checked',
    'false',
  )
})
