import {
  BadRequestException,
  ConflictException,
  ForbiddenException,
  Inject,
  Injectable,
  Logger,
  NotFoundException,
} from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { CACHE_MANAGER } from '@nestjs/cache-manager';
import type { Cache } from 'cache-manager';
import {
  MarketplaceQueryDto,
  MarketplaceResponseDto,
} from './dto/marketplace-query.dto';
import { DataSource, Repository } from 'typeorm';
import { assetIssuer, isExpectedAsset } from '../../stellar/asset-issuers';
import { TicketEntity } from '../entities/ticket.entity';
import { Event } from '../../events/entities/event.entity';
import { User } from '../../users/entities/user.entity';
import { AuditService } from '../../audit/audit.service';
import { AuditAction } from '../../audit/entities/audit-log.entity';
import { NotificationService } from '../../notifications/notification.service';
import { StellarService } from '../../stellar/stellar.service';
import {
  ResaleTransaction,
  ResaleStatus,
} from './resale-transaction.entity';
import { ResalePriceCeiling } from './resale-price-ceiling.entity';
import { ListTicketForResaleDto } from './dto/list-ticket-resale.dto';
import { BuyResaleTicketDto } from './dto/buy-resale-ticket.dto';
import { SetPriceCeilingDto } from './dto/set-price-ceiling.dto';
import { VerifyResalePriceDto } from './dto/verify-resale-price.dto';
import { EnforceResaleComplianceDto } from './dto/enforce-resale-compliance.dto';
import { FraudDetectionService } from './fraud-detection/fraud-detection.service';
import { FraudRiskLevel } from './fraud-detection/fraud-flag.entity';

const DEFAULT_MAX_RESALE_MULTIPLIER = 1.5; // 150% of original price
const ORGANIZER_FEE_BPS = 500; // 5% = 500 basis points

/** #861: marketplace cache lifetime. The issue specifies 60s. */
const MARKETPLACE_CACHE_TTL_MS = 60_000;

@Injectable()
export class ResaleService {
  private readonly logger = new Logger(ResaleService.name);

  constructor(
    @InjectRepository(TicketEntity)
    private readonly ticketRepo: Repository<TicketEntity>,
    @InjectRepository(Event)
    private readonly eventRepo: Repository<Event>,
    @InjectRepository(User)
    private readonly userRepo: Repository<User>,
    @InjectRepository(ResaleTransaction)
    private readonly resaleTransactionRepo: Repository<ResaleTransaction>,
    @InjectRepository(ResalePriceCeiling)
    private readonly ceilingRepo: Repository<ResalePriceCeiling>,
    private readonly stellarService: StellarService,
    private readonly auditService: AuditService,
    private readonly notificationService: NotificationService,
    private readonly fraudDetectionService: FraudDetectionService,
    @Inject(CACHE_MANAGER)
    private readonly cache: Cache,
    private readonly dataSource: DataSource,
  ) {}

  async listTicketForResale(
    ticketId: string,
    ownerId: string,
    dto: ListTicketForResaleDto,
  ): Promise<{ isListed: boolean; listingPrice: number; maxAllowedPrice: number }> {
    const ticket = await this.ticketRepo.findOne({ where: { id: ticketId } });
    if (!ticket) throw new NotFoundException('Ticket not found');
    if (ticket.ownerId !== ownerId) throw new ForbiddenException('Not ticket owner');
    if (ticket.status !== 'valid') throw new BadRequestException('Only valid tickets can be listed');
    if (ticket.isListed) throw new BadRequestException('Ticket is already listed');

    const event = await this.eventRepo.findOne({ where: { id: ticket.eventId } });
    if (!event) throw new NotFoundException('Event not found');

    const originalPrice = Number(event.ticketPrice);
    const maxAllowed = await this.getMaxAllowedPrice(ticket.eventId, originalPrice);

    if (dto.price > maxAllowed) {
      throw new BadRequestException(
        `Resale price cannot exceed the maximum set for this event. ` +
        `Original price: ${originalPrice} ${event.currency}, max allowed: ${maxAllowed.toFixed(2)} ${dto.currency}.`,
      );
    }

    if (dto.currency && dto.currency !== 'XLM' && !assetIssuer(dto.currency)) {
      throw new BadRequestException(`Resale in ${dto.currency} is not supported`);
    }

    ticket.isListed = true;
    ticket.listingPrice = dto.price;
    ticket.listingCurrency = dto.currency;
    ticket.listedAt = new Date();
    await this.ticketRepo.save(ticket);

    await this.auditService.log({
      action: AuditAction.RESALE_LISTED,
      userId: ownerId,
      resourceId: ticketId,
      meta: { price: dto.price, currency: dto.currency, originalPrice },
    });

    // #861: listing state changed — drop cached marketplace pages so a sold
    // or withdrawn ticket stops appearing as available.
    await this.invalidateMarketplaceCache();

    return {
      isListed: true,
      listingPrice: dto.price,
      maxAllowedPrice: maxAllowed,
    };
  }

  async buyResaleTicket(
    ticketId: string,
    buyerId: string,
    dto: BuyResaleTicketDto,
  ): Promise<{
    ticket: TicketEntity;
    salePrice: number;
    organizerFee: number;
    sellerPayout: number;
  }> {
    const ticket = await this.ticketRepo.findOne({ where: { id: ticketId } });
    if (!ticket) throw new NotFoundException('Ticket not found');
    if (!ticket.isListed) throw new BadRequestException('Ticket is not listed for resale');
    if (ticket.ownerId === buyerId) throw new BadRequestException('Cannot buy your own ticket');

    const event = await this.eventRepo.findOne({ where: { id: ticket.eventId } });
    if (!event) throw new NotFoundException('Associated event not found');

    const sellerId = ticket.ownerId;
    const salePrice = Number(ticket.listingPrice);
    const originalPrice = Number(event.ticketPrice);

    const maxAllowed = await this.getMaxAllowedPrice(ticket.eventId, originalPrice);
    if (salePrice > maxAllowed) {
      throw new BadRequestException(
        'This listing exceeds the maximum allowed resale price and has been invalidated.',
      );
    }

    const organizerFee = parseFloat((salePrice * (ORGANIZER_FEE_BPS / 10000)).toFixed(7));
    const sellerPayout = parseFloat((salePrice - organizerFee).toFixed(7));

    // #908: run fraud heuristics before final settlement. Low-risk trades
    // proceed untouched; medium-risk trades are flagged for audit but not
    // blocked (avoids unnecessarily blocking legitimate trades); high-risk
    // trades are flagged, held, and rejected here so settlement never occurs.
    const { analysis, flag } = await this.fraudDetectionService.evaluateTrade({
      ticketId: ticket.id,
      eventId: ticket.eventId,
      buyerId,
      sellerId,
      price: salePrice,
    });
    if (analysis.riskLevel === FraudRiskLevel.HIGH) {
      throw new ForbiddenException(
        `Trade held for fraud review (flag ${flag?.id}). Reasons: ${analysis.reasons.join(', ')}.`,
      );
    }

    let txRecord: Awaited<ReturnType<StellarService['getTransaction']>>;
    try {
      txRecord = await this.stellarService.getTransaction(dto.transactionHash);
    } catch {
      throw new BadRequestException('Transaction not found on Stellar network');
    }
    if (!txRecord.successful) {
      throw new BadRequestException('Transaction was not successful');
    }

    // A transaction hash may fund only one purchase.
    const reused = await this.resaleTransactionRepo.findOne({
      where: { transactionHash: dto.transactionHash },
    });
    if (reused) {
      throw new BadRequestException(
        'This transaction has already been used for a purchase',
      );
    }

    const buyerWallet = await this.userRepo
      .findOne({ where: { id: buyerId }, select: ['stellarPublicKey'] })
      .then((u) => u?.stellarPublicKey);
    if (!buyerWallet) {
      throw new BadRequestException('Buyer has no linked Stellar wallet');
    }
    const listingCurrency = ticket.listingCurrency ?? 'XLM';

    const operations = await this.resolvePaymentOperations(txRecord);
    const sellerWallet = await this.userRepo
      .findOne({ where: { id: sellerId }, select: ['stellarPublicKey'] })
      .then((u) => u?.stellarPublicKey);

    if (!sellerWallet) throw new BadRequestException('Seller has no linked Stellar wallet');

    const matchingOp = operations.find(
      (op) =>
        op.type === 'payment' &&
        op.to === sellerWallet &&
        // The payment must come from the buyer's own wallet...
        (op.from ?? op.source_account) === buyerWallet &&
        // ...in the listing's currency.
        isExpectedAsset(op, listingCurrency),
    );
    if (!matchingOp) throw new BadRequestException('Payment destination does not match seller wallet');

    const onChainAmount = parseFloat(matchingOp.amount);
    if (Math.abs(onChainAmount - salePrice) > 0.0000001) {
      throw new BadRequestException(
        `Incorrect payment amount. Expected ${salePrice}, received ${onChainAmount}.`,
      );
    }

    const previousOwnerId = ticket.ownerId;
    const saleCurrency = ticket.listingCurrency ?? 'XLM';
    let resaleTx!: ResaleTransaction;
    let savedTicket!: TicketEntity;
    try {
      await this.dataSource.transaction(async (manager) => {
        const locked = await manager.findOne(TicketEntity, {
          where: { id: ticket.id },
          lock: { mode: 'pessimistic_write' },
        });
        if (!locked?.isListed || locked.ownerId !== previousOwnerId) {
          throw new ConflictException('This listing is no longer available');
        }

        // Insert first: a reused hash hits the unique index before any transfer.
        resaleTx = await manager.save(
          this.resaleTransactionRepo.create({
            ticketId: ticket.id,
            eventId: ticket.eventId,
            sellerId: previousOwnerId,
            buyerId,
            salePrice,
            currency: saleCurrency,
            originalPrice,
            organizerFee,
            sellerPayout,
            status: ResaleStatus.COMPLETED,
            transactionHash: dto.transactionHash,
          }),
        );

        locked.ownerId = buyerId;
        locked.isListed = false;
        locked.listingPrice = null;
        locked.listingCurrency = null;
        locked.listedAt = null;
        savedTicket = await manager.save(locked);
      });
    } catch (err) {
      if ((err as { code?: string }).code === '23505') {
        throw new ConflictException('This transaction has already been used');
      }
      throw err;
    }

    await this.auditService.log({
      action: AuditAction.RESALE_BOUGHT,
      userId: buyerId,
      resourceId: ticket.id,
      meta: {
        salePrice,
        organizerFee,
        sellerPayout,
        resaleTransactionId: resaleTx.id,
      },
    });

    const seller = await this.userRepo.findOne({ where: { id: previousOwnerId } });
    if (seller) {
      await this.notificationService.queueTicketSoldEmail({
        email: seller.email,
        ticketId: ticket.id,
        amount: sellerPayout,
        currency: saleCurrency,
      });
    }

    // #861: listing state changed — drop cached marketplace pages so a sold
    // or withdrawn ticket stops appearing as available.
    await this.invalidateMarketplaceCache();

    return {
      ticket: savedTicket,
      salePrice,
      organizerFee,
      sellerPayout,
    };
  }

  async cancelResaleListing(
    ticketId: string,
    ownerId: string,
  ): Promise<{ cancelled: boolean }> {
    const ticket = await this.ticketRepo.findOne({ where: { id: ticketId } });
    if (!ticket) throw new NotFoundException('Ticket not found');
    if (ticket.ownerId !== ownerId) throw new ForbiddenException('Not ticket owner');
    if (!ticket.isListed) throw new BadRequestException('Ticket is not listed for resale');

    ticket.isListed = false;
    ticket.listingPrice = null;
    ticket.listingCurrency = null;
    ticket.listedAt = null;
    await this.ticketRepo.save(ticket);

    await this.auditService.log({
      action: AuditAction.RESALE_CANCELLED,
      userId: ownerId,
      resourceId: ticketId,
    });

    // #861: listing state changed — drop cached marketplace pages so a sold
    // or withdrawn ticket stops appearing as available.
    await this.invalidateMarketplaceCache();

    return { cancelled: true };
  }

  /**
   * #861: public marketplace listing of every active resale ticket.
   *
   * Reads from `tickets` rather than `resale_transactions`: a transaction row
   * records a completed or cancelled sale, whereas an *active listing* is a
   * ticket with `isListed = true`. Querying transactions would return sold
   * inventory and miss everything currently for sale.
   *
   * Unauthenticated, so it returns only what a buyer needs to decide — no
   * seller identifiers beyond a display name, no ticket secrets.
   */
  async getMarketplaceListings(query: MarketplaceQueryDto): Promise<MarketplaceResponseDto> {
    const page = query.page ?? 1;
    const limit = query.limit ?? 20;

    const cacheKey = `resale:marketplace:${query.eventId ?? 'all'}:${page}:${limit}`;
    const cached = await this.cache.get<MarketplaceResponseDto>(cacheKey);
    if (cached) return cached;

    const qb = this.ticketRepo
      .createQueryBuilder('ticket')
      .innerJoin(Event, 'event', 'event.id = ticket.eventId')
      .leftJoin(User, 'seller', 'seller.id = ticket.ownerId')
      .where('ticket.isListed = :isListed', { isListed: true })
      .select([
        'ticket.id AS "ticketId"',
        'ticket.eventId AS "eventId"',
        'ticket.listingPrice AS "askPrice"',
        'ticket.listingCurrency AS "currency"',
        'ticket.listedAt AS "listedAt"',
        'event.title AS "eventTitle"',
        'event.startDate AS "eventDate"',
        'seller.displayName AS "sellerDisplayName"',
      ]);

    if (query.eventId) {
      qb.andWhere('ticket.eventId = :eventId', { eventId: query.eventId });
    }

    // Count before pagination so `total` reflects the filter, not the page.
    const total = await qb.getCount();

    const rows = await qb
      .orderBy('ticket.listedAt', 'DESC')
      .offset((page - 1) * limit)
      .limit(limit)
      .getRawMany();

    const response: MarketplaceResponseDto = {
      data: rows.map((r) => ({
        ticketId: r.ticketId,
        eventId: r.eventId,
        eventTitle: r.eventTitle,
        eventDate: r.eventDate ?? null,
        // Postgres returns DECIMAL as a string; without this the client gets
        // "12.5000000" where it expects a number.
        askPrice: r.askPrice === null ? 0 : Number(r.askPrice),
        currency: r.currency ?? 'XLM',
        sellerDisplayName: r.sellerDisplayName ?? 'Anonymous',
        listedAt: r.listedAt,
      })),
      total,
      page,
      limit,
      totalPages: Math.max(1, Math.ceil(total / limit)),
    };

    await this.cache.set(cacheKey, response, MARKETPLACE_CACHE_TTL_MS);
    return response;
  }

  /**
   * #861: drop every cached marketplace page.
   *
   * Called after any listing or sale. Invalidating by prefix rather than by
   * key because the same listing appears on an unknown number of paginated and
   * filtered variants — evicting only the obvious key would leave stale pages
   * serving tickets that are already sold.
   */
  async invalidateMarketplaceCache(): Promise<void> {
    const store: any = (this.cache as any).store;
    try {
      if (typeof store?.keys === 'function') {
        const keys: string[] = await store.keys('resale:marketplace:*');
        await Promise.all(keys.map((k) => this.cache.del(k)));
        return;
      }
    } catch (err) {
      this.logger.warn(`Marketplace cache invalidation failed: ${String(err)}`);
    }
    // A cache that cannot be swept is not a correctness failure — entries
    // expire in 60s regardless, which is the bound the issue asks for.
  }

  async getResaleHistory(
    ticketId: string,
  ): Promise<ResaleTransaction[]> {
    return this.resaleTransactionRepo.find({
      where: { ticketId },
      order: { createdAt: 'DESC' },
    });
  }

  async getOrganizerResaleEarnings(
    organizerId: string,
  ): Promise<{ totalEarnings: number; transactions: number }> {
    const events = await this.eventRepo.find({
      where: { organizerId },
      select: ['id'],
    });

    if (events.length === 0) {
      return { totalEarnings: 0, transactions: 0 };
    }

    const eventIds = events.map((e) => e.id);
    const result = await this.resaleTransactionRepo
      .createQueryBuilder('r')
      .select('COALESCE(SUM(r.organizerFee), 0)', 'totalEarnings')
      .addSelect('COUNT(*)', 'transactions')
      .where('r.eventId IN (:...eventIds)', { eventIds })
      .getRawOne();

    return {
      totalEarnings: Number(result?.totalEarnings ?? 0),
      transactions: Number(result?.transactions ?? 0),
    };
  }

  // ── Price Ceiling Management ──────────────────────────────────────────────

  /**
   * Single source of truth for the resale price cap of an event: the
   * organizer-configured ceiling (persisted in `resale_price_ceilings`) when
   * one exists, otherwise the default multiplier of the original price.
   */
  private async getMaxAllowedPrice(eventId: string, originalPrice: number): Promise<number> {
    const ceiling = await this.ceilingRepo.findOne({ where: { eventId } });
    if (!ceiling) return originalPrice * DEFAULT_MAX_RESALE_MULTIPLIER;

    const multiplierMax = originalPrice * (Number(ceiling.ceilingMultiplierBps) / 10000);
    const absoluteCeiling = Number(ceiling.absoluteCeiling);
    return absoluteCeiling > 0 ? Math.min(multiplierMax, absoluteCeiling) : multiplierMax;
  }

  /**
   * Set a custom price ceiling for an event.
   * Only the event organizer can set this.
   * `ceilingMultiplierBps` is the max multiplier in basis points (e.g., 15000 = 150%).
   * `absoluteCeiling` is a hard cap (0 = disabled).
   */
  async setPriceCeiling(
    organizerId: string,
    dto: SetPriceCeilingDto,
  ): Promise<{
    eventId: string;
    ceilingMultiplierBps: number;
    absoluteCeiling: number;
    effectiveMaxMultiple: number;
  }> {
    const event = await this.eventRepo.findOne({ where: { id: dto.eventId } });
    if (!event) throw new NotFoundException('Event not found');
    if (event.organizerId !== organizerId) throw new ForbiddenException('Not the event organizer');

    const multiplier = dto.ceilingMultiplierBps;
    if (multiplier < 100 || multiplier > 100000) {
      throw new BadRequestException('ceilingMultiplierBps must be between 100 (1%) and 100000 (1000%)');
    }

    await this.ceilingRepo.save(
      this.ceilingRepo.create({
        eventId: dto.eventId,
        ceilingMultiplierBps: multiplier,
        absoluteCeiling: dto.absoluteCeiling ?? 0,
      }),
    );

    const effectiveMaxMultiple = multiplier / 10000;

    this.logger.log(
      `Price ceiling set for event ${dto.eventId}: ${effectiveMaxMultiple}x ` +
        `(${multiplier} bps), absolute cap: ${dto.absoluteCeiling}`,
    );

    await this.auditService.log({
      action: AuditAction.RESALE_LISTED,
      userId: organizerId,
      resourceId: dto.eventId,
      meta: {
        ceilingMultiplierBps: multiplier,
        absoluteCeiling: dto.absoluteCeiling,
        effectiveMaxMultiple,
      },
    });

    return {
      eventId: dto.eventId,
      ceilingMultiplierBps: multiplier,
      absoluteCeiling: dto.absoluteCeiling,
      effectiveMaxMultiple,
    };
  }

  /**
   * Verify whether a proposed resale price is compliant with the price ceiling.
   * Returns true if the price is within bounds.
   */
  async verifyResalePrice(
    dto: VerifyResalePriceDto,
  ): Promise<{ compliant: boolean; proposedPrice: number; maxAllowedPrice: number; reason: string }> {
    const event = await this.eventRepo.findOne({ where: { id: dto.eventId } });
    if (!event) throw new NotFoundException('Event not found');

    const originalPrice = Number(event.ticketPrice);
    const maxAllowed = await this.getMaxAllowedPrice(dto.eventId, originalPrice);

    const compliant = dto.proposedPrice <= maxAllowed;

    return {
      compliant,
      proposedPrice: dto.proposedPrice,
      maxAllowedPrice: Math.round(maxAllowed * 100) / 100,
      reason: compliant
        ? 'Price is within the allowed ceiling'
        : `Price exceeds maximum allowed (${Math.round(maxAllowed * 100) / 100})`,
    };
  }

  /**
   * Enforce resale price compliance by capping a proposed price to the ceiling.
   * Returns the adjusted (enforced) price.
   */
  async enforceResaleCompliance(
    enforcerId: string,
    dto: EnforceResaleComplianceDto,
  ): Promise<{
    originalPrice: number;
    enforcedPrice: number;
    wasAdjusted: boolean;
    maxAllowedPrice: number;
  }> {
    const event = await this.eventRepo.findOne({ where: { id: dto.eventId } });
    if (!event) throw new NotFoundException('Event not found');

    const originalPrice = Number(event.ticketPrice);
    const maxAllowed = await this.getMaxAllowedPrice(dto.eventId, originalPrice);

    const wasAdjusted = dto.proposedPrice > maxAllowed;
    const enforcedPrice = wasAdjusted ? maxAllowed : dto.proposedPrice;

    if (wasAdjusted) {
      await this.auditService.log({
        action: AuditAction.RESALE_LISTED,
        userId: enforcerId,
        resourceId: dto.eventId,
        meta: {
          originalProposed: dto.proposedPrice,
          enforcedPrice,
          maxAllowedPrice: maxAllowed,
        },
      });
    }

    return {
      originalPrice: dto.proposedPrice,
      enforcedPrice: Math.round(enforcedPrice * 100) / 100,
      wasAdjusted,
      maxAllowedPrice: Math.round(maxAllowed * 100) / 100,
    };
  }

  private async resolvePaymentOperations(
    txRecord: Awaited<ReturnType<StellarService['getTransaction']>>,
  ): Promise<
    Array<{
      type: string;
      to: string;
      from?: string;
      source_account?: string;
      amount: string;
      asset_type: string;
      asset_code?: string;
    }>
  > {
    try {
      const operationsHref = (txRecord as any)._links?.operations?.href;
      if (!operationsHref) return [];
      const response = await fetch(operationsHref);
      if (!response.ok) return [];
      const payload = (await response.json()) as { _embedded: { records: any[] } };
      return payload._embedded.records.filter(
        (operation: any) => operation.type === 'payment',
      );
    } catch {
      return [];
    }
  }
}
