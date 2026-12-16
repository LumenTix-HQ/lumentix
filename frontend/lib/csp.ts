/** Builds the per-request Content-Security-Policy. */
export function buildCsp(nonce: string, env: Record<string, string | undefined> = process.env): string {
  const isDev = env.NODE_ENV === 'development';
  const connectSrc = [
    "'self'",
    'https://horizon-testnet.stellar.org',
    'https://horizon.stellar.org',
    'https://*.walletconnect.com',
    'wss://*.walletconnect.com',
  ];
  // Public pages still read the API directly; analytics posts to its own origin.
  for (const raw of [env.NEXT_PUBLIC_API_URL ?? 'http://localhost:8000', env.NEXT_PUBLIC_ANALYTICS_URL]) {
    try {
      if (raw) connectSrc.push(new URL(raw.trim()).origin);
    } catch {
      /* ignore invalid URLs */
    }
  }

  const scriptSrc = ["'self'", `'nonce-${nonce}'`, "'strict-dynamic'"];
  if (isDev) scriptSrc.push("'unsafe-eval'");

  return [
    "default-src 'self'",
    `script-src ${scriptSrc.join(' ')}`,
    "style-src 'self' 'unsafe-inline'",
    "img-src 'self' data: blob: https:",
    "font-src 'self' data:",
    `connect-src ${connectSrc.join(' ')}`,
    "frame-ancestors 'none'",
    "base-uri 'self'",
    "form-action 'self'",
    "object-src 'none'",
  ].join('; ');
}
