import type { NextRequest } from 'next/server';

const SAFE_HEADERS = [
  'idempotency-key',
  'accept',
  'accept-language',
  'user-agent',
  'if-none-match',
];

/**
 * Upstream headers identifying the real client, so backend rate limits and
 * login lockout apply per user rather than to the Next.js server.
 */
export function forwardedHeaders(request: NextRequest): Headers {
  const headers = new Headers();
  for (const name of SAFE_HEADERS) {
    const value = request.headers.get(name);
    if (value) headers.set(name, value);
  }
  const chain = (request.headers.get('x-forwarded-for') ?? '')
    .split(',')
    .map((ip) => ip.trim())
    .filter(Boolean);
  const ip = (request as NextRequest & { ip?: string }).ip;
  if (ip && chain[chain.length - 1] !== ip) chain.push(ip);
  if (chain.length) headers.set('x-forwarded-for', chain.join(', '));
  return headers;
}
