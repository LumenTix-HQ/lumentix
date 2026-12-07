import { NextRequest, NextResponse } from 'next/server';

/**
 * Enforce JSON content-type and same-origin headers for browser auth POST routes
 * to prevent cross-site form submissions and login/registration CSRF.
 */
export function rejectCrossSiteOrNonJson(request: NextRequest): NextResponse | null {
  const contentType = request.headers.get('content-type') ?? '';
  if (!contentType.toLowerCase().includes('application/json')) {
    return NextResponse.json(
      { message: 'Content-Type must be application/json' },
      { status: 415 },
    );
  }

  const origin = request.headers.get('origin');
  if (origin && origin !== request.nextUrl.origin) {
    return NextResponse.json({ message: 'Forbidden' }, { status: 403 });
  }

  const secFetchSite = request.headers.get('sec-fetch-site');
  if (secFetchSite && secFetchSite !== 'same-origin' && secFetchSite !== 'none') {
    return NextResponse.json({ message: 'Forbidden' }, { status: 403 });
  }

  return null;
}

/** Attach httpOnly session cookies for the access and optional refresh tokens. */
export function setAuthCookies(
  response: NextResponse,
  accessToken: string,
  refreshToken?: string,
): void {
  response.cookies.set('lumentix_access_token', accessToken, {
    httpOnly: true,
    secure: process.env.NODE_ENV === 'production',
    sameSite: 'lax',
    path: '/',
    maxAge: 60 * 60 * 24 * 7,
  });
  if (refreshToken) {
    response.cookies.set('lumentix_refresh_token', refreshToken, {
      httpOnly: true,
      secure: process.env.NODE_ENV === 'production',
      sameSite: 'lax',
      path: '/',
      maxAge: 60 * 60 * 24 * 30,
    });
  }
}
