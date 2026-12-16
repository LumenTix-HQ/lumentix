import { isExpectedAsset } from './asset-issuers';

describe('isExpectedAsset', () => {
  const op = { asset_type: 'credit_alphanum4', asset_code: 'USDC', asset_issuer: 'GREAL' };
  beforeEach(() => (process.env.STELLAR_ASSET_ISSUERS = 'USDC:GREAL'));
  afterEach(() => delete process.env.STELLAR_ASSET_ISSUERS);

  it('accepts the configured issuer and rejects a look-alike', () => {
    expect(isExpectedAsset(op, 'USDC')).toBe(true);
    expect(isExpectedAsset({ ...op, asset_issuer: 'GFAKE' }, 'USDC')).toBe(false);
    expect(isExpectedAsset(op, 'XLM')).toBe(false);
    expect(isExpectedAsset({ asset_type: 'native' }, 'XLM')).toBe(true);
  });
});
