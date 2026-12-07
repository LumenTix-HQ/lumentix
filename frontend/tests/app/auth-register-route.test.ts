import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { NextRequest } from 'next/server';
import { POST } from '@/app/api/auth/register/route';

const SAME_ORIGIN = 'https://lumentix.test';

function buildRequest(
  init: {
    origin?: string;
    contentType?: string;
    secFetchSite?: string;
    body?: string;
  } = {},
): NextRequest {
  const headers = new Headers();
  if (init.contentType) headers.set('content-type', init.contentType);
  if (init.origin) headers.set('origin', init.origin);
  if (init.secFetchSite) headers.set('sec-fetch-site', init.secFetchSite);

  return new NextRequest(`${SAME_ORIGIN}/api/auth/register`, {
    method: 'POST',
    headers,
    body: init.body ?? JSON.stringify({ email: 'new@b.c', password: 'password1' }),
  });
}

function setCookieHeader(res: Response): string {
  return res.headers.get('set-cookie') ?? '';
}

describe('POST /api/auth/register', () => {
  const fetchMock = vi.fn();

  beforeEach(() => {
    fetchMock.mockReset();
    vi.stubGlobal('fetch', fetchMock);
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('rejects a cross-origin POST without calling the backend', async () => {
    const request = buildRequest({
      origin: 'https://evil.example',
      contentType: 'application/json',
    });

    const res = await POST(request);

    expect(res.status).toBe(403);
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it('rejects a non-JSON content type', async () => {
    const request = buildRequest({
      origin: SAME_ORIGIN,
      contentType: 'text/plain',
    });

    const res = await POST(request);

    expect(res.status).toBe(415);
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it('sets httpOnly cookies and strips tokens from the response body', async () => {
    fetchMock.mockResolvedValue(
      new Response(
        JSON.stringify({
          access_token: 'reg-access',
          refresh_token: 'reg-refresh',
        }),
        { status: 201, headers: { 'content-type': 'application/json' } },
      ),
    );

    const request = buildRequest({
      origin: SAME_ORIGIN,
      contentType: 'application/json',
      secFetchSite: 'same-origin',
    });

    const res = await POST(request);

    expect(res.status).toBe(201);
    const body = await res.json();
    expect(body).toEqual({ ok: true });
    expect(body).not.toHaveProperty('accessToken');
    expect(body).not.toHaveProperty('refreshToken');
    expect(body).not.toHaveProperty('access_token');
    expect(body).not.toHaveProperty('refresh_token');

    const cookies = setCookieHeader(res);
    expect(cookies).toContain('lumentix_access_token=reg-access');
    expect(cookies).toContain('lumentix_refresh_token=reg-refresh');
  });

  it('forwards backend validation/conflict errors without setting cookies', async () => {
    fetchMock.mockResolvedValue(
      new Response(JSON.stringify({ message: 'A user with this email already exists' }), {
        status: 409,
        headers: { 'content-type': 'application/json' },
      }),
    );

    const request = buildRequest({
      origin: SAME_ORIGIN,
      contentType: 'application/json',
    });

    const res = await POST(request);

    expect(res.status).toBe(409);
    expect(await res.json()).toEqual({ message: 'A user with this email already exists' });
    expect(setCookieHeader(res)).not.toContain('lumentix_access_token');
  });
});
