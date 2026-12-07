import { NextRequest, NextResponse } from 'next/server';
import { rejectCrossSiteOrNonJson, setAuthCookies } from '@/lib/auth/cookies';

/**
 * Credential login route.
 *
 * Sets httpOnly session cookies derived from the backend's /auth/login response
 * and returns only `{ ok: true, user }` so tokens never reach browser JavaScript.
 * Rejects cross-site callers and caller-supplied tokens (no session fixation).
 */
export async function POST(request: NextRequest) {
  const rejected = rejectCrossSiteOrNonJson(request);
  if (rejected) return rejected;

  let body: { email?: string; password?: string };
  try {
    body = await request.json();
  } catch {
    return NextResponse.json({ message: 'Invalid JSON body' }, { status: 400 });
  }

  const apiUrl = process.env.NEXT_PUBLIC_API_URL ?? 'http://localhost:3001';

  const response = await fetch(`${apiUrl}/auth/login`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ email: body.email, password: body.password }),
  });

  const data = await response.json();

  if (!response.ok) {
    return NextResponse.json(data, { status: response.status });
  }

  const accessToken = data.accessToken ?? data.access_token;
  const refreshToken = data.refreshToken ?? data.refresh_token;

  if (!accessToken) {
    return NextResponse.json(
      { message: 'Authentication failed' },
      { status: 502 },
    );
  }

  const res = NextResponse.json(
    { ok: true, user: data.user },
    { status: 200 },
  );
  setAuthCookies(res, accessToken, refreshToken);
  return res;
}
