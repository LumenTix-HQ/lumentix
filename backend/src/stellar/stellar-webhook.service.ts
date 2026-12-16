import {
  Inject,
  Injectable,
  Logger,
  OnModuleDestroy,
  OnModuleInit,
  Optional,
} from '@nestjs/common';
import { DataSource } from 'typeorm';
import Redis from 'ioredis';
import { REDIS_CLIENT } from '../common/redis/redis.provider';
import { Horizon } from '@stellar/stellar-sdk';
import { StellarService } from './stellar.service';
import { PaymentsService } from '../payments/payments.service';
import { SponsorsService } from '../sponsors/sponsors.service';
import { ContributionsService } from '../sponsors/contributions.service';
import { NotificationService } from '../notifications/notification.service';

/**
 * Shared queue type for unmatched payment events.
 */
export interface DlqItem {
  id: string;
  transactionHash: string;
  type: string;
  payload: Record<string, unknown>;
  retryCount: number;
  enqueuedAt: string;
  lastError: string | null;
}

const INITIAL_RECONNECT_DELAY_MS = 1_000;
const MAX_RECONNECT_DELAY_MS = 60_000;
const BACKOFF_MULTIPLIER = 2;
const MAX_RECONNECT_ATTEMPTS = 10;
const CURSOR_KEY = 'stellar:payments:cursor';
const DLQ_KEY = 'stellar:payments:dlq';

@Injectable()
export class StellarWebhookService implements OnModuleInit, OnModuleDestroy {
  private readonly logger = new Logger(StellarWebhookService.name);

  private streamCloser: (() => void) | null = null;
  private reconnectTimer: NodeJS.Timeout | null = null;
  private reconnectAttempts = 0;
  private reconnectDelay = INITIAL_RECONNECT_DELAY_MS;
  private destroyed = false;

  private cursor = 'now';
  private streamErrors = 0;

  /** Dead-letter queue, mirrored to Redis so it survives restarts. */
  private readonly deadLetterQueue: DlqItem[] = [];
  private dlqProcessingInterval: NodeJS.Timeout | null = null;

  constructor(
    private readonly stellarService: StellarService,
    private readonly paymentsService: PaymentsService,
    private readonly sponsorsService: SponsorsService,
    private readonly contributionsService: ContributionsService,
    private readonly notificationService: NotificationService,
    @Optional() private readonly dataSource?: DataSource,
    @Optional() @Inject(REDIS_CLIENT) private readonly redis?: Redis,
  ) {}

  // ─── Lifecycle ────────────────────────────────────────────────────────────

  onModuleInit(): void {
    this.logger.log('Starting Stellar payment stream listener');
    if (this.redis) {
      void this.restoreState().finally(() => this.connect());
    } else {
      this.connect();
    }
    this.startDlqProcessor();
  }

  private async restoreState(): Promise<void> {
    try {
      this.cursor = (await this.redis!.get(CURSOR_KEY)) ?? 'now';
      const stored = await this.redis!.get(DLQ_KEY);
      if (stored) this.deadLetterQueue.push(...(JSON.parse(stored) as DlqItem[]));
    } catch (err) {
      this.logger.error('Could not restore the stream cursor and DLQ', err);
    }
  }

  private persist(key: string, value: string): void {
    void this.redis
      ?.set(key, value)
      .catch((err) => this.logger.error(`Could not persist ${key}`, err));
  }

  private persistDlq(): void {
    this.persist(DLQ_KEY, JSON.stringify(this.deadLetterQueue));
  }

  onModuleDestroy(): void {
    this.destroyed = true;
    this.clearReconnectTimer();
    this.closeStream();
    this.stopDlqProcessor();
    this.logger.log('Stellar payment stream shut down');
  }

  // ─── Public reconnect (admin-triggered) ──────────────────────────────────

  reconnect(): void {
    this.logger.log('Manual reconnect requested — resetting retry counter');
    this.reconnectAttempts = 0;
    this.reconnectDelay = INITIAL_RECONNECT_DELAY_MS;
    this.clearReconnectTimer();
    this.closeStream();
    this.connect();
  }

  // ─── Connection management ────────────────────────────────────────────────

  private connect(): void {
    if (this.destroyed) return;

    this.logger.log('Opening Stellar payment stream...');

    try {
      this.streamCloser = this.stellarService.streamPayments(
        (payment) => void this.onStreamPayment(payment),
        { cursor: this.cursor, onError: () => this.onStreamError() },
      );

      // Reset backoff and failure counter on successful connection
      this.reconnectDelay = INITIAL_RECONNECT_DELAY_MS;
      this.reconnectAttempts = 0;
      this.logger.log('Stellar payment stream connected');
    } catch (err) {
      this.reconnectAttempts += 1;
      this.logger.error(
        `Failed to open stream (attempt ${this.reconnectAttempts} of ${MAX_RECONNECT_ATTEMPTS})`,
        err,
      );

      if (this.reconnectAttempts >= MAX_RECONNECT_ATTEMPTS) {
        this.logger.error(
          '[CRITICAL][STELLAR_STREAM_DEAD] Stellar payment stream has failed ' +
            `${this.reconnectAttempts} consecutive times and will no longer ` +
            'attempt to reconnect automatically. ' +
            'Use POST /admin/stellar/reconnect to restart manually.',
        );
        // No NotificationService.emit exists; the CRITICAL log above is the alert.
        return;
      }

      this.scheduleReconnect();
    }
  }

  private async onStreamPayment(
    payment: Horizon.ServerApi.PaymentOperationRecord,
  ): Promise<void> {
    this.streamErrors = 0;
    await this.handlePayment(payment);
    // Advance only after handling, so a crash replays instead of skipping.
    if (payment.paging_token) {
      this.cursor = payment.paging_token;
      this.persist(CURSOR_KEY, this.cursor);
    }
  }

  private onStreamError(): void {
    // Ignore repeats while a reconnect is already pending.
    if (this.destroyed || !this.streamCloser) return;
    this.closeStream();
    this.clearReconnectTimer();
    const delay = Math.min(
      INITIAL_RECONNECT_DELAY_MS * BACKOFF_MULTIPLIER ** this.streamErrors,
      MAX_RECONNECT_DELAY_MS,
    );
    this.streamErrors += 1;
    this.logger.warn(`Stellar stream error, reconnecting in ${delay}ms`);
    this.reconnectTimer = setTimeout(() => this.connect(), delay);
  }

  /** True unless the destination is known not to be one of our escrow accounts. */
  private async isEscrowDestination(account: string): Promise<boolean> {
    if (!this.dataSource) return true;
    if (account === process.env.ESCROW_WALLET_PUBLIC_KEY) return true;
    const rows: unknown[] = await this.dataSource.query(
      `SELECT 1 FROM events WHERE "escrowPublicKey" = $1
       UNION ALL SELECT 1 FROM event_series WHERE "escrowPublicKey" = $1
       LIMIT 1`,
      [account],
    );
    return rows.length > 0;
  }

  private closeStream(): void {
    if (this.streamCloser) {
      this.streamCloser();
      this.streamCloser = null;
    }
  }

  private scheduleReconnect(): void {
    if (this.destroyed) return;

    this.clearReconnectTimer();

    const delay = Math.min(
      INITIAL_RECONNECT_DELAY_MS * Math.pow(BACKOFF_MULTIPLIER, this.reconnectAttempts),
      MAX_RECONNECT_DELAY_MS,
    );
    this.reconnectAttempts++;
    this.logger.warn(`Scheduling Stellar stream reconnect in ${delay}ms (attempt ${this.reconnectAttempts})`);

    this.reconnectTimer = setTimeout(() => {
      this.connect();
    }, delay);
  }

  private clearReconnectTimer(): void {
    if (this.reconnectTimer) {
      clearTimeout(this.reconnectTimer);
      this.reconnectTimer = null;
    }
  }

  // ─── Dead-letter queue public accessors ──────────────────────────────────

  // ─── Dead-letter queue (in-memory) ────────────────────────────────────────

  private static readonly DLQ_MAX_ITEMS = 1000;
  private static readonly DLQ_MAX_RETRIES = 5;
  private static readonly DLQ_PROCESS_INTERVAL_MS = 60_000;

  /** Park an unmatched on-chain payment so it can be retried later. */
  private enqueueDlq(
    payment: Horizon.ServerApi.PaymentOperationRecord,
    reason: string,
  ): void {
    if (this.deadLetterQueue.length >= StellarWebhookService.DLQ_MAX_ITEMS) {
      this.deadLetterQueue.shift(); // drop the oldest rather than grow forever
    }
    this.deadLetterQueue.push({
      id: `${payment.transaction_hash}:${Date.now()}`,
      transactionHash: payment.transaction_hash,
      type: 'unmatched_payment',
      payload: { ...(payment as unknown as Record<string, unknown>) },
      retryCount: 0,
      enqueuedAt: new Date().toISOString(),
      lastError: reason,
    });
    this.persistDlq();
  }

  /** Periodically retry parked items, giving up after DLQ_MAX_RETRIES. */
  private startDlqProcessor(): void {
    if (this.dlqProcessingInterval) return;
    this.dlqProcessingInterval = setInterval(() => {
      void this.processDlq();
    }, StellarWebhookService.DLQ_PROCESS_INTERVAL_MS);
    this.dlqProcessingInterval.unref?.();
  }

  private stopDlqProcessor(): void {
    if (this.dlqProcessingInterval) {
      clearInterval(this.dlqProcessingInterval);
      this.dlqProcessingInterval = null;
    }
  }

  private async processDlq(): Promise<void> {
    for (const item of [...this.deadLetterQueue]) {
      if (item.retryCount >= StellarWebhookService.DLQ_MAX_RETRIES) continue;
      await this.retryDlqItem(item.id);
    }
  }

  getDlq(): DlqItem[] {
    return [...this.deadLetterQueue];
  }

  getDlqItem(id: string): DlqItem | undefined {
    return this.deadLetterQueue.find((item) => item.id === id);
  }

  async retryDlqItem(id: string): Promise<void> {
    const idx = this.deadLetterQueue.findIndex((item) => item.id === id);
    if (idx === -1) return;

    const [item] = this.deadLetterQueue.splice(idx, 1);
    this.logger.log(`Retrying DLQ item ${id} (txHash=${item.transactionHash})`);

    // Re-attempt payment / sponsor confirmation
    const confirmed =
      (await this.tryConfirmPayment(item.transactionHash)) ||
      (await this.tryConfirmSponsor(item.transactionHash));

    if (!confirmed) {
      this.logger.debug(
        `DLQ retry still unmatched for tx ${item.transactionHash}, re-enqueuing`,
      );
      item.retryCount += 1;
      item.lastError = 'Retry still unmatched';
      item.enqueuedAt = new Date().toISOString();
      this.deadLetterQueue.push(item);
    }
    this.persistDlq();
  }

  // ─── Payment handler ──────────────────────────────────────────────────────

  async handlePayment(
    payment: Horizon.ServerApi.PaymentOperationRecord,
  ): Promise<void> {
    this.logger.debug(
      `Received payment: type=${payment.type} id=${payment.id}`,
    );

    // We only handle payment and create_account operations
    if (payment.type !== 'payment' && payment.type !== 'create_account') {
      this.logger.debug(`Skipping non-payment operation type: ${payment.type}`);
      return;
    }

    const transactionHash = payment.transaction_hash;

    if (!transactionHash) {
      this.logger.warn('Payment record has no transaction_hash, skipping');
      return;
    }

    const record = payment as unknown as { to?: string; account?: string };
    const destination = record.to ?? record.account;
    if (destination && !(await this.isEscrowDestination(destination))) return;

    // Try payment confirmation first, then sponsor confirmation
    const confirmed =
      (await this.tryConfirmPayment(transactionHash)) ||
      (await this.tryConfirmSponsor(transactionHash));

    if (!confirmed) {
      this.logger.debug(
        `No pending payment or sponsor found for tx: ${transactionHash}`,
      );

      // Enqueue unmatched event to dead-letter queue instead of discarding
      this.enqueueDlq(payment, 'No matching payment or sponsor found');
    }
  }

  // ─── Payment confirmation ─────────────────────────────────────────────────

  private async tryConfirmPayment(transactionHash: string): Promise<boolean> {
    try {
      await this.paymentsService.confirmPayment(
        { transactionHash },
        'system',
      );
      this.logger.log(
        `Payment confirmed via stream: txHash=${transactionHash}`,
      );
      return true;
    } catch (err: unknown) {
      if (isNotFound(err)) return false;
      if (isBadRequest(err) && isNotFoundMessage(err)) return false;

      this.logger.error(
        `Unexpected error confirming payment for tx ${transactionHash}`,
        err,
      );
      return false;
    }
  }

  // ─── Sponsor confirmation ─────────────────────────────────────────────────

  private async tryConfirmSponsor(transactionHash: string): Promise<boolean> {
    try {
      await this.contributionsService.confirmContribution(transactionHash);
      this.logger.log(
        `Sponsor contribution confirmed via stream: txHash=${transactionHash}`,
      );
      return true;
    } catch (err: unknown) {
      if (isNotFound(err)) return false;
      if (isBadRequest(err) && isNotFoundMessage(err)) return false;

      this.logger.error(
        `Unexpected error confirming sponsor contribution for tx ${transactionHash}`,
        err,
      );
      return false;
    }
  }
}

// ─── Error type helpers ───────────────────────────────────────────────────────

function isNotFound(err: unknown): boolean {
  return (
    typeof err === 'object' &&
    err !== null &&
    'status' in err &&
    (err as { status: number }).status === 404
  );
}

function isBadRequest(err: unknown): boolean {
  return (
    typeof err === 'object' &&
    err !== null &&
    'status' in err &&
    (err as { status: number }).status === 400
  );
}

function isNotFoundMessage(err: unknown): boolean {
  return (
    typeof err === 'object' &&
    err !== null &&
    'message' in err &&
    typeof (err as { message: unknown }).message === 'string' &&
    (err as { message: string }).message.toLowerCase().includes('not found')
  );
}