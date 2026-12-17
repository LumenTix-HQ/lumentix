import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { renderHook, waitFor } from '@testing-library/react';
import { useSponsorBanners } from '@/hooks/useSponsorBanners';

const banners = [
  {
    id: 'sp-1',
    displayName: 'Stellar Co',
    logoUrl: 'https://cdn.example.com/logo.png',
    websiteUrl: 'https://example.com',
  },
];

describe('useSponsorBanners (#1831)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.stubGlobal('fetch', vi.fn());
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('loads the rotated banner list for an event', async () => {
    vi.mocked(fetch).mockResolvedValue({
      ok: true,
      json: async () => banners,
    } as Response);

    const { result } = renderHook(() => useSponsorBanners('evt-1'));

    expect(result.current.loading).toBe(true);
    await waitFor(() => expect(result.current.loading).toBe(false));

    expect(result.current.banners).toEqual(banners);
    expect(result.current.error).toBeNull();
    expect(fetch).toHaveBeenCalledWith(
      expect.stringContaining('/events/evt-1/sponsors/banners'),
    );
  });

  it('records banner impressions and click-throughs', () => {
    vi.mocked(fetch).mockResolvedValue({ ok: true } as Response);
    const { result } = renderHook(() => useSponsorBanners('evt-1'));

    result.current.recordImpression('sp-1');
    result.current.recordClick('sp-1');

    expect(fetch).toHaveBeenCalledWith(
      expect.stringContaining('/sponsors/sp-1/impression'),
      { method: 'POST' },
    );
    expect(fetch).toHaveBeenCalledWith(
      expect.stringContaining('/sponsors/sp-1/click'),
      { method: 'POST' },
    );
  });

  it('surfaces banner loading failures without throwing', async () => {
    vi.mocked(fetch).mockResolvedValue({
      ok: false,
      status: 500,
      json: async () => ({}),
    } as Response);

    const { result } = renderHook(() => useSponsorBanners('evt-1'));

    await waitFor(() => expect(result.current.loading).toBe(false));

    expect(result.current.banners).toEqual([]);
    expect(result.current.error).toMatch(/500/);
  });
});
