import { describe, it, expect, vi } from 'vitest';
import { render, screen, waitFor } from '@testing-library/react';

const apiGet = vi.fn().mockResolvedValue({ data: [] });
const router = { replace: vi.fn(), push: vi.fn() };
const auth = { user: { id: 'u1', role: 'organizer' }, isLoading: false, isAuthenticated: true };

vi.mock('next/navigation', () => ({ useRouter: () => router }));
vi.mock('@/contexts/AuthContext', () => ({ useAuth: () => auth }));
vi.mock('@/lib/api-client', () => ({
  apiGet: (...a: unknown[]) => apiGet(...a),
  apiPost: vi.fn(),
  apiClient: { getMyReviews: vi.fn().mockResolvedValue({ data: [] }) },
}));
vi.mock('@/components/reviews/SentimentPanel', () => ({ SentimentPanel: () => null }));

import OrganizerDashboardPage from '@/app/organizer/dashboard/page';
import ReviewsPage from '@/app/reviews/page';

describe('cookie-session organizer and review pages (#1778)', () => {
  it('lists the signed-in organizer\'s events', async () => {
    render(<OrganizerDashboardPage />);
    await waitFor(() => expect(apiGet).toHaveBeenCalledWith('/events?organizerId=u1&limit=100'));
    expect(router.replace).not.toHaveBeenCalled();
  });

  it('does not ask a signed-in user to sign in', () => {
    render(<ReviewsPage />);
    expect(screen.queryByText(/sign in to submit reviews/i)).not.toBeInTheDocument();
  });
});
