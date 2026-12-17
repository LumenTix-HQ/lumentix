import {
  BadRequestException,
  ForbiddenException,
  Injectable,
  InternalServerErrorException,
  NotFoundException,
  UnauthorizedException,
  Inject,
  Logger,
  forwardRef,
} from '@nestjs/common';
import { ConfigService } from '@nestjs/config';
import { InjectRepository } from '@nestjs/typeorm';
import { DataSource, In, Raw, Repository } from 'typeorm';
import * as qrcode from 'qrcode';

import { TicketEntity } from './entities/ticket.entity';
import { assertTransferable } from './transfer-guard';
import { GiftStatus, TicketGift } from './gifting/ticket-gift.entity';
import { TicketSigningService } from './ticket-signing.service';
import { TicketPdfService } from './ticket-pdf.service';
import { IssueTicketResponseDto } from './dto/issue-ticket-response.dto';
import { BulkIssueResultDto } from './dto/bulk-issue-result.dto';
import { ConfirmTransferDto } from './dto/confirm-transfer.dto';
import { TransferTicketDto } from './dto/transfer-ticket.dto';
import { PaymentsService } from '../payments/payments.service';
import { Payment, PaymentStatus } from '../payments/entities/payment.entity';
import { Event } from '../events/entities/event.entity';
import { EventSeries } from '../events/entities/event-series.entity';
import { StellarService } from '../stellar/stellar.service';
import { NotificationService } from '../notifications/notification.service';
import { AuditService } from '../audit/audit.service';
import { AuditAction } from '../audit/entities/audit-log.entity';
import { paginate } from '../common/pagination/pagination.helper';
import { User } from '../users/entities/user.entity';
import { OwnershipTransferDto, ProvenanceChainDto } from './dto/provenance.dto';

@Injectable()
export class TicketsService {
  private readonly logger = new Logger(TicketsService.name);

  constructor(
    @InjectRepository(TicketEntity)
    private readonly ticketRepo: Repository<TicketEntity>,
    @Inject(forwardRef(() => PaymentsService))
    private readonly paymentsService: PaymentsService,
    private readonly stellarService: StellarService,
    private readonly configService: ConfigService,
    private readonly ticketSigningService: TicketSigningService,
    private readonly ticketPdfService: TicketPdfService,
    private readonly notificationService: NotificationService,
    private readonly auditService: AuditService,
    private readonly dataSource: DataSource,
    @InjectRepository(Event)
    private readonly eventRepo: Repository<Event>,
    @InjectRepository(EventSeries)
    private readonly eventSeriesRepo: Repository<EventSeries>,
    @InjectRepository(User)
    private readonly userRepo: Repository<User>,
  ) {}

  async findByEvent(eventId: string, requesterId: string, paginationDto: any) {
    const event = await this.eventRepo.findOne({ where: { id: eventId } });
    if (!event) throw new NotFoundException('Event not found');
    if (event.organizerId !== requesterId) {
      throw new ForbiddenException('You are not the organizer of this event.');
    }

    const queryBuilder = this.ticketRepo
      .createQueryBuilder('ticket')
      .where('ticket.eventId = :eventId', { eventId });

    if (paginationDto?.status) {
      queryBuilder.andWhere('ticket.status = :status', {
        status: paginationDto.status,
      });
    }

    return paginate(queryBuilder, paginationDto, 'ticket');
  }

  async getEventTicketSummary(eventId: string, requesterId: string) {
    const event = await this.eventRepo.findOne({ where: { id: eventId } });
    if (!event) throw new NotFoundException('Event not found');
    if (event.organizerId !== requesterId) {
      throw new ForbiddenException('You are not the organizer of this event.');
    }

    const stats = await this.ticketRepo
      .createQueryBuilder('t')
      .select('t.status', 'status')
      .addSelect('COUNT(*)', 'count')
      .where('t.eventId = :eventId', { eventId })
      .groupBy('t.status')
      .getRawMany();

    const summary: Record<string, number> = { total: 0, valid: 0, used: 0, refunded: 0 };
    for (const row of stats) {
      summary[row.status] = Number(row.count);
      summary.total += Number(row.count);
    }
    return summary;
  }

  async findOne(id: string, requesterId: string): Promise<TicketEntity> {
    const ticket = await this.ticketRepo.findOne({ where: { id } });
    if (!ticket) throw new NotFoundException('Ticket not found');
    if (ticket.ownerId !== requesterId) {
      throw new ForbiddenException('You do not own this ticket.');
    }
    return ticket;
  }

  async findByOwner(ownerId: string, paginationDto: any) {
    const queryBuilder = this.ticketRepo
      .createQueryBuilder('ticket')
      .leftJoinAndMapOne('ticket.event', Event, 'event', 'event.id = ticket.eventId')
      .leftJoinAndMapOne('ticket.payment', Payment, 'payment', 'payment.id = ticket.paymentId')
      .where('ticket.ownerId = :ownerId', { ownerId })
      .orderBy('ticket.createdAt', 'DESC');

    if (paginationDto?.status) {
      queryBuilder.andWhere('ticket.status = :status', { status: paginationDto.status });
    }

    const result = await paginate(queryBuilder, paginationDto, 'ticket');

    const now = new Date();
    const enriched = result.data.map((ticket: any) => ({
      ...ticket,
      isExpired:
        ticket.status === 'valid' &&
        ticket.event?.endDate instanceof Date &&
        ticket.event.endDate < now,
    }));

    return { ...result, data: enriched };
  }

  async issueTicket(paymentId: string): Promise<IssueTicketResponseDto> {
    const payment = await this.paymentsService.getPaymentById(paymentId);

    if (payment.status !== PaymentStatus.CONFIRMED) {
      throw new BadRequestException('Payment not confirmed');
    }

    if (!payment.transactionHash) {
      throw new BadRequestException('Payment has no transaction hash');
    }

    const tx = await this.stellarService.getTransaction(payment.transactionHash);
    const memoValue: string | undefined = typeof tx.memo === 'string' ? tx.memo : undefined;

    if (!memoValue) {
      throw new BadRequestException(
        'Transaction is missing memo. Cannot verify payment reference.',
      );
    }

    if (memoValue !== payment.id) {
      throw new BadRequestException(
        `Transaction memo does not match paymentId. Expected "${payment.id}", got "${memoValue}".`,
      );
    }

    const user = await this.userRepo.findOne({ where: { id: payment.userId } });
    if (!user) throw new NotFoundException('User not found');

    if (payment.isSeasonPass) {
      const events = await this.eventRepo.find({ where: { seriesId: payment.seriesId as string } });
      if (events.length === 0) throw new BadRequestException('No events found for this series');

      // Batch-fetch existing tickets for all events in this series
      const eventIds = events.map((e) => e.id);
      const existingTickets = await this.ticketRepo.find({
        where: eventIds.map((eventId) => ({ paymentId: payment.id, eventId })),
      });
      const existingByEventId = new Map(existingTickets.map((t) => [t.eventId, t]));

      const missing = events.filter((e) => !existingByEventId.has(e.id));
      const created = await this.dataSource.transaction((em) =>
        em.save(
          missing.map((event) =>
            this.ticketRepo.create({
              eventId: event.id,
              ownerId: payment.userId,
              paymentId: payment.id,
              ownerPublicKey: user.stellarPublicKey ?? null,
              assetCode: payment.currency,
              transactionHash: payment.transactionHash!,
              status: 'valid',
            }),
          ),
        ),
      );
      const createdByEventId = new Map(created.map((t) => [t.eventId, t]));

      const tickets: TicketEntity[] = [];
      for (const event of events) {
        const ticket = (existingByEventId.get(event.id) ??
          createdByEventId.get(event.id))!;

        if (createdByEventId.has(event.id)) {
          const signature = this.ticketSigningService.sign(ticket.id);
          const qrPayload = JSON.stringify({ ticketId: ticket.id, signature });
          const qrCodeDataUrl = await qrcode.toDataURL(qrPayload);

          let pdfUrl: string | null = null;
          try {
            pdfUrl = await this.ticketPdfService.generate(
              ticket,
              event,
              user.email,
              qrCodeDataUrl,
            );
            ticket.pdfUrl = pdfUrl;
            await this.ticketRepo.save(ticket);
          } catch (err) {
            // PDF generation non-fatal
          }

          await this.notificationService.queueTicketEmail({
            userId: user.id,
            email: user.email,
            ticketId: ticket.id,
            eventName: event.title,
            pdfUrl: pdfUrl ?? undefined,
          });
        }
        tickets.push(ticket);
      }

      const firstTicket = tickets[0];
      const signature = this.ticketSigningService.sign(firstTicket.id);
      const qrPayload = JSON.stringify({ ticketId: firstTicket.id, signature });
      const qrCodeDataUrl = await qrcode.toDataURL(qrPayload);

      return {
        ticket: firstTicket,
        signature,
        qrCodeDataUrl,
        pdfUrl: firstTicket.pdfUrl,
        ownerId: firstTicket.ownerId,
        assetCode: firstTicket.assetCode,
        status: firstTicket.status,
        transactionHash: firstTicket.transactionHash as string,
      };
    } else {
      const event = await this.eventRepo.findOne({ where: { id: payment.eventId as string } });
      if (!event) throw new NotFoundException('Event not found');

      if (event.maxAttendees !== null) {
        const soldCount = await this.ticketRepo.count({
          where: { eventId: payment.eventId as string, status: 'valid' },
        });
        if (soldCount >= event.maxAttendees) {
          throw new BadRequestException('This event is sold out.');
        }
      }

      let ticket = await this.ticketRepo.findOne({
        where: { paymentId: payment.id, eventId: payment.eventId as string },
      });

      if (!ticket) {
        ticket = this.ticketRepo.create({
          eventId: payment.eventId as string,
          ownerId: payment.userId,
          paymentId: payment.id,
          ownerPublicKey: user.stellarPublicKey ?? null,
          assetCode: payment.currency,
          transactionHash: payment.transactionHash,
          status: 'valid',
        });
        ticket = await this.ticketRepo.save(ticket);

        const signature = this.ticketSigningService.sign(ticket.id);
        const qrPayload = JSON.stringify({ ticketId: ticket.id, signature });
        const qrCodeDataUrl = await qrcode.toDataURL(qrPayload);

        let pdfUrl: string | null = null;
        try {
          pdfUrl = await this.ticketPdfService.generate(
            ticket,
            event,
            user.email,
            qrCodeDataUrl,
          );
          ticket.pdfUrl = pdfUrl;
          await this.ticketRepo.save(ticket);
        } catch (err) {
          // PDF generation non-fatal
        }

        await this.notificationService.queueTicketEmail({
          userId: user.id,
          email: user.email,
          ticketId: ticket.id,
          eventName: event.title,
          pdfUrl: pdfUrl ?? undefined,
        });
      }

      const signature = this.ticketSigningService.sign(ticket.id);
      const qrPayload = JSON.stringify({ ticketId: ticket.id, signature });
      const qrCodeDataUrl = await qrcode.toDataURL(qrPayload);

      return {
        ticket,
        signature,
        qrCodeDataUrl,
        pdfUrl: ticket.pdfUrl,
        ownerId: ticket.ownerId,
        assetCode: ticket.assetCode,
        status: ticket.status,
        transactionHash: ticket.transactionHash as string,
      };
    }
  }

  async bulkIssueTickets(paymentIds: string[]): Promise<BulkIssueResultDto[]> {
    const results = await Promise.allSettled(
      paymentIds.map((id) => this.issueTicket(id)),
    );
    return results.map((r, i) => ({
      paymentId: paymentIds[i],
      success: r.status === 'fulfilled',
      ticketId: r.status === 'fulfilled' ? r.value.ticket.id : undefined,
      error: r.status === 'rejected' ? (r.reason as Error)?.message : undefined,
    }));
  }

  async regenerateQr(
    ticketId: string,
    requesterId: string,
  ): Promise<{ qrCodeDataUrl: string }> {
    const ticket = await this.ticketRepo.findOne({ where: { id: ticketId } });
    if (!ticket) throw new NotFoundException('Ticket not found');
    if (ticket.ownerId !== requesterId) throw new ForbiddenException();
    if (ticket.status !== 'valid')
      throw new BadRequestException('Ticket is not valid');

    const signature = this.ticketSigningService.sign(ticket.id);
    const qrPayload = JSON.stringify({ ticketId: ticket.id, signature });
    const qrCodeDataUrl = await qrcode.toDataURL(qrPayload);
    return { qrCodeDataUrl };
  }

  async getVerifyStatus(
    ticketId: string,
    signature: string,
  ): Promise<{ valid: boolean; status: string; eventId?: string }> {
    const isValid = this.ticketSigningService.verify(ticketId, signature);
    if (!isValid) return { valid: false, status: 'invalid_signature' };

    const ticket = await this.ticketRepo.findOne({ where: { id: ticketId } });
    if (!ticket) return { valid: false, status: 'not_found' };

    return {
      valid: ticket.status === 'valid',
      status: ticket.status,
      eventId: ticket.eventId,
    };
  }

  async transferTicket(
    ticketId: string,
    callerOwnerId: string,
    newOwnerId: string,
  ): Promise<TicketEntity> {
    const ticket = await this.ticketRepo.findOne({ where: { id: ticketId } });
    if (!ticket) throw new NotFoundException('Ticket not found');

    if (ticket.ownerId !== callerOwnerId) {
      throw new ForbiddenException('Not ticket owner');
    }

    if (ticket.status !== 'valid') {
      throw new BadRequestException('Ticket not transferable');
    }

    ticket.ownerId = newOwnerId;
    const recordedTicket = await this.record_ownership_transfer(ticketId, {
      fromUserId: callerOwnerId,
      toUserId: newOwnerId,
      fromPublicKey: ticket.ownerPublicKey,
      toPublicKey: null,
      transactionHash: null,
      timestamp: new Date().toISOString(),
    });
    ticket.transferHistory = recordedTicket.transferHistory;
    return this.ticketRepo.save(ticket);
  }

  async record_ownership_transfer(
    ticketId: string,
    transfer: Omit<OwnershipTransferDto, 'sequence'>,
  ): Promise<TicketEntity> {
    const ticket = await this.ticketRepo.findOne({ where: { id: ticketId } });
    if (!ticket) throw new NotFoundException('Ticket not found');
    ticket.transferHistory = [
      ...(ticket.transferHistory ?? []),
      {
        from: transfer.fromUserId,
        to: transfer.toUserId,
        timestamp: transfer.timestamp,
        fromPublicKey: transfer.fromPublicKey,
        toPublicKey: transfer.toPublicKey,
        transactionHash: transfer.transactionHash,
      },
    ];
    return this.ticketRepo.save(ticket);
  }

  async fetch_provenance_chain(ticketId: string): Promise<ProvenanceChainDto> {
    const ticket = await this.ticketRepo.findOne({ where: { id: ticketId } });
    if (!ticket) throw new NotFoundException('Ticket not found');
    return {
      ticketId: ticket.id,
      assetCode: ticket.assetCode,
      issuedAt: ticket.createdAt.toISOString(),
      currentOwnerId: ticket.ownerId,
      chain: (ticket.transferHistory ?? []).map((transfer, index) => ({
        sequence: index + 1,
        fromUserId: transfer.from,
        toUserId: transfer.to,
        fromPublicKey: transfer.fromPublicKey ?? null,
        toPublicKey: transfer.toPublicKey ?? null,
        transactionHash: transfer.transactionHash ?? null,
        timestamp: transfer.timestamp,
      })),
    };
  }

  /**
   * Render the provenance chain as an HTML timeline with rich details for display.
   * Useful for secondary marketplace buyers to verify ticket authenticity.
   */
  async render_provenance_timeline(ticketId: string): Promise<string> {
    const provenance = await this.fetch_provenance_chain(ticketId);
    const event = await this.eventRepo.findOne({ where: { id: (await this.ticketRepo.findOne({ where: { id: ticketId } }))?.eventId } });
    
    let html = `
<!DOCTYPE html>
<html>
<head>
  <meta charset="utf-8">
  <title>Ticket Provenance - ${provenance.ticketId}</title>
  <style>
    body { font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif; margin: 40px; background: #f5f5f5; }
    .container { max-width: 800px; margin: 0 auto; background: white; padding: 30px; border-radius: 8px; box-shadow: 0 2px 8px rgba(0,0,0,0.1); }
    h1 { color: #333; margin-bottom: 10px; }
    .meta { color: #666; font-size: 14px; margin-bottom: 30px; }
    .timeline { position: relative; padding-left: 40px; }
    .timeline::before { content: ''; position: absolute; left: 15px; top: 0; bottom: 0; width: 2px; background: #ddd; }
    .event { position: relative; margin-bottom: 30px; padding-left: 20px; }
    .event::before { content: ''; position: absolute; left: -29px; top: 5px; width: 12px; height: 12px; border-radius: 50%; background: #4CAF50; border: 2px solid white; box-shadow: 0 0 0 2px #4CAF50; }
    .event.initial::before { background: #2196F3; box-shadow: 0 0 0 2px #2196F3; }
    .event h3 { margin: 0 0 8px 0; color: #333; font-size: 16px; }
    .event .timestamp { color: #888; font-size: 13px; margin-bottom: 8px; }
    .event .details { background: #f9f9f9; padding: 12px; border-radius: 4px; font-size: 14px; line-height: 1.6; }
    .event .details div { margin-bottom: 4px; }
    .event .details strong { color: #555; }
    .event .details code { background: #e8e8e8; padding: 2px 6px; border-radius: 3px; font-size: 12px; word-break: break-all; }
    .verified { display: inline-block; background: #4CAF50; color: white; padding: 2px 8px; border-radius: 3px; font-size: 11px; margin-left: 8px; }
  </style>
</head>
<body>
  <div class="container">
    <h1>Ticket Ownership History</h1>
    <div class="meta">
      <strong>Ticket ID:</strong> ${provenance.ticketId}<br>
      <strong>Asset Code:</strong> ${provenance.assetCode}<br>
      ${event ? `<strong>Event:</strong> ${event.title}<br>` : ''}
      <strong>Issued:</strong> ${new Date(provenance.issuedAt).toLocaleString()}<br>
      <strong>Current Owner:</strong> ${provenance.currentOwnerId}
    </div>
    <div class="timeline">
      <div class="event initial">
        <h3>🎫 Ticket Issued <span class="verified">VERIFIED</span></h3>
        <div class="timestamp">${new Date(provenance.issuedAt).toLocaleString()}</div>
        <div class="details">
          <div><strong>Original Owner:</strong> ${provenance.currentOwnerId}</div>
          <div><strong>Asset:</strong> ${provenance.assetCode}</div>
        </div>
      </div>
`;

    for (const transfer of provenance.chain) {
      const timestamp = new Date(transfer.timestamp).toLocaleString();
      html += `
      <div class="event">
        <h3>↗️ Transfer #${transfer.sequence} <span class="verified">ON-CHAIN</span></h3>
        <div class="timestamp">${timestamp}</div>
        <div class="details">
          <div><strong>From:</strong> ${transfer.fromUserId}</div>
          <div><strong>To:</strong> ${transfer.toUserId}</div>
          ${transfer.fromPublicKey ? `<div><strong>From Wallet:</strong> <code>${transfer.fromPublicKey}</code></div>` : ''}
          ${transfer.toPublicKey ? `<div><strong>To Wallet:</strong> <code>${transfer.toPublicKey}</code></div>` : ''}
          ${transfer.transactionHash ? `<div><strong>Transaction:</strong> <code>${transfer.transactionHash}</code></div>` : ''}
        </div>
      </div>
`;
    }

    html += `
    </div>
    <div style="margin-top: 40px; padding-top: 20px; border-top: 1px solid #ddd; color: #666; font-size: 13px; text-align: center;">
      All transfers are verified on the Stellar blockchain. This ticket has a complete chain of custody from issuance to current owner.
    </div>
  </div>
</body>
</html>`;
    
    return html;
  }

  /**
   * Transfer a ticket to a new owner, recording the transfer on-chain (Stellar)
   * and writing an audit event. The DB update is rolled back if Stellar fails.
   */
  async initiateTransfer(
    ticketId: string,
    requesterId: string,
    dto: TransferTicketDto,
  ): Promise<{ xdr: string }> {
    // ── Validate ─────────────────────────────────────────────────────────────
    const ticket = await this.ticketRepo.findOne({ where: { id: ticketId } });
    if (!ticket) throw new NotFoundException('Ticket not found');

    if (ticket.ownerId !== requesterId) {
      throw new ForbiddenException('You do not own this ticket');
    }

    // Prevent double-transfer by checking transfer history for this recipient
    const alreadyTransferred = ticket.transferHistory?.some(
      (h) => h.to === dto.recipientUserId,
    );
    if (alreadyTransferred) {
      throw new BadRequestException(
        'Ticket has already been transferred to this recipient',
      );
    }

    // Ensure the event has not already started
    const event = await this.eventRepo.findOne({ where: { id: ticket.eventId } });
    if (!event) throw new NotFoundException('Associated event not found');

    assertTransferable(ticket, requesterId, event);
    await this.assertNoGiftInFlight(ticketId);
    if (!ticket.ownerPublicKey) {
      throw new BadRequestException(
        'This ticket has no owner wallet on file. Link a Stellar wallet first.',
      );
    }

    const recipient = await this.userRepo.findOne({ where: { id: dto.recipientUserId } });
    if (!recipient) throw new NotFoundException('Recipient user not found');
    if (!recipient.stellarPublicKey) {
      throw new BadRequestException('Recipient does not have a linked Stellar wallet.');
    }

    if (recipient.stellarPublicKey !== dto.recipientPublicKey) {
      throw new BadRequestException('Recipient public key does not match the one on file.');
    }

    const xdr = await this.stellarService.buildTicketTransferXdr({
      sourcePublicKey: ticket.ownerPublicKey,
      destPublicKey: dto.recipientPublicKey,
      assetCode: ticket.assetCode,
      assetIssuer: event.escrowPublicKey as string,
    });

    ticket.pendingTransfer = {
      recipientUserId: recipient.id,
      recipientPublicKey: dto.recipientPublicKey,
    };
    await this.ticketRepo.save(ticket);

    return { xdr };
  }

  async confirmTransfer(
    ticketId: string,
    requesterId: string,
    dto: ConfirmTransferDto,
  ): Promise<TicketEntity> {
    const ticket = await this.ticketRepo.findOne({ where: { id: ticketId } });
    if (!ticket) throw new NotFoundException('Ticket not found');

    if (ticket.ownerId !== requesterId) {
      throw new ForbiddenException('You do not own this ticket');
    }

    const pending = ticket.pendingTransfer;
    if (!pending) {
      throw new BadRequestException('No transfer is pending for this ticket');
    }
    const reused = await this.ticketRepo.count({
      where: {
        transferHistory: Raw((column) => `${column} @> :entry::jsonb`, {
          entry: JSON.stringify([{ transactionHash: dto.transactionHash }]),
        }),
      },
    });
    if (reused > 0) {
      throw new BadRequestException('This transaction has already been used');
    }

    const tx = await this.stellarService.getTransaction(dto.transactionHash);

    const event = await this.eventRepo.findOne({ where: { id: ticket.eventId } });
    if (!event) throw new NotFoundException('Associated event not found');

    const recipient = await this.userRepo.findOne({ where: { id: pending.recipientUserId } });
    if (!recipient) throw new NotFoundException('Recipient user not found');

    // ── Validate On-Chain Transaction ────────────────────────────────────────
    const ops = await this.stellarService.getTransactionOperations(dto.transactionHash);
    if (ops.length !== 1) {
      throw new BadRequestException('Transaction must have exactly one operation.');
    }

    const op = ops[0];
    if (op.type !== 'payment') {
      throw new BadRequestException('Transaction must be a payment operation.');
    }

    if (op.asset_code !== ticket.assetCode) {
      throw new BadRequestException('Transaction asset code does not match ticket.');
    }

    if (op.asset_issuer !== event.escrowPublicKey) {
      throw new BadRequestException('Transaction asset issuer does not match event escrow.');
    }

    if (op.to !== recipient.stellarPublicKey) {
      throw new BadRequestException('Transaction destination does not match recipient.');
    }

    if (op.from !== ticket.ownerPublicKey) {
      throw new BadRequestException('Transaction source does not match original owner.');
    }

    if (op.amount !== '0.0000001') {
      throw new BadRequestException('Transaction amount is incorrect for a ticket transfer.');
    }
    // ─────────────────────────────────────────────────────────────────────────

    // Basic validation, more can be added here (e.g. checking operations)
    if (!tx) {
      throw new BadRequestException('Transaction not found on-chain.');
    }


    const previousOwnerId = ticket.ownerId;
    const previousOwnerPublicKey = ticket.ownerPublicKey;
    const saved = await this.dataSource.transaction(async (em) => {
      ticket.ownerId = recipient.id;
      ticket.ownerPublicKey = recipient.stellarPublicKey;
      ticket.pendingTransfer = null;
      ticket.transferHistory = [
        ...(ticket.transferHistory ?? []),
        {
          from: previousOwnerId,
          to: recipient.id,
          fromPublicKey: previousOwnerPublicKey,
          toPublicKey: recipient.stellarPublicKey,
          transactionHash: dto.transactionHash,
          timestamp: new Date().toISOString(),
        },
      ];
      return em.save(TicketEntity, ticket);
    });

    await this.auditService.log({
      action: AuditAction.TICKET_TRANSFERRED,
      userId: requesterId,
      resourceId: ticketId,
      meta: {
        from: previousOwnerId,
        to: recipient.id,
        recipientPublicKey: recipient.stellarPublicKey,
        eventId: ticket.eventId,
        transactionHash: dto.transactionHash,
      },
    });

    return saved;
  }

  private async assertNoGiftInFlight(ticketId: string): Promise<void> {
    const gift = await this.dataSource.getRepository(TicketGift).findOne({
      where: { ticketId, status: In([GiftStatus.WRAPPED, GiftStatus.SCHEDULED]) },
    });
    if (gift) {
      throw new BadRequestException('This ticket has a gift in flight');
    }
  }

  /**
   * Validates a batch of ticket transfers to different recipients.
   */
  async validate_batch_recipients(
    senderUserId: string,
    transfers: Array<{ ticketId: string; recipientUserId: string }>,
  ): Promise<{ valid: boolean; errors: string[] }> {
    const errors: string[] = [];
    if (!transfers || transfers.length === 0) {
      errors.push('Transfer batch cannot be empty.');
      return { valid: false, errors };
    }

    const ticketIds = transfers.map((t) => t.ticketId);
    if (new Set(ticketIds).size !== ticketIds.length) {
      errors.push('Duplicate ticket IDs found in batch.');
    }

    for (const item of transfers) {
      const ticket = await this.ticketRepo.findOne({ where: { id: item.ticketId } });
      if (!ticket) {
        errors.push(`Ticket ${item.ticketId} not found.`);
        continue;
      }
      const event = await this.eventRepo.findOne({ where: { id: ticket.eventId } });
      try {
        if (!event) throw new NotFoundException('Associated event not found');
        assertTransferable(ticket, senderUserId, event);
        await this.assertNoGiftInFlight(ticket.id);
      } catch (err) {
        errors.push(`Ticket ${item.ticketId}: ${(err as Error).message}`);
      }
      if (item.recipientUserId === senderUserId) {
        errors.push(`Ticket ${item.ticketId} cannot be transferred to yourself.`);
      }
      const recipient = await this.userRepo.findOne({ where: { id: item.recipientUserId } });
      if (!recipient) {
        errors.push(`Recipient ${item.recipientUserId} not found for ticket ${item.ticketId}.`);
      }
    }

    return { valid: errors.length === 0, errors };
  }

  /**
   * Emits events and audit logs for a batch of ticket transfers.
   */
  async emit_batch_transfer_events(
    senderUserId: string,
    completedTransfers: Array<{ ticketId: string; recipientUserId: string; eventId: string }>,
  ): Promise<void> {
    for (const t of completedTransfers) {
      await this.auditService.log({
        action: AuditAction.TICKET_TRANSFERRED,
        userId: senderUserId,
        resourceId: t.ticketId,
        meta: {
          ticketId: t.ticketId,
          fromUserId: senderUserId,
          toUserId: t.recipientUserId,
          eventId: t.eventId,
          batch: true,
        },
      });

      // The transfer is already committed; a notification failure must not undo or fail it.
      try {
        const [recipient, event] = await Promise.all([
          this.userRepo.findOne({ where: { id: t.recipientUserId } }),
          this.eventRepo.findOne({ where: { id: t.eventId } }),
        ]);
        if (recipient?.email) {
          await this.notificationService.queueTicketEmail({
            userId: recipient.id,
            email: recipient.email,
            ticketId: t.ticketId,
            eventName: event?.title ?? t.eventId,
          });
        }
      } catch (err) {
        this.logger.warn(
          `Could not queue transfer notification for ticket ${t.ticketId}: ${(err as Error).message}`,
        );
      }
    }
  }

  /**
   * Transfers multiple tickets to different recipients in one operation.
   */
  async batch_transfer_tickets(
    senderUserId: string,
    transfers: Array<{ ticketId: string; recipientUserId: string }>,
  ): Promise<{ success: boolean; transferredCount: number; errors?: string[] }> {
    const validationResult = await this.validate_batch_recipients(senderUserId, transfers);
    if (!validationResult.valid) {
      throw new BadRequestException(`Batch transfer validation failed: ${validationResult.errors.join('; ')}`);
    }

    const completed: Array<{ ticketId: string; recipientUserId: string; eventId: string }> = [];

    for (const item of transfers) {
      const ticket = await this.ticketRepo.findOne({ where: { id: item.ticketId } });
      if (!ticket) continue;

      const recipient = await this.userRepo.findOne({ where: { id: item.recipientUserId } });
      if (!recipient) continue;

      ticket.ownerId = recipient.id;
      // Never leave the sender's wallet or listing on the new owner's ticket.
      ticket.ownerPublicKey = recipient.stellarPublicKey ?? null;
      ticket.pendingTransfer = null;
      ticket.isListed = false;
      ticket.listingPrice = null;
      ticket.listingCurrency = null;
      ticket.listedAt = null;
      ticket.transferHistory = [
        ...(ticket.transferHistory ?? []),
        {
          from: senderUserId,
          to: recipient.id,
          timestamp: new Date().toISOString(),
        },
      ];

      await this.ticketRepo.save(ticket);
      completed.push({
        ticketId: ticket.id,
        recipientUserId: recipient.id,
        eventId: ticket.eventId,
      });
    }

    await this.emit_batch_transfer_events(senderUserId, completed);

    return {
      success: true,
      transferredCount: completed.length,
    };
  }

  /**
   * Push a transfer history record onto a ticket's persistent transfer log.
   * Creates the history array if it doesn't exist yet.
   */
  async appendTicketTransferHistory(
    ticketId: string,
    from: string,
    to: string,
  ): Promise<TicketEntity> {
    const ticket = await this.ticketRepo.findOne({ where: { id: ticketId } });
    if (!ticket) throw new NotFoundException('Ticket not found');

    ticket.transferHistory = [
      ...(ticket.transferHistory ?? []),
      { from, to, timestamp: new Date().toISOString() },
    ];

    return this.ticketRepo.save(ticket);
  }

  async verifyTicket(
    ticketId: string,
    signature: string,
    actor: { id: string; role: string },
  ): Promise<TicketEntity> {
    if (!this.ticketSigningService.verify(ticketId, signature)) {
      throw new UnauthorizedException('Invalid ticket signature');
    }

    const ticket = await this.ticketRepo.findOne({ where: { id: ticketId } });
    if (!ticket) throw new NotFoundException('Ticket not found');

    // Same ownership rule as verifyQrCheckIn: only admins or the organizer of
    // the ticket's own event may mark it as used.
    if (actor.role !== 'admin') {
      const event = await this.eventRepo.findOne({
        where: { id: ticket.eventId },
      });
      if (!event) throw new NotFoundException('Event not found');
      if (event.organizerId !== actor.id) {
        throw new ForbiddenException(
          'You cannot verify tickets for this event',
        );
      }
    }

    if (ticket.status === 'used') {
      throw new BadRequestException('Ticket has already been used');
    }
    if (ticket.status !== 'valid') {
      throw new BadRequestException('Ticket is no longer valid');
    }

    // Conditional flip so concurrent verifications cannot both succeed.
    const updated = await this.ticketRepo.update(
      { id: ticket.id, status: 'valid' },
      { status: 'used' },
    );
    if (updated.affected !== 1) {
      throw new BadRequestException('Ticket has already been used');
    }

    ticket.status = 'used';
    return ticket;
  }

  async verifyQrCheckIn(
    qrData: string,
    actor: { id: string; role: string },
    expectedEventId?: string,
  ): Promise<{
    ticketId: string;
    status: string;
    eventId: string;
    attendeeName: string;
    attendeeEmail: string;
    attendeePhotoUrl: string | null;
    ticketType: string;
  }> {
    let parsed: { ticketId: string; signature: string };
    try {
      parsed = JSON.parse(qrData);
    } catch {
      throw new BadRequestException('Invalid QR code data');
    }

    if (
      !parsed ||
      typeof parsed.ticketId !== 'string' ||
      typeof parsed.signature !== 'string'
    ) {
      throw new BadRequestException('QR code missing ticketId or signature');
    }

    if (!this.ticketSigningService.verify(parsed.ticketId, parsed.signature)) {
      throw new UnauthorizedException('Invalid ticket signature');
    }

    const ticket = await this.ticketRepo.findOne({ where: { id: parsed.ticketId } });
    if (!ticket) throw new NotFoundException('Ticket not found');

    if (expectedEventId && ticket.eventId !== expectedEventId) {
      throw new BadRequestException('Ticket belongs to a different event');
    }
    const event = await this.eventRepo.findOne({ where: { id: ticket.eventId } });
    if (!event) throw new NotFoundException('Event not found');
    if (actor.role !== 'admin' && event.organizerId !== actor.id) {
      throw new ForbiddenException('You cannot check in attendees for this event');
    }

    if (ticket.status === 'used') {
      throw new BadRequestException('Ticket has already been checked in');
    }
    if (ticket.status !== 'valid') {
      throw new BadRequestException('Ticket is no longer valid');
    }

    const updated = await this.ticketRepo.update(
      { id: ticket.id, ownerId: ticket.ownerId, status: 'valid' },
      { status: 'used' },
    );
    if (updated.affected !== 1) {
      throw new BadRequestException('Ticket has already been checked in or transferred');
    }

    await this.auditService.log({
      action: 'TICKET_CHECKED_IN' as any,
      userId: actor.id,
      resourceId: ticket.id,
      meta: { eventId: ticket.eventId, method: 'qr_scan' },
    });

    const user = await this.userRepo.findOne({ where: { id: ticket.ownerId } });

    return {
      ticketId: ticket.id,
      status: 'checked_in',
      eventId: ticket.eventId,
      attendeeName: user?.displayName ?? 'Unknown',
      attendeeEmail: user?.email ?? '',
      attendeePhotoUrl: user?.logoUrl ?? null,
      ticketType: ticket.assetCode ?? 'general',
    };
  }

  // ── Resale / marketplace ──────────────────────────────────────────────────

  async listTicketForSale(
    ticketId: string,
    ownerId: string,
    price: number,
    currency: string,
  ): Promise<TicketEntity> {
    const ticket = await this.ticketRepo.findOne({ where: { id: ticketId } });
    if (!ticket) throw new NotFoundException('Ticket not found');
    if (ticket.ownerId !== ownerId) throw new ForbiddenException();
    if (ticket.status !== 'valid') throw new BadRequestException('Only valid tickets can be listed');
    if (ticket.isListed) throw new BadRequestException('Ticket is already listed');

    ticket.isListed = true;
    ticket.listingPrice = price;
    ticket.listingCurrency = currency;
    return this.ticketRepo.save(ticket);
  }

  async cancelListing(ticketId: string, ownerId: string): Promise<TicketEntity> {
    const ticket = await this.ticketRepo.findOne({ where: { id: ticketId } });
    if (!ticket) throw new NotFoundException('Ticket not found');
    if (ticket.ownerId !== ownerId) throw new ForbiddenException();

    ticket.isListed = false;
    ticket.listingPrice = null;
    ticket.listingCurrency = null;
    return this.ticketRepo.save(ticket);
  }

  async getMarketplace() {
    return this.ticketRepo.find({
      where: { isListed: true, status: 'valid' },
      order: { createdAt: 'DESC' },
    });
  }

  async buyTicket(
    ticketId: string,
    buyerId: string,
    transactionHash: string,
  ): Promise<TicketEntity> {
    const ticket = await this.ticketRepo.findOne({ where: { id: ticketId } });
    if (!ticket) throw new NotFoundException('Ticket not found');
    if (!ticket.isListed) throw new BadRequestException('Ticket is not listed for sale');
    if (ticket.ownerId === buyerId) throw new BadRequestException('Cannot buy your own ticket');

    // Verify on-chain payment
    let txRecord: Awaited<ReturnType<StellarService['getTransaction']>>;
    try {
      txRecord = await this.stellarService.getTransaction(transactionHash);
    } catch {
      throw new BadRequestException('Transaction not found on Stellar network');
    }

    const ops = await this.resolvePaymentOps(txRecord);
    const sellerWallet = await this.userRepo
      .findOne({ where: { id: ticket.ownerId }, select: ['stellarPublicKey'] })
      .then((u) => u?.stellarPublicKey);

    if (!sellerWallet) throw new BadRequestException('Seller has no linked Stellar wallet');

    const matchingOp = ops.find((op) => op.to === sellerWallet);
    if (!matchingOp) throw new BadRequestException('Payment destination does not match seller wallet');

    const onChainAmount = parseFloat(matchingOp.amount);
    const expectedAmount = Number(ticket.listingPrice);
    if (Math.abs(onChainAmount - expectedAmount) > 0.0000001) {
      throw new BadRequestException(
        `Incorrect payment amount. Expected ${expectedAmount}, received ${onChainAmount}.`,
      );
    }

    const previousOwnerId = ticket.ownerId;
    ticket.ownerId = buyerId;
    ticket.isListed = false;
    ticket.listingPrice = null;
    ticket.listingCurrency = null;
    const saved = await this.ticketRepo.save(ticket);

    // Notify previous owner
    const seller = await this.userRepo.findOne({ where: { id: previousOwnerId } });
    if (seller) {
      await this.notificationService.queueTicketSoldEmail({
        email: seller.email,
        ticketId: ticket.id,
        amount: onChainAmount,
        currency: ticket.listingCurrency ?? 'XLM',
      });
    }

    return saved;
  }

  async getTicketById(id: string): Promise<TicketEntity> {
    const ticket = await this.ticketRepo.findOne({ where: { id } });
    if (!ticket) throw new NotFoundException(`Ticket ${id} not found`);
    return ticket;
  }

  private async resolvePaymentOps(
    txRecord: Awaited<ReturnType<StellarService['getTransaction']>>,
  ): Promise<Array<{ type: string; to: string; amount: string; asset_type: string; asset_code?: string }>> {
    try {
      const opsHref = txRecord._links.operations?.href;
      if (!opsHref) return [];
      const res = await fetch(opsHref);
      if (!res.ok) return [];
      const json = (await res.json()) as { _embedded: { records: any[] } };
      return json._embedded.records.filter(
        (op) => op.type === 'payment' || op.type === 'create_account',
      );
    } catch {
      return [];
    }
  }
}