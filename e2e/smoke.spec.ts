import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';

test('the page starts without errors and gets a renderer (B-07, B-11)', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  page.on('console', (message) => {
    if (message.type() === 'error') errors.push(message.text());
  });
  await page.goto('./');
  await expect(page.locator('html')).toHaveAttribute('data-ready', 'true');
  await expect(page.locator('html')).toHaveAttribute('data-backend', /^(webgpu|webgl2)$/);
  await expect(page.locator('#boot-error')).toBeHidden();
  await expect(page).toHaveTitle('Brickgame');
  expect(errors).toEqual([]);
});

test('the build has no fixture bricks (GEN-02)', () => {
  const files = readdirSync('dist', { recursive: true, encoding: 'utf8' });
  const scripts = files.filter((file) => file.endsWith('.js'));
  expect(scripts.length).toBeGreaterThan(0);
  for (const file of scripts) {
    expect(readFileSync(join('dist', file), 'utf8'), file).not.toContain('fixture:');
  }
});

test('the build has the feature status page', async ({ page }) => {
  await page.goto('./status.html');
  await expect(page.locator('h1')).toHaveText('Brickgame feature status');
});
