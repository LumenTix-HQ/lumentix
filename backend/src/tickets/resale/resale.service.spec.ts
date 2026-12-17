import { BadRequestException, ConflictException } from '@nestjs/common';
import { ResaleService } from './resale.service';

describe('ResaleService.buyResaleTicket', () => {
  const listed = {
    id: 'ticket-1',
    eventId: 'event-1',
    ownerId: 'seller',
    isListed: true,
    listingPrice: 100,
    listingCurrency: 'XLM',
  };
  const payment = {
    type: 'payment',
    from: 'GBUYER',
    to: 'GSELLER',
    asset_type: 'native',
    amount: '100',
  };

  let manager: { findOne: jest.Mock; save: jest.Mock };
  let tx: { successful: boolean };
  let txRepo: { findOne: jest.Mock; create: jest.Mock };
  let service: ResaleService;
  let operations: jest.SpyInstance;

  beforeEach(() => {
    tx = { successful: true };
    manager = {
      findOne: jest.fn().mockResolvedValue({ ...listed }),
      save: jest.fn(async (value) => value),
    };
    txRepo = { findOne: jest.fn().mockResolvedValue(null), create: jest.fn((v) => v) };
    const users = {
      findOne: jest.fn(async ({ where }) => ({
        stellarPublicKey: where.id === 'buyer' ? 'GBUYER' : 'GSELLER',
        email: 'x@example.com',
      })),
    };
    service = new ResaleService(
      { findOne: jest.fn().mockResolvedValue({ ...listed }) } as never,
      { findOne: jest.fn().mockResolvedValue({ id: 'event-1', ticketPrice: 100 }) } as never,
      users as never,
      txRepo as never,
      { findOne: jest.fn().mockResolvedValue(null) } as never,
      { getTransaction: jest.fn(async () => tx) } as never,
      { log: jest.fn() } as never,
      { queueTicketSoldEmail: jest.fn() } as never,
      { evaluateTrade: jest.fn().mockResolvedValue({ analysis: {} }) } as never,
      {} as never,
      { transaction: (work: (m: unknown) => unknown) => work(manager) } as never,
    );
    jest.spyOn(service as never, 'invalidateMarketplaceCache').mockResolvedValue(undefined as never);
    operations = jest
      .spyOn(service as never, 'resolvePaymentOperations')
      .mockResolvedValue([payment] as never);
  });

  const buy = () =>
    service.buyResaleTicket('ticket-1', 'buyer', { transactionHash: 'hash' } as never);

  it.each([
    ['another account', { from: 'GOTHER' }],
    ['a different asset', { asset_type: 'credit_alphanum4', asset_code: 'USDC' }],
  ])('rejects payment from or in %s', async (_label, override) => {
    operations.mockResolvedValue([{ ...payment, ...override }] as never);
    await expect(buy()).rejects.toThrow(BadRequestException);
    expect(manager.save).not.toHaveBeenCalled();
  });

  it('rejects an unsuccessful transaction', async () => {
    tx.successful = false;
    await expect(buy()).rejects.toThrow(BadRequestException);
  });

  it('rejects a reused hash', async () => {
    txRepo.findOne.mockResolvedValue({ id: 'old' });
    await expect(buy()).rejects.toThrow(BadRequestException);
  });

  it('maps a concurrent duplicate to 409 without transferring', async () => {
    manager.save.mockRejectedValueOnce({ code: '23505' });
    await expect(buy()).rejects.toThrow(ConflictException);
    expect(manager.save).toHaveBeenCalledTimes(1);
  });
});
