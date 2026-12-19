import { Test, TestingModule } from '@nestjs/testing';
import { getRepositoryToken } from '@nestjs/typeorm';
import { ForbiddenException } from '@nestjs/common';
import { Response } from 'express';
import { OrganizerAuditController } from './organizer-audit.controller';
import { AuditService } from './audit.service';
import { AuditLog } from './entities/audit-log.entity';
import { Event } from '../events/entities/event.entity';
import { AuthenticatedRequest } from '../common/interfaces/authenticated-request.interface';
import { ListAuditLogsDto } from './dto/list-audit-logs.dto';

function logRow(overrides: Partial<AuditLog> = {}): AuditLog {
  return {
    id: 'log-1',
    action: 'TICKET_REFUNDED',
    userId: 'user-1',
    resourceId: 'event-1',
    metadata: { ticketId: 'ticket-1' },
    createdAt: new Date('2026-01-15T10:30:00.000Z'),
    ...overrides,
  } as AuditLog;
}

function mockRes() {
  return {
    setHeader: jest.fn(),
    send: jest.fn(),
  } as unknown as Response & { setHeader: jest.Mock; send: jest.Mock };
}

const req = { user: { id: 'organizer-1' } } as unknown as AuthenticatedRequest;

describe('OrganizerAuditController (issue #1862)', () => {
  let controller: OrganizerAuditController;
  let service: { findLogs: jest.Mock };
  let events: { find: jest.Mock };

  beforeEach(async () => {
    service = {
      findLogs: jest.fn().mockResolvedValue({
        data: [logRow()],
        total: 1,
        page: 1,
        lastPage: 1,
        hasNextPage: false,
      }),
    };
    events = {
      find: jest.fn().mockResolvedValue([{ id: 'event-1' }, { id: 'event-2' }]),
    };

    const module: TestingModule = await Test.createTestingModule({
      controllers: [OrganizerAuditController],
      providers: [
        { provide: AuditService, useValue: service },
        { provide: getRepositoryToken(Event), useValue: events },
      ],
    }).compile();

    controller = module.get(OrganizerAuditController);
  });

  it("scopes the search to the caller's events", async () => {
    const dto = { action: 'TICKET_REFUNDED', page: 1, limit: 25 } as ListAuditLogsDto;

    await controller.getEventAuditLogs(dto, req);

    expect(events.find).toHaveBeenCalledWith({
      where: { organizerId: 'organizer-1' },
      select: ['id'],
    });
    expect(service.findLogs).toHaveBeenCalledWith(dto, ['event-1', 'event-2']);
  });

  it('narrows to one event when resourceId is one of the caller\'s events', async () => {
    const dto = { resourceId: 'event-2' } as ListAuditLogsDto;

    await controller.getEventAuditLogs(dto, req);

    expect(service.findLogs).toHaveBeenCalledWith(dto, ['event-2']);
  });

  it("refuses a resourceId on another organizer's event", async () => {
    const dto = { resourceId: 'someone-elses-event' } as ListAuditLogsDto;

    await expect(controller.getEventAuditLogs(dto, req)).rejects.toBeInstanceOf(
      ForbiddenException,
    );
    expect(service.findLogs).not.toHaveBeenCalled();
  });

  it('returns an empty page without querying when the caller has no events', async () => {
    events.find.mockResolvedValue([]);

    const result = await controller.getEventAuditLogs({} as ListAuditLogsDto, req);

    expect(result).toEqual({ data: [], total: 0, page: 1, lastPage: 1, hasNextPage: false });
    expect(service.findLogs).not.toHaveBeenCalled();
  });

  it('exports only scoped rows as CSV, ignoring pagination', async () => {
    const res = mockRes();

    await controller.exportEventAuditLogs(
      { page: 3, limit: 10 } as ListAuditLogsDto,
      req,
      res,
    );

    expect(service.findLogs).toHaveBeenCalledWith(
      { page: 1, limit: 200 },
      ['event-1', 'event-2'],
    );
    expect(res.setHeader).toHaveBeenCalledWith('Content-Type', 'text/csv');
    const csv = res.send.mock.calls[0][0] as string;
    expect(csv.split('\n')).toHaveLength(2);
    expect(csv).toContain('"TICKET_REFUNDED"');
  });

  it('exports scoped rows as JSON', async () => {
    const res = mockRes();

    await controller.exportEventAuditLogsJson({} as ListAuditLogsDto, req, res);

    const body = JSON.parse(res.send.mock.calls[0][0] as string);
    expect(body).toEqual([
      expect.objectContaining({ id: 'log-1', resourceId: 'event-1' }),
    ]);
  });
});
