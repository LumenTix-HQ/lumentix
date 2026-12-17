import {
  BadRequestException,
  Injectable,
  InternalServerErrorException,
  Logger,
  OnModuleDestroy,
  Optional,
} from '@nestjs/common';
import { ConfigService } from '@nestjs/config';
import { InjectRepository } from '@nestjs/typeorm';
import { InjectQueue } from '@nestjs/bull';
import { Repository } from 'typeorm';
import { Queue } from 'bull';
import { UsersService } from '../users/users.service';
import { verifySignature as verifyStellarSignature } from './verify-signature.util';
import { InsufficientBalanceException } from '../common/exceptions/insufficient-balance.exception';
import { Payment } from '../payments/entities/payment.entity';
import {
  Horizon,
  Transaction,
  FeeBumpTransaction,
  Keypair,
  TransactionBuilder,
  BASE_FEE,
  Operation,
  Asset,
} from '@stellar/stellar-sdk';
import * as crypto from 'crypto';
import { toMemo } from './memo';
import { PersistedXdr, XdrStatus } from './entities/persisted-xdr.entity';
import { assetIssuer } from './asset-issuers';

export type PaymentCallback = (
  payment: Horizon.ServerApi.PaymentOperationRecord,
) => void;

export interface EscrowKeypair {
  publicKey: string;
  /** Raw secret — caller is responsible for encrypting before storage */
  secret: string;
}

/** Name of the Bull queue that retries a payment's persisted signed XDR after a Horizon timeout. */
export const PAYMENT_RETRY_QUEUE = 'payment-retry';

/**
 * True for Horizon submission failures that are transient/network-level
 * (timeout, connection reset, DNS failure, HTTP 408) rather than a
 * definitive on-chain rejection (e.g. bad sequence number, insufficient
 * balance) -- only these are worth retrying with the same signed XDR.
 */
export function isHorizonTimeoutError(err: unknown): boolean {
  const e = err as {
    code?: string;
    message?: string;
    response?: { status?: number };
  } | null;
  if (!e) return false;
  if (e.response?.status === 408) return true;
  if (e.code && ['ECONNABORTED', 'ETIMEDOUT', 'ECONNRESET', 'ENOTFOUND', 'EAI_AGAIN'].includes(e.code)) {
    return true;
  }
  if (typeof e.message === 'string' && /timeout|timed out/i.test(e.message)) {
    return true;
  }
  return false;
}

@Injectable()
export class StellarService implements OnModuleDestroy {
  private readonly logger = new Logger(StellarService.name);
  private readonly server: Horizon.Server;
  private readonly networkPassphrase: string;
  private streamCloser: (() => void) | null = null;

  constructor(
    private readonly configService: ConfigService,
    private readonly usersService: UsersService,
    @Optional()
    @InjectRepository(Payment)
    private readonly paymentsRepository?: Repository<Payment>,
    @Optional()
    @InjectQueue(PAYMENT_RETRY_QUEUE)
    private readonly paymentRetryQueue?: Queue,
    @Optional()
    @InjectRepository(PersistedXdr)
    private readonly xdrRepository?: Repository<PersistedXdr>,
  ) {
    const horizonUrl =
      this.configService.get<string>('stellar.horizonUrl') ??
      'https://horizon-testnet.stellar.org';
    this.networkPassphrase =
      this.configService.get<string>('stellar.networkPassphrase') ??
      'Test SDF Network ; September 2015';

    this.server = new Horizon.Server(horizonUrl);
    this.logger.log(`StellarService initialised → ${horizonUrl}`);
  }

  /**
   * Check connectivity to the Stellar Horizon server (for health checks).
   */
  async checkConnectivity(): Promise<void> {
    await this.server.ledgers().limit(1).call();
  }

  // ─── Existing methods ────────────────────────────────────────────────────

  async getAccount(publicKey: string): Promise<Horizon.AccountResponse> {
    this.logger.debug(`getAccount: ${publicKey}`);
    return this.server.loadAccount(publicKey);
  }

  async submitTransaction(
    xdr: string,
  ): Promise<Horizon.HorizonApi.SubmitTransactionResponse> {
    this.logger.debug('submitTransaction');
    const tx: Transaction | FeeBumpTransaction = new Transaction(
      xdr,
      this.networkPassphrase,
    );
    return this.server.submitTransaction(tx);
  }

  /**
   * Persist the XDR to the database, then broadcast it to Horizon.
   * On broadcast failure the persisted record enables later replay.
   */
  async persistAndSubmitTransaction(
    xdr: string,
    paymentId?: string,
  ): Promise<Horizon.HorizonApi.SubmitTransactionResponse> {
    const xdrRepository = this.xdrRepository;
    if (!xdrRepository) {
      // Persistence is not configured (e.g. unit tests): submit directly.
      return this.submitTransaction(xdr);
    }

    const record = xdrRepository.create({
      xdr,
      networkPassphrase: this.networkPassphrase,
      status: XdrStatus.PENDING,
      paymentId: paymentId ?? null,
    });
    const saved = await xdrRepository.save(record);

    try {
      const result = await this.submitTransaction(xdr);

      saved.status = result.successful ? XdrStatus.CONFIRMED : XdrStatus.FAILED;
      saved.transactionHash = result.hash ?? null;
      if (!result.successful) {
        saved.lastError =
          (result as { extras?: { result_codes?: { transaction?: string } } }).extras?.result_codes?.transaction ?? 'Submission failed';
      }
      await xdrRepository.save(saved);

      return result;
    } catch (err: unknown) {
      saved.status = XdrStatus.FAILED;
      saved.lastError = err instanceof Error ? err.message : String(err);
      saved.nextRetryAt = new Date(Date.now() + 30_000); // first retry in 30s
      await xdrRepository.save(saved);
      throw err;
    }
  }

  async getTransaction(
    hash: string,
  ): Promise<Horizon.ServerApi.TransactionRecord> {
    this.logger.debug(`getTransaction: ${hash}`);
    const record = await this.server.transactions().transaction(hash).call();

    // A UUID does not fit in a 28-byte text memo, so wallets send it as a
    // hash memo (16 UUID bytes + 16 zero bytes). Decode it here so every
    // caller sees the UUID string.
    if (record.memo_type === 'hash' && record.memo) {
      const hex = Buffer.from(record.memo, 'base64').toString('hex');
      if (/^[0-9a-f]{32}0{32}$/.test(hex)) {
        record.memo = hex
          .slice(0, 32)
          .replace(/^(.{8})(.{4})(.{4})(.{4})(.{12})$/, '$1-$2-$3-$4-$5');
      }
    }
    return record;
  }

  async getTransactionOperations(
    hash: string,
  ): Promise<Horizon.ServerApi.OperationRecord[]> {
    const ops = await this.server.operations().forTransaction(hash).call();
    return ops.records;
  }

  extractAndValidateMemo(
    txRecord: Horizon.ServerApi.TransactionRecord,
  ): string {
    const memo =
      typeof txRecord.memo === 'string' ? txRecord.memo.trim() : undefined;

    if (!memo) {
      throw new BadRequestException(
        'Transaction is missing a memo. Cannot correlate with a payment or contribution intent.',
      );
    }

    return memo;
  }

  streamPayments(
    callback: PaymentCallback,
    options: { cursor?: string; onError?: (error: unknown) => void } = {},
  ): () => void {
    this.logger.debug('streamPayments: opening stream');

    const close = this.server
      .payments()
      .cursor(options.cursor ?? 'now')
      .stream({
        onmessage: (payment) => {
          callback(payment as Horizon.ServerApi.PaymentOperationRecord);
        },
        onerror: (error) => {
          this.logger.error('streamPayments error', error);
          options.onError?.(error);
        },
      });

    this.streamCloser = close;
    return close;
  }

  // ─── Escrow methods ──────────────────────────────────────────────────────

  /**
   * Generate a new Stellar keypair for use as an escrow account.
   * The caller must encrypt `secret` before persisting it.
   */
  generateEscrowKeypair(): EscrowKeypair {
    const keypair = Keypair.random();
    return { publicKey: keypair.publicKey(), secret: keypair.secret() };
  }

  /**
   * Fund a new escrow account using the platform funding account.
   * Submits a createAccount operation from the funder to the new escrow.
   *
   * @param funderSecret  Secret key of the account paying the starting balance
   * @param escrowPublicKey  New account to create
   * @param startingBalance  XLM to seed (minimum 1 XLM on testnet)
   */
  async fundEscrowAccount(
    funderSecret: string,
    escrowPublicKey: string,
    startingBalance: string = '2',
  ): Promise<Horizon.HorizonApi.SubmitTransactionResponse> {
    this.logger.debug(`fundEscrowAccount: escrow=${escrowPublicKey}`);
    await this.checkPlatformBalance();

    const funderKeypair = Keypair.fromSecret(funderSecret);
    const funderAccount = await this.server.loadAccount(
      funderKeypair.publicKey(),
    );

    const tx = new TransactionBuilder(funderAccount, {
      fee: BASE_FEE,
      networkPassphrase: this.networkPassphrase,
    })
      .addOperation(
        Operation.createAccount({
          destination: escrowPublicKey,
          startingBalance,
        }),
      )
      .setTimeout(30)
      .build();

    tx.sign(funderKeypair);
    return this.server.submitTransaction(tx);
  }

  /**
   * Release all funds held in an escrow account to the destination wallet
   * and close the escrow account.
   *
   * Transfers every non-native asset balance (e.g. USDC) via individual
   * `payment` operations first, then merges the account to sweep the
   * remaining native XLM balance to the destination.
   *
   * @param escrowSecret  Decrypted secret key of the escrow account
   * @param destination   Recipient's Stellar public key (e.g. organizer wallet)
   */
  async releaseEscrowFunds(
    escrowSecret: string,
    destination: string,
  ): Promise<Horizon.HorizonApi.SubmitTransactionResponse> {
    this.logger.debug(`releaseEscrowFunds: destination=${destination}`);

    const escrowKeypair = Keypair.fromSecret(escrowSecret);
    const escrowAccount = await this.server.loadAccount(
      escrowKeypair.publicKey(),
    );

    const txBuilder = new TransactionBuilder(escrowAccount, {
      fee: BASE_FEE,
      networkPassphrase: this.networkPassphrase,
    });

    // Send each non-native asset balance before merging
    for (const balance of escrowAccount.balances) {
      if (balance.asset_type !== 'native' && parseFloat(balance.balance) > 0) {
        const bal = balance as Horizon.HorizonApi.BalanceLine<
          'credit_alphanum4' | 'credit_alphanum12'
        >;
        txBuilder.addOperation(
          Operation.payment({
            destination,
            asset: new Asset(bal.asset_code, bal.asset_issuer),
            amount: bal.balance,
          }),
        );
      }
    }

    // Merge account to send remaining XLM and close the escrow
    txBuilder.addOperation(Operation.accountMerge({ destination }));

    const tx = txBuilder.setTimeout(30).build();
    tx.sign(escrowKeypair);
    return this.server.submitTransaction(tx);
  }

  /**
   * Builds and signs a payment transaction without submitting it. Useful
   * when the caller needs to persist the signed XDR (e.g. for retry-on-
   * timeout) before calling submitTransaction() itself.
   */
  async buildSignedPaymentXdr(
    escrowSecret: string,
    destination: string,
    amount: string,
    assetCode: string = 'XLM',
    assetIssuer?: string,
  ): Promise<string> {
    const escrowKeypair = Keypair.fromSecret(escrowSecret);
    const escrowAccount = await this.server.loadAccount(
      escrowKeypair.publicKey(),
    );

    const asset =
      assetCode.toUpperCase() === 'XLM'
        ? Asset.native()
        : new Asset(assetCode, assetIssuer);

    const tx = new TransactionBuilder(escrowAccount, {
      fee: BASE_FEE,
      networkPassphrase: this.networkPassphrase,
    })
      .addOperation(
        Operation.payment({
          destination,
          asset,
          amount,
        }),
      )
      .setTimeout(30)
      .build();

    tx.sign(escrowKeypair);
    return tx.toXDR();
  }

  /**
   * Builds, signs, and submits a payment transaction.
   *
   * When `paymentId` is provided (and the payments repository / retry queue
   * were injected — see StellarModule), the signed XDR is persisted to
   * `payments.signedXdr` before submission. If submission then fails with a
   * transient Horizon timeout/connection error, a retry job is enqueued
   * (RetryPaymentJob, up to 3 attempts with exponential backoff) and this
   * method rethrows so the caller does not mistake a scheduled retry for a
   * completed submission — the payment is left in its current (PENDING)
   * status rather than marked FAILED, since a retry is in flight.
   */
  async sendPayment(
    escrowSecret: string,
    destination: string,
    amount: string,
    assetCode: string = 'XLM',
    assetIssuer?: string,
    paymentId?: string,
  ): Promise<Horizon.HorizonApi.SubmitTransactionResponse> {
    this.logger.debug(
      `sendPayment: destination=${destination} amount=${amount} asset=${assetCode}`,
    );

    const xdr = await this.buildSignedPaymentXdr(
      escrowSecret,
      destination,
      amount,
      assetCode,
      assetIssuer,
    );

    if (paymentId && this.paymentsRepository) {
      await this.paymentsRepository.update({ id: paymentId }, { signedXdr: xdr });
    }

    try {
      const response = await this.submitTransaction(xdr);
      if (paymentId && this.paymentsRepository) {
        await this.paymentsRepository.update({ id: paymentId }, { signedXdr: null });
      }
      return response;
    } catch (err) {
      if (paymentId && this.paymentRetryQueue && isHorizonTimeoutError(err)) {
        this.logger.warn(
          `sendPayment: Horizon timeout for payment ${paymentId}; enqueuing retry`,
        );
        await this.paymentRetryQueue.add('retry', { paymentId });
      }
      throw err;
    }
  }

  /**
   * Get paginated transaction history for a Stellar account.
   * Returns an empty records array for new/unfunded accounts (Horizon 404).
   */
  async getAccountTransactions(
    publicKey: string,
    cursor?: string,
    limit = 10,
  ): Promise<{ records: Horizon.ServerApi.TransactionRecord[] }> {
    try {
      let query = this.server
        .transactions()
        .forAccount(publicKey)
        .limit(limit)
        .order('desc');
      if (cursor) query = query.cursor(cursor);
      return await query.call();
    } catch (err: unknown) {
      const status = (err as { response?: { status?: number } })?.response
        ?.status;
      if (status === 404) {
        return { records: [] };
      }
      throw err;
    }
  }

  generateNonce(): string {
    return crypto.randomBytes(32).toString('hex');
  }
  /**
   * Create and fund a new Stellar keypair via Friendbot (testnet only).
   */
  async createTestnetAccount(
    userId: string,
  ): Promise<{ publicKey: string; secret: string }> {
    if (this.configService.get<string>('STELLAR_NETWORK') !== 'testnet') {
      throw new BadRequestException(
        'Account creation is only available on testnet',
      );
    }
    const keypair = Keypair.random();
    const res = await fetch(
      `https://friendbot.stellar.org?addr=${keypair.publicKey()}`,
    );
    if (!res.ok) {
      throw new InternalServerErrorException('Friendbot funding failed');
    }

    const account = { publicKey: keypair.publicKey(), secret: keypair.secret() };

    // Link account to user profile if userId provided
    if (userId) {
      await this.usersService.updateWallet(userId, account.publicKey);
    }

    return account;
  }

  // ─── Path payment methods ────────────────────────────────────────────────

  /** XLM, or a credit asset whose issuer is configured. */
  private resolveAsset(code: string): Asset {
    if (code.toUpperCase() === 'XLM') return Asset.native();
    const issuer = assetIssuer(code);
    if (!issuer) {
      throw new BadRequestException(`Unsupported asset code "${code}".`);
    }
    return new Asset(code.toUpperCase(), issuer);
  }

  /**
   * Find available payment paths via Horizon's strict-receive path-finding API.
   * Returns paths where the destination receives exactly `destAmount` of `destAsset`.
   */
  async findPaymentPath(
    sourcePublicKey: string,
    sourceAssetCode: string,
    destAssetCode: string,
    destAmount: string,
  ): Promise<Horizon.ServerApi.PaymentPathRecord[]> {
    // Unknown codes are a client error; checking the source too catches typos.
    this.resolveAsset(sourceAssetCode);
    const destAsset = this.resolveAsset(destAssetCode);

    const result = await this.server
      .strictReceivePaths(sourcePublicKey, destAsset, destAmount)
      .call();

    if (!result.records.length) {
      throw new BadRequestException(
        `No payment path found from "${sourceAssetCode}" to "${destAssetCode}" for amount ${destAmount}.`,
      );
    }

    return result.records;
  }

  /**
   * Build a pathPaymentStrictReceive XDR string for the client to sign.
   * Guarantees the destination receives exactly `destAmount` of `destAsset`.
   */
  async buildPathPaymentXdr(params: {
    sourcePublicKey: string;
    sourceAsset: Asset;
    sendMax: string;
    destPublicKey: string;
    destAsset: Asset;
    destAmount: string;
    path: Asset[];
    memo: string;
  }): Promise<string> {
    const sourceAccount = await this.server.loadAccount(params.sourcePublicKey);

    const tx = new TransactionBuilder(sourceAccount, {
      fee: BASE_FEE,
      networkPassphrase: this.networkPassphrase,
    })
      .addOperation(
        Operation.pathPaymentStrictReceive({
          sendAsset: params.sourceAsset,
          sendMax: params.sendMax,
          destination: params.destPublicKey,
          destAsset: params.destAsset,
          destAmount: params.destAmount,
          path: params.path,
        }),
      )
      .addMemo(toMemo(params.memo))
      .setTimeout(30)
      .build();

    return tx.toXDR();
  }

  /**
   * Build a pathPaymentStrictReceive operation (without wrapping in a full transaction).
   * Useful when composing multi-operation transactions on the client side.
   */
  buildPathPaymentOp(params: {
    sourceAsset: Asset;
    sendMax: string;
    destPublicKey: string;
    destAsset: Asset;
    destAmount: string;
    path: Asset[];
  }): ReturnType<typeof Operation.pathPaymentStrictReceive> {
    return Operation.pathPaymentStrictReceive({
      sendAsset: params.sourceAsset,
      sendMax: params.sendMax,
      destination: params.destPublicKey,
      destAsset: params.destAsset,
      destAmount: params.destAmount,
      path: params.path,
    });
  }

  async buildTicketTransferXdr(params: {
    sourcePublicKey: string;
    destPublicKey: string;
    assetCode: string;
    assetIssuer: string;
  }): Promise<string> {
    const sourceAccount = await this.server.loadAccount(params.sourcePublicKey);

    const tx = new TransactionBuilder(sourceAccount, {
      fee: BASE_FEE,
      networkPassphrase: this.networkPassphrase,
    })
      .addOperation(
        Operation.payment({
          destination: params.destPublicKey,
          asset: new Asset(params.assetCode, params.assetIssuer),
          amount: '0.0000001', // NFTs are non-divisible
        }),
      )
      .setTimeout(30)
      .build();

    return tx.toXDR();
  }

  /** @param signature Base64-encoded signature. See verify-signature.util.ts. */
  verifySignature(
    publicKey: string,
    signature: string,
    message: string,
  ): boolean {
    return verifyStellarSignature(publicKey, signature, message);
  }

  /**
   * Merge an escrow account into a destination account.
   * Sends all remaining XLM balance to `destinationPublicKey` and permanently
   * closes the escrow account. Should be called after all refunds succeed.
   *
   * @param escrowSecret          Decrypted secret key of the escrow account
   * @param destinationPublicKey  Platform (or organizer) account to receive residual XLM
   */
  async mergeAccount(
    escrowSecret: string,
    destinationPublicKey: string,
  ): Promise<Horizon.HorizonApi.SubmitTransactionResponse> {
    this.logger.debug(
      `mergeAccount: destination=${destinationPublicKey}`,
    );

    const escrowKeypair = Keypair.fromSecret(escrowSecret);
    const escrowAccount = await this.server.loadAccount(
      escrowKeypair.publicKey(),
    );

    const tx = new TransactionBuilder(escrowAccount, {
      fee: BASE_FEE,
      networkPassphrase: this.networkPassphrase,
    })
      .addOperation(
        Operation.accountMerge({ destination: destinationPublicKey }),
      )
      .setTimeout(30)
      .build();

    tx.sign(escrowKeypair);
    return this.server.submitTransaction(tx);
  }

  /**
   * Get the XLM balance of an account.
   */
  async getXlmBalance(publicKey: string): Promise<string> {
    const account = await this.server.loadAccount(publicKey);
    const xlmBalance = account.balances.find(
      (b): b is Horizon.HorizonApi.BalanceLine<'native'> =>
        b.asset_type === 'native',
    );
    return xlmBalance?.balance ?? '0';
  }

  // ─── Platform balance / pre-flight ──────────────────────────────────────

  private static readonly BASE_RESERVE = 0.5;
  private static readonly FEE_BUFFER = 1;

  async getPlatformBalanceInfo(): Promise<{
    available: string;
    reserved: string;
    minimumRequired: string;
  }> {
    const platformPublicKey = this.configService.get<string>(
      'stellar.platformPublicKey',
    );
    if (!platformPublicKey) {
      throw new InternalServerErrorException(
        'Platform public key is not configured',
      );
    }

    const account = await this.server.loadAccount(platformPublicKey);
    const xlmBalance = account.balances.find(
      (b): b is Horizon.HorizonApi.BalanceLine<'native'> =>
        b.asset_type === 'native',
    );

    const total = parseFloat(xlmBalance?.balance ?? '0');
    const subentries = account.subentry_count ?? 0;
    const minimumRequired =
      (subentries + 2) * StellarService.BASE_RESERVE +
      StellarService.FEE_BUFFER;
    const reserved =
      (subentries + 2) * StellarService.BASE_RESERVE;

    return {
      available: total.toFixed(7),
      reserved: reserved.toFixed(7),
      minimumRequired: minimumRequired.toFixed(7),
    };
  }

  async checkPlatformBalance(): Promise<void> {
    const platformPublicKey = this.configService.get<string>(
      'stellar.platformPublicKey',
    );
    if (!platformPublicKey) {
      throw new InternalServerErrorException(
        'Platform public key is not configured',
      );
    }

    const account = await this.server.loadAccount(platformPublicKey);
    const xlmBalance = account.balances.find(
      (b): b is Horizon.HorizonApi.BalanceLine<'native'> =>
        b.asset_type === 'native',
    );

    const total = parseFloat(xlmBalance?.balance ?? '0');
    const subentries = account.subentry_count ?? 0;
    const minimumRequired =
      (subentries + 2) * StellarService.BASE_RESERVE +
      StellarService.FEE_BUFFER;

    if (total < minimumRequired) {
      throw new InsufficientBalanceException(
        total.toFixed(7),
        minimumRequired.toFixed(7),
      );
    }
  }

  /**
   * Transfer a ticket asset to a new owner on the Stellar network.
   *
   * Flow:
   *  1. Load the recipient account and check whether it already trusts the
   *     ticket asset. If not, return a changeTrust XDR the recipient must
   *     sign and submit first.
   *  2. Build a payment transaction from the platform issuer account to the
   *     recipient for the non-divisible ticket asset, sign it with the
   *     platform secret, and submit.
   *
   * @param ticket            Ticket record (must include assetCode)
   * @param recipientPublicKey  Stellar public key of the new owner
   * @returns An object with the on-chain transaction hash, and optionally
   *          a `trustlineXdr` the recipient must submit first if they
   *          didn't already trust the asset.
   */
  async transferTicketAsset(
    ticket: { id: string; assetCode: string; ownerId: string },
    recipientPublicKey: string,
  ): Promise<{ txHash: string; trustlineXdr?: string }> {
    this.logger.log(
      `transferTicketAsset: ticket=${ticket.id} asset=${ticket.assetCode} ` +
        `to recipient=${recipientPublicKey}`,
    );

    const issuerSecret = this.configService.get<string>(
      'PLATFORM_SECRET_KEY',
    );
    if (!issuerSecret) {
      throw new InternalServerErrorException(
        'PLATFORM_SECRET_KEY is not configured — cannot sign ticket asset transfer.',
      );
    }

    const issuerKeypair = Keypair.fromSecret(issuerSecret);
    const issuerPublicKey = issuerKeypair.publicKey();

    // ── 1. Build the ticket asset (issued by the platform) ────────────────
    const ticketAsset = new Asset(ticket.assetCode, issuerPublicKey);

    // ── 2. Check recipient trustline ──────────────────────────────────────
    let recipientTrustsAsset = false;
    let recipientAccount: Horizon.AccountResponse;
    try {
      recipientAccount = await this.server.loadAccount(recipientPublicKey);
      recipientTrustsAsset = recipientAccount.balances.some(
        (b) =>
          b.asset_type !== 'native' &&
          'asset_code' in b &&
          b.asset_code === ticket.assetCode &&
          'asset_issuer' in b &&
          b.asset_issuer === issuerPublicKey,
      );
    } catch {
      throw new BadRequestException(
        `Recipient account "${recipientPublicKey}" could not be loaded from Horizon.`,
      );
    }

    let trustlineXdr: string | undefined;

    if (!recipientTrustsAsset) {
      // Build a changeTrust XDR for the recipient to sign & submit
      const trustlineTx = new TransactionBuilder(recipientAccount, {
        fee: BASE_FEE,
        networkPassphrase: this.networkPassphrase,
      })
        .addOperation(
          Operation.changeTrust({
            asset: ticketAsset,
            limit: '1', // NFT — non-divisible, max supply 1
          }),
        )
        .setTimeout(30)
        .build();

      trustlineXdr = trustlineTx.toXDR();
    }

    // ── 3. Build + sign the payment from issuer to recipient ──────────────
    //    The issuer account sends the ticket asset (1 unit, non-divisible)
    //    to the recipient.  The issuer must have previously issued this
    //    asset by sending a payment from their own account.
    const issuerAccount = await this.server.loadAccount(issuerPublicKey);

    const paymentTx = new TransactionBuilder(issuerAccount, {
      fee: BASE_FEE,
      networkPassphrase: this.networkPassphrase,
    })
      .addOperation(
        Operation.payment({
          destination: recipientPublicKey,
          asset: ticketAsset,
          amount: '0.0000001', // Stellar NFT — minimum non-divisible amount
        }),
      )
      .setTimeout(30)
      .build();

    paymentTx.sign(issuerKeypair);

    const response = await this.server.submitTransaction(paymentTx);

    if (!response.successful) {
      const errCode =
        (response as { extras?: { result_codes?: { transaction?: string } } })
          .extras?.result_codes?.transaction ?? 'unknown';
      throw new InternalServerErrorException(
        `Stellar ticket transfer failed (code: ${errCode}).`,
      );
    }

    this.logger.log(
      `transferTicketAsset: ticket=${ticket.id} transferred on-chain txHash=${response.hash}`,
    );

    return {
      txHash: response.hash,
      ...(trustlineXdr && { trustlineXdr }),
    };
  }

  onModuleDestroy(): void {
    if (this.streamCloser) {
      this.logger.log('Closing Stellar payment stream');
      this.streamCloser();
    }
  }
}