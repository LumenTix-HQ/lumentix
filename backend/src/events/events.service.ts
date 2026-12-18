import { assertPublicHttpsUrl } from '../common/security/safe-url';
import { enqueueCancelEvent } from './jobs/enqueue-cancel-event';
import { InjectQueue } from '@nestjs/bull';
import { Queue } from 'bull';
import {
  BadRequestException,
  ConflictException,
  ForbiddenException,
  Injectable,
  Logger,
  NotFoundException,
  Inject,
  Optional,
  forwardRef,
} from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { In, Repository } from 'typeorm';
import { Event, EventStatus, EventCategory, EventAgeRestriction } from './entities/event.entity';
import { EventSeries } from './entities/event-series.entity';
import { CreateEventDto } from './dto/create-event.dto';
import { UpdateEventDto } from './dto/update-event.dto';
import { ListEventsDto } from './dto/list-events.dto';
import { DuplicateEventDto } from './dto/duplicate-event.dto';
import { CreateEventSeriesDto } from './dto/create-event-series.dto';
import { UpdateEventSeriesDto } from './dto/update-event-series.dto';
import { BulkUpdateSeriesDto } from './dto/bulk-update-series.dto';
import { EventStatsResponseDto } from './dto/event-stats-response.dto';
import { EventStateService } from './state/event-state.service';
import { EventCacheService } from './cache/event-cache.service';
import { NotificationService } from '../notifications/notification.service';
import { AuditService } from '../audit/audit.service';
import { AuditAction } from '../audit/entities/audit-log.entity';
import { User } from '../users/entities/user.entity';
import { TicketEntity } from '../tickets/entities/ticket.entity';
import { Payment, PaymentStatus } from '../payments/entities/payment.entity';
import {
  SponsorContribution,
  ContributionStatus,
} from '../sponsors/entities/sponsor-contribution.entity';
import { EscrowService } from '../payments/services/escrow.service';
import { RefundService } from '../payments/refunds/refund.service';
import { CurrenciesService } from '../currencies/currencies.service';
import { EventImage } from './entities/event-image.entity';
import { EventHistory } from './entities/event-history.entity';
import { HistoricalAnalysisDto } from './dto/historical-analysis.dto';
import { AddEventImageDto } from './dto/add-event-image.dto';
import { UpdateImageOrderDto } from './dto/update-image-order.dto';
import { buildListEventsOptions } from './build-list-events-options';
import { CalendarService, CalendarAttendeeContact } from '../calendar/calendar.service';
import { SchedulingService, AlternativeSlot } from '../scheduling/scheduling.service';
import { SmartRefundService } from './smart-refund.service';

export interface PaginatedResult<T> {
  data: T[];
  total: number;
  page: number;
  limit: number;
}

export type EventWithCapacity = Event & {
  soldTickets: number;
  remainingCapacity: number | null;
  availableSpots: number | null;
};

@Injectable()
export class EventsService {
  private readonly logger = new Logger(EventsService.name);

  constructor(
    @InjectRepository(Event)
    private readonly eventRepository: Repository<Event>,
    @InjectRepository(User)
    private readonly userRepository: Repository<User>,
    @InjectRepository(TicketEntity)
    private readonly ticketRepository: Repository<TicketEntity>,
    @InjectRepository(Payment)
    private readonly paymentRepository: Repository<Payment>,
    @InjectRepository(SponsorContribution)
    private readonly contributionRepository: Repository<SponsorContribution>,
    @InjectRepository(EventImage)
    private readonly eventImageRepo: Repository<EventImage>,
    private readonly eventStateService: EventStateService,
    private readonly eventCacheService: EventCacheService,
    private readonly notificationService: NotificationService,
    private readonly auditService: AuditService,
    private readonly escrowService: EscrowService,
    @Inject(forwardRef(() => RefundService))
    private readonly refundService: RefundService,
    private readonly currenciesService: CurrenciesService,
    @InjectRepository(EventSeries)
    private readonly eventSeriesRepository: Repository<EventSeries>,
    @InjectRepository(EventHistory)
    private readonly eventHistoryRepository: Repository<EventHistory>,
    @InjectQueue('events') private readonly eventsQueue: Queue,
    private readonly calendarService: CalendarService,
    @Optional() private readonly schedulingService: SchedulingService,
    private readonly smartRefundService: SmartRefundService,
  ) {}

  /**
   * Runs a venue conflict check via SchedulingService and throws a
   * ConflictException (HTTP 409) if any overlap is found.
   *
   * The exception message is structured JSON so callers can parse the
   * conflict list and display meaningful suggestions to the user.
   *
   * No-ops gracefully when SchedulingService is not available (e.g. in
   * unit tests that don't wire the scheduling module).
   */
  private async assertNoScheduleConflict(
    venue: string,
    startDate: Date,
    endDate: Date,
    excludeEventId?: string,
  ): Promise<void> {
    if (!this.schedulingService) return;

    const report = await this.schedulingService.detect_schedule_conflict(
      venue,
      startDate,
      endDate,
      excludeEventId,
    );

    if (!report.hasConflict) return;

    let suggestedSlots: AlternativeSlot[] = [];
    try {
      suggestedSlots = await this.schedulingService.suggest_alternative_slots(
        venue,
        startDate,
        endDate,
        { excludeEventId, limit: 3 },
      );
    } catch (error) {
      this.logger.error(
        `Failed to suggest alternative slots for venue "${venue}"`,
        error instanceof Error ? error.stack : String(error),
      );
    }

    const names = report.conflicts.map((c) => `"${c.title}"`).join(', ');
    throw new ConflictException({
      message: `Venue "${venue}" is already booked during the requested time slot. Conflicting events: ${names}.`,
      venue,
      requestedSlot: { startDate, endDate },
      conflicts: report.conflicts,
      suggestedSlots,
      alternatives: suggestedSlots,
    });
  }

  /**
   * Analytics #992 — distinct, non-empty attendee email/name contacts for
   * an event, sourced from its ticket holders. Used to notify attendees of
   * calendar-relevant changes (date/time/location updates, cancellation).
   */
  private async getCalendarAttendeeContacts(eventId: string): Promise<CalendarAttendeeContact[]> {
    const tickets = await this.ticketRepository.find({ where: { eventId } });
    const ownerIds = [...new Set(tickets.map((t) => t.ownerId))];
    if (ownerIds.length === 0) return [];

    const users = await this.userRepository.find({ where: { id: In(ownerIds) } });
    return users
      .filter((u) => Boolean(u.email))
      .map((u) => ({ email: u.email, name: (u as any).displayName ?? undefined }));
  }

  async createEvent(dto: CreateEventDto, organizerId: string): Promise<Event> {
    if (dto.currency) {
      const codes = await this.currenciesService.findActiveCodes();
      const supported = codes.map((c) => c.toLowerCase());
      if (!supported.includes(dto.currency.toLowerCase())) {
        throw new BadRequestException(
          `Currency "${dto.currency}" is not supported. Supported: ${codes.join(', ')}`,
        );
      }
    }

    // ── Conflict detection ──────────────────────────────────────────────────
    if (dto.location && dto.startDate && dto.endDate) {
      await this.assertNoScheduleConflict(
        dto.location,
        new Date(dto.startDate),
        new Date(dto.endDate),
        undefined, // no existing event to exclude on creation
      );
    }

    const event = this.eventRepository.create({
      ...dto,
      startDate: new Date(dto.startDate),
      endDate: new Date(dto.endDate),
      organizerId,
    });
    return this.eventRepository.save(event);
  }

  async updateEvent(id: string, dto: UpdateEventDto, callerId: string): Promise<Event> {
    const event = await this.getEventById(id);
    if (event.organizerId !== callerId) {
      throw new ForbiddenException('You are not the organiser of this event.');
    }
    if (dto.status !== undefined && dto.status !== event.status) {
      this.eventStateService.validateTransition(event.status, dto.status);
    }
    if (dto.webhookUrl !== undefined) {
      try {
        await assertPublicHttpsUrl(dto.webhookUrl);
      } catch (err) {
        throw new BadRequestException(
          `Invalid webhookUrl: ${(err as Error).message}`,
        );
      }
    }
    const previousStatus = event.status;
    const previousStartDate = event.startDate;
    const previousEndDate = event.endDate;
    const previousLocation = event.location;
    const isPublishing = dto.status === EventStatus.PUBLISHED && dto.status !== previousStatus;
    const updates: Partial<Event> = {
      ...(dto.title !== undefined && { title: dto.title }),
      ...(dto.description !== undefined && { description: dto.description }),
      ...(dto.location !== undefined && { location: dto.location }),
      ...(dto.ticketPrice !== undefined && { ticketPrice: dto.ticketPrice }),
      ...(dto.currency !== undefined && { currency: dto.currency }),
      ...(dto.category !== undefined && { category: dto.category }),
      ...(!isPublishing && dto.status !== undefined && { status: dto.status }),
      ...(dto.startDate !== undefined && { startDate: new Date(dto.startDate) }),
      ...(dto.endDate !== undefined && { endDate: new Date(dto.endDate) }),
      ...(dto.webhookUrl !== undefined && { webhookUrl: dto.webhookUrl }),
    };

    // ── Conflict detection on reschedule / relocation ──────────────────────
    // Check when the slot or venue is changing, but only for events that
    // already hold a venue (PUBLISHED/COMPLETED) or are being published now.
    const slotOrVenueChanging =
      dto.location !== undefined ||
      dto.startDate !== undefined ||
      dto.endDate !== undefined;

    const eventWillHoldVenue =
      isPublishing ||
      event.status === EventStatus.PUBLISHED ||
      event.status === EventStatus.COMPLETED;

    const venueForCheck = dto.location ?? event.location;
    const startForCheck = dto.startDate ? new Date(dto.startDate) : event.startDate;
    const endForCheck = dto.endDate ? new Date(dto.endDate) : event.endDate;

    if (slotOrVenueChanging && eventWillHoldVenue && venueForCheck) {
      await this.assertNoScheduleConflict(venueForCheck, startForCheck, endForCheck, id);
    }

    Object.assign(event, updates);
    if (isPublishing) {
      await this.eventRepository.save(event);
      const published = await this.publishEvent(id, callerId);
      this.queueLifecycleEmail(published).catch(() => undefined);
      return published;
    }
    const saved = await this.eventRepository.save(event);
    await this.eventCacheService.invalidateCacheEntry(id);

    if (dto.status !== undefined && dto.status !== previousStatus) {
      this.queueLifecycleEmail(saved).catch(() => undefined);
    }

    const scheduleOrLocationChanged =
      saved.startDate.getTime() !== previousStartDate.getTime() ||
      saved.endDate.getTime() !== previousEndDate.getTime() ||
      saved.location !== previousLocation;
    if (scheduleOrLocationChanged && saved.status === EventStatus.PUBLISHED) {
      this.notifyCalendarUpdate(saved).catch((err) =>
        this.logger.error(`Failed to sync calendar update for event ${id}`, err?.stack),
      );
    }

    return saved;
  }

  /**
   * Analytics #992 — email every ticket holder an updated calendar invite
   * (RFC 5545 METHOD:REQUEST with an incremented SEQUENCE) after the
   * event's date/time/location changes, so calendar apps that already
   * imported the original invite pick up the change automatically.
   */
  private async notifyCalendarUpdate(event: Event): Promise<void> {
    const attendees = await this.getCalendarAttendeeContacts(event.id);
    await this.calendarService.sync_calendar_update(event, attendees);
  }

  async publishEvent(id: string, callerId: string): Promise<Event> {
    const event = await this.getEventById(id);
    if (event.organizerId !== callerId) {
      throw new ForbiddenException('You are not the organiser of this event.');
    }
    this.eventStateService.validateTransition(event.status, EventStatus.PUBLISHED);
    if (event.location) {
      await this.assertNoScheduleConflict(
        event.location,
        event.startDate,
        event.endDate,
        id,
      );
    }
    // Escrow first: if it fails the event stays DRAFT. Keep the key on the
    // entity so the save below does not overwrite it with null.
    if (!event.escrowPublicKey) {
      event.escrowPublicKey = await this.escrowService.createEscrow(event.id);
    }
    event.status = EventStatus.PUBLISHED;
    await this.eventRepository.save(event);
    await this.eventCacheService.invalidateCacheEntry(id);
    await this.auditService.log({
      action: AuditAction.EVENT_PUBLISHED,
      userId: callerId,
      resourceId: id,
    });
    return this.getEventById(id);
  }

  async completeEvent(id: string, callerId: string): Promise<Event> {
    const event = await this.getEventById(id);
    if (event.organizerId !== callerId) {
      throw new ForbiddenException('You are not the organiser of this event.');
    }
    if (new Date() < event.endDate) {
      throw new BadRequestException('Event has not ended yet.');
    }
    this.eventStateService.validateTransition(event.status, EventStatus.COMPLETED);
    event.status = EventStatus.COMPLETED;
    const saved = await this.eventRepository.save(event);
    await this.eventCacheService.invalidateCacheEntry(id);

    await this.auditService.log({
      action: AuditAction.EVENT_COMPLETED,
      userId: callerId,
      resourceId: id,
    });
    this.queueLifecycleEmail(saved).catch(() => undefined);
    return saved;
  }

  /**
   * Archive a completed event: snapshot its history, then transition
   * COMPLETED → ARCHIVED through the state machine. The snapshot is written
   * before the status changes so the recorded data reflects the final state of
   * the live event.
   */
  async archiveCompletedEvent(id: string, callerId: string): Promise<Event> {
    const event = await this.getEventById(id);
    if (event.organizerId !== callerId) {
      throw new ForbiddenException('You are not the organiser of this event.');
    }
    if (event.status !== EventStatus.COMPLETED) {
      throw new BadRequestException('Only completed events can be archived.');
    }

    this.eventStateService.validateTransition(event.status, EventStatus.ARCHIVED);

    await this.preserveEventHistory(id, callerId);

    event.status = EventStatus.ARCHIVED;
    event.archivedAt = new Date();
    const saved = await this.eventRepository.save(event);
    await this.eventCacheService.invalidateCacheEntry(id);

    await this.auditService.log({
      action: AuditAction.EVENT_ARCHIVED,
      userId: callerId,
      resourceId: id,
    });

    return saved;
  }

  /**
   * Capture a durable snapshot of an event (event fields plus ticket, payment
   * and sponsorship aggregates) in `event_history` for later analysis.
   */
  async preserveEventHistory(id: string, callerId: string): Promise<EventHistory> {
    const event = await this.getEventById(id);
    if (event.organizerId !== callerId) {
      throw new ForbiddenException('You are not the organiser of this event.');
    }

    const stats = await this.computeEventStats(event);

    const snapshot: Record<string, unknown> = {
      id: event.id,
      title: event.title,
      description: event.description,
      organizerId: event.organizerId,
      category: event.category,
      status: event.status,
      location: event.location,
      startDate: event.startDate,
      endDate: event.endDate,
      maxAttendees: event.maxAttendees,
      ticketPrice: event.ticketPrice,
      currency: event.currency,
    };

    const history = this.eventHistoryRepository.create({
      eventId: id,
      snapshot,
      ticketSummary: {
        sold: stats.ticketsSold,
        used: stats.ticketsUsed,
        refunded: stats.ticketsRefunded,
        remainingCapacity: stats.remainingCapacity,
      },
      paymentSummary: {
        totalRevenue: stats.totalRevenue,
        refundCount: stats.refundCount,
      },
      sponsorshipSummary: {
        totalSponsorship: stats.totalSponsorship,
      },
      totalTicketsSold: stats.ticketsSold,
      totalTicketsUsed: stats.ticketsUsed,
      totalRevenue: stats.totalRevenue,
      totalSponsorship: stats.totalSponsorship,
    });

    const saved = await this.eventHistoryRepository.save(history);

    await this.auditService.log({
      action: AuditAction.EVENT_HISTORY_PRESERVED,
      userId: callerId,
      resourceId: id,
    });

    return saved;
  }

  /**
   * Query preserved event history for trend analysis. Filters map onto the
   * event's organizer/category (via the joined event) and the archival date.
   */
  async enableHistoricalAnalysis(
    filterDto: HistoricalAnalysisDto,
  ): Promise<PaginatedResult<EventHistory>> {
    const page = filterDto.page ?? 1;
    const limit = filterDto.limit ?? 10;

    const qb = this.eventHistoryRepository
      .createQueryBuilder('eh')
      .leftJoinAndSelect('eh.event', 'event');

    if (filterDto.organizerId) {
      qb.andWhere('event.organizerId = :organizerId', {
        organizerId: filterDto.organizerId,
      });
    }

    if (filterDto.category) {
      qb.andWhere('event.category = :category', {
        category: filterDto.category,
      });
    }

    if (filterDto.search) {
      qb.andWhere(
        '(event.title ILIKE :search OR event.description ILIKE :search)',
        { search: `%${filterDto.search}%` },
      );
    }

    if (filterDto.fromDate) {
      qb.andWhere('eh.archivedAt >= :fromDate', {
        fromDate: new Date(filterDto.fromDate),
      });
    }

    if (filterDto.toDate) {
      qb.andWhere('eh.archivedAt <= :toDate', {
        toDate: new Date(filterDto.toDate),
      });
    }

    qb.orderBy('eh.archivedAt', 'DESC')
      .skip((page - 1) * limit)
      .take(limit);

    const [data, total] = await qb.getManyAndCount();

    return { data, total, page, limit };
  }

  async cancelEvent(id: string, callerId: string): Promise<{ status: string; jobId: string | number; eventId: string }> {
    const event = await this.getEventById(id);
    if (event.organizerId !== callerId) {
      throw new ForbiddenException('You are not the organiser of this event.');
    }
    if (event.status === EventStatus.CANCELLED) {
        throw new ConflictException('Event has already been cancelled.');
    }
    this.eventStateService.validateTransition(event.status, EventStatus.CANCELLED);
    event.status = EventStatus.CANCELLED;
    const saved = await this.eventRepository.save(event);
    await this.eventCacheService.invalidateCacheEntry(id);

    await this.auditService.log({
      action: AuditAction.EVENT_CANCELLED,
      userId: callerId,
      resourceId: id,
    });

    const job = await enqueueCancelEvent(this.eventsQueue, id);

    this.queueLifecycleEmail(saved).catch(() => undefined);
    return { status: 'cancellation_in_progress', jobId: job.id, eventId: id };
  }

  async getCancellationStatus(id: string, callerId: string) {
    const event = await this.getEventById(id);
    if (event.organizerId !== callerId) {
      throw new ForbiddenException('You are not the organiser of this event.');
    }

    const job = await this.eventsQueue.getJob(id);

    if (!job) {
      return { status: 'not_found' };
    }

    const state = await job.getState();
    const isFailed = await job.isFailed();
    const isCompleted = await job.isCompleted();

    return {
        jobId: job.id,
        status: state,
        failed: isFailed,
        completed: isCompleted,
        progress: job.progress(),
        failedReason: job.failedReason,
    };
  }

  async deleteEvent(id: string, callerId: string): Promise<void> {
    const event = await this.getEventById(id);
    if (event.organizerId !== callerId) {
      throw new ForbiddenException('You are not the organiser of this event.');
    }
    if (
      event.status !== EventStatus.DRAFT ||
      event.escrowPublicKey ||
      (await this.ticketRepository.count({ where: { eventId: id } })) > 0 ||
      (await this.paymentRepository.count({ where: { eventId: id } })) > 0
    ) {
      throw new ConflictException(
        'Only an unsold draft event without an escrow account can be deleted. Cancel it instead.',
      );
    }
    await this.eventRepository.softRemove(event);
    await this.eventCacheService.invalidateCacheEntry(id);
  }

  async getEventById(id: string): Promise<EventWithCapacity> {
    let event: Event | null =
      await this.eventCacheService.fetchCachedMetadata(id);

    if (!event) {
      event = await this.eventRepository.findOne({ where: { id } });
      if (!event) {
        throw new NotFoundException(`Event with id "${id}" not found`);
      }
      await this.eventCacheService.cacheEventMetadata(id, event);
    }

    // Capacity is derived from live ticket rows and is deliberately not cached:
    // a sale or refund must be visible on the next read even when the event
    // row itself is still cached (#1606).
    const soldTickets = await this.ticketRepository.count({
      where: { eventId: id, status: 'valid' },
    });

    const remainingCapacity =
      event.maxAttendees !== null ? event.maxAttendees - soldTickets : null;

    return {
      ...event,
      soldTickets,
      remainingCapacity,
      availableSpots: remainingCapacity,
    };
  }

  async listEvents(filterDto: ListEventsDto): Promise<PaginatedResult<EventWithCapacity>> {
    const page = filterDto.page ?? 1;
    const limit = filterDto.limit ?? 20;
    const [events, total] = await this.eventRepository.findAndCount(
      buildListEventsOptions(filterDto),
    );
    const soldCounts = await Promise.all(
      events.map((event) =>
        this.ticketRepository.count({
          where: { eventId: event.id, status: 'valid' },
        }),
      ),
    );
    const data: EventWithCapacity[] = events.map((event, i) => {
      const soldTickets = soldCounts[i];
      const remainingCapacity =
        event.maxAttendees !== null ? event.maxAttendees - soldTickets : null;
      return {
        ...event,
        soldTickets,
        remainingCapacity,
        availableSpots: remainingCapacity,
      };
    });
    return { data, total, page, limit };
  }

  async getEventStats(id: string, callerId: string): Promise<EventStatsResponseDto> {
    const event = await this.eventRepository.findOne({ where: { id } });
    if (!event) throw new NotFoundException(`Event with id "${id}" not found`);
    if (event.organizerId !== callerId) throw new ForbiddenException('You are not the organiser of this event.');
    return this.computeEventStats(event);
  }

  /**
   * Aggregate ticket, payment and sponsorship figures for an already-loaded
   * event. Split out of `getEventStats` so history snapshots can reuse the
   * exact same numbers without re-fetching the event.
   */
  private async computeEventStats(event: Event): Promise<EventStatsResponseDto> {
    const { id } = event;
    const [ticketStats, paymentStats, sponsorStats] = await Promise.all([
      this.ticketRepository
        .createQueryBuilder('t').select('t.status', 'status').addSelect('COUNT(*)', 'count')
        .where('t.eventId = :id', { id }).groupBy('t.status').getRawMany(),
      this.paymentRepository
        .createQueryBuilder('p').select('COALESCE(SUM(p.amount), 0)', 'totalRevenue')
        .addSelect('COUNT(*)', 'refundCount').where('p.eventId = :id AND p.status = :s', { id, s: PaymentStatus.REFUNDED })
        .getRawOne(),
      this.contributionRepository
        .createQueryBuilder('c').innerJoin('c.tier', 'tier').select('COALESCE(SUM(c.amount), 0)', 'totalSponsorship')
        .where('tier.eventId = :id AND c.status = :s', { id, s: ContributionStatus.CONFIRMED }).getRawOne(),
    ]);
    const ticketMap: Record<string, number> = {};
    for (const row of ticketStats) ticketMap[row.status] = Number(row.count);
    const ticketsSold = ticketMap['valid'] ?? 0;
    const ticketsUsed = ticketMap['used'] ?? 0;
    const ticketsRefunded = ticketMap['refunded'] ?? 0;
    const confirmedRevenue = await this.paymentRepository
      .createQueryBuilder('p').select('COALESCE(SUM(p.amount), 0)', 'totalRevenue')
      .where('p.eventId = :id AND p.status = :s', { id, s: PaymentStatus.CONFIRMED }).getRawOne();
    return {
      ticketsSold, ticketsUsed, ticketsRefunded,
      totalRevenue: Number(confirmedRevenue?.totalRevenue ?? 0),
      totalSponsorship: Number(sponsorStats?.totalSponsorship ?? 0),
      refundCount: Number(paymentStats?.refundCount ?? 0),
      remainingCapacity: event.maxAttendees !== null ? event.maxAttendees - (ticketsSold + ticketsUsed) : null,
    };
  }

  async updateEventImage(eventId: string, imageUrl: string, organizerId: string): Promise<Event> {
    const event = await this.eventRepository.findOne({ where: { id: eventId } });
    if (!event) throw new NotFoundException('Event not found');
    if (event.organizerId !== organizerId) throw new ForbiddenException();
    event.imageUrl = imageUrl;
    const saved = await this.eventRepository.save(event);
    await this.eventCacheService.invalidateCacheEntry(eventId);
    return saved;
  }

  async trigger_emergency_protocol(
    id: string, callerId: string,
    data: { protocol?: string; message?: string; emergencyServicesContact?: string },
  ) {
    const event = await this.getEventById(id);
    if (event.organizerId !== callerId) throw new ForbiddenException();
    await this.send_emergency_notifications(id, callerId, data.message ?? 'Emergency protocol activated.');
    return {
      eventId: id, protocol: data.protocol ?? 'standard_evacuation',
      status: 'active', emergencyServicesContact: data.emergencyServicesContact ?? null,
      activatedAt: new Date().toISOString(),
    };
  }

  async track_evacuation_status(id: string, callerId: string) {
    const event = await this.getEventById(id);
    if (event.organizerId !== callerId) throw new ForbiddenException();
    const ticketStats = await this.getEventStats(id, callerId);
    return {
      eventId: id, status: 'tracking',
      checkedInOrUsedTickets: ticketStats.ticketsUsed,
      activeTicketHolders: ticketStats.ticketsSold, updatedAt: new Date().toISOString(),
    };
  }

  async send_emergency_notifications(id: string, callerId: string, message: string) {
    const event = await this.getEventById(id);
    if (event.organizerId !== callerId) throw new ForbiddenException();
    await this.notificationService.queueEmergencyEmail(event, message);
    return { eventId: id, message, queued: true };
  }

  async monitor_weather_conditions(id: string, callerId: string) {
    const event = await this.getEventById(id);
    if (event.organizerId !== callerId) throw new ForbiddenException();
    return { eventId: id, location: event.location, status: 'monitoring', riskLevel: 'unknown', checkedAt: new Date().toISOString() };
  }

  async trigger_automatic_postponement(id: string, callerId: string, reason = 'Unsafe weather conditions') {
    const event = await this.getEventById(id);
    if (event.organizerId !== callerId) throw new ForbiddenException();
    this.eventStateService.validateTransition(event.status, EventStatus.CANCELLED);
    event.status = EventStatus.CANCELLED;
    const saved = await this.eventRepository.save(event);
    await this.eventCacheService.invalidateCacheEntry(id);
    await this.notificationService.queueLifecycleEmail(saved);
    return saved;
  }

  async reschedule_event(id: string, callerId: string, data: { startDate: string; endDate: string; reason?: string }) {
    const event = await this.getEventById(id);
    if (event.organizerId !== callerId) throw new ForbiddenException();
    const startDate = new Date(data.startDate);
    const endDate = new Date(data.endDate);
    if (Number.isNaN(startDate.getTime()) || Number.isNaN(endDate.getTime()) || endDate <= startDate) {
      throw new BadRequestException('Invalid reschedule date range.');
    }
    const previous = { startDate: event.startDate, endDate: event.endDate };
    event.startDate = startDate;
    event.endDate = endDate;
    const saved = await this.eventRepository.save(event);
    await this.eventCacheService.invalidateCacheEntry(id);
    await this.notificationService.queueRescheduleEmail(
      saved,
      previous,
      data.reason,
    );
    return { ...saved, rescheduleReason: data.reason ?? null };
  }

  private async queueLifecycleEmail(event: Event): Promise<void> {
    await this.notificationService.queueLifecycleEmail(event);
  }

  async duplicateEvent(id: string, dto: DuplicateEventDto, organizerId: string): Promise<Event> {
    const event = await this.getEventById(id);
    if (event.organizerId !== organizerId) {
      throw new ForbiddenException('You are not the organizer of this event.');
    }
    const duplicated = this.eventRepository.create({
      ...event,
      id: undefined,
      title: dto.title ?? `${event.title} (Copy)`,
      startDate: new Date(dto.startDate),
      endDate: new Date(dto.endDate),
      status: EventStatus.DRAFT,
      escrowPublicKey: null,
      escrowSecretEncrypted: null,
      createdAt: undefined,
      updatedAt: undefined,
    });
    return this.eventRepository.save(duplicated);
  }

  async create_event_series(
    dto: CreateEventSeriesDto,
    organizerId: string,
  ): Promise<{ series: EventSeries; events: Event[] }> {
    const series = this.eventSeriesRepository.create({
      title: dto.title,
      description: dto.description ?? null,
      location: dto.location ?? null,
      ticketPrice: dto.ticketPrice ?? 0,
      seasonPassPrice: dto.seasonPassPrice ?? null,
      discountPercentage: dto.discountPercentage ?? null,
      currency: dto.currency ?? 'USD',
      organizerId,
      maxAttendees: dto.maxAttendees ?? null,
      category: dto.category ?? EventCategory.OTHER,
      ageRestriction: dto.ageRestriction ?? EventAgeRestriction.NONE,
      imageUrl: dto.imageUrl ?? null,
    } as any) as any as EventSeries;
    const savedSeries = await this.eventSeriesRepository.save(series);

    const occurrences = dto.occurrencesCount ?? 5;
    const start = new Date(dto.startDate);
    const end = new Date(dto.endDate);
    const durationMs = end.getTime() - start.getTime();

    const events: Event[] = [];
    for (let i = 0; i < occurrences; i++) {
      const occurrenceStart = new Date(start);
      if (dto.recurrencePattern === 'weekly') {
        occurrenceStart.setDate(start.getDate() + i * 7);
      } else if (dto.recurrencePattern === 'monthly') {
        occurrenceStart.setMonth(start.getMonth() + i);
      } else if (dto.recurrencePattern === 'annually') {
        occurrenceStart.setFullYear(start.getFullYear() + i);
      }

      const occurrenceEnd = new Date(occurrenceStart.getTime() + durationMs);

      const event = this.eventRepository.create({
        title: `${dto.title} - Occurrence ${i + 1}`,
        description: dto.description ?? null,
        location: dto.location ?? null,
        ticketPrice: dto.ticketPrice ?? 0,
        currency: dto.currency ?? 'USD',
        organizerId,
        maxAttendees: dto.maxAttendees ?? null,
        startDate: occurrenceStart,
        endDate: occurrenceEnd,
        status: EventStatus.DRAFT,
        seriesId: savedSeries.id,
        category: dto.category ?? EventCategory.OTHER,
        ageRestriction: dto.ageRestriction ?? EventAgeRestriction.NONE,
        imageUrl: dto.imageUrl ?? null,
      } as any) as any as Event;
      events.push(event);
    }

    const savedEvents = await this.eventRepository.save(events);
    return { series: savedSeries, events: savedEvents };
  }

  async manage_series_settings(
    seriesId: string,
    dto: UpdateEventSeriesDto,
    organizerId: string,
  ): Promise<{ series: EventSeries; updatedEventsCount: number }> {
    const series = await this.eventSeriesRepository.findOne({
      where: { id: seriesId },
    });
    if (!series) throw new NotFoundException('Event series not found');
    if (series.organizerId !== organizerId) {
      throw new ForbiddenException('Not the organizer of this series');
    }

    Object.assign(series, dto);
    const savedSeries = await this.eventSeriesRepository.save(series);

    const events = await this.eventRepository.find({
      where: { seriesId },
    });

    for (const event of events) {
      if (dto.title !== undefined) {
        event.title = dto.title;
      }
      if (dto.description !== undefined) {
        event.description = dto.description;
      }
      if (dto.location !== undefined) {
        event.location = dto.location;
      }
      if (dto.ticketPrice !== undefined) {
        event.ticketPrice = dto.ticketPrice;
      }
      if (dto.currency !== undefined) {
        event.currency = dto.currency;
      }
      if (dto.maxAttendees !== undefined) {
        event.maxAttendees = dto.maxAttendees;
      }
      if (dto.category !== undefined) {
        event.category = dto.category;
      }
      if (dto.ageRestriction !== undefined) {
        event.ageRestriction = dto.ageRestriction;
      }
      if (dto.imageUrl !== undefined) {
        event.imageUrl = dto.imageUrl;
      }
    }
    await this.eventRepository.save(events);
    await Promise.all(
      events.map((event) => this.eventCacheService.invalidateCacheEntry(event.id)),
    );

    return { series: savedSeries, updatedEventsCount: events.length };
  }

  async bulk_update_series(
    seriesId: string,
    dto: BulkUpdateSeriesDto,
    organizerId: string,
  ): Promise<{ updatedEvents: Event[] }> {
    const series = await this.eventSeriesRepository.findOne({
      where: { id: seriesId },
    });
    if (!series) throw new NotFoundException('Event series not found');
    if (series.organizerId !== organizerId) {
      throw new ForbiddenException('Not the organizer of this series');
    }

    const events = await this.eventRepository.find({
      where: { seriesId },
    });

    const targetEvents = dto.eventIds && dto.eventIds.length > 0
      ? events.filter((e) => dto.eventIds!.includes(e.id))
      : events;

    // Validate the whole batch up front so an illegal transition rejects the
    // request before any event is mutated (#1605).
    if (dto.status !== undefined) {
      for (const event of targetEvents) {
        if (event.status !== dto.status) {
          this.eventStateService.validateTransition(event.status, dto.status);
        }
      }
    }

    const newlyCancelled = targetEvents.filter(
      (e) =>
        dto.status === EventStatus.CANCELLED && e.status !== EventStatus.CANCELLED,
    );

    for (const event of targetEvents) {
      if (dto.status !== undefined) {
        event.status = dto.status;
      }
      if (dto.ticketPrice !== undefined) {
        event.ticketPrice = dto.ticketPrice;
      }
    }

    const saved = await this.eventRepository.save(targetEvents);
    await Promise.all(
      saved.map((event) => this.eventCacheService.invalidateCacheEntry(event.id)),
    );
    await Promise.all(
      newlyCancelled.map((e) => enqueueCancelEvent(this.eventsQueue, e.id)),
    );
    return { updatedEvents: saved };
  }

  async addEventImage(eventId: string, organizerId: string, dto: AddEventImageDto): Promise<EventImage> {
    const event = await this.eventRepository.findOne({ where: { id: eventId } });
    if (!event) throw new NotFoundException('Event not found');
    if (event.organizerId !== organizerId) throw new ForbiddenException();
    const count = await this.eventImageRepo.count({ where: { eventId } });
    if (count >= 10) throw new BadRequestException('Maximum 10 images per event');
    if (dto.isPrimary) {
      await this.eventImageRepo.update({ eventId }, { isPrimary: false });
    }
    return this.eventImageRepo.save(this.eventImageRepo.create({ ...dto, eventId }));
  }

  async updateImageOrder(eventId: string, organizerId: string, dto: UpdateImageOrderDto): Promise<void> {
    const event = await this.eventRepository.findOne({ where: { id: eventId } });
    if (!event) throw new NotFoundException('Event not found');
    if (event.organizerId !== organizerId) throw new ForbiddenException();

    if (!dto.images?.length) {
      throw new BadRequestException('At least one image order entry is required');
    }

    // #860: validate before writing anything. Previously the updates fired as
    // independent queries via Promise.all, so a payload with duplicate or
    // missing order values was applied verbatim — leaving the gallery with two
    // images claiming position 1 and an ordering the UI could not render
    // deterministically.
    const ids = dto.images.map((i) => i.id);
    if (new Set(ids).size !== ids.length) {
      throw new BadRequestException('Duplicate image id in order payload');
    }

    const orders = dto.images.map((i) => i.order);
    if (new Set(orders).size !== orders.length) {
      throw new BadRequestException('Duplicate order value in order payload');
    }

    // Contiguous from 0: gaps make "order + 1" insertion ambiguous and let the
    // sequence drift further apart with every reorder.
    const sorted = [...orders].sort((a, b) => a - b);
    const hasGap = sorted.some((value, index) => value !== index);
    if (hasGap) {
      throw new BadRequestException(
        `Order values must be contiguous starting at 0 (received: ${sorted.join(', ')})`,
      );
    }

    // Every id must belong to this event — otherwise an organizer could reorder
    // images on an event they do not own by passing foreign ids.
    const owned = await this.eventImageRepo.find({ where: { eventId } });
    const ownedIds = new Set(owned.map((i) => i.id));
    const foreign = ids.filter((id) => !ownedIds.has(id));
    if (foreign.length > 0) {
      throw new BadRequestException(`Image(s) do not belong to this event: ${foreign.join(', ')}`);
    }

    if (ids.length !== owned.length) {
      throw new BadRequestException(
        `Order payload must cover every image (expected ${owned.length}, received ${ids.length})`,
      );
    }

    // Atomic: a partially-applied reorder is worse than a rejected one, since
    // it leaves the gallery in a state the client never asked for.
    await this.eventImageRepo.manager.transaction(async (manager) => {
      for (const { id, order } of dto.images) {
        await manager.update(EventImage, { id, eventId }, { order });
      }
    });
  }

  /**
   * #860: images for an event, ordered for display.
   *
   * Exposed so `GET /events/:id` can include the gallery — the acceptance
   * criterion — without callers needing a second round trip.
   */
  async getEventImages(eventId: string): Promise<EventImage[]> {
    return this.eventImageRepo.find({
      where: { eventId },
      order: { order: 'ASC', createdAt: 'ASC' },
    });
  }

  async deleteEventImage(eventId: string, imageId: string, organizerId: string): Promise<void> {
    const event = await this.eventRepository.findOne({ where: { id: eventId } });
    if (!event) throw new NotFoundException('Event not found');
    if (event.organizerId !== organizerId) throw new ForbiddenException();
    await this.eventImageRepo.delete({ id: imageId, eventId });
  }

  async updateCapacity(
    id: string,
    callerId: string,
    maxAttendees: number | null,
  ): Promise<EventWithCapacity> {
    const event = await this.getEventById(id);
    if (event.organizerId !== callerId) throw new ForbiddenException();

    if (maxAttendees !== null) {
      if (maxAttendees < 0) {
        throw new BadRequestException('maxAttendees must be a non-negative integer.');
      }
      if (maxAttendees < event.soldTickets) {
        throw new ConflictException(
          `Cannot reduce capacity to ${maxAttendees}: ${event.soldTickets} ticket(s) have already been sold.`,
        );
      }
    }

    await this.eventRepository.update(id, { maxAttendees });
    await this.eventCacheService.invalidateCacheEntry(id);
    return this.getEventById(id);
  }

  async cancelEventOnChain(id: string, callerId: string) {
    const event = await this.getEventById(id);
    if (event.organizerId !== callerId) {
      throw new ForbiddenException('You are not the organiser of this event.');
    }
    return this.smartRefundService.cancelEventOnChain(id);
  }

  async executeMassRefund(id: string, callerId: string) {
    const event = await this.getEventById(id);
    if (event.organizerId !== callerId) {
      throw new ForbiddenException('You are not the organiser of this event.');
    }
    return this.smartRefundService.executeMassRefund(id);
  }

  async verifyRefundCompletion(id: string, callerId: string) {
    const event = await this.getEventById(id);
    if (event.organizerId !== callerId) {
      throw new ForbiddenException('You are not the organiser of this event.');
    }

    const [totalTickets, refundedTickets, validTickets, onChain] = await Promise.all([
      this.ticketRepository.count({ where: { eventId: id } }),
      this.ticketRepository.count({ where: { eventId: id, status: 'refunded' } }),
      this.ticketRepository.count({ where: { eventId: id, status: 'valid' } }),
      this.smartRefundService.verifyRefundCompletion(id),
    ]);

    const failedCount = totalTickets - refundedTickets - validTickets;

    return {
      eventId: id,
      complete: onChain.complete && validTickets === 0,
      onChainComplete: onChain.complete,
      totalTickets,
      refundedCount: refundedTickets,
      pendingCount: validTickets,
      failedCount: failedCount > 0 ? failedCount : 0,
    };
  }
}
