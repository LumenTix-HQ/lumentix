import { describe, it, expect, vi } from 'vitest';
import { render, screen } from '@testing-library/react';

vi.mock('@/components/events/EventCard', () => ({
  default: ({ event }: { event: { title: string } }) => <div>{event.title}</div>,
}));
vi.mock('@/components/recommendations/RecommendationStrip', () => ({ default: () => null }));
vi.mock('@/lib/pwa/offline-events', () => ({
  precacheEventData: vi.fn(),
  eventDataUrls: () => [],
}));

import EventsPage from '@/app/events/page';

describe('events page (#1772)', () => {
  it('renders the list from a 200 response', async () => {
    vi.stubGlobal('IntersectionObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal(
      'fetch',
      vi.fn().mockResolvedValue({
        ok: true,
        json: async () => ({ data: [{ id: '1', title: 'Public Gig' }] }),
      }),
    );
    render(<EventsPage />);
    expect(await screen.findByText('Public Gig')).toBeInTheDocument();
  });
});
