import { NextRequest, NextResponse } from 'next/server';
import { isTokenExpired, maxAgeFromJwt, decodeJwtRole } from '@/lib/auth/token';
import { hasRole, ROLES } from '@/lib/auth/roles';
import { buildCsp } from '@/lib/csp';

/**
 * Pages that require an authenticated user. `/events/:id/analytics` and
 * `/venues/:eventId/capacity` are additionally organizer/admin-only; their
 * backend controllers use JwtAuthGuard + RolesGuard(ORGANIZER).
 */
export const config = {
  matcher: [
    '/create',
    '/my-tickets',
    '/my-payments',
    '/reviews',
    '/scheduling',
    '/gamification',
    '/insurance',
    '/resale',
    '/profile',
    '/organizer/:path*',
    '/admin/:path*',
    '/events/:id/analytics',
    '/venues/:eventId/capacity',
    // Every page needs the CSP nonce.
    '/((?!api|_next/static|_next/image|favicon.ico|sw.js).*)',
  ],
};

const ORGANIZER_ROUTE_PATTERNS = [
  /^\/organizer(?:\/|$)/,
  /^\/scheduling(?:\/|$)/,
  /^\/events\/[^/]+\/analytics(?:\/|$)/,
  /^\/venues\/[^/]+\/capacity(?:\/|$)/,
];

function isOrganizerRoute(pathname: string): boolean {
  return ORGANIZER_ROUTE_PATTERNS.some((pattern) => pattern.test(pathname));
}

interface Tokens {
  access_token: string;
  refresh_token?: string;
}

async function refreshTokens(refreshToken: string): Promise<Tokens | null> {
  const apiUrl = process.env.NEXT_PUBLIC_API_URL ?? 'http://localhost:3001';
  try {
    const res = await fetch(`${apiUrl}/auth/refresh`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ refreshToken }),
    });
    if (!res.ok) return null;
    const data = await res.json();
    return data.access_token ? data : null;
  } catch {
    return null;
  }
}

const PROTECTED_ROUTE =
  /^\/(?:create|my-tickets|my-payments|reviews|scheduling|gamification|insurance|resale|profile)$|^\/(?:organizer|admin)(?:\/|$)|^\/events\/[^/]+\/analytics$|^\/venues\/[^/]+\/capacity$/;

/** Continues the request with a fresh CSP nonce on both request and response. */
function withCsp(req: NextRequest): NextResponse {
  const nonce = btoa(crypto.randomUUID());
  const csp = buildCsp(nonce);
  const headers = new Headers(req.headers);
  headers.set('x-nonce', nonce);
  headers.set('Content-Security-Policy', csp);
  const res = NextResponse.next({ request: { headers } });
  res.headers.set('Content-Security-Policy', csp);
  return res;
}

export default async function middleware(req: NextRequest) {
  if (!PROTECTED_ROUTE.test(req.nextUrl.pathname)) return withCsp(req);
  let token = req.cookies.get('lumentix_access_token')?.value;
  const url = req.nextUrl.clone();
  const pathname = req.nextUrl.pathname;

  let refreshed: Tokens | null = null;
  const refreshToken = req.cookies.get('lumentix_refresh_token')?.value;
  if ((!token || isTokenExpired(token)) && refreshToken) {
    refreshed = await refreshTokens(refreshToken);
    if (refreshed) {
      token = refreshed.access_token;
      // Let this request's server components and proxy see the new session.
      req.cookies.set('lumentix_access_token', token);
      if (refreshed.refresh_token) {
        req.cookies.set('lumentix_refresh_token', refreshed.refresh_token);
      }
    }
  }

  if (!token || isTokenExpired(token)) {
    url.pathname = '/login';
    url.search = '';
    url.searchParams.set('redirect', pathname + req.nextUrl.search);
    return NextResponse.redirect(url);
  }

  if (isOrganizerRoute(pathname)) {
    const role = decodeJwtRole(token);
    if (!hasRole(role, ROLES.ORGANIZER, ROLES.ADMIN)) {
      url.pathname = '/';
      url.searchParams.delete('redirect');
      return NextResponse.redirect(url);
    }
  }

  if (pathname.startsWith('/admin')) {
    const role = decodeJwtRole(token);
    if (!hasRole(role, ROLES.ADMIN)) {
      url.pathname = '/';
      url.searchParams.delete('redirect');
      return NextResponse.redirect(url);
    }
  }

  if (!refreshed) return withCsp(req);

  const res = withCsp(req);
  const options = {
    httpOnly: true,
    secure: process.env.NODE_ENV === 'production',
    sameSite: 'lax' as const,
    path: '/',
  };
  res.cookies.set('lumentix_access_token', refreshed.access_token, {
    ...options,
    maxAge: maxAgeFromJwt(refreshed.access_token, 60 * 60),
  });
  if (refreshed.refresh_token) {
    res.cookies.set('lumentix_refresh_token', refreshed.refresh_token, {
      ...options,
      maxAge: 60 * 60 * 24 * 30,
    });
  }
  return res;
}
