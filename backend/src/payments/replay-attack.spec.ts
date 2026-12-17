import { ConflictException } from '@nestjs/common';
import { PaymentsService } from './payments.service';
import { PaymentStatus } from './entities/payment.entity';

describe('PaymentsService — #824 transaction hash replay prevention', () => {
  let service: PaymentsService;
  let paymentsRepo: any;
  let stellarService: any;
  let auditService: any;
  let eventsService: any;
  let webhooksService: any;
  let notificationService: any;

  beforeEach(() => {
    paymentsRepo = {
      findOne: jest.fn(),
      save: jest.fn(),
      create: jest.fn(),
    };
    stellarService = {
      getTransaction: jest.fn(),
      extractAndValidateMemo: jest.fn(),
    };
    auditService = { log: jest.fn() };
    eventsService = { getEventById: jest.fn() };
    webhooksService = { queueDelivery: jest.fn() };
    notificationService = {};

    service = new PaymentsService(
      paymentsRepo,
      {} as any,
      {} as any,
      {} as any,
      {} as any,
      eventsService,
      stellarService,
      auditService,
      {} as any,
      {} as any,
      notificationService,
      webhooksService,
    );
  });

  it('rejects a payment confirm if transactionHash already exists on another payment', async () => {
    paymentsRepo.findOne.mockResolvedValueOnce({
      id: 'existing-payment',
      transactionHash: 'abc123',
      status: PaymentStatus.CONFIRMED,
    });

    await expect(
      service.confirmPayment({ transactionHash: 'abc123' } as any, 'user-1'),
    ).rejects.toThrow(ConflictException);
    expect(stellarService.getTransaction).not.toHaveBeenCalled();
  });

  it('allows confirm when transactionHash is unique', async () => {
    paymentsRepo.findOne
      .mockResolvedValueOnce(null) // hash not used yet
      .mockResolvedValueOnce({
        id: 'pay-1',
        status: PaymentStatus.PENDING,
        userId: 'user-1',
        amount: 10,
        currency: 'XLM',
        eventId: 'ev-1',
        isSeasonPass: false,
        expiresAt: new Date(Date.now() + 3600000),
      });
    paymentsRepo.save.mockImplementation(async (p: unknown) => p);
    stellarService.getTransaction.mockResolvedValue({
      _links: { operations: { href: 'https://horizon.test/operations' } },
    });
    stellarService.extractAndValidateMemo.mockReturnValue('pay-1');
    eventsService.getEventById.mockResolvedValue({ escrowPublicKey: 'ESCROW' });
    webhooksService.queueDelivery.mockResolvedValue(undefined);
    jest.spyOn(global, 'fetch').mockResolvedValue({
      ok: true,
      json: async () => ({
        _embedded: {
          records: [
            { type: 'payment', to: 'ESCROW', asset_type: 'native', amount: '10' },
          ],
        },
      }),
    } as Response);

    const result = await service.confirmPayment(
      { transactionHash: 'unique-hash' } as any,
      'user-1',
    );
    expect(result.status).toBe(PaymentStatus.CONFIRMED);
  });

});
