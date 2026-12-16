import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';

const useAuth = vi.fn();
const apiPost = vi.fn();

vi.mock('@/contexts/AuthContext', () => ({ useAuth: () => useAuth() }));
vi.mock('@/lib/api-client', () => ({ apiPost: (...a: unknown[]) => apiPost(...a) }));
vi.mock('@stellar/freighter-api', () => ({
  requestAccess: vi.fn().mockResolvedValue({ address: 'GKEY' }),
  signMessage: vi.fn().mockResolvedValue({ signedMessage: 'signed-message' }),
}));

// eslint-disable-next-line import/first
import WalletLinkSection from '@/components/WalletLinkSection';

describe('WalletLinkSection (#1779)', () => {
  const onLinked = vi.fn();
  const onToast = vi.fn();

  beforeEach(() => {
    vi.clearAllMocks();
    useAuth.mockReturnValue({ isAuthenticated: true });
    apiPost.mockImplementation(async (path: string) =>
      path === '/wallet/challenge' ? { message: 'Sign this: n1' } : { id: 'u1' },
    );
  });

  it('links through /wallet/* and never handles tokens', async () => {
    const user = userEvent.setup();
    render(<WalletLinkSection linkedAddress={null} onLinked={onLinked} onToast={onToast} />);

    await user.click(screen.getByRole('button', { name: /link freighter wallet/i }));
    await screen.findByText('Sign this: n1');
    await user.click(screen.getByRole('button', { name: /sign with freighter/i }));

    await waitFor(() => expect(onLinked).toHaveBeenCalledWith('GKEY'));
    expect(apiPost.mock.calls).toEqual([
      ['/wallet/challenge', { publicKey: 'GKEY' }],
      ['/wallet/verify', { publicKey: 'GKEY', signature: 'signed-message' }],
    ]);
  });

  it('blocks linking when not authenticated', async () => {
    useAuth.mockReturnValue({ isAuthenticated: false });
    const user = userEvent.setup();
    render(<WalletLinkSection linkedAddress={null} onLinked={onLinked} onToast={onToast} />);

    await user.click(screen.getByRole('button', { name: /link freighter wallet/i }));

    expect(apiPost).not.toHaveBeenCalled();
  });
});
