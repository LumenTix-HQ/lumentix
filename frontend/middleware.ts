import { NextRequest, NextResponse } from 'next/server';
import { isTokenExpired, maxAgeFromJwt, decodeJwtRole } from '@/lib/auth/token';
import { hasRole, ROLES } from '@/lib/auth/roles';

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
  ],
};

const ORGANIZER_ROUTE_PATTERNS = [
  /^\/organizer(?:\/|$)/,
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

export default async function middleware(req: NextRequest) {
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

  if (!refreshed) return NextResponse.next();

  const res = NextResponse.next({ request: { headers: req.headers } });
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
