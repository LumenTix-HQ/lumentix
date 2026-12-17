import { BadRequestException, ConflictException } from '@nestjs/common';
import { Keypair } from '@stellar/stellar-sdk';
import { approvalMessage } from './approval-message';
import { PayoutStatus } from './entities/multisig-payout.entity';
import { MultisigService } from './multisig.service';

describe('MultisigService', () => {
  const key = Keypair.random();
  let row: any;
  let repo: any;
  let stellar: { sendPayment: jest.Mock };
  let service: MultisigService;

  const sign = (message: string, by = key) =>
    by.sign(Buffer.from(message)).toString('hex');

  beforeEach(() => {
    row = {
      id: 'p1',
      eventId: 'e1',
      amount: '100',
      currency: 'XLM',
      organizerWallet: 'GORG',
      nonce: 'n1',
      requiredSignatures: 2,
      signatures: {},
      status: PayoutStatus.PENDING,
    };
    repo = {
      findOne: jest.fn(async () => ({ ...row })),
      save: jest.fn(async (v) => Object.assign(row, v)),
      update: jest.fn(async (where, values) => {
        if (where.status && row.status !== where.status) return { affected: 0 };
        Object.assign(row, values);
        return { affected: 1 };
      }),
    };
    // Serialise transactions, as the row lock would.
    let queue: Promise<unknown> = Promise.resolve();
    repo.manager = {
      transaction: (work: (m: unknown) => Promise<unknown>) => {
        const run = queue.then(() =>
          work({ findOne: repo.findOne, save: repo.save }),
        );
        queue = run.catch(() => undefined);
        return run;
      },
    };
    stellar = { sendPayment: jest.fn().mockResolvedValue({ hash: 'h' }) };
    service = new MultisigService(
      repo,
      { findOne: jest.fn().mockResolvedValue({ escrowSecretEncrypted: 'x' }) } as never,
      { decryptEscrowSecret: jest.fn().mockResolvedValue('S') } as never,
      stellar as never,
      { log: jest.fn() } as never,
      {
        get: (k: string) =>
          k === 'COORDINATOR_PUBLIC_KEY_ghost' ? undefined : key.publicKey(),
      } as never,
    );
  });

  it.each([
    ['a wrong key', () => sign(approvalMessage(row), Keypair.random())],
    ['a wrong message', () => sign(row.id)],
  ])('rejects %s', async (_label, signature) => {
    await expect(
      service.approvePayoutSignature('p1', 'a', signature()),
    ).rejects.toThrow(BadRequestException);
  });

  it('rejects an unknown coordinator', async () => {
    await expect(
      service.approvePayoutSignature('p1', 'ghost', sign(approvalMessage(row))),
    ).rejects.toThrow(BadRequestException);
  });

  it('rejects a double signature', async () => {
    const signature = sign(approvalMessage(row));
    await service.approvePayoutSignature('p1', 'a', signature);
    await expect(
      service.approvePayoutSignature('p1', 'a', signature),
    ).rejects.toThrow(ConflictException);
  });

  it('keeps both concurrent approvals', async () => {
    const signature = sign(approvalMessage(row));
    await Promise.all(
      ['a', 'b'].map((c) => service.approvePayoutSignature('p1', c, signature)),
    );
    expect(Object.keys(row.signatures)).toEqual(['a', 'b']);
    expect(row.status).toBe(PayoutStatus.APPROVED);
  });

  it('pays once under concurrent execution', async () => {
    row.status = PayoutStatus.APPROVED;
    const results = await Promise.allSettled([
      service.executePayout('p1', 'x'),
      service.executePayout('p1', 'y'),
    ]);
    expect(results.filter((r) => r.status === 'fulfilled')).toHaveLength(1);
    expect(stellar.sendPayment).toHaveBeenCalledTimes(1);
  });
});
