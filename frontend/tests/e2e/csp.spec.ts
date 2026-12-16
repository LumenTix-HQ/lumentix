import { test, expect } from '@playwright/test';

// Run against a production build:
//   npm run build && npm start, then PLAYWRIGHT_BASE_URL=http://localhost:3000 CSP_E2E=1
test.skip(!process.env.CSP_E2E, 'requires a production server');

test('production build hydrates without CSP violations', async ({ page }) => {
  const violations: string[] = [];
  page.on('console', (m) => {
    if (/Content Security Policy/i.test(m.text())) violations.push(m.text());
  });
  await page.goto('/login');
  // Client-side validation only appears once React has hydrated.
  await page.getByRole('button', { name: /log ?in|sign ?in/i }).click();
  await expect(page.locator('form')).toContainText(/required|invalid|valid email/i);
  expect(violations).toEqual([]);
});
