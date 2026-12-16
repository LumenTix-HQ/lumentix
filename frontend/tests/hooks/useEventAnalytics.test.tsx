import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderHook, waitFor } from '@testing-library/react';

const apiGet = vi.fn();
vi.mock('@/lib/api-client', () => ({ apiGet: (...a: unknown[]) => apiGet(...a) }));

import { useEventAnalytics } from '@/hooks/useEventAnalytics';

beforeEach(() => apiGet.mockReset());

describe('useEventAnalytics', () => {
  it('does not fetch when eventId is null', () => {
    renderHook(() => useEventAnalytics(null));
    expect(apiGet).not.toHaveBeenCalled();
  });

  it('loads analytics', async () => {
    apiGet.mockResolvedValue({ totalRevenue: 1200, confirmedCount: 8, refundedCount: 1, revenueHistory: [] });
    const { result } = renderHook(() => useEventAnalytics('e1'));
    await waitFor(() => expect(result.current.totalRevenue).toBe(1200));
    expect(result.current.confirmedCount).toBe(8);
  });

  it('sets an error when the request fails', async () => {
    apiGet.mockRejectedValue(new Error('down'));
    const { result } = renderHook(() => useEventAnalytics('e2'));
    await waitFor(() => expect(result.current.error).toBe('down'));
  });
});
