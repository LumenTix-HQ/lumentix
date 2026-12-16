import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderHook, act } from '@testing-library/react';

const apiPost = vi.fn();
const payToEscrow = vi.fn();

vi.mock('@/contexts/WalletContext', () => ({
  useWallet: () => ({ publicKey: 'GABC', walletType: 'freighter', network: 'testnet' }),
}));
vi.mock('@/lib/api-client', () => ({ apiPost: (...a: unknown[]) => apiPost(...a) }));
vi.mock('@/lib/stellar/escrow-payment', () => ({
  payToEscrow: (...a: unknown[]) => payToEscrow(...a),
}));

// eslint-disable-next-line import/first
import { useSponsorContribution } from '@/hooks/useSponsorContribution';

const tier = { id: 'tier-1', name: 'Gold', minAmount: 500, currency: 'XLM' };

describe('useSponsorContribution (#1781)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    apiPost.mockResolvedValue({
      contributionId: 'c-1',
      escrowWallet: 'GESCROW',
      amount: 500,
      currency: 'XLM',
    });
    payToEscrow.mockResolvedValue('hash-1');
  });

  it('runs intent, payment, then confirm', async () => {
    const { result } = renderHook(() => useSponsorContribution('evt-1'));
    await act(() => result.current.contribute(tier));

    expect(apiPost.mock.calls).toEqual([
      ['/events/evt-1/tiers/contribute/intent', { tierId: 'tier-1' }],
      ['/events/evt-1/tiers/contribute/confirm', { transactionHash: 'hash-1' }],
    ]);
    expect(payToEscrow).toHaveBeenCalledWith(
      expect.objectContaining({ destination: 'GESCROW', amount: 500, reference: 'c-1' }),
    );
    expect(result.current.status).toBe('confirmed');
  });

  it('carries an intent failure into a failed status', async () => {
    apiPost.mockRejectedValue(new Error('Tier is full'));
    const { result } = renderHook(() => useSponsorContribution('evt-1'));
    await act(() => result.current.contribute(tier));

    expect(result.current.status).toBe('failed');
    expect(result.current.error).toBe('Tier is full');
    expect(payToEscrow).not.toHaveBeenCalled();
  });
});
