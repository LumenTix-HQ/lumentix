'use client';

import { useState, useEffect } from 'react';
import { useWallet } from '@/contexts/WalletContext';
import { WalletType } from '@/types/wallet';
import usePaymentStatus from '@/hooks/usePaymentStatus';
import { useWalletBalance } from '@/hooks/useWalletBalance';
import { InsufficientFundsWarning } from '@/components/payments/InsufficientFundsWarning';
import TaxBreakdown from '@/components/TaxBreakdown';
import type { TaxCalculationResult } from '@/types/tax';
import { announceCartUpdate } from '@/lib/a11y';
import { apiPost } from '@/lib/api-client';
import { payToEscrow } from '@/lib/stellar/escrow-payment';

interface PaymentFlowProps {
  eventId: string;
  ticketPrice: number;
  currency: string;
}

type FlowState = 'idle' | 'connecting' | 'initiating' | 'polling' | 'confirmed' | 'failed';

interface PaymentIntent {
  paymentId: string;
  memo: string;
  amount: number;
  currency: string;
  escrowWallet: string;
}

export default function PaymentFlow({ eventId, ticketPrice, currency }: PaymentFlowProps) {
  const wallet = useWallet();
  const isConnected = wallet.state?.isConnected ?? wallet.isConnected;
  const connectWallet = wallet.state ? wallet.connectWallet : (wallet as any).connect;
  const { balance, hasInsufficientFunds, shortfall: getShortfall, refreshBalance } = useWalletBalance();

  const [flowState, setFlowState] = useState<FlowState>('idle');
  const [paymentId, setPaymentId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [taxResult, setTaxResult] = useState<TaxCalculationResult | null>(null);

  const { status: paymentStatus, timedOut: statusTimedOut } = usePaymentStatus(paymentId);
  const { networkMismatch } = useWallet();

  // Use tax-inclusive price for insufficiency check when tax has been calculated
  const effectivePrice = taxResult ? taxResult.totalPrice / 100 : ticketPrice;
  const insufficientFunds = effectivePrice > 0 && hasInsufficientFunds(effectivePrice);
  const shortfall = getShortfall(effectivePrice);
  const isBlocked = !isConnected || flowState !== 'idle' || insufficientFunds || networkMismatch;
  const isBusy = flowState === 'connecting' || flowState === 'initiating';

  // Refresh balance after successful payment
  useEffect(() => {
    if (paymentStatus === 'CONFIRMED') {
      refreshBalance();
      announceCartUpdate('Payment confirmed. Your ticket is ready to download.');
    }
  }, [paymentStatus, refreshBalance]);

  if (paymentStatus === 'CONFIRMED') {
    return (
      <div className="space-y-3">
        <div
          role="status"
          className="bg-green-500/10 border border-green-500/20 text-green-400 p-3 rounded-xl text-center font-medium"
        >
          ✓ Payment confirmed!
        </div>
        <a
          href={`/my-tickets?paymentId=${paymentId}`}
          className="block w-full bg-green-600 text-white text-center py-3 rounded-xl font-semibold hover:bg-green-500 transition-colors"
        >
          Download Ticket
        </a>
      </div>
    );
  }

  if (statusTimedOut && paymentStatus !== 'CONFIRMED' && paymentStatus !== 'FAILED') {
    return (
      <div
        role="status"
        className="bg-yellow-500/10 border border-yellow-500/20 text-yellow-300 p-3 rounded-xl text-sm text-center"
      >
        Your payment is still processing. This is taking longer than expected — check back
        later in <a href={`/my-tickets?paymentId=${paymentId}`} className="underline font-medium">My Tickets</a>.
      </div>
    );
  }

  if (paymentStatus === 'FAILED' || flowState === 'failed') {
    return (
      <div className="space-y-3">
        <div role="alert" className="bg-red-500/10 border border-red-500/20 text-red-400 p-3 rounded-xl text-sm">
          {error || 'Payment failed. Please try again.'}
        </div>
        <button
          onClick={() => { setFlowState('idle'); setError(null); setPaymentId(null); }}
          className="w-full bg-blue-600 text-white py-3 rounded-xl font-semibold hover:bg-blue-500 transition-colors"
        >
          Try Again
        </button>
      </div>
    );
  }

  if (flowState === 'polling') {
    return (
      <div className="text-center space-y-2 py-2" role="status" aria-live="polite">
        <div className="animate-spin mx-auto h-7 w-7 border-[3px] border-blue-500 border-t-transparent rounded-full" aria-hidden="true" />
        <p className="text-sm text-gray-400">Confirming payment on Stellar…</p>
      </div>
    );
  }

  const handleRegister = async () => {
    setError(null);

    if (!isConnected) {
      setFlowState('connecting');
      announceCartUpdate('Connecting wallet…');
      try {
        await connectWallet?.(WalletType.FREIGHTER);
      } catch {
        setError('Failed to connect wallet');
        setFlowState('idle');
        return;
      }
    }

    const state = wallet.state ?? (wallet as any);
    setFlowState('initiating');
    announceCartUpdate('Initiating payment…');
    try {
      if (!state.publicKey || !state.walletType) {
        throw new Error('Connect your wallet, then try again.');
      }
      const intent = await apiPost<PaymentIntent>('/payments/intent', { eventId, currency });
      const transactionHash = await payToEscrow({
        sourcePublicKey: state.publicKey,
        walletType: state.walletType,
        network: state.network,
        destination: intent.escrowWallet,
        amount: intent.amount,
        currency: intent.currency,
        reference: intent.memo,
      });
      await apiPost('/payments/confirm', { transactionHash });
      setPaymentId(intent.paymentId);
      setFlowState('polling');
    } catch (e: any) {
      setError(e.message);
      setFlowState('failed');
    }
  };

  // Compute display price — use tax total if available
  const displayTotal = taxResult
    ? `${(taxResult.totalPrice / 100).toFixed(2)} ${currency} (incl. tax)`
    : ticketPrice === 0
    ? 'Free'
    : `${ticketPrice} ${currency}`;

  return (
    <div className="space-y-3">
      {error && <p id={`payment-error-${eventId}`} role="alert" className="text-red-400 text-sm">{error}</p>}

      {/* Tax breakdown — only shown for paid tickets */}
      {ticketPrice > 0 && (
        <TaxBreakdown
          eventId={eventId}
          basePrice={ticketPrice * 100} // convert to cents
          currency={currency}
          onTaxCalculated={setTaxResult}
        />
      )}

      {/* Insufficient funds warning */}
      {insufficientFunds && (
        <InsufficientFundsWarning
          balance={balance}
          requiredAmount={effectivePrice + 0.50001}
          shortfall={shortfall}
        />
      )}

      <button
        type="button"
        onClick={handleRegister}
        disabled={isBlocked}
        aria-busy={isBusy}
        aria-describedby={
          [
            error ? `payment-error-${eventId}` : null,
            !isConnected ? `payment-wallet-hint-${eventId}` : null,
          ]
            .filter(Boolean)
            .join(' ') || undefined
        }
        className={`w-full py-3 rounded-xl font-semibold transition-colors ${
          isBlocked
            ? 'bg-gray-700 text-gray-400 cursor-not-allowed'
            : 'bg-blue-600 text-white hover:bg-blue-500 disabled:opacity-50 disabled:cursor-not-allowed'
        }`}
      >
        {networkMismatch
          ? 'Network mismatch — fix to continue'
          : flowState === 'connecting'
          ? 'Connecting wallet…'
          : flowState === 'initiating'
          ? 'Initiating payment…'
          : !isConnected
          ? 'Connect Wallet & Register'
          : ticketPrice === 0
          ? 'Register (Free)'
          : `Register — ${displayTotal}`}
      </button>

      {!isConnected && (
        <p id={`payment-wallet-hint-${eventId}`} className="text-xs text-gray-500 text-center">
          Requires Freighter wallet
        </p>
      )}
    </div>
  );
}
