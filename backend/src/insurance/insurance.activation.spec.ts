import { BadRequestException, ConflictException } from '@nestjs/common';
import { InsurancePolicyStatus } from './entities/insurance-policy.entity';
import { InsuranceService } from './insurance.service';

describe('InsuranceService activation and claim', () => {
  const policy = () => ({
    id: 'policy-1',
    eventId: 'e1',
    ticketId: 't1',
    userId: 'u1',
    premiumPaid: 10,
    coverageAmount: 100,
    currency: 'XLM',
    status: InsurancePolicyStatus.PENDING_PAYMENT,
  });
  const payment = {
    type: 'payment',
    from: 'GUSER',
    to: 'GESCROW',
    asset_type: 'native',
    amount: '10',
  };
  let policyRepo: any;
  let ticketRepo: any;
  let stellar: any;
  let service: InsuranceService;

  beforeEach(() => {
    policyRepo = {
      findOne: jest.fn(async ({ where }) => (where.id ? policy() : null)),
      save: jest.fn(async (v) => v),
      update: jest.fn().mockResolvedValue({ affected: 0 }),
    };
    ticketRepo = { findOne: jest.fn().mockResolvedValue({ status: 'valid' }) };
    stellar = {
      getTransaction: jest.fn().mockResolvedValue({ successful: true, memo: 'policy-1', hash: 'h' }),
      getTransactionOperations: jest.fn().mockResolvedValue([payment]),
      sendPayment: jest.fn(),
    };
    const event = { status: 'cancelled', escrowPublicKey: 'GESCROW', escrowSecretEncrypted: 'x' };
    service = new InsuranceService(
      policyRepo,
      ticketRepo,
      {
        findOne: jest.fn().mockResolvedValue(event),
        createQueryBuilder: () => ({
          addSelect: jest.fn().mockReturnThis(),
          where: jest.fn().mockReturnThis(),
          getOne: jest.fn().mockResolvedValue(event),
        }),
      } as never,
      {} as never,
      { findOne: jest.fn().mockResolvedValue({ stellarPublicKey: 'GUSER' }) } as never,
      stellar,
      { log: jest.fn() } as never,
      { decryptEscrowSecret: jest.fn().mockResolvedValue('S') } as never,
      {} as never,
    );
  });

  const activate = () => service.activatePolicy('u1', 'policy-1', 'h');

  it('activates on a matching payment', async () => {
    await expect(activate()).resolves.toMatchObject({ status: 'active' });
  });

  it.each([
    ['the wrong payer', { from: 'GOTHER' }],
    ['the wrong destination', { to: 'GOTHER' }],
    ['a short amount', { amount: '9' }],
  ])('rejects %s', async (_label, override) => {
    stellar.getTransactionOperations.mockResolvedValue([{ ...payment, ...override }]);
    await expect(activate()).rejects.toThrow(BadRequestException);
  });

  it('rejects a reused hash', async () => {
    policyRepo.findOne.mockResolvedValue(policy());
    await expect(activate()).rejects.toThrow(ConflictException);
  });

  const claim = () =>
    (service as any).payoutClaim({ ...policy(), status: 'active' }, 'other', 'u1');

  it('does not pay when another claim got there first', async () => {
    await expect(claim()).rejects.toThrow(ConflictException);
    expect(stellar.sendPayment).not.toHaveBeenCalled();
  });

  it('does not pay a ticket already refunded', async () => {
    ticketRepo.findOne.mockResolvedValue({ status: 'refunded' });
    await expect(claim()).rejects.toThrow(BadRequestException);
    expect(stellar.sendPayment).not.toHaveBeenCalled();
  });
});
