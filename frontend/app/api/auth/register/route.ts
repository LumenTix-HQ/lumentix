import { NextRequest, NextResponse } from 'next/server';
import { rejectCrossSiteOrNonJson, setAuthCookies } from '@/lib/auth/cookies';

/**
 * Account registration route.
 *
 * Forwards registration to the backend `/auth/register`, sets httpOnly session
 * cookies when the backend issues tokens, and strips any token fields from the
 * JSON body returned to the browser.
 */
export async function POST(request: NextRequest) {
  const rejected = rejectCrossSiteOrNonJson(request);
  if (rejected) return rejected;

  let body: { email?: string; password?: string; displayName?: string };
  try {
    body = await request.json();
  } catch {
    return NextResponse.json({ message: 'Invalid JSON body' }, { status: 400 });
  }

  const apiUrl = process.env.NEXT_PUBLIC_API_URL ?? 'http://localhost:3001';

  const response = await fetch(`${apiUrl}/auth/register`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({
      email: body.email,
      password: body.password,
      ...(body.displayName ? { displayName: body.displayName } : {}),
    }),
  });

  const data = await response.json().catch(() => ({}));

  if (!response.ok) {
    return NextResponse.json(data, { status: response.status });
  }

  const accessToken = data.accessToken ?? data.access_token;
  const refreshToken = data.refreshToken ?? data.refresh_token;

  const res = NextResponse.json(
    { ok: true, ...(data.user ? { user: data.user } : {}) },
    { status: response.status },
  );
  if (accessToken) {
    setAuthCookies(res, accessToken, refreshToken);
  }
  return res;
}
