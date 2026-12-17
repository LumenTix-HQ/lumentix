/** The exact text a coordinator signs: it fixes where the money goes. */
export function approvalMessage(payout: {
  id: string;
  amount: string | number;
  currency: string;
  organizerWallet: string;
  nonce: string;
}): string {
  return [
    'lumentix-payout:v1',
    payout.id,
    Number(payout.amount).toFixed(7),
    payout.currency.toUpperCase(),
    payout.organizerWallet,
    payout.nonce,
  ].join('|');
}
