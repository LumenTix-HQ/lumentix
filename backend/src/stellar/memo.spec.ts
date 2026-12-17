import { toMemo } from './memo';

describe('toMemo', () => {
  it('round-trips a UUID through a hash memo', () => {
    const id = '3f1c2a9e-1b2c-4d5e-8f90-123456789abc';
    const memo = toMemo(id);
    expect(memo.type).toBe('hash');
    expect((memo.value as Buffer).toString('hex')).toBe(
      id.replace(/-/g, '') + '0'.repeat(32),
    );
  });
});
