import { describe, it, expect } from 'vitest';
import { createRequire } from 'node:module';
import { buildCsp } from '@/lib/csp';

const require = createRequire(import.meta.url);
const {
  nextConfig,
  getAllowedImageHosts,
  DEFAULT_IMAGE_HOSTS,
} = require('../../next.config.base.js');

describe('next.config image allowlist', () => {
  it('only allows https remote patterns', () => {
    expect(nextConfig.images.remotePatterns.length).toBeGreaterThan(0);
    for (const pattern of nextConfig.images.remotePatterns) {
      expect(pattern.protocol).toBe('https');
    }
  });

  it('never allows a wildcard host', () => {
    const hosts = nextConfig.images.remotePatterns.map(
      (pattern: { hostname: string }) => pattern.hostname,
    );
    expect(hosts).not.toContain('**');
    expect(hosts).not.toContain('*');
  });

  it('defaults to the known static image hosts when nothing is configured', () => {
    expect(getAllowedImageHosts({})).toEqual(DEFAULT_IMAGE_HOSTS);
  });

  it('reads extra hosts from NEXT_PUBLIC_IMAGE_HOSTS', () => {
    expect(
      getAllowedImageHosts({
        NEXT_PUBLIC_IMAGE_HOSTS: ' cdn.example.com, images.example.org ,,',
      }),
    ).toEqual(['cdn.example.com', 'images.example.org']);
  });
});

describe('next.config security headers', () => {
  it('forbids framing and other baseline protections', async () => {
    const rules = await nextConfig.headers();
    expect(rules).toHaveLength(1);
    expect(rules[0].source).toBe('/:path*');

    const headers = Object.fromEntries(
      rules[0].headers.map((header: { key: string; value: string }) => [
        header.key,
        header.value,
      ]),
    );

    expect(headers['Content-Security-Policy']).toBeUndefined();
    expect(headers['X-Frame-Options']).toBe('DENY');
    expect(headers['X-Content-Type-Options']).toBe('nosniff');
    expect(headers['Referrer-Policy']).toBe('strict-origin-when-cross-origin');
    expect(headers['Permissions-Policy']).toContain('camera=()');
  });
});

describe('buildCsp (#1771)', () => {
  it('uses a nonce with strict-dynamic and no unsafe-inline scripts', () => {
    const csp = buildCsp('abc', { NODE_ENV: 'production' });
    expect(csp).toContain("script-src 'self' 'nonce-abc' 'strict-dynamic';");
    expect(csp).toContain("object-src 'none'");
  });

  it('adds valid API and analytics origins to connect-src only', () => {
    const csp = buildCsp('n', {
      NEXT_PUBLIC_API_URL: 'https://api.example.com/v1',
      NEXT_PUBLIC_ANALYTICS_URL: 'not a url',
    });
    expect(csp).toContain('https://api.example.com');
    expect(csp).not.toContain('not a url');
  });
});
