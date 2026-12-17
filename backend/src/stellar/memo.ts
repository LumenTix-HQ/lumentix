import { Memo } from '@stellar/stellar-sdk';

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

/**
 * A UUID is 36 characters and a text memo holds 28 bytes, so ids travel as a
 * hash memo: 16 UUID bytes followed by 16 zero bytes.
 */
export function toMemo(value: string): Memo {
  return UUID.test(value)
    ? Memo.hash(value.replace(/-/g, '') + '0'.repeat(32))
    : Memo.text(value);
}
