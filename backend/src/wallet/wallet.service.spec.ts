import { Test, TestingModule } from '@nestjs/testing';
import { WalletService } from './wallet.service';
import { UsersService } from '../users/users.service';
import { StellarService } from '../stellar/stellar.service';
import { getRepositoryToken } from '@nestjs/typeorm';
import { User } from '../users/entities/user.entity';
import { UserWallet } from './entities/user-wallet.entity';
import { REDIS_CLIENT } from '../common/redis/redis.provider';
import { BadRequestException, UnauthorizedException, ConflictException } from '@nestjs/common';
import { Keypair } from '@stellar/stellar-sdk';

describe('WalletService', () => {
  let walletService: WalletService;
  let usersService: any;
  let stellarService: any;
  let usersRepository: any;
  let userWalletsRepository: any;
  let redis: any;

  beforeEach(async () => {
    const module: TestingModule = await Test.createTestingModule({
      providers: [
        WalletService,
        {
          provide: UsersService,
          useValue: { updateWallet: jest.fn() },
        },
        {
          provide: StellarService,
          useValue: { getAccount: jest.fn(), getAccountTransactions: jest.fn() },
        },
        {
          provide: getRepositoryToken(User),
          useValue: { findOne: jest.fn(), update: jest.fn() },
        },
        {
          provide: getRepositoryToken(UserWallet),
          useValue: { findOne: jest.fn(), find: jest.fn(), count: jest.fn(), create: jest.fn(), save: jest.fn(), delete: jest.fn(), remove: jest.fn(), update: jest.fn() },
        },
        {
          provide: REDIS_CLIENT,
          useValue: { set: jest.fn(), get: jest.fn(), del: jest.fn() },
        },
      ],
    }).compile();

    walletService = module.get<WalletService>(WalletService);
    usersService = module.get(UsersService);
    stellarService = module.get(StellarService);
    usersRepository = module.get(getRepositoryToken(User));
    userWalletsRepository = module.get(getRepositoryToken(UserWallet));
    redis = module.get(REDIS_CLIENT);
  });

  afterEach(() => {
    jest.restoreAllMocks();
  });

  const validKp = Keypair.random();
  const validPublicKey = validKp.publicKey();

  describe('requestChallenge', () => {
    it('should throw BadRequestException for invalid public key', async () => {
      await expect(walletService.requestChallenge('invalid')).rejects.toThrow(BadRequestException);
    });

    it('should store nonce and return message', async () => {
      const result = await walletService.requestChallenge(validPublicKey);
      expect(result.message).toContain('Sign this message to link wallet:');
      expect(redis.set).toHaveBeenCalledWith(`wallet:nonce:${validPublicKey}`, expect.any(String), 'EX', 300);
    });
  });

  describe('verifyAndLink', () => {
    const userId = 'user-1';

    it('should throw BadRequestException if invalid public key', async () => {
      await expect(walletService.verifyAndLink(userId, 'invalid', 'sig')).rejects.toThrow(BadRequestException);
    });

    it('should throw BadRequestException if no active challenge', async () => {
      redis.get.mockResolvedValue(null);
      await expect(walletService.verifyAndLink(userId, validPublicKey, 'sig')).rejects.toThrow(BadRequestException);
    });

    it('should throw UnauthorizedException if signature is invalid', async () => {
      redis.get.mockResolvedValue('nonce');
      await expect(walletService.verifyAndLink(userId, validPublicKey, 'invalid-sig')).rejects.toThrow(UnauthorizedException);
    });

    it('should throw ConflictException if public key is linked to another user', async () => {
      const nonce = 'my-nonce';
      redis.get.mockResolvedValue(nonce);

      const message = `Sign this message to link wallet: ${nonce}`;
      const validSignature = validKp.sign(Buffer.from(message)).toString('base64');

      usersRepository.findOne.mockResolvedValue({ id: 'user-2', stellarPublicKey: validPublicKey });

      await expect(walletService.verifyAndLink(userId, validPublicKey, validSignature)).rejects.toThrow(ConflictException);
    });

    it('should update and return user if successful', async () => {
      const nonce = 'my-nonce';
      redis.get.mockResolvedValue(nonce);

      const message = `Sign this message to link wallet: ${nonce}`;
      const validSignature = validKp.sign(Buffer.from(message)).toString('base64');

      usersRepository.findOne.mockResolvedValue(null);
      stellarService.getAccount.mockResolvedValue({});
      usersService.updateWallet.mockResolvedValue({ id: userId, stellarPublicKey: validPublicKey });

      const result = await walletService.verifyAndLink(userId, validPublicKey, validSignature);

      expect(result).toEqual({ id: userId, stellarPublicKey: validPublicKey });
      expect(redis.del).toHaveBeenCalledWith(`wallet:nonce:${validPublicKey}`);
      expect(usersService.updateWallet).toHaveBeenCalledWith(userId, validPublicKey);
    });
  });

  describe('verifyAndLink signature encoding', () => {
    const userId = 'user-1';
    const nonce = 'encoding-nonce';
    const message = `Sign this message to link wallet: ${nonce}`;

    beforeEach(() => {
      redis.get.mockResolvedValue(nonce);
      usersRepository.findOne.mockResolvedValue(null);
      stellarService.getAccount.mockResolvedValue({});
      userWalletsRepository.findOne.mockResolvedValue(null);
      userWalletsRepository.count.mockResolvedValue(0);
      userWalletsRepository.create.mockImplementation((w) => w);
      usersService.updateWallet.mockResolvedValue({
        id: userId,
        stellarPublicKey: validPublicKey,
      });
    });

    it('accepts a base64-encoded signature of the challenge message', async () => {
      const signature = validKp
        .sign(Buffer.from(message, 'utf8'))
        .toString('base64');

      await expect(
        walletService.verifyAndLink(userId, validPublicKey, signature),
      ).resolves.toEqual({ id: userId, stellarPublicKey: validPublicKey });
      expect(userWalletsRepository.save).toHaveBeenCalledWith(
        expect.objectContaining({
          userId,
          publicKey: validPublicKey,
          isPrimary: true,
        }),
      );
    });

    it('rejects a hex-encoded signature (base64 is the only supported encoding)', async () => {
      const signature = validKp
        .sign(Buffer.from(message, 'utf8'))
        .toString('hex');

      await expect(
        walletService.verifyAndLink(userId, validPublicKey, signature),
      ).rejects.toThrow(UnauthorizedException);
      expect(redis.del).not.toHaveBeenCalled();
    });

    it('rejects a base64 signature produced by a different key', async () => {
      const signature = Keypair.random()
        .sign(Buffer.from(message, 'utf8'))
        .toString('base64');

      await expect(
        walletService.verifyAndLink(userId, validPublicKey, signature),
      ).rejects.toThrow(UnauthorizedException);
    });
  });

  describe('getTransactionHistory', () => {
    it('should return transactions with nextCursor from Horizon', async () => {
      const mockRecords = [
        { paging_token: 'token-1', id: 'tx-1' },
        { paging_token: 'token-2', id: 'tx-2' },
      ];
      stellarService.getAccountTransactions.mockResolvedValue({ records: mockRecords });

      const result = await walletService.getTransactionHistory(validPublicKey, undefined, 10);

      expect(result).toEqual({
        transactions: mockRecords,
        nextCursor: 'token-2',
      });
      expect(stellarService.getAccountTransactions).toHaveBeenCalledWith(validPublicKey, undefined, 10);
    });

    it('should cap limit at 50', async () => {
      stellarService.getAccountTransactions.mockResolvedValue({ records: [] });

      await walletService.getTransactionHistory(validPublicKey, undefined, 100);

      expect(stellarService.getAccountTransactions).toHaveBeenCalledWith(validPublicKey, undefined, 50);
    });

    it('should return empty list and null cursor for new account', async () => {
      stellarService.getAccountTransactions.mockResolvedValue({ records: [] });

      const result = await walletService.getTransactionHistory(validPublicKey);

      expect(result).toEqual({
        transactions: [],
        nextCursor: null,
      });
    });

    it('should pass cursor to Horizon query', async () => {
      const mockRecords = [{ paging_token: 'token-3', id: 'tx-3' }];
      stellarService.getAccountTransactions.mockResolvedValue({ records: mockRecords });

      await walletService.getTransactionHistory(validPublicKey, 'cursor-token', 20);

      expect(stellarService.getAccountTransactions).toHaveBeenCalledWith(validPublicKey, 'cursor-token', 20);
    });

    it('should handle single transaction', async () => {
      const mockRecords = [{ paging_token: 'token-1', id: 'tx-1' }];
      stellarService.getAccountTransactions.mockResolvedValue({ records: mockRecords });

      const result = await walletService.getTransactionHistory(validPublicKey);

      expect(result).toEqual({
        transactions: mockRecords,
        nextCursor: 'token-1',
      });
    });
  });

  describe('WalletConnect session ownership (#1765)', () => {
    const session = (over = {}) =>
      JSON.stringify({
        userId: 'user-1',
        message: 'sign me',
        publicKey: validPublicKey,
        pairingTopic: 't',
        status: 'pending',
        ...over,
      });
    const sig = validKp.sign(Buffer.from('sign me')).toString('base64');

    it('rejects another user', async () => {
      (redis.get as jest.Mock).mockResolvedValue(session());
      await expect(
        walletService.approveWalletConnectSession('s', validPublicKey, 't', sig, 'user-2'),
      ).rejects.toThrow('not found');
    });

    it('rejects a swapped key', async () => {
      (redis.get as jest.Mock).mockResolvedValue(session());
      await expect(
        walletService.approveWalletConnectSession('s', Keypair.random().publicKey(), 't', sig, 'user-1'),
      ).rejects.toThrow('does not match');
    });

    it('rejects a missing signature', async () => {
      (redis.get as jest.Mock).mockResolvedValue(session());
      await expect(
        walletService.approveWalletConnectSession('s', validPublicKey, 't', '', 'user-1'),
      ).rejects.toThrow('Invalid signature');
    });

    it("does not disconnect another user's session", async () => {
      (redis.get as jest.Mock).mockResolvedValue(session());
      await expect(
        walletService.disconnectWalletConnectSession('s', validPublicKey, 'user-2'),
      ).rejects.toThrow('not found');
      expect(redis.del).not.toHaveBeenCalled();
    });
  });
});
