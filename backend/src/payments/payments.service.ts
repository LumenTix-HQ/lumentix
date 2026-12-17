import {
  BadRequestException,
  ConflictException,
  ForbiddenException,
  Injectable,
  NotFoundException,
} from '@nestjs/common';
import { ModuleRef } from '@nestjs/core';
import { InjectRepository } from '@nestjs/typeorm';
import { Repository, LessThan, In, MoreThan, Not } from 'typeorm';
import { Horizon } from '@stellar/stellar-sdk';
import { Payment, PaymentStatus } from './entities/payment.entity';
import { PaginationDto } from '../common/pagination/dto/pagination.dto';
import { paginate } from '../common/pagination/pagination.helper';
import { AuditAction } from '../audit/entities/audit-log.entity';
import { AuditService } from '../audit/audit.service';
import { CurrenciesService } from '../currencies/currencies.service';
import { EventStatus, Event } from '../events/entities/event.entity';
import { EventsService } from '../events/events.service';
import { EventSeries } from '../events/entities/event-series.entity';
import { TicketEntity } from '../tickets/entities/ticket.entity';
import { NotificationService } from '../notifications/notification.service';
import { StellarService } from '../stellar/stellar.service';
import { User } from '../users/entities/user.entity';
import { ConfirmPaymentDto } from './dto/confirm-payment.dto';
import { EscrowService } from './services/escrow.service';
import { WebhooksService } from '../webhooks/webhooks.service';
import { RefundService } from './refunds/refund.service';
import { isExpectedAsset } from '../stellar/asset-issuers';

@Injectable()
export class PaymentsService {
  private readonly logger = new Logger(PaymentsService.name);

  constructor(
    @InjectRepository(Payment)
    private readonly paymentsRepository: Repository<Payment>,
    @InjectRepository(User)
    private readonly userRepository: Repository<User>,
    @InjectRepository(EventSeries)
    private readonly eventSeriesRepository: Repository<EventSeries>,
    @InjectRepository(Event)
    private readonly eventRepository: Repository<Event>,
    @InjectRepository(TicketEntity)
    private readonly ticketRepository: Repository<TicketEntity>,
    private readonly eventsService: EventsService,
    private readonly stellarService: StellarService,
    private readonly auditService: AuditService,
    private readonly notificationService: NotificationService,
    private readonly currenciesService: CurrenciesService,
    private readonly escrowService: EscrowService,
    private readonly webhooksService: WebhooksService,
    private readonly moduleRef: ModuleRef,
  ) {}


  

  async getPaymentById(id: string): Promise<Payment> {
    const payment = await this.paymentsRepository.findOne({ where: { id } });
    if (!payment) throw new NotFoundException(`Payment ${id} not found`);
    return payment;
  }

  async getPaymentStatus(paymentId: string) {
    const payment = await this.getPaymentById(paymentId);

    let ticket: {
      id: string;
      status: string;
      pdfUrl: string | null;
      qrCodeDataUrl: string | null;
    } | null = null;

    if (payment.status === PaymentStatus.CONFIRMED && payment.eventId) {
      const ticketRecord = await this.ticketRepository.findOne({
        where: { eventId: payment.eventId, ownerId: payment.userId },
      });
      if (ticketRecord) {
        ticket = {
          id: ticketRecord.id,
          status: ticketRecord.status,
          pdfUrl: ticketRecord.pdfUrl,
          qrCodeDataUrl: null,
        };
      }
    }

    return {
      paymentId: payment.id,
      status: payment.status,
      transactionHash: payment.transactionHash,
      confirmedAt: payment.status === PaymentStatus.CONFIRMED ? payment.updatedAt : null,
      ticket,
    };
  }

  async getHistory(userId: string, dto: PaginationDto) {
    const qb = this.paymentsRepository
      .createQueryBuilder('payment')
      .where('payment.userId = :userId', { userId })
      .orderBy('payment.createdAt', 'DESC');

    return paginate(qb, dto, 'payment');
  }

  async getPending(userId: string, dto: PaginationDto) {
    const qb = this.paymentsRepository
      .createQueryBuilder('payment')
      .where('payment.userId = :userId', { userId })
      .andWhere('payment.status = :status', { status: PaymentStatus.PENDING })
      .orderBy('payment.createdAt', 'DESC');

    return paginate(qb, dto, 'payment');
  }

  async createPaymentIntent(
    eventId: string,
    userId: string,
    currency?: string,
    usePathPayment?: boolean,
    sourceAsset?: string,
    includeCarbonOffset?: boolean,
  ) {
    const event = await this.eventsService.getEventById(eventId);

    if (event.status === EventStatus.CANCELLED) {
      throw new BadRequestException('This event is suspended.');
    }

    if (event.status !== EventStatus.PUBLISHED) {
      throw new BadRequestException('This event is not available for purchase.');
    }

    if (!event.escrowPublicKey) {
      throw new ConflictException(
        'This event does not have an escrow wallet configured.',
      );
    }

    const selectedCurrency = currency?.toUpperCase() ?? event.currency;
    const activeCodes = await this.currenciesService.findActiveCodes();

    if (!activeCodes.includes(selectedCurrency)) {
      throw new BadRequestException(
        `Currency "${selectedCurrency}" is not supported. Supported: ${activeCodes.join(', ')}`,
      );
    }

    const existing = await this.paymentsRepository.findOne({
      where: { eventId, userId, status: PaymentStatus.PENDING },
    });

    if (existing) {
      if (existing.expiresAt && existing.expiresAt > new Date()) {
        return {
          paymentId: existing.id,
          memo: existing.id,
          memoType: 'hash' as const,
          amount: Number(existing.amount),
          currency: existing.currency,
          escrowWallet: event.escrowPublicKey,
          expiresAt: existing.expiresAt,
        };
      }
      existing.status = PaymentStatus.FAILED;
      await this.paymentsRepository.save(existing);
    }

    let finalPrice = Number(event.ticketPrice);

    // Apply series discount if user owns another ticket in the series
    if (event.seriesId) {
      const series = await this.eventSeriesRepository.findOne({
        where: { id: event.seriesId },
      });
      if (series && series.discountPercentage && series.discountPercentage > 0) {
        const ownedTicketsCount = await this.ticketRepository.count({
          where: { ownerId: userId, eventId: In(
            await this.eventRepository.find({
              select: ['id'],
              where: { seriesId: event.seriesId },
            }).then((evs) => evs.map((e) => e.id))
          ), status: 'valid' },
        });

        if (ownedTicketsCount > 0) {
          finalPrice = finalPrice * (1 - Number(series.discountPercentage) / 100);
        }
      }
    }

    // Optional carbon offset, added on top of the (possibly discounted) price
    let carbonOffsetAmount = 0;
    if (includeCarbonOffset) {
      carbonOffsetAmount = await this.calculate_travel_offset(eventId);
      finalPrice += carbonOffsetAmount;
    }

    // Count seats and reserve one while holding the event row, so concurrent
    // intents cannot oversell.
    const saved = await this.paymentsRepository.manager.transaction(
      async (manager) => {
        if (event.maxAttendees !== null) {
          await manager.findOne(Event, {
            where: { id: eventId },
            lock: { mode: 'pessimistic_write' },
          });
          const sold = await manager.count(TicketEntity, {
            where: { eventId, status: 'valid' },
          });
          const pending = await manager.count(Payment, {
            where: {
              eventId,
              status: PaymentStatus.PENDING,
              expiresAt: MoreThan(new Date()),
            },
          });
          if (sold + pending >= event.maxAttendees) {
            throw new BadRequestException('Event has reached maximum capacity');
          }
        }
        const payment = this.paymentsRepository.create({
          eventId,
          userId,
          amount: finalPrice,
          currency: selectedCurrency,
          status: PaymentStatus.PENDING,
          expiresAt: new Date(Date.now() + 30 * 60 * 1000), // 30 minutes TTL
          transactionHash: null,
          seriesId: event.seriesId,
          isSeasonPass: false,
          carbonOffsetAmount,
        });
        return manager.save(Payment, payment);
      },
    );

    await this.auditService.log({
      action: AuditAction.PAYMENT_INTENT_CREATED,
      userId,
      resourceId: saved.id,
      meta: {
        eventId,
        amount: Number(saved.amount),
        currency: saved.currency,
      },
    });

    // Include path payment info for non-XLM currencies
    let pathPayment: {
      sendAsset: string;
      sendAmount: string;
      path: string[];
    } | null = null;

    if (
      (usePathPayment || selectedCurrency !== 'XLM') &&
      sourceAsset &&
      sourceAsset !== selectedCurrency
    ) {
      try {
        const user = await this.userRepository.findOne({ where: { id: userId } });
        const userPublicKey = user?.stellarPublicKey ?? null;
        if (userPublicKey) {
          const pathResults = await this.stellarService.findPaymentPath(
            userPublicKey,
            sourceAsset,
            selectedCurrency,
            String(finalPrice),
          );
          const best = this.selectBestPath(pathResults);
          if (best) {
            pathPayment = {
              sendAsset: sourceAsset,
              sendAmount: best.source_amount ?? String(finalPrice),
              path: (best.path ?? []).map((hop) =>
                hop.asset_type === 'native' ? 'XLM' : (hop.asset_code ?? ''),
              ),
            };
          }
        }
      } catch (err) {
        // Path payment info is optional; proceed without it
        this.logger.warn(
          `Path lookup ${sourceAsset} -> ${selectedCurrency} failed: ${(err as Error).message}`,
        );
      }
    }

    return {
      paymentId: saved.id,
      memo: saved.id,
      memoType: 'hash' as const,
      amount: Number(saved.amount),
      currency: saved.currency,
      escrowWallet: event.escrowPublicKey,
      expiresAt: saved.expiresAt,
      ...(pathPayment && { pathPayment }),
    };
  }

  async createSeasonPassIntent(
    seriesId: string,
    userId: string,
    currency?: string,
  ) {
    const series = await this.eventSeriesRepository.findOne({
      where: { id: seriesId },
    });

    if (!series) {
      throw new NotFoundException('Event series not found');
    }

    if (!series.seasonPassPrice) {
      throw new BadRequestException('This series does not offer a season pass.');
    }

    if (!series.escrowPublicKey) {
      throw new ConflictException(
        'This series does not have an escrow wallet configured.',
      );
    }

    const selectedCurrency = currency?.toUpperCase() ?? series.currency;
    const activeCodes = await this.currenciesService.findActiveCodes();

    if (!activeCodes.includes(selectedCurrency)) {
      throw new BadRequestException(
        `Currency "${selectedCurrency}" is not supported. Supported: ${activeCodes.join(', ')}`,
      );
    }

    const existing = await this.paymentsRepository.findOne({
      where: { seriesId, userId, status: PaymentStatus.PENDING, isSeasonPass: true },
    });

    if (existing) {
      if (existing.expiresAt && existing.expiresAt > new Date()) {
        return {
          paymentId: existing.id,
          memo: existing.id,
          memoType: 'hash' as const,
          amount: Number(existing.amount),
          currency: existing.currency,
          escrowWallet: series.escrowPublicKey,
          expiresAt: existing.expiresAt,
        };
      }
      existing.status = PaymentStatus.FAILED;
      await this.paymentsRepository.save(existing);
    }

    const payment = this.paymentsRepository.create({
      eventId: null,
      seriesId,
      isSeasonPass: true,
      userId,
      amount: Number(series.seasonPassPrice),
      currency: selectedCurrency,
      status: PaymentStatus.PENDING,
      expiresAt: new Date(Date.now() + 30 * 60 * 1000), // 30 mins
      transactionHash: null,
    });
    const saved = await this.paymentsRepository.save(payment);

    await this.auditService.log({
      action: AuditAction.SEASON_PASS_INTENT_CREATED,
      userId,
      resourceId: saved.id,
      meta: {
        seriesId,
        amount: Number(saved.amount),
        currency: saved.currency,
        isSeasonPass: true,
      },
    });

    return {
      paymentId: saved.id,
      memo: saved.id,
      memoType: 'hash' as const,
      amount: Number(saved.amount),
      currency: saved.currency,
      escrowWallet: series.escrowPublicKey,
      expiresAt: saved.expiresAt,
    };
  }

  async confirmPayment(
    { transactionHash }: ConfirmPaymentDto,
    userId: string,
  ): Promise<Payment> {

    // Reject duplicate transaction hash submissions (replay attack prevention)
    const existingByHash = await this.paymentsRepository.findOne({
      where: { transactionHash },
    });
    if (existingByHash) {
      throw new ConflictException(
        'This transaction has already been used to confirm a payment.',
      );
    }

    let txRecord: Horizon.ServerApi.TransactionRecord;
    try {
      txRecord = await this.stellarService.getTransaction(transactionHash);
    } catch {
      throw new BadRequestException(
        `Transaction "${transactionHash}" not found on the Stellar network.`,
      );
    }

    const memoValue = this.stellarService.extractAndValidateMemo(txRecord);
    const payment = await this.paymentsRepository.findOne({
      where: {
        id: memoValue,
        // FAILED covers intents the expiry job closed after an on-time transfer.
        status: In([PaymentStatus.PENDING, PaymentStatus.FAILED]),
      },
    });

    if (!payment) {
      throw new NotFoundException(
        `No pending payment found for memo "${memoValue}".`,
      );
    }

    if (userId !== 'system' && payment.userId !== userId) {
      throw new ForbiddenException('You are not authorised to confirm this payment.');
    }

    // Judge expiry by when the transfer happened, not when we heard of it.
    const paidAt = txRecord.created_at ? new Date(txRecord.created_at) : new Date();
    if (payment.expiresAt && payment.expiresAt < paidAt) {
      payment.status = PaymentStatus.FAILED;
      await this.paymentsRepository.save(payment);
      throw new BadRequestException('Payment has expired.');
    }

    let targetEscrowPublicKey: string | null = null;
    let event: Event | null = null;
    if (payment.isSeasonPass) {
      const series = await this.eventSeriesRepository.findOne({
        where: { id: payment.seriesId as string },
      });
      if (!series || !series.escrowPublicKey) {
        throw new ConflictException('Escrow wallet is not configured for this series.');
      }
      targetEscrowPublicKey = series.escrowPublicKey;
    } else {
      event = await this.eventsService.getEventById(payment.eventId as string);
      if (!event.escrowPublicKey) {
        throw new ConflictException('Escrow wallet is not configured for this event.');
      }
      targetEscrowPublicKey = event.escrowPublicKey;
    }

    const operations = await this.resolvePaymentOperations(txRecord);
    if (operations.length === 0) {
      throw new BadRequestException('Transaction contains no payment operations.');
    }

    const matchingOperation = operations.find(
      (operation) => operation.to === targetEscrowPublicKey,
    );

    if (!matchingOperation) {
      throw new BadRequestException(
        'Payment destination does not match the escrow wallet.',
      );
    }

    if (!isExpectedAsset(matchingOperation, payment.currency)) {
      throw new BadRequestException(
        'Payment asset does not match expected currency',
      );
    }

    const onChainAmount = parseFloat(matchingOperation.amount);
    const expectedAmount = Number(payment.amount);
    if (Math.abs(onChainAmount - expectedAmount) > 0.0000001) {
      throw new BadRequestException(
        `Incorrect payment amount. Expected ${expectedAmount}, received ${onChainAmount}.`,
      );
    }

    payment.status = PaymentStatus.CONFIRMED;
    payment.transactionHash = transactionHash;
    const confirmed = await this.paymentsRepository.save(payment);

    if (event && (await this.cannotBeSeated(event, confirmed))) {
      await this.moduleRef
        .get(RefundService, { strict: false })
        .refundSinglePayment(confirmed.id);
      throw new ConflictException(
        'The event is sold out or cancelled; the payment is being refunded.',
      );
    }

    if (Number(confirmed.carbonOffsetAmount) > 0) {
      await this.process_carbon_donation(confirmed.id, Number(confirmed.carbonOffsetAmount));
      await this.allocate_offset_funds(confirmed.id);
    }

    await this.auditService.log({
      action: AuditAction.PAYMENT_CONFIRMED,
      userId: payment.userId,
      resourceId: payment.id,
      meta: {
        transactionHash,
        currency: payment.currency,
        amount: Number(payment.amount),
      },
    });

    if (event) {
      this.webhooksService.queueDelivery(event, confirmed).catch(() => undefined);
    }

    return confirmed;
  }

  private async cannotBeSeated(event: Event, payment: Payment): Promise<boolean> {
    if (event.status === EventStatus.CANCELLED) return true;
    if (event.maxAttendees == null) return false;
    // Confirmed payments that got there first hold the seats.
    const ahead = await this.paymentsRepository.count({
      where: {
        eventId: event.id,
        status: PaymentStatus.CONFIRMED,
        id: Not(payment.id),
      },
    });
    return ahead >= event.maxAttendees;
  }

  async findPaymentPath(
    sourcePublicKey: string,
    sourceAsset: string,
    destAsset: string,
    destAmount: string,
  ) {
    return this.stellarService.findPaymentPath(
      sourcePublicKey,
      sourceAsset,
      destAsset,
      destAmount,
    );
  }

  async findPaymentPaths(
    sourcePublicKey: string,
    sourceAsset: string,
    destAsset: string,
    destAmount: string,
  ) {
    const records = await this.stellarService.findPaymentPath(
      sourcePublicKey,
      sourceAsset,
      destAsset,
      destAmount,
    );

    return records.map((record: Horizon.ServerApi.PaymentPathRecord, index: number) => ({
      rank: index + 1,
      sourceAmount: record.source_amount,
      sourceAsset: sourceAsset,
      destinationAmount: record.destination_amount,
      destinationAsset: destAsset,
      path: (record.path ?? []).map((a: { asset_code?: string; asset_issuer?: string }) =>
        a.asset_code ? `${a.asset_code}:${a.asset_issuer}` : 'native',
      ),
    }));
  }

  async expireStalePayments(): Promise<void> {
    const expired = await this.paymentsRepository.find({
      where: {
        status: PaymentStatus.PENDING,
        expiresAt: LessThan(new Date()),
      },
    });

    const results = await Promise.allSettled(
      expired.map((payment) => this.markFailed(payment, 'Payment expired')),
    );

    const failures = results.filter((r) => r.status === 'rejected');
    if (failures.length > 0) {
      console.error(
        `${failures.length}/${expired.length} stale payments failed to mark as failed:`,
        failures.map((f) => (f as PromiseRejectedResult).reason),
      );
    }
  }

  async mergeEscrowToOrganizer(eventId: string, organizerId: string) {
    const event = await this.eventRepository.findOne({ where: { id: eventId } });
    if (!event) throw new NotFoundException(`Event ${eventId} not found`);
    if (event.organizerId !== organizerId) {
      throw new ForbiddenException('You are not the organizer of this event.');
    }
    return this.escrowService.mergeEscrowToOrganizer(eventId, event.organizerId);
  }

  private async resolvePaymentOperations(txRecord: any): Promise<PaymentOperation[]> {
    try {
      const operationsHref = txRecord._links.operations?.href;
      if (!operationsHref) {
        return [];
      }

      const response = await fetch(operationsHref);
      if (!response.ok) {
        return [];
      }

      const payload = (await response.json()) as {
        _embedded?: { records?: PaymentOperation[] };
      };

      return (payload._embedded?.records ?? []).filter(
        // For path payments, amount and asset_* describe what arrived.
        (operation) =>
          ['payment', 'path_payment_strict_receive', 'path_payment_strict_send'].includes(
            operation.type,
          ),
      );
    } catch {
      return [];
    }
  }

  private async markFailed(payment: Payment, reason: string): Promise<void> {
    payment.status = PaymentStatus.FAILED;
    const saved = await this.paymentsRepository.save(payment);

    await this.auditService.log({
      action: AuditAction.PAYMENT_FAILED,
      userId: payment.userId,
      resourceId: payment.id,
      meta: { reason, currency: payment.currency },
    });

    try {
      if (payment.eventId) {
        const event = await this.eventsService.getEventById(payment.eventId);
        await this.notificationService.queuePaymentFailedEmail({
          userId: payment.userId,
          email: '',
          eventTitle: event.title,
          amount: Number(payment.amount),
          currency: payment.currency,
          reason,
        });
        this.webhooksService.queueDelivery(event, saved).catch(() => undefined);
      }
    } catch (error) {
      console.error(
        `Failed to queue payment failure email for ${payment.id}:`,
        error,
      );
    }
  }

  /** Picks the path that costs the sender the least; undefined when there are none. */
  private selectBestPath<T extends { source_amount?: string }>(paths: T[] | null | undefined): T | undefined {
    if (!paths || paths.length === 0) return undefined;
    return paths.reduce((best, candidate) =>
      Number(candidate.source_amount ?? Infinity) < Number(best.source_amount ?? Infinity)
        ? candidate
        : best,
    );
  }

  async calculate_travel_offset(eventId: string): Promise<number> {
    // Logic: Replace with your actual carbon calculation provider or formula
    // e.g., const carbonTons = await this.carbonProvider.calculate(eventId);
    return 2.50; // Example fixed cost
  }

  async process_carbon_donation(paymentId: string, amount: number): Promise<void> {
    // Logic: Trigger external payment for the donation
    console.log(`Processing carbon donation of ${amount} for payment ${paymentId}`);
  }

  async allocate_offset_funds(paymentId: string): Promise<void> {
    // Logic: Finalize allocation to the carbon project
    console.log(`Allocating funds for payment ${paymentId}`);
  }
}

interface PaymentOperation {
  type: string;
  to: string;
  amount: string;
  asset_type: string;
  asset_code?: string;
}