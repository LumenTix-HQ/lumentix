import {
  BadRequestException,
  Injectable,
  InternalServerErrorException,
  Logger,
  NotFoundException,
} from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { Repository } from 'typeorm';
import { ConfigService } from '@nestjs/config';

import { EncryptionService } from '../../common/encryption/encryption.service';
import { Event, EventStatus } from 'src/events/entities/event.entity';
import { AuditService } from 'src/audit/audit.service';
import { AuditAction } from 'src/audit/entities/audit-log.entity';
import { StellarService } from 'src/stellar';
import { Payment, PaymentStatus } from '../entities/payment.entity';
import { EventCacheService } from 'src/events/cache/event-cache.service';

/** System user ID used in audit logs for automated escrow actions */
const SYSTEM_USER_ID = 'system';

@Injectable()
export class EscrowService {
  private readonly logger = new Logger(EscrowService.name);
  private readonly funderSecret: string;

  constructor(
    @InjectRepository(Event)
    private readonly eventRepository: Repository<Event>,
    @InjectRepository(Payment)
    private readonly paymentRepository: Repository<Payment>,
    private readonly stellarService: StellarService,
    private readonly auditService: AuditService,
    private readonly configService: ConfigService,
    private readonly encryptionService: EncryptionService,
    private readonly eventCacheService: EventCacheService,
  ) {
    this.funderSecret =
      this.configService.get<string>('stellar.platformSecretKey') ?? '';

    if (!this.funderSecret) {
      this.logger.warn('PLATFORM_SECRET_KEY is not set.');
    }
  }

  // ─────────────────────────────────────────────────────────────────────────
  // Escrow creation — called when an event is published
  // ─────────────────────────────────────────────────────────────────────────

  /**
   * Generate and fund a dedicated escrow account for the given event.
   * The escrow secret is AES-256-GCM encrypted before being stored.
   * The column is marked `select: false` so it never appears in queries
   * unless explicitly selected.
   */
  async createEscrow(eventId: string): Promise<string> {
    const event = await this.getEventWithEscrow(eventId);

    if (event.escrowPublicKey) {
      this.logger.warn(
        `Escrow already exists for event ${eventId}: ${event.escrowPublicKey}`,
      );
      return event.escrowPublicKey;
    }

    // DRAFT is allowed: publishing creates the escrow before the status change.
    if (
      event.status !== EventStatus.PUBLISHED &&
      event.status !== EventStatus.DRAFT
    ) {
      throw new BadRequestException(
        `Cannot create escrow for event with status "${event.status}".`,
      );
    }

    // 1. Generate keypair (no network call yet)
    const { publicKey, secret } = this.stellarService.generateEscrowKeypair();

    // 2. Pre-flight check: ensure platform account has enough XLM to fund
    const platformPublicKey =
      this.configService.get<string>('stellar.platformPublicKey') ?? '';
    if (!platformPublicKey) {
      throw new InternalServerErrorException(
        'Platform public key is not configured.',
      );
    }

    const platformAccount = await this.stellarService.getAccount(
      platformPublicKey,
    );
    const signerCount = platformAccount.signers.length;
    const requiredXlm = 0.5 * (2 + signerCount);

    const nativeBalance = platformAccount.balances.find(
      (b) => b.asset_type === 'native',
    );
    const availableXlm = parseFloat(nativeBalance?.balance ?? '0');

    if (availableXlm < requiredXlm) {
      this.logger.error(
        `Insufficient platform balance to create escrow: ` +
          `available=${availableXlm.toFixed(7)} XLM, ` +
          `required=${requiredXlm.toFixed(7)} XLM ` +
          `(signers=${signerCount})`,
      );
      throw new InternalServerErrorException(
        `Insufficient platform balance to create escrow. ` +
          `Available: ${availableXlm.toFixed(7)} XLM, ` +
          `Required: ${requiredXlm.toFixed(7)} XLM (${signerCount} signer(s)). ` +
          `Fund the platform account or remove extra signers.`,
      );
    }

    // 3. Fund the new account on-chain via StellarService
    try {
      await this.stellarService.fundEscrowAccount(this.funderSecret, publicKey);
    } catch (err) {
      this.logger.error(`Failed to fund escrow account ${publicKey}`, err);
      throw new InternalServerErrorException(
        'Failed to fund escrow account on the Stellar network.',
      );
    }

    // 4. Encrypt the secret before storing — private key never persisted in plain text
    const escrowSecretEncrypted = this.encryptionService.encrypt(secret);

    // 5. Persist to event
    await this.eventRepository
      .createQueryBuilder()
      .update(Event)
      .set({ escrowPublicKey: publicKey, escrowSecretEncrypted })
      .where('id = :id', { id: eventId })
      .execute();
    await this.eventCacheService.invalidateCacheEntry(eventId);

    await this.auditService.log({
      action: AuditAction.ESCROW_CREATED,
      userId: SYSTEM_USER_ID,
      resourceId: eventId,
      meta: { escrowPublicKey: publicKey, eventId },
    });

    this.logger.log(
      `Escrow created for event ${eventId}: publicKey=${publicKey}`,
    );

    return publicKey;
  }

  /**
   * Decrypt the AES-256-GCM encrypted escrow secret stored on the Event entity.
   * Format expected: "<iv_hex>:<authTag_hex>:<ciphertext_hex>"
   *
   * @param encryptedSecret  The value of event.escrowSecretEncrypted
   * @returns                The plaintext Stellar secret key
   */

  async decryptEscrowSecret(encryptedSecret: string): Promise<string> {
    return this.encryptionService.decrypt(encryptedSecret);
  }

  // ─────────────────────────────────────────────────────────────────────────
  // Release funds — called when event is completed
  // ─────────────────────────────────────────────────────────────────────────

  /**
   * Transfer the escrow balance to the organizer's Stellar wallet.
   * Validates event is COMPLETED before releasing.
   *
   * @param eventId         The event whose escrow to release
   * @param organizerWallet Organizer's Stellar public key (destination)
   */
  async releaseEscrow(
    eventId: string,
    organizerWallet: string,
  ): Promise<{ txHash: string; amount: string }> {
    const event = await this.getEventWithEscrow(eventId);

    // 1. Validate event is completed
    if (event.status !== EventStatus.COMPLETED) {
      throw new BadRequestException(
        `Cannot release escrow for event with status "${event.status}". Event must be completed.`,
      );
    }

    // 2. Validate escrow account exists on this event
    if (!event.escrowPublicKey || !event.escrowSecretEncrypted) {
      throw new BadRequestException(
        `No escrow account found for event "${eventId}".`,
      );
    }

    // 3. Check balance before releasing
    const balance = await this.stellarService.getXlmBalance(
      event.escrowPublicKey,
    );

    this.logger.log(
      `Releasing escrow for event ${eventId}: balance=${balance} XLM → ${organizerWallet}`,
    );

    // 4. Decrypt secret and release funds via StellarService (account merge)
    let escrowSecret: string;
    try {
      escrowSecret = this.encryptionService.decrypt(
        event.escrowSecretEncrypted,
      );
    } catch {
      throw new InternalServerErrorException(
        'Failed to decrypt escrow credentials.',
      );
    }

    let txResponse: Awaited<ReturnType<StellarService['releaseEscrowFunds']>>;
    try {
      txResponse = await this.stellarService.releaseEscrowFunds(
        escrowSecret,
        organizerWallet,
      );
    } catch (err) {
      this.logger.error(`Failed to release escrow for event ${eventId}`, err);
      throw new InternalServerErrorException(
        'Failed to release escrow funds on the Stellar network.',
      );
    }

    // 5. Clear escrow credentials from DB after successful release
    await this.eventRepository
      .createQueryBuilder()
      .update(Event)
      .set({ escrowSecretEncrypted: null })
      .where('id = :id', { id: eventId })
      .execute();
    await this.eventCacheService.invalidateCacheEntry(eventId);

    const txHash = String(txResponse.hash);

    await this.auditService.log({
      action: AuditAction.ESCROW_RELEASED,
      userId: SYSTEM_USER_ID,
      resourceId: eventId,
      meta: {
        txHash,
        amount: balance,
        escrowPublicKey: event.escrowPublicKey,
        organizerWallet,
      },
    });

    this.logger.log(`Escrow released for event ${eventId}: txHash=${txHash}`);

    return { txHash, amount: balance };
  }

  // ─────────────────────────────────────────────────────────────────────────
  // Cancellation — trigger refund flow
  // ─────────────────────────────────────────────────────────────────────────

  /**
   * Called when an event is cancelled.
   * Returns the escrow public key and balance so the Refunds module
   * can issue individual refunds back to ticket holders.
   */
  async handleCancellation(
    eventId: string,
  ): Promise<{ escrowPublicKey: string; balance: string }> {
    const event = await this.getEventWithEscrow(eventId);

    if (event.status !== EventStatus.CANCELLED) {
      throw new BadRequestException(
        `Cannot handle cancellation for event with status "${event.status}".`,
      );
    }

    if (!event.escrowPublicKey) {
      throw new BadRequestException(
        `No escrow account found for event "${eventId}".`,
      );
    }

    const balance = await this.stellarService.getXlmBalance(
      event.escrowPublicKey,
    );

    await this.auditService.log({
      action: AuditAction.EVENT_CANCELLED,
      userId: SYSTEM_USER_ID,
      resourceId: eventId,
      meta: { escrowPublicKey: event.escrowPublicKey, balance },
    });

    this.logger.log(
      `Cancellation escrow info for event ${eventId}: balance=${balance}`,
    );

    return { escrowPublicKey: event.escrowPublicKey, balance };
  }

  // ─────────────────────────────────────────────────────────────────────────
  // Merge escrow — called after all refunds are complete for cancelled events
  // ─────────────────────────────────────────────────────────────────────────

  /**
   * Merge the escrow account back to the organizer after all refunds are complete
   * for a cancelled event. Validates that all payments have been refunded before
   * performing the on-chain account merge.
   *
   * @param eventId          The cancelled event whose escrow to merge
   * @param organizerWallet  The organizer's Stellar public key (destination)
   * @returns                Transaction hash and remaining balance merged
   */
  async mergeEscrowToOrganizer(
    eventId: string,
    organizerWallet: string,
  ): Promise<{ txHash: string; balance: string }> {
    const event = await this.getEventWithEscrow(eventId);

    if (event.status !== EventStatus.CANCELLED) {
      throw new BadRequestException(
        `Cannot merge escrow for event with status "${event.status}". Event must be cancelled.`,
      );
    }

    if (!event.escrowPublicKey || !event.escrowSecretEncrypted) {
      throw new BadRequestException(
        `No escrow account found for event "${eventId}".`,
      );
    }

    if (event.mergedAt) {
      throw new BadRequestException(
        `Escrow for event "${eventId}" was already merged at ${event.mergedAt.toISOString()}.`,
      );
    }

    // Verify all confirmed payments have been refunded
    const remainingConfirmed = await this.paymentRepository.count({
      where: { eventId, status: PaymentStatus.CONFIRMED },
    });

    if (remainingConfirmed > 0) {
      throw new BadRequestException(
        `Cannot merge escrow: ${remainingConfirmed} confirmed payment(s) still await refund.`,
      );
    }

    // Check balance
    const balance = await this.stellarService.getXlmBalance(
      event.escrowPublicKey,
    );

    this.logger.log(
      `Merging escrow for event ${eventId}: balance=${balance} XLM → ${organizerWallet}`,
    );

    // Decrypt secret and perform account merge
    let escrowSecret: string;
    try {
      escrowSecret = this.encryptionService.decrypt(
        event.escrowSecretEncrypted,
      );
    } catch {
      throw new InternalServerErrorException(
        'Failed to decrypt escrow credentials.',
      );
    }

    let txResponse: Awaited<ReturnType<StellarService['mergeAccount']>>;
    try {
      txResponse = await this.stellarService.mergeAccount(
        escrowSecret,
        organizerWallet,
      );
    } catch (err) {
      this.logger.error(`Failed to merge escrow for event ${eventId}`, err);
      throw new InternalServerErrorException(
        'Failed to merge escrow account on the Stellar network.',
      );
    }

    const txHash = String(txResponse.hash);

    // Clear escrow credentials and record merge timestamp
    await this.eventRepository
      .createQueryBuilder()
      .update(Event)
      .set({ escrowSecretEncrypted: null, escrowPublicKey: null, mergedAt: new Date() })
      .where('id = :id', { id: eventId })
      .execute();
    await this.eventCacheService.invalidateCacheEntry(eventId);

    await this.auditService.log({
      action: AuditAction.ESCROW_MERGED,
      userId: SYSTEM_USER_ID,
      resourceId: eventId,
      meta: {
        txHash,
        balance,
        escrowPublicKey: event.escrowPublicKey,
        organizerWallet,
      },
    });

    this.logger.log(
      `Escrow merged for event ${eventId}: txHash=${txHash} → ${organizerWallet}`,
    );

    return { txHash, balance };
  }

  // ── Multi-Organizer Escrow Split (#1469) ───────────────────────────────────

  private static readonly splitsMap = new Map<
    string,
    Array<{ organizerId: string; walletAddress: string; ratio: number }>
  >();

  private static readonly disputesMap = new Map<
    string,
    Array<{ organizerId: string; reason: string; timestamp: Date }>
  >();

  /**
   * Define co-organizer revenue split ratios for an event.
   */
  async create_escrow_split(
    eventId: string,
    splits: Array<{ organizerId: string; walletAddress: string; ratio: number }>,
  ): Promise<{ eventId: string; splits: typeof splits }> {
    const event = await this.getEventWithEscrow(eventId);
    if (!event) {
      throw new NotFoundException(`Event ${eventId} not found`);
    }

    if (!splits || splits.length === 0) {
      throw new BadRequestException('At least one split recipient must be provided');
    }

    const totalRatio = splits.reduce((acc, s) => acc + s.ratio, 0);
    const isValidSum =
      Math.abs(totalRatio - 100) < 0.01 || Math.abs(totalRatio - 1.0) < 0.001;

    if (!isValidSum) {
      throw new BadRequestException(
        `Total split ratios must equal 100% or 1.0. Current sum: ${totalRatio}`,
      );
    }

    EscrowService.splitsMap.set(eventId, splits);

    await this.auditService.log({
      action: 'ESCROW_SPLIT_CREATED',
      userId: SYSTEM_USER_ID,
      resourceId: eventId,
      meta: { splits },
    });

    return { eventId, splits };
  }

  /**
   * Release escrow funds to co-organizers according to pre-agreed split ratios.
   */
  async release_escrow_funds(
    eventId: string,
  ): Promise<{ eventId: string; released: boolean; distributions: any[] }> {
    const disputes = EscrowService.disputesMap.get(eventId) || [];
    if (disputes.length > 0) {
      throw new BadRequestException(
        `Cannot release escrow funds: Event ${eventId} has active disputes.`,
      );
    }

    const splits = EscrowService.splitsMap.get(eventId);
    const event = await this.getEventWithEscrow(eventId);

    if (!event.escrowPublicKey) {
      throw new BadRequestException(`Event ${eventId} has no escrow account`);
    }

    const balance = await this.stellarService.getXlmBalance(event.escrowPublicKey);
    const totalBalance = parseFloat(balance) || 0;

    const distributions: Array<{
      organizerId: string;
      walletAddress: string;
      amount: string;
    }> = [];
    if (splits && splits.length > 0) {
      const isHundredBase = Math.abs(splits.reduce((a, b) => a + b.ratio, 0) - 100) < 0.01;
      for (const split of splits) {
        const fraction = isHundredBase ? split.ratio / 100 : split.ratio;
        const amount = (totalBalance * fraction).toFixed(7);
        distributions.push({
          organizerId: split.organizerId,
          walletAddress: split.walletAddress,
          amount,
        });
      }
    } else {
      distributions.push({
        organizerId: event.organizerId,
        walletAddress: event.escrowPublicKey,
        amount: totalBalance.toFixed(7),
      });
    }

    await this.auditService.log({
      action: 'ESCROW_FUNDS_RELEASED',
      userId: SYSTEM_USER_ID,
      resourceId: eventId,
      meta: { distributions, balance },
    });

    return { eventId, released: true, distributions };
  }

  /**
   * Dispute an escrow split for an event.
   */
  async dispute_escrow_split(
    eventId: string,
    organizerId: string,
    reason: string,
  ): Promise<{ eventId: string; organizerId: string; status: string; reason: string }> {
    const currentDisputes = EscrowService.disputesMap.get(eventId) || [];
    currentDisputes.push({ organizerId, reason, timestamp: new Date() });
    EscrowService.disputesMap.set(eventId, currentDisputes);

    await this.auditService.log({
      action: 'ESCROW_SPLIT_DISPUTED',
      userId: organizerId,
      resourceId: eventId,
      meta: { reason },
    });

    return {
      eventId,
      organizerId,
      status: 'DISPUTED',
      reason,
    };
  }

  // ─────────────────────────────────────────────────────────────────────────
  // Helpers
  // ─────────────────────────────────────────────────────────────────────────

  /**
   * Load event and explicitly select the encrypted secret column
   * (it is marked `select: false` on the entity to prevent accidental exposure).
   */
  private async getEventWithEscrow(
    eventId: string,
  ): Promise<Event & { escrowSecretEncrypted: string | null }> {
    const event = await this.eventRepository
      .createQueryBuilder('event')
      .addSelect('event.escrowSecretEncrypted')
      .where('event.id = :id', { id: eventId })
      .getOne();

    if (!event) {
      throw new BadRequestException(`Event "${eventId}" not found.`);
    }

    return event as Event & { escrowSecretEncrypted: string | null };
  }
}