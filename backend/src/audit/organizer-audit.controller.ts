import {
  Controller,
  ForbiddenException,
  Get,
  PayloadTooLargeException,
  Query,
  Req,
  Res,
  UseGuards,
} from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import {
  ApiBearerAuth,
  ApiOperation,
  ApiResponse,
  ApiTags,
} from '@nestjs/swagger';
import { Response } from 'express';
import { Repository } from 'typeorm';
import { JwtAuthGuard } from '../auth/guards/jwt-auth.guard';
import { Roles } from '../common/decorators/roles.decorator';
import { RolesGuard } from '../common/guards/roles.guard';
import { AuthenticatedRequest } from '../common/interfaces/authenticated-request.interface';
import { Event } from '../events/entities/event.entity';
import { UserRole } from '../users/enums/user-role.enum';
import { AuditService } from './audit.service';
import { ListAuditLogsDto } from './dto/list-audit-logs.dto';
import { AuditLog } from './entities/audit-log.entity';

/** Rows fetched per query while walking an export. */
const EXPORT_PAGE_SIZE = 200;
/** Upper bound on a single export, so a wide filter cannot exhaust memory. */
const EXPORT_MAX_ROWS = 50_000;

/**
 * Audit trail for organizers (issue #1862).
 *
 * The admin audit endpoints cover every record in the system, so organizers
 * could not use them. These endpoints take the same filters but only ever
 * return records whose `resourceId` is one of the caller's own events, so an
 * organizer can review ticket modifications, refunds and access changes on
 * their events without seeing anyone else's.
 */
@ApiTags('Audit')
@ApiBearerAuth()
@Controller('organizer/audit')
@UseGuards(JwtAuthGuard, RolesGuard)
@Roles(UserRole.ORGANIZER, UserRole.ADMIN)
export class OrganizerAuditController {
  constructor(
    private readonly auditService: AuditService,
    @InjectRepository(Event)
    private readonly eventRepository: Repository<Event>,
  ) {}

  @Get()
  @ApiOperation({
    summary: "Search audit logs for the caller's events",
    description:
      'Same filters as the admin search, limited to records on events the caller organizes. A `resourceId` filter must be one of those events.',
  })
  @ApiResponse({ status: 200, description: 'Audit logs retrieved successfully' })
  @ApiResponse({ status: 401, description: 'Unauthorized' })
  @ApiResponse({ status: 403, description: 'Event belongs to another organizer' })
  async getEventAuditLogs(
    @Query() dto: ListAuditLogsDto,
    @Req() req: AuthenticatedRequest,
  ) {
    const eventIds = await this.resolveEventIds(req.user.id, dto.resourceId);
    if (eventIds.length === 0) {
      return { data: [], total: 0, page: dto.page ?? 1, lastPage: 1, hasNextPage: false };
    }
    return this.auditService.findLogs(dto, eventIds);
  }

  @Get('export')
  @ApiOperation({ summary: "Export audit logs for the caller's events as CSV" })
  @ApiResponse({ status: 200, description: 'Audit log CSV generated successfully' })
  @ApiResponse({ status: 403, description: 'Event belongs to another organizer' })
  @ApiResponse({ status: 413, description: 'Too many matching rows; narrow the filters' })
  async exportEventAuditLogs(
    @Query() dto: ListAuditLogsDto,
    @Req() req: AuthenticatedRequest,
    @Res() res: Response,
  ) {
    const logs = await this.resolveExportRows(req.user.id, dto);

    const header = ['id', 'action', 'userId', 'resourceId', 'metadata', 'createdAt'];
    const csvRows = [header.join(',')];
    for (const log of logs) {
      csvRows.push(
        [
          log.id,
          log.action,
          log.userId,
          log.resourceId ?? '',
          JSON.stringify(log.metadata ?? {}),
          log.createdAt.toISOString(),
        ]
          .map((value) => `"${String(value).replace(/"/g, '""')}"`)
          .join(','),
      );
    }

    res.setHeader('Content-Type', 'text/csv');
    res.setHeader('Content-Disposition', 'attachment; filename="audit_logs.csv"');
    res.send(csvRows.join('\n'));
  }

  @Get('export/json')
  @ApiOperation({ summary: "Export audit logs for the caller's events as JSON" })
  @ApiResponse({ status: 200, description: 'Audit log JSON generated successfully' })
  @ApiResponse({ status: 403, description: 'Event belongs to another organizer' })
  @ApiResponse({ status: 413, description: 'Too many matching rows; narrow the filters' })
  async exportEventAuditLogsJson(
    @Query() dto: ListAuditLogsDto,
    @Req() req: AuthenticatedRequest,
    @Res() res: Response,
  ) {
    const logs = await this.resolveExportRows(req.user.id, dto);

    res.setHeader('Content-Type', 'application/json');
    res.setHeader('Content-Disposition', 'attachment; filename="audit_logs.json"');
    res.send(
      JSON.stringify(
        logs.map((log) => ({
          id: log.id,
          action: log.action,
          userId: log.userId,
          resourceId: log.resourceId,
          metadata: log.metadata ?? {},
          createdAt: log.createdAt.toISOString(),
        })),
        null,
        2,
      ),
    );
  }

  /**
   * IDs of the events the audit query may cover: every event the organizer
   * owns, or just `resourceId` when it is one of them. A `resourceId` on
   * someone else's event is refused rather than silently returning nothing.
   */
  private async resolveEventIds(
    organizerId: string,
    resourceId?: string,
  ): Promise<string[]> {
    const events = await this.eventRepository.find({
      where: { organizerId },
      select: ['id'],
    });
    const eventIds = events.map((event) => event.id);

    if (resourceId) {
      if (!eventIds.includes(resourceId)) {
        throw new ForbiddenException(
          'You can only view audit logs for your own events',
        );
      }
      return [resourceId];
    }
    return eventIds;
  }

  /** Every matching row for an export, walked page by page and capped. */
  private async resolveExportRows(
    organizerId: string,
    dto: ListAuditLogsDto,
  ): Promise<AuditLog[]> {
    const { page, limit, ...filters } = dto;
    const eventIds = await this.resolveEventIds(organizerId, filters.resourceId);
    const rows: AuditLog[] = [];
    if (eventIds.length === 0) {
      return rows;
    }

    for (let next = 1; ; next += 1) {
      const result = await this.auditService.findLogs(
        { ...filters, page: next, limit: EXPORT_PAGE_SIZE },
        eventIds,
      );

      rows.push(...result.data);

      if (rows.length >= EXPORT_MAX_ROWS) {
        throw new PayloadTooLargeException(
          `Refusing to export more than ${EXPORT_MAX_ROWS} audit logs. Narrow the filters or narrow the date range and try again.`,
        );
      }
      if (!result.hasNextPage) {
        return rows;
      }
    }
  }
}
