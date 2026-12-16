import { describe, it, expect, vi } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';

const apiRequest = vi.fn().mockResolvedValue(null);
vi.mock('@/lib/api-client', () => ({
  apiClient: {},
  apiRequest: (...a: unknown[]) => apiRequest(...a),
  apiGet: vi.fn(async (path: string) =>
    path.startsWith('/users/me/registrations')
      ? { data: [{ id: 'r1', eventId: 'e1', ticketId: 't1', status: 'confirmed' }], total: 1 }
      : { title: 'Big Gig', startDate: '2999-01-01T00:00:00Z' },
  ),
}));
vi.mock('@/components/BatchTransferPanel', () => ({ default: () => null }));
vi.mock('@/hooks/useTicketGifting', () => ({ useTicketGifting: () => ({ openGift: vi.fn() }) }));

import MyTicketsPage from '@/app/my-tickets/page';

describe('My Tickets (#1777)', () => {
  it('lists paginated registrations, downloads the PDF and refunds', async () => {
    URL.createObjectURL = vi.fn(() => 'blob:x');
    URL.revokeObjectURL = vi.fn();
    const fetchMock = vi.fn(async (..._a: unknown[]) => ({
      ok: true,
      json: async () => ({ pdfUrl: '/files/t1.pdf', chain: [] }),
      blob: async () => new Blob(['pdf']),
    }));
    vi.stubGlobal('fetch', fetchMock);

    render(<MyTicketsPage />);
    expect(await screen.findByText('Big Gig')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /pdf/i }));
    await waitFor(() =>
      expect(fetchMock).toHaveBeenCalledWith('/api/proxy/pdf-tickets/t1/generate', { method: 'POST' }),
    );

    fireEvent.click(screen.getByRole('button', { name: /request refund/i }));
    fireEvent.click((await screen.findAllByRole('button', { name: /request refund/i }))[1]);
    await waitFor(() =>
      expect(apiRequest).toHaveBeenCalledWith('/events/e1/registrations/r1', { method: 'DELETE' }),
    );
    vi.unstubAllGlobals();
  });
});
