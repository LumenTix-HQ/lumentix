/** Trusted issuers, from STELLAR_ASSET_ISSUERS="USDC:G...,EURC:G...". */
export function assetIssuer(code: string): string | undefined {
  for (const pair of (process.env.STELLAR_ASSET_ISSUERS ?? '').split(',')) {
    const [name, issuer] = pair.split(':').map((part) => part.trim());
    if (name?.toUpperCase() === code.toUpperCase() && issuer) return issuer;
  }
  return undefined;
}

/** Matches code and issuer: anyone can mint an asset with a familiar code. */
export function isExpectedAsset(
  operation: { asset_type?: string; asset_code?: string; asset_issuer?: string },
  currency: string,
): boolean {
  if (currency.toUpperCase() === 'XLM') return operation.asset_type === 'native';
  const issuer = assetIssuer(currency);
  return (
    !!issuer &&
    operation.asset_code?.toUpperCase() === currency.toUpperCase() &&
    operation.asset_issuer === issuer
  );
}
