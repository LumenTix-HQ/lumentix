import { Asset, BASE_FEE, Horizon, Memo, Operation, TransactionBuilder } from '@stellar/stellar-sdk';
import { NetworkType, WalletType } from '@/types/wallet';
import { getConnector } from './connectors';
import { getNetworkPassphrase } from './wallet-utils';

export interface EscrowPayment {
  sourcePublicKey: string;
  walletType: WalletType;
  network: NetworkType;
  destination: string;
  amount: number | string;
  currency: string;
  /** Intent / contribution UUID used to match the payment on the backend. */
  reference: string;
}

/** Encodes a UUID as a 32-byte hash memo (16 UUID bytes + 16 zero bytes). */
export function uuidMemoHex(uuid: string): string {
  const hex = uuid.replace(/-/g, '').toLowerCase();
  if (!/^[0-9a-f]{32}$/.test(hex)) throw new Error('Payment reference is not a UUID');
  return hex + '0'.repeat(32);
}

function assetFor(currency: string): Asset {
  if (currency.toUpperCase() === 'XLM') return Asset.native();
  const issuer = currency.toUpperCase() === 'USDC' ? process.env.NEXT_PUBLIC_USDC_ISSUER : undefined;
  if (!issuer) throw new Error(`Payments in ${currency} are not supported yet`);
  return new Asset(currency.toUpperCase(), issuer);
}

/** Builds, signs and submits a payment into escrow. Returns the transaction hash. */
export async function payToEscrow(p: EscrowPayment): Promise<string> {
  const server = new Horizon.Server(
    p.network === NetworkType.MAINNET
      ? 'https://horizon.stellar.org'
      : 'https://horizon-testnet.stellar.org',
  );
  const passphrase = getNetworkPassphrase(p.network);
  const source = await server.loadAccount(p.sourcePublicKey);
  const tx = new TransactionBuilder(source, { fee: BASE_FEE, networkPassphrase: passphrase })
    .addOperation(
      Operation.payment({
        destination: p.destination,
        asset: assetFor(p.currency),
        amount: Number(p.amount).toFixed(7),
      }),
    )
    .addMemo(Memo.hash(uuidMemoHex(p.reference)))
    .setTimeout(180)
    .build();

  const signed = await getConnector(p.walletType).signTransaction(tx.toXDR(), p.network);
  const result = await server.submitTransaction(TransactionBuilder.fromXDR(signed, passphrase));
  return result.hash;
}
