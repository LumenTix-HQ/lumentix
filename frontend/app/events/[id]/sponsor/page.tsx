'use client';

import { useEffect, useState } from 'react';
import { useParams, useRouter } from 'next/navigation';
import { SponsorTierCard, SponsorTier } from '@/components/SponsorTierCard';
import { useSponsorContribution } from '@/hooks/useSponsorContribution';
import { useWallet } from '@/contexts/WalletContext';
import { WalletType } from '@/types/wallet';
import { apiClient, apiGet } from '@/lib/api-client';

interface EventSummary {
  id: string;
  title: string;
  sponsorTiers?: SponsorTier[];
}

export default function SponsorPage() {
  const params = useParams<{ id: string }>();
  const router = useRouter();
  const eventId = params.id;

  const { isConnected, connect } = useWallet();
  const { status, error, result, contribute, reset } = useSponsorContribution(eventId);

  const [event, setEvent] = useState<EventSummary | null>(null);
  const [loading, setLoading] = useState(true);
  const [fetchError, setFetchError] = useState<string | null>(null);
  const [selectedTier, setSelectedTier] = useState<SponsorTier | null>(null);

  useEffect(() => {
    setLoading(true);
    Promise.all([apiClient.getSponsorEvent(eventId), apiGet<any>(`/events/${eventId}/tiers`)])
      .then(([data, response]) => {
        const tiers: SponsorTier[] = (Array.isArray(response) ? response : (response?.data ?? []))
          .map((t: any) => ({
            id: t.id,
            name: t.name,
            minAmount: Number(t.price),
            maxContributors: t.maxSponsors,
            benefits: t.benefits ? String(t.benefits).split('\n').filter(Boolean) : [],
            currency: (data as { currency?: string }).currency,
          }))
          .sort((a: SponsorTier, b: SponsorTier) => a.minAmount - b.minAmount);
        setEvent({ ...data, sponsorTiers: tiers });
        setLoading(false);
      })
      .catch(() => {
        setFetchError('Failed to load event details');
        setLoading(false);
      });
  }, [eventId]);

  const handleTierSelect = (tier: SponsorTier) => {
    setSelectedTier(tier);
    reset();
  };

  const handleContribute = async () => {
    if (!selectedTier) return;
    if (!isConnected) {
      await connect(WalletType.FREIGHTER);
      return;
    }
    await contribute(selectedTier);
  };

  // ── Thank-you screen ───────────────────────────────────────────────────────
  if (status === 'confirmed' && result) {
    return (
      <main className="min-h-screen bg-[#060609] text-white flex items-center justify-center px-4">
        <div className="max-w-md w-full text-center">
          <div className="text-6xl mb-6">🏆</div>
          <h1 className="text-3xl font-extrabold mb-3 text-transparent bg-clip-text bg-gradient-to-r from-blue-400 to-purple-400">
            Thank you for sponsoring!
          </h1>
          <p className="text-gray-400 mb-4">
            Your contribution to <strong className="text-white">{event?.title}</strong> has been confirmed.
          </p>
          {result.rank && (
            <p className="text-lg font-semibold text-blue-400 mb-6">
              You are sponsor #{result.rank} on the leaderboard
            </p>
          )}
          {result.transactionHash && (
            <a
              href={`https://stellar.expert/explorer/testnet/tx/${result.transactionHash}`}
              target="_blank"
              rel="noopener noreferrer"
              className="text-xs text-gray-500 underline hover:text-gray-300 block mb-8"
            >
              View transaction on Stellar Expert
            </a>
          )}
          <button
            onClick={() => router.push(`/events/${eventId}`)}
            className="px-6 py-3 rounded-full bg-blue-600 hover:bg-blue-500 text-white font-semibold transition-colors"
          >
            Back to Event
          </button>
        </div>
      </main>
    );
  }

  // ── Main page ──────────────────────────────────────────────────────────────
  return (
    <main className="min-h-screen bg-[#060609] text-white px-4 pb-20 pt-28">
      <div className="max-w-4xl mx-auto">
        {loading && (
          <p className="text-gray-400 text-center animate-pulse">Loading event…</p>
        )}

        {fetchError && (
          <p role="alert" className="text-red-400 text-center">{fetchError}</p>
        )}

        {event && !loading && (
          <>
            <header className="mb-10">
              <p className="text-blue-400 text-sm font-semibold uppercase tracking-wider mb-2">Become a Sponsor</p>
              <h1 className="text-3xl sm:text-4xl font-extrabold text-white">{event.title}</h1>
            </header>

            <div className="grid grid-cols-1 lg:grid-cols-2 gap-8">
              {/* Tier selection */}
              <section aria-labelledby="tiers-heading">
                <h2 id="tiers-heading" className="text-lg font-bold text-white mb-4">Select a Tier</h2>
                {!event.sponsorTiers?.length ? (
                  <p className="text-gray-500">No sponsor tiers available for this event.</p>
                ) : (
                  <div className="space-y-3" role="radiogroup" aria-label="Sponsor tiers">
                    {event.sponsorTiers.map((tier) => (
                      <SponsorTierCard
                        key={tier.id}
                        tier={tier}
                        selected={selectedTier?.id === tier.id}
                        onSelect={handleTierSelect}
                      />
                    ))}
                  </div>
                )}
              </section>

              {/* Contribution form */}
              <section aria-labelledby="form-heading">
                <h2 id="form-heading" className="text-lg font-bold text-white mb-4">Contribution Details</h2>
                <div className="rounded-2xl border border-white/10 bg-white/5 p-6 space-y-5">
                  <p className="text-sm text-gray-300">
                    {selectedTier
                      ? `Amount: ${selectedTier.minAmount} ${selectedTier.currency ?? 'XLM'}`
                      : 'Select a tier to see its price.'}
                  </p>

                  {/* Error */}
                  {error && (
                    <p role="alert" className="text-sm text-red-400 bg-red-500/10 rounded-xl px-4 py-3">
                      {error}
                    </p>
                  )}

                  {/* Submit */}
                  <button
                    type="button"
                    onClick={handleContribute}
                    disabled={!selectedTier || ['initiating', 'signing', 'confirming'].includes(status)}
                    aria-busy={['initiating', 'signing', 'confirming'].includes(status)}
                    className="w-full py-3 rounded-full bg-blue-600 hover:bg-blue-500 disabled:opacity-50 disabled:cursor-not-allowed text-white font-semibold transition-colors"
                  >
                    {!isConnected
                      ? 'Connect Wallet to Contribute'
                      : status === 'initiating'
                      ? 'Initiating…'
                      : status === 'signing'
                      ? 'Waiting for signature…'
                      : status === 'confirming'
                      ? 'Confirming on-chain…'
                      : 'Contribute'}
                  </button>
                </div>
              </section>
            </div>
          </>
        )}
      </div>
    </main>
  );
}
