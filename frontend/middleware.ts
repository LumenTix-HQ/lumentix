import { getTokenMaxAge } from '@/lib/auth/token';
import { NextRequest, NextResponse } from 'next/server';
import { isTokenExpired, decodeJwtRole } from '@/lib/auth/token';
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

export default async function middleware(req: NextRequest) {
  let token = req.cookies.get('lumentix_access_token')?.value;
  const refreshToken = req.cookies.get('lumentix_refresh_token')?.value;
  const url = req.nextUrl.clone();
  const pathname = req.nextUrl.pathname;
  const fullRedirectPath = `${pathname}${req.nextUrl.search}`;

  let refreshedAccessToken: string | undefined;
  let refreshedRefreshToken: string | undefined;

  if (!token || isTokenExpired(token)) {
    if (refreshToken) {
      try {
        const apiUrl = process.env.NEXT_PUBLIC_API_URL ?? 'http://localhost:3001';
        const refreshRes = await fetch(`${apiUrl}/auth/refresh`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ refreshToken }),
        });
        if (refreshRes.ok) {
          const data = await refreshRes.json();
          const nextAccess = data.access_token ?? data.accessToken;
          const nextRefresh = data.refresh_token ?? data.refreshToken;
          if (nextAccess && !isTokenExpired(nextAccess)) {
            token = nextAccess;
            refreshedAccessToken = nextAccess;
            if (nextRefresh) refreshedRefreshToken = nextRefresh;
          }
        }
      } catch {
        // Fall through to login redirect
      }
    }

    if (!token || isTokenExpired(token)) {
      url.pathname = '/login';
      url.search = '';
      url.searchParams.set('redirect', fullRedirectPath);
      const redirectRes = NextResponse.redirect(url);
      if (refreshToken) {
        redirectRes.cookies.set('lumentix_access_token', '', { maxAge: 0, path: '/' });
        redirectRes.cookies.set('lumentix_refresh_token', '', { maxAge: 0, path: '/' });
      }
      return redirectRes;
    }
  }

  const applyRefreshedCookies = (res: NextResponse) => {
    if (refreshedAccessToken) {
      res.cookies.set('lumentix_access_token', refreshedAccessToken, {
        httpOnly: true,
        secure: process.env.NODE_ENV === 'production',
        sameSite: 'lax',
        path: '/',
        maxAge: getTokenMaxAge(refreshedAccessToken),
      });
    }
    if (refreshedRefreshToken) {
      res.cookies.set('lumentix_refresh_token', refreshedRefreshToken, {
        httpOnly: true,
        secure: process.env.NODE_ENV === 'production',
        sameSite: 'lax',
        path: '/',
        maxAge: 60 * 60 * 24 * 30,
      });
    }
    return res;
  };

  if (isOrganizerRoute(pathname)) {
    const role = decodeJwtRole(token);
    if (!hasRole(role, ROLES.ORGANIZER, ROLES.ADMIN)) {
      url.pathname = '/';
      url.search = '';
      return applyRefreshedCookies(NextResponse.redirect(url));
    }
  }

  if (pathname.startsWith('/admin')) {
    const role = decodeJwtRole(token);
    if (!hasRole(role, ROLES.ADMIN)) {
      url.pathname = '/';
      url.search = '';
      return applyRefreshedCookies(NextResponse.redirect(url));
    }
  }

  return applyRefreshedCookies(NextResponse.next());
}
