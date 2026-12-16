/** Returns `value` only when it is a path on this origin, else `fallback`. */
export function safeRedirect(value: string | null, origin: string, fallback = '/events'): string {
  if (!value || !value.startsWith('/') || value.includes('\\')) return fallback;
  try {
    const url = new URL(value, origin);
    return url.origin === origin ? url.pathname + url.search + url.hash : fallback;
  } catch {
    return fallback;
  }
}
