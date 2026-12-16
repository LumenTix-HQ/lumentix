import { NextRequest, NextResponse } from 'next/server';
import { isTokenExpired, decodeJwtRole } from '@/lib/auth/token';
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
  /^\/events\/[^/]+\/analytics(?:\/|$)/,
  /^\/venues\/[^/]+\/capacity(?:\/|$)/,
];

function isOrganizerRoute(pathname: string): boolean {
  return ORGANIZER_ROUTE_PATTERNS.some((pattern) => pattern.test(pathname));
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

export default function middleware(req: NextRequest) {
  if (!PROTECTED_ROUTE.test(req.nextUrl.pathname)) return withCsp(req);
  const token = req.cookies.get('lumentix_access_token')?.value;
  const url = req.nextUrl.clone();
  const pathname = req.nextUrl.pathname;

  if (!token || isTokenExpired(token)) {
    url.pathname = '/login';
    url.searchParams.set('redirect', pathname);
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

  return withCsp(req);
}
