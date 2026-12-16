import { NextRequest, NextResponse } from 'next/server';
import { forwardedHeaders } from '@/lib/server/forwarded-headers';
import { isTokenExpired, maxAgeFromJwt } from '@/lib/auth/token';

export async function POST(request: NextRequest) {
  const refreshToken = request.cookies.get('lumentix_refresh_token')?.value;

  if (!refreshToken) {
    return NextResponse.json({ message: 'No refresh token' }, { status: 401 });
  }

  // Only rotate an expired token; rotating twice reads as theft to the backend.
  const accessToken = request.cookies.get('lumentix_access_token')?.value;
  if (accessToken && !isTokenExpired(accessToken)) {
    return NextResponse.json({ message: 'Token still valid' }, { status: 409 });
  }

  const apiUrl = process.env.NEXT_PUBLIC_API_URL ?? 'http://localhost:3001';

  const response = await fetch(`${apiUrl}/auth/refresh`, {
    method: 'POST',
    headers: {
      ...Object.fromEntries(forwardedHeaders(request)),
      'Content-Type': 'application/json',
    },
    body: JSON.stringify({ refreshToken }),
  });

  const data = await response.json();

  if (!response.ok) {
    const res = NextResponse.json(data, { status: response.status });
    // Only a rejected token ends the session, not a 429 or an outage.
    if (response.status === 401 || response.status === 403) {
      res.cookies.set('lumentix_access_token', '', { maxAge: 0, path: '/' });
      res.cookies.set('lumentix_refresh_token', '', { maxAge: 0, path: '/' });
    }
    return res;
  }

  const res = NextResponse.json({ ok: true }, { status: 200 });

  if (data.access_token) {
    res.cookies.set('lumentix_access_token', data.access_token, {
      httpOnly: true,
      secure: process.env.NODE_ENV === 'production',
      sameSite: 'lax',
      path: '/',
      maxAge: maxAgeFromJwt(data.access_token, 60 * 60 * 24 * 7),
    });
  }

  if (data.refresh_token) {
    res.cookies.set('lumentix_refresh_token', data.refresh_token, {
      httpOnly: true,
      secure: process.env.NODE_ENV === 'production',
      sameSite: 'lax',
      path: '/',
      maxAge: 60 * 60 * 24 * 30,
    });
  }

  return res;
}
