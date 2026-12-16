import { describe, it, expect, vi } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';

const apiPost = vi.fn().mockResolvedValue({ id: 'e1', title: 'Gig' });
vi.mock('@/lib/api-client', () => ({
  apiPost: (...a: unknown[]) => apiPost(...a),
  apiGet: vi.fn().mockResolvedValue({ data: [] }),
}));
vi.mock('@/contexts/WalletContext', () => ({ useWallet: () => ({ publicKey: 'G' }) }));
vi.mock('@/contexts/AuthContext', () => ({ useAuth: () => ({ user: { role: 'organizer' } }) }));
vi.mock('@/components/ImageDropzone', () => ({ default: () => null }));
vi.mock('@/components/events/EventForm', () => ({
  default: ({ onSubmit }: { onSubmit: (v: unknown) => void }) => (
    <button
      onClick={() =>
        onSubmit({
          title: 'Gig',
          startDate: '2027-01-01T10:00',
          endDate: '2027-01-01T12:00',
          timezone: 'UTC',
          ticketPrice: 1,
          currency: 'XLM',
          status: 'draft',
          sponsorshipEnabled: true,
          sponsorTiers: [{ name: 'Gold', minAmount: 10 }],
        })
      }
    >
      create
    </button>
  ),
}));

import CreateEventPage from '@/app/create/page';

describe('create event page (#1773)', () => {
  it('sends only DTO fields, then posts the tiers', async () => {
    render(<CreateEventPage />);
    fireEvent.click(screen.getByText('create'));
    await waitFor(() => expect(apiPost).toHaveBeenCalledTimes(2));
    expect(apiPost.mock.calls[0][1]).not.toHaveProperty('timezone');
    expect(apiPost.mock.calls[1]).toEqual([
      'events/e1/tiers',
      { name: 'Gold', price: 10, maxSponsors: 100, benefits: undefined },
    ]);
  });
});
