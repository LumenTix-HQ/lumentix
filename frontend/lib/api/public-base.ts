/** Base URL for credential-free backend reads (public pages, server components). */
export const PUBLIC_API_BASE = (
  process.env.NEXT_PUBLIC_API_URL ?? 'http://localhost:8000'
).replace(/\/+$/, '');
