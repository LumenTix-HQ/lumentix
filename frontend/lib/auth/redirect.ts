/**
 * Validate a post-login redirect target so only same-origin relative paths are allowed.
 * Rejects protocol-relative URLs (`//host`), backslash tricks (`/\host`, `\/host`),
 * and external origins, falling back to `/events`.
 */
export function safeRedirectPath(requested: string | null): string {
  if (!requested || !requested.startsWith('/') || requested.includes('\\')) {
    return '/events';
  }

  const origin =
    typeof window !== 'undefined' ? window.location.origin : 'https://lumentix.invalid';

  try {
    const parsed = new URL(requested, origin);
    if (parsed.origin !== origin) {
      return '/events';
    }
    return `${parsed.pathname}${parsed.search}${parsed.hash}`;
  } catch {
    return '/events';
  }
}
