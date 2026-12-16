'use client';

import { useState, useCallback } from 'react';
import { useWallet } from '@/contexts/WalletContext';
import { SponsorTier } from '@/components/SponsorTierCard';
import { apiPost } from '@/lib/api-client';
import { payToEscrow } from '@/lib/stellar/escrow-payment';

export type ContributionStatus = 'idle' | 'initiating' | 'signing' | 'confirming' | 'confirmed' | 'failed';

export interface ContributionResult {
  rank?: number;
  transactionHash?: string;
  contributionId?: string;
}

interface ContributionIntent {
  contributionId: string;
  escrowWallet: string;
  amount: number;
  currency: string;
}

export function useSponsorContribution(eventId: string) {
  const { publicKey, walletType, network } = useWallet();
  const [status, setStatus] = useState<ContributionStatus>('idle');
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<ContributionResult | null>(null);

  const contribute = useCallback(
    async (tier: SponsorTier) => {
      if (!publicKey || !walletType) {
        setError('Wallet not connected');
        return;
      }

      setStatus('initiating');
      setError(null);
      setResult(null);

      let paidHash: string | undefined;
      try {
        const intent = await apiPost<ContributionIntent>(
          `/events/${eventId}/tiers/contribute/intent`,
          { tierId: tier.id },
        );

        setStatus('signing');
        paidHash = await payToEscrow({
          sourcePublicKey: publicKey,
          walletType,
          network,
          destination: intent.escrowWallet,
          amount: intent.amount,
          currency: intent.currency,
          reference: intent.contributionId,
        });

        setStatus('confirming');
        await apiPost(`/events/${eventId}/tiers/contribute/confirm`, { transactionHash: paidHash });
        setResult({ transactionHash: paidHash, contributionId: intent.contributionId });
        setStatus('confirmed');
      } catch (err) {
        const msg = err instanceof Error ? err.message : 'Contribution failed';
        if (!paidHash && /user declined|cancelled/i.test(msg)) {
          setStatus('idle');
          return;
        }
        setError(
          paidHash ? `Payment sent (${paidHash}) but not yet confirmed: ${msg}` : msg,
        );
        setStatus('failed');
      }
    },
    [eventId, publicKey, walletType, network],
  );

  const reset = useCallback(() => {
    setStatus('idle');
    setError(null);
    setResult(null);
  }, []);

  return { status, error, result, contribute, reset };
}
