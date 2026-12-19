import { Test, TestingModule } from '@nestjs/testing';
import { getRepositoryToken } from '@nestjs/typeorm';
import { ConfigService } from '@nestjs/config';
import { Response } from 'express';
import { CalendarController } from './calendar.controller';
import { CalendarService } from './calendar.service';
import { MailerService } from '../mailer/mailer.service';
import { Event } from '../events/entities/event.entity';
import { Registration } from '../registrations/entities/registration.entity';
import { TicketEntity } from '../tickets/entities/ticket.entity';
import { AuthenticatedRequest } from '../common/interfaces/authenticated-request.interface';

const EVENT_ID = '11111111-1111-1111-1111-111111111111';
const TICKET_ID = '22222222-2222-2222-2222-222222222222';
const UPDATED_AT = new Date('2026-06-01T12:00:00.000Z');

function mockRes() {
  return {
    setHeader: jest.fn(),
    send: jest.fn(),
  } as unknown as Response & { setHeader: jest.Mock; send: jest.Mock };
}

describe('CalendarController (issue #1852)', () => {
  let controller: CalendarController;
  let service: CalendarService;
  let mailer: { send: jest.Mock };

  const event = {
    id: EVENT_ID,
    title: 'Launch Party',
    description: 'Doors at 7',
    startDate: new Date('2026-07-01T19:00:00.000Z'),
    endDate: new Date('2026-07-01T23:00:00.000Z'),
    location: 'Main Hall',
    updatedAt: UPDATED_AT,
  } as Event;

  beforeEach(async () => {
    mailer = { send: jest.fn().mockResolvedValue(undefined) };

    const module: TestingModule = await Test.createTestingModule({
      controllers: [CalendarController],
      providers: [
        CalendarService,
        { provide: ConfigService, useValue: { get: jest.fn() } },
        { provide: MailerService, useValue: mailer },
        {
          provide: getRepositoryToken(Event),
          useValue: { findOne: jest.fn().mockResolvedValue(event) },
        },
        { provide: getRepositoryToken(Registration), useValue: {} },
        {
          provide: getRepositoryToken(TicketEntity),
          useValue: {
            findOne: jest
              .fn()
              .mockResolvedValue({ id: TICKET_ID, eventId: EVENT_ID, ownerId: 'user-1' }),
          },
        },
      ],
    }).compile();

    controller = module.get(CalendarController);
    service = module.get(CalendarService);
  });

  it('uses the event UID for a purchased ticket, so update emails replace the entry', async () => {
    const res = mockRes();
    const req = { user: { id: 'user-1', email: 'fan@example.com' } } as unknown as AuthenticatedRequest;

    await controller.downloadTicketIcal(TICKET_ID, req, res);

    const ticketIcs = res.send.mock.calls[0][0] as string;
    expect(ticketIcs).toContain(`UID:event-${EVENT_ID}@lumentix`);
    expect(ticketIcs).not.toContain(`UID:ticket-${TICKET_ID}@lumentix`);

    // The update email for the same event carries the same UID and SEQUENCE.
    await service.syncCalendarUpdate(event, [{ email: 'fan@example.com' }]);
    const updateIcs = mailer.send.mock.calls[0][0].attachments[0].content as string;
    const uidOf = (ics: string) => ics.match(/^UID:(.*)$/m)?.[1];
    const sequenceOf = (ics: string) => ics.match(/^SEQUENCE:(.*)$/m)?.[1];
    expect(uidOf(updateIcs)).toBe(uidOf(ticketIcs));
    expect(sequenceOf(updateIcs)).toBe(sequenceOf(ticketIcs));
  });

  it('stamps the public event download with the event updatedAt sequence', async () => {
    const res = mockRes();

    await controller.downloadEventIcal(EVENT_ID, res);

    const ics = res.send.mock.calls[0][0] as string;
    expect(ics).toContain(`UID:event-${EVENT_ID}@lumentix`);
    expect(ics).toContain(`SEQUENCE:${Math.floor(UPDATED_AT.getTime() / 1000)}`);
  });
});
