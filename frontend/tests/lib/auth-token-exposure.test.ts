import { describe, it, expect, vi } from 'vitest';
import { NextRequest } from 'next/server';
import { safeRedirect } from '@/lib/auth/safe-redirect';
import { POST as login } from '@/app/api/auth/login/route';
import { POST as proxy } from '@/app/api/proxy/[...path]/route';

const origin = 'https://lumentix.test';

function jsonPost(url: string) {
  return new NextRequest(url, {
    method: 'POST',
    headers: { 'content-type': 'application/json', origin },
    body: '{}',
  });
}

describe('session tokens stay server-side (#1783)', () => {
  it.each(['/\\evil.com', '//evil.com', 'https://evil.com', null])(
    'falls back to /events for %s',
    (value) => expect(safeRedirect(value, origin)).toBe('/events'),
  );

  it('keeps a same-origin path', () => {
    expect(safeRedirect('/my-tickets?x=1', origin)).toBe('/my-tickets?x=1');
  });

  it('omits tokens from the login response body', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn().mockResolvedValue(
        new Response(JSON.stringify({ accessToken: 'a', refreshToken: 'r', user: { id: 'u' } })),
      ),
    );
    const res = await login(jsonPost(`${origin}/api/auth/login`));
    expect(await res.json()).toEqual({ ok: true, user: { id: 'u' } });
    vi.unstubAllGlobals();
  });

  it.each(['register', 'login', 'refresh'])('refuses to proxy auth/%s', async (name) => {
    const res = await proxy(jsonPost(`${origin}/api/proxy/auth/${name}`), {
      params: Promise.resolve({ path: ['auth', name] }),
    });
    expect(res.status).toBe(400);
  });
});
