/* eslint-disable @typescript-eslint/no-unsafe-member-access, @typescript-eslint/no-unsafe-assignment, @typescript-eslint/no-unsafe-return */
import { BadRequestException } from '@nestjs/common';
import { ConfigService } from '@nestjs/config';
import { Horizon, Keypair } from '@stellar/stellar-sdk';
import { StellarService, isHorizonTimeoutError } from './stellar.service';

// ─── Mocks ────────────────────────────────────────────────────────────────────

const ESCROW_SECRET = Keypair.random().secret();
const ESCROW_PUBLIC = Keypair.fromSecret(ESCROW_SECRET).publicKey();
const DESTINATION = Keypair.random().publicKey();
const USDC_ISSUER = Keypair.random().publicKey();
const EUR_ISSUER = Keypair.random().publicKey();
const LONG_ISSUER = Keypair.random().publicKey();

const mockSubmitTransaction = jest.fn().mockResolvedValue({ hash: 'tx-hash' });

function makeBalances(
  extras: Horizon.HorizonApi.BalanceLine[] = [],
): Horizon.HorizonApi.BalanceLine[] {
  return [
    ...extras,
    {
      asset_type: 'native',
      balance: '100.0000000',
    } as Horizon.HorizonApi.BalanceLine<'native'>,
  ];
}

function makeMockAccount(
  balances: Horizon.HorizonApi.BalanceLine[],
): Horizon.AccountResponse {
  return {
    accountId: () => ESCROW_PUBLIC,
    sequenceNumber: () => '1',
    incrementSequenceNumber: jest.fn(),
    balances,
  } as unknown as Horizon.AccountResponse;
}

const mockLoadAccount = jest.fn();

jest.mock('@stellar/stellar-sdk', () => {
  const actual = jest.requireActual('@stellar/stellar-sdk');
  return {
    ...actual,
    Horizon: {
      ...actual.Horizon,
      Server: jest.fn().mockImplementation(() => ({
        loadAccount: mockLoadAccount,
        submitTransaction: mockSubmitTransaction,
        ledgers: () => ({ limit: () => ({ call: jest.fn() }) }),
        payments: () => ({
          cursor: () => ({ stream: jest.fn().mockReturnValue(jest.fn()) }),
        }),
        transactions: () => ({ transaction: () => ({ call: jest.fn() }) }),
      })),
    },
  };
});

// ─── Helpers ──────────────────────────────────────────────────────────────────

function buildService(overrides?: {
  paymentsRepository?: any;
  paymentRetryQueue?: any;
}): StellarService {
  const configService = {
    get: jest.fn((key: string) => {
      if (key === 'stellar.horizonUrl')
        return 'https://horizon-testnet.stellar.org';
      if (key === 'stellar.networkPassphrase')
        return 'Test SDF Network ; September 2015';
      return undefined;
    }),
  } as unknown as ConfigService;

  const usersService = {} as any;

  return new StellarService(
    configService,
    usersService,
    overrides?.paymentsRepository,
    overrides?.paymentRetryQueue,
  );
}

/** Extract operations from the transaction passed to submitTransaction */
function capturedOps(): any[] {
  const tx = mockSubmitTransaction.mock.calls[0][0];
  return tx.operations;
}

// ─── Tests ────────────────────────────────────────────────────────────────────

describe('StellarService', () => {
  let service: StellarService;

  beforeEach(() => {
    jest.clearAllMocks();
    service = buildService();
  });

  it('should be defined', () => {
    expect(service).toBeDefined();
  });

  describe('extractAndValidateMemo', () => {
    it('returns a string memo', () => {
      expect(
        service.extractAndValidateMemo({
          memo: 'payment-123',
        } as Horizon.ServerApi.TransactionRecord),
      ).toBe('payment-123');
    });

    it('trims and returns a string memo', () => {
      expect(
        service.extractAndValidateMemo({
          memo: '  contribution-456  ',
        } as Horizon.ServerApi.TransactionRecord),
      ).toBe('contribution-456');
    });

    it('throws when memo is undefined', () => {
      expect(() =>
        service.extractAndValidateMemo({
          memo: undefined,
        } as Horizon.ServerApi.TransactionRecord),
      ).toThrow(
        new BadRequestException(
          'Transaction is missing a memo. Cannot correlate with a payment or contribution intent.',
        ),
      );
    });

    it('throws when memo is empty', () => {
      expect(() =>
        service.extractAndValidateMemo({
          memo: '   ',
        } as Horizon.ServerApi.TransactionRecord),
      ).toThrow(
        new BadRequestException(
          'Transaction is missing a memo. Cannot correlate with a payment or contribution intent.',
        ),
      );
    });

    it('throws when memo is not a string', () => {
      expect(() =>
        service.extractAndValidateMemo({
          memo: 123,
        } as unknown as Horizon.ServerApi.TransactionRecord),
      ).toThrow(
        new BadRequestException(
          'Transaction is missing a memo. Cannot correlate with a payment or contribution intent.',
        ),
      );
    });
  });

  // ── releaseEscrowFunds ─────────────────────────────────────────────────

  describe('releaseEscrowFunds', () => {
    it('merges account when escrow holds only native XLM', async () => {
      mockLoadAccount.mockResolvedValue(makeMockAccount(makeBalances()));

      await service.releaseEscrowFunds(ESCROW_SECRET, DESTINATION);

      const ops = capturedOps();
      expect(ops).toHaveLength(1);
      expect(ops[0].type).toBe('accountMerge');
      expect(ops[0].destination).toBe(DESTINATION);
    });

    it('sends non-native assets via payment before merging', async () => {
      const usdcBalance = {
        asset_type: 'credit_alphanum4',
        asset_code: 'USDC',
        asset_issuer: USDC_ISSUER,
        balance: '250.0000000',
      } as unknown as Horizon.HorizonApi.BalanceLine;

      mockLoadAccount.mockResolvedValue(
        makeMockAccount(makeBalances([usdcBalance])),
      );

      await service.releaseEscrowFunds(ESCROW_SECRET, DESTINATION);

      const ops = capturedOps();
      expect(ops).toHaveLength(2);

      // First op: payment for USDC
      expect(ops[0].type).toBe('payment');
      expect(ops[0].destination).toBe(DESTINATION);
      expect(ops[0].amount).toBe('250.0000000');
      expect(ops[0].asset.code).toBe('USDC');
      expect(ops[0].asset.issuer).toBe(USDC_ISSUER);

      // Second op: accountMerge for XLM
      expect(ops[1].type).toBe('accountMerge');
      expect(ops[1].destination).toBe(DESTINATION);
    });

    it('handles multiple non-native assets', async () => {
      const usdcBalance = {
        asset_type: 'credit_alphanum4',
        asset_code: 'USDC',
        asset_issuer: USDC_ISSUER,
        balance: '100.0000000',
      } as unknown as Horizon.HorizonApi.BalanceLine;

      const eurBalance = {
        asset_type: 'credit_alphanum4',
        asset_code: 'EUR',
        asset_issuer: EUR_ISSUER,
        balance: '50.0000000',
      } as unknown as Horizon.HorizonApi.BalanceLine;

      mockLoadAccount.mockResolvedValue(
        makeMockAccount(makeBalances([usdcBalance, eurBalance])),
      );

      await service.releaseEscrowFunds(ESCROW_SECRET, DESTINATION);

      const ops = capturedOps();
      expect(ops).toHaveLength(3);
      expect(ops[0].type).toBe('payment');
      expect(ops[0].asset.code).toBe('USDC');
      expect(ops[1].type).toBe('payment');
      expect(ops[1].asset.code).toBe('EUR');
      expect(ops[2].type).toBe('accountMerge');
    });

    it('skips non-native assets with zero balance', async () => {
      const emptyUsdc = {
        asset_type: 'credit_alphanum4',
        asset_code: 'USDC',
        asset_issuer: USDC_ISSUER,
        balance: '0.0000000',
      } as unknown as Horizon.HorizonApi.BalanceLine;

      mockLoadAccount.mockResolvedValue(
        makeMockAccount(makeBalances([emptyUsdc])),
      );

      await service.releaseEscrowFunds(ESCROW_SECRET, DESTINATION);

      const ops = capturedOps();
      expect(ops).toHaveLength(1);
      expect(ops[0].type).toBe('accountMerge');
    });

    it('handles credit_alphanum12 assets', async () => {
      const longAsset = {
        asset_type: 'credit_alphanum12',
        asset_code: 'LONGASSET',
        asset_issuer: LONG_ISSUER,
        balance: '75.0000000',
      } as unknown as Horizon.HorizonApi.BalanceLine;

      mockLoadAccount.mockResolvedValue(
        makeMockAccount(makeBalances([longAsset])),
      );

      await service.releaseEscrowFunds(ESCROW_SECRET, DESTINATION);

      const ops = capturedOps();
      expect(ops).toHaveLength(2);
      expect(ops[0].type).toBe('payment');
      expect(ops[0].asset.code).toBe('LONGASSET');
      expect(ops[1].type).toBe('accountMerge');
    });

    it('propagates errors from loadAccount', async () => {
      mockLoadAccount.mockRejectedValue(new Error('Account not found'));

      await expect(
        service.releaseEscrowFunds(ESCROW_SECRET, DESTINATION),
      ).rejects.toThrow('Account not found');
    });

    it('propagates errors from submitTransaction', async () => {
      mockLoadAccount.mockResolvedValue(makeMockAccount(makeBalances()));
      mockSubmitTransaction.mockRejectedValue(new Error('tx_failed'));

      await expect(
        service.releaseEscrowFunds(ESCROW_SECRET, DESTINATION),
      ).rejects.toThrow('tx_failed');
    });
  });

  // ── findPaymentPath ────────────────────────────────────────────────────

  describe('findPaymentPath', () => {
    const SOURCE_PUBLIC = Keypair.random().publicKey();

    it('returns path records when paths are available', async () => {
      const mockRecords = [{ source_asset_type: 'native', path: [] }];
      const mockServer = (service as any).server;
      mockServer.strictReceivePaths = jest.fn().mockReturnValue({
        call: jest.fn().mockResolvedValue({ records: mockRecords }),
      });

      process.env.STELLAR_ASSET_ISSUERS = `USDC:${Keypair.random().publicKey()}`;

      const result = await service.findPaymentPath(SOURCE_PUBLIC, 'XLM', 'USDC', '10');

      expect(result).toEqual(mockRecords);
      expect(mockServer.strictReceivePaths).toHaveBeenCalled();
    });

    it('accepts XLM as the destination without any issuer', async () => {
      delete process.env.STELLAR_ASSET_ISSUERS;
      const mockServer = (service as any).server;
      mockServer.strictReceivePaths = jest.fn().mockReturnValue({
        call: jest.fn().mockResolvedValue({ records: [{}] }),
      });

      await expect(
        service.findPaymentPath(SOURCE_PUBLIC, 'XLM', 'XLM', '10'),
      ).resolves.toHaveLength(1);
    });

    it('rejects an asset with no configured issuer', async () => {
      delete process.env.STELLAR_ASSET_ISSUERS;

      await expect(
        service.findPaymentPath(SOURCE_PUBLIC, 'XLM', 'NOPE', '10'),
      ).rejects.toThrow('Unsupported asset code');
    });

    it('throws BadRequestException when no paths are found', async () => {
      const mockServer = (service as any).server;
      mockServer.strictReceivePaths = jest.fn().mockReturnValue({
        call: jest.fn().mockResolvedValue({ records: [] }),
      });

      await expect(
        service.findPaymentPath(SOURCE_PUBLIC, 'XLM', 'USDC', '10'),
      ).rejects.toThrow(BadRequestException);
    });
  });

  // ── buildPathPaymentXdr ────────────────────────────────────────────────

  describe('buildPathPaymentXdr', () => {
    it('returns a valid XDR string', async () => {
      const { Asset: ActualAsset } = jest.requireActual('@stellar/stellar-sdk');
      mockLoadAccount.mockResolvedValue(
        makeMockAccount(makeBalances()),
      );

      const xdr = await service.buildPathPaymentXdr({
        sourcePublicKey: ESCROW_PUBLIC,
        sourceAsset: ActualAsset.native(),
        sendMax: '15',
        destPublicKey: DESTINATION,
        destAsset: ActualAsset.native(),
        destAmount: '10',
        path: [],
        memo: 'test-memo',
      });

      expect(typeof xdr).toBe('string');
      expect(xdr.length).toBeGreaterThan(0);
    });
  });

  // ── getAccountTransactions ─────────────────────────────────────────────

  describe('getAccountTransactions', () => {
    const testPublicKey = Keypair.random().publicKey();

    it('should return transactions with paging_token for cursor', async () => {
      const mockRecords = [
        { paging_token: 'token-1', id: 'tx-1', type: 'payment' },
        { paging_token: 'token-2', id: 'tx-2', type: 'payment' },
      ];

      const mockServer = (service as any).server;
      mockServer.transactions = jest.fn().mockReturnValue({
        forAccount: jest.fn().mockReturnValue({
          limit: jest.fn().mockReturnValue({
            order: jest.fn().mockReturnValue({
              cursor: jest.fn().mockReturnValue({
                call: jest.fn().mockResolvedValue({ records: mockRecords }),
              }),
            }),
          }),
        }),
      });

      const result = await service.getAccountTransactions(testPublicKey, 'cursor-token', 20);

      expect(result).toEqual({ records: mockRecords });
      expect(mockServer.transactions().forAccount).toHaveBeenCalledWith(testPublicKey);
      expect(mockServer.transactions().forAccount().limit).toHaveBeenCalledWith(20);
      expect(mockServer.transactions().forAccount().limit().order).toHaveBeenCalledWith('desc');
    });

    it('should use default limit of 10', async () => {
      const mockRecords = [];
      const mockServer = (service as any).server;
      mockServer.transactions = jest.fn().mockReturnValue({
        forAccount: jest.fn().mockReturnValue({
          limit: jest.fn().mockReturnValue({
            order: jest.fn().mockReturnValue({
              call: jest.fn().mockResolvedValue({ records: mockRecords }),
            }),
          }),
        }),
      });

      await service.getAccountTransactions(testPublicKey);

      expect(mockServer.transactions().forAccount().limit).toHaveBeenCalledWith(10);
    });

    it('should pass limit to Horizon without capping (capping is done in WalletService)', async () => {
      const mockRecords = [];
      const mockServer = (service as any).server;
      mockServer.transactions = jest.fn().mockReturnValue({
        forAccount: jest.fn().mockReturnValue({
          limit: jest.fn().mockReturnValue({
            order: jest.fn().mockReturnValue({
              call: jest.fn().mockResolvedValue({ records: mockRecords }),
            }),
          }),
        }),
      });

      await service.getAccountTransactions(testPublicKey, undefined, 100);

      expect(mockServer.transactions().forAccount().limit).toHaveBeenCalledWith(100);
    });

    it('should return empty records for 404 (unfunded account)', async () => {
      const mockServer = (service as any).server;
      const error = { response: { status: 404 } };
      mockServer.transactions = jest.fn().mockReturnValue({
        forAccount: jest.fn().mockReturnValue({
          limit: jest.fn().mockReturnValue({
            order: jest.fn().mockReturnValue({
              call: jest.fn().mockRejectedValue(error),
            }),
          }),
        }),
      });

      const result = await service.getAccountTransactions(testPublicKey);

      expect(result).toEqual({ records: [] });
    });

    it('should propagate non-404 errors', async () => {
      const mockServer = (service as any).server;
      const error = { response: { status: 500 } };
      mockServer.transactions = jest.fn().mockReturnValue({
        forAccount: jest.fn().mockReturnValue({
          limit: jest.fn().mockReturnValue({
            order: jest.fn().mockReturnValue({
              call: jest.fn().mockRejectedValue(error),
            }),
          }),
        }),
      });

      await expect(service.getAccountTransactions(testPublicKey)).rejects.toEqual(error);
    });

    it('should order transactions in descending order', async () => {
      const mockRecords = [];
      const mockServer = (service as any).server;
      mockServer.transactions = jest.fn().mockReturnValue({
        forAccount: jest.fn().mockReturnValue({
          limit: jest.fn().mockReturnValue({
            order: jest.fn().mockReturnValue({
              call: jest.fn().mockResolvedValue({ records: mockRecords }),
            }),
          }),
        }),
      });

      await service.getAccountTransactions(testPublicKey);

      expect(mockServer.transactions().forAccount().limit().order).toHaveBeenCalledWith('desc');
    });

    it('should not call cursor if cursor is not provided', async () => {
      const mockRecords = [];
      const mockServer = (service as any).server;
      const mockCursor = jest.fn().mockReturnValue({
        call: jest.fn().mockResolvedValue({ records: mockRecords }),
      });

      mockServer.transactions = jest.fn().mockReturnValue({
        forAccount: jest.fn().mockReturnValue({
          limit: jest.fn().mockReturnValue({
            order: jest.fn().mockReturnValue({
              cursor: mockCursor,
              call: jest.fn().mockResolvedValue({ records: mockRecords }),
            }),
          }),
        }),
      });

      await service.getAccountTransactions(testPublicKey);

      expect(mockCursor).not.toHaveBeenCalled();
    });
  });

  // ── Platform balance ───────────────────────────────────────────────────

  describe('Platform Balance', () => {
    const PLATFORM_PUBLIC = Keypair.random().publicKey();

    function buildServiceWithPlatformKey(): StellarService {
      const configService = {
        get: jest.fn((key: string) => {
          if (key === 'stellar.platformPublicKey') return PLATFORM_PUBLIC;
          if (key === 'stellar.horizonUrl')
            return 'https://horizon-testnet.stellar.org';
          if (key === 'stellar.networkPassphrase')
            return 'Test SDF Network ; September 2015';
          return undefined;
        }),
      } as unknown as ConfigService;

      return new StellarService(configService);
    }

    function makePlatformMockAccount(
      balance: string,
      subentry_count: number,
    ): Horizon.AccountResponse {
      return {
        ...makeMockAccount(makeBalances()),
        subentry_count,
        balances: [
          { asset_type: 'native', balance } as Horizon.HorizonApi.BalanceLine,
        ],
      } as unknown as Horizon.AccountResponse;
    }

    describe('getPlatformBalanceInfo', () => {
      it('calculates available, reserved, and minimum balances correctly', async () => {
        // (2 subentries + 2) * 0.5 XLM reserve + 1 XLM buffer = 3 XLM minimum
        // 2 subentries * 0.5 XLM reserve = 2 XLM reserved
        mockLoadAccount.mockResolvedValue(
          makePlatformMockAccount('100.0000000', 2),
        );
        service = buildServiceWithPlatformKey();

        const result = await service.getPlatformBalanceInfo();

        expect(result.available).toBe('100.0000000');
        expect(result.reserved).toBe('2.0000000');
        expect(result.minimumRequired).toBe('3.0000000');
      });

      it('handles zero subentries', async () => {
        // (0 subentries + 2) * 0.5 XLM reserve + 1 XLM buffer = 2 XLM minimum
        mockLoadAccount.mockResolvedValue(
          makePlatformMockAccount('50.0000000', 0),
        );
        service = buildServiceWithPlatformKey();

        const result = await service.getPlatformBalanceInfo();

        expect(result.available).toBe('50.0000000');
        expect(result.reserved).toBe('1.0000000');
        expect(result.minimumRequired).toBe('2.0000000');
      });
    });

    describe('checkPlatformBalance', () => {
      it('does not throw when balance is sufficient', async () => {
        // Have 10 XLM, need 3 XLM. Should be fine.
        mockLoadAccount.mockResolvedValue(
          makePlatformMockAccount('10.0000000', 2),
        );
        service = buildServiceWithPlatformKey();

        await expect(service.checkPlatformBalance()).resolves.not.toThrow();
      });

      it('does not throw when balance is exactly the minimum required', async () => {
        // Have 3 XLM, need 3 XLM. Should be fine.
        mockLoadAccount.mockResolvedValue(
          makePlatformMockAccount('3.0000000', 2),
        );
        service = buildServiceWithPlatformKey();

        await expect(service.checkPlatformBalance()).resolves.not.toThrow();
      });

      it('throws InsufficientBalanceException when balance is too low', async () => {
        // Have 2.99 XLM, need 3 XLM. Should throw.
        mockLoadAccount.mockResolvedValue(
          makePlatformMockAccount('2.9999999', 2),
        );
        service = buildServiceWithPlatformKey();

        await expect(service.checkPlatformBalance()).rejects.toThrow(
          'Platform XLM balance 2.9999999 is below the required minimum of 3.0000000',
        );
      });
    });
  });

  describe('sendPayment — XDR persistence and retry on timeout (#449)', () => {
    function buildPaymentsRepo() {
      return { update: jest.fn().mockResolvedValue({ affected: 1 }) };
    }
    function buildRetryQueue() {
      return { add: jest.fn().mockResolvedValue({}) };
    }

    beforeEach(() => {
      mockLoadAccount.mockResolvedValue(makeMockAccount(makeBalances()));
    });

    it('does not touch the payments repository when no paymentId is given', async () => {
      mockSubmitTransaction.mockResolvedValue({ hash: 'tx-hash' });
      const paymentsRepository = buildPaymentsRepo();
      const service = buildService({ paymentsRepository });

      await service.sendPayment(ESCROW_SECRET, DESTINATION, '10');

      expect(paymentsRepository.update).not.toHaveBeenCalled();
    });

    it('persists the signed XDR before submitting, and clears it on success', async () => {
      mockSubmitTransaction.mockResolvedValue({ hash: 'tx-hash' });
      const paymentsRepository = buildPaymentsRepo();
      const service = buildService({ paymentsRepository });

      const response = await service.sendPayment(
        ESCROW_SECRET,
        DESTINATION,
        '10',
        'XLM',
        undefined,
        'payment-1',
      );

      expect(response.hash).toBe('tx-hash');
      expect(paymentsRepository.update).toHaveBeenNthCalledWith(
        1,
        { id: 'payment-1' },
        { signedXdr: expect.any(String) },
      );
      expect(paymentsRepository.update).toHaveBeenNthCalledWith(
        2,
        { id: 'payment-1' },
        { signedXdr: null },
      );
    });

    it('enqueues a retry job and rethrows on a Horizon timeout, without clearing the persisted XDR', async () => {
      const timeoutError = Object.assign(new Error('timeout of 30000ms exceeded'), {
        code: 'ECONNABORTED',
      });
      mockSubmitTransaction.mockRejectedValue(timeoutError);
      const paymentsRepository = buildPaymentsRepo();
      const paymentRetryQueue = buildRetryQueue();
      const service = buildService({ paymentsRepository, paymentRetryQueue });

      await expect(
        service.sendPayment(
          ESCROW_SECRET,
          DESTINATION,
          '10',
          'XLM',
          undefined,
          'payment-2',
        ),
      ).rejects.toThrow('timeout of 30000ms exceeded');

      expect(paymentRetryQueue.add).toHaveBeenCalledWith('retry', {
        paymentId: 'payment-2',
      });
      // Only the initial persist call -- never cleared, since submission didn't succeed.
      expect(paymentsRepository.update).toHaveBeenCalledTimes(1);
      expect(paymentsRepository.update).toHaveBeenCalledWith(
        { id: 'payment-2' },
        { signedXdr: expect.any(String) },
      );
    });

    it('does not enqueue a retry for a non-timeout (definitive) submission failure', async () => {
      mockSubmitTransaction.mockRejectedValue(
        new Error('tx_bad_seq: sequence number mismatch'),
      );
      const paymentsRepository = buildPaymentsRepo();
      const paymentRetryQueue = buildRetryQueue();
      const service = buildService({ paymentsRepository, paymentRetryQueue });

      await expect(
        service.sendPayment(
          ESCROW_SECRET,
          DESTINATION,
          '10',
          'XLM',
          undefined,
          'payment-3',
        ),
      ).rejects.toThrow('tx_bad_seq');

      expect(paymentRetryQueue.add).not.toHaveBeenCalled();
    });
  });
});

describe('isHorizonTimeoutError', () => {
  it('returns true for an HTTP 408 response', () => {
    expect(isHorizonTimeoutError({ response: { status: 408 } })).toBe(true);
  });

  it('returns true for common connection-level error codes', () => {
    for (const code of ['ECONNABORTED', 'ETIMEDOUT', 'ECONNRESET', 'ENOTFOUND', 'EAI_AGAIN']) {
      expect(isHorizonTimeoutError({ code })).toBe(true);
    }
  });

  it('returns true when the message mentions a timeout', () => {
    expect(isHorizonTimeoutError({ message: 'timeout of 30000ms exceeded' })).toBe(true);
  });

  it('returns false for a definitive on-chain rejection', () => {
    expect(
      isHorizonTimeoutError({
        response: { status: 400 },
        message: 'tx_bad_seq',
      }),
    ).toBe(false);
  });

  it('returns false for null/undefined', () => {
    expect(isHorizonTimeoutError(null)).toBe(false);
    expect(isHorizonTimeoutError(undefined)).toBe(false);
  });
});