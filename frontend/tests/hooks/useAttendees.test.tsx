import { describe, it, expect, vi } from 'vitest';
import { renderHook, waitFor } from '@testing-library/react';

const apiGet = vi.fn();
vi.mock('@/lib/api-client', () => ({ apiGet: (...a: unknown[]) => apiGet(...a) }));

import { useAttendees } from '@/hooks/useAttendees';

describe('useAttendees', () => {
  it('loads and normalizes registrations through the proxy client', async () => {
    apiGet.mockResolvedValue({
      data: [{ id: 'r1', name: 'Alice', email: 'a@b.com', createdAt: '2024-01-01', status: 'CONFIRMED' }],
    });
    const { result } = renderHook(() => useAttendees('event-1'));
    await waitFor(() => expect(result.current.isLoading).toBe(false));
    expect(result.current.rows).toHaveLength(1);
    expect(apiGet).toHaveBeenCalledWith('/events/event-1/registrations?page=1&limit=200');
  });

  it('surfaces an error on a failed request', async () => {
    apiGet.mockRejectedValue(new Error('boom'));
    const { result } = renderHook(() => useAttendees('event-2'));
    await waitFor(() => expect(result.current.error).toBe('boom'));
  });
});
