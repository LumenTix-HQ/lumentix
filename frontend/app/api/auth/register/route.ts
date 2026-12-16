import { NextRequest, NextResponse } from 'next/server';

/** Registers through the backend and never hands its tokens to the browser. */
export async function POST(request: NextRequest) {
  const contentType = request.headers.get('content-type') ?? '';
  if (!contentType.toLowerCase().includes('application/json')) {
    return NextResponse.json({ message: 'Content-Type must be application/json' }, { status: 415 });
  }
  const origin = request.headers.get('origin');
  const site = request.headers.get('sec-fetch-site');
  if ((origin && origin !== request.nextUrl.origin) || (site && site !== 'same-origin' && site !== 'none')) {
    return NextResponse.json({ message: 'Forbidden' }, { status: 403 });
  }

  let body: { email?: string; password?: string; displayName?: string };
  try {
    body = await request.json();
  } catch {
    return NextResponse.json({ message: 'Invalid JSON body' }, { status: 400 });
  }

  const apiUrl = process.env.NEXT_PUBLIC_API_URL ?? 'http://localhost:3001';
  const headers: Record<string, string> = { 'Content-Type': 'application/json' };
  const forwardedFor = request.headers.get('x-forwarded-for');
  if (forwardedFor) headers['X-Forwarded-For'] = forwardedFor;

  const response = await fetch(`${apiUrl}/auth/register`, {
    method: 'POST',
    headers,
    body: JSON.stringify({
      email: body.email,
      password: body.password,
      displayName: body.displayName,
    }),
  });

  if (!response.ok) {
    const data = await response.json().catch(() => ({ message: 'Registration failed' }));
    return NextResponse.json(data, { status: response.status });
  }
  return NextResponse.json({ ok: true }, { status: 201 });
}
