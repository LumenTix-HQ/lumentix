import { PaymentStatus } from '../payments/entities/payment.entity';
import { TicketsService } from './tickets.service';

describe('TicketsService season pass and transfers', () => {
  const future = new Date('2099-01-01');
  let ticketRepo: any;
  let eventRepo: any;
  let userRepo: any;
  let stellar: any;
  let service: TicketsService;

  beforeEach(() => {
    ticketRepo = {
      findOne: jest.fn(),
      find: jest.fn().mockResolvedValue([]),
      create: jest.fn((v) => v),
      save: jest.fn(async (v) => v),
      count: jest.fn().mockResolvedValue(0),
    };
    eventRepo = {
      find: jest.fn().mockResolvedValue([{ id: 'e1' }, { id: 'e2' }, { id: 'e3' }]),
      findOne: jest.fn().mockResolvedValue({ id: 'e1', startDate: future, escrowPublicKey: 'GESC' }),
    };
    userRepo = {
      findOne: jest.fn().mockResolvedValue({ id: 'u2', stellarPublicKey: 'GTO', email: 'a@b.c' }),
    };
    stellar = {
      getTransaction: jest.fn().mockResolvedValue({ memo: 'p1' }),
      buildTicketTransferXdr: jest.fn().mockResolvedValue('xdr'),
      getTransactionOperations: jest.fn().mockResolvedValue([
        {
          type: 'payment',
          asset_code: 'TKT',
          asset_issuer: 'GESC',
          to: 'GTO',
          from: 'GFROM',
          amount: '0.0000001',
        },
      ]),
    };
    const dataSource = {
      transaction: (work: (em: unknown) => unknown) =>
        work({
          save: async (first: unknown, second?: unknown) =>
            second ?? (first as object[]).map((t, i) => ({ id: `t${i}`, ...t })),
        }),
      getRepository: () => ({ findOne: jest.fn().mockResolvedValue(null) }),
    };
    service = new TicketsService(
      ticketRepo,
      {
        getPaymentById: jest.fn().mockResolvedValue({
          id: 'p1',
          userId: 'u1',
          seriesId: 's1',
          isSeasonPass: true,
          status: PaymentStatus.CONFIRMED,
          transactionHash: 'h',
          currency: 'XLM',
        }),
      } as never,
      stellar,
      {} as never,
      { sign: () => 'sig' } as never,
      { generate: jest.fn().mockResolvedValue('pdf') } as never,
      { queueTicketEmail: jest.fn() } as never,
      { log: jest.fn() } as never,
      dataSource as never,
      eventRepo,
      {} as never,
      userRepo,
    );
  });

  const held = () => ({
    id: 't1',
    eventId: 'e1',
    ownerId: 'u1',
    status: 'valid',
    assetCode: 'TKT',
    ownerPublicKey: 'GFROM',
    isListed: false,
    transferHistory: [],
  });

  it('issues one ticket per event in the series', async () => {
    await service.issueTicket('p1');
    expect(ticketRepo.create).toHaveBeenCalledTimes(3);
  });

  it.each([
    ['a listed ticket', { isListed: true }, future],
    ['a started event', {}, new Date('2000-01-01')],
  ])('refuses to batch transfer %s', async (_label, override, startDate) => {
    ticketRepo.findOne.mockResolvedValue({ ...held(), ...override });
    eventRepo.findOne.mockResolvedValue({ id: 'e1', startDate });
    await expect(
      service.batch_transfer_tickets('u1', [{ ticketId: 't1', recipientUserId: 'u2' }]),
    ).rejects.toThrow('Batch transfer validation failed');
    expect(ticketRepo.save).not.toHaveBeenCalled();
  });

  it('completes initiate then confirm', async () => {
    const ticket = held();
    ticketRepo.findOne.mockResolvedValue(ticket);

    await service.initiateTransfer('t1', 'u1', {
      recipientUserId: 'u2',
      recipientPublicKey: 'GTO',
    });
    const done = await service.confirmTransfer('t1', 'u1', { transactionHash: 'x' });

    expect(done.ownerId).toBe('u2');
    expect(done.pendingTransfer).toBeNull();
  });
});
