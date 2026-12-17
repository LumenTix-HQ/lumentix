import { AuditService } from '../audit/audit.service';
import { Test, TestingModule } from '@nestjs/testing';
import { AuthService } from './auth.service';
import { UsersService } from '../users/users.service';
import { JwtService } from '@nestjs/jwt';
import { ConfigService } from '@nestjs/config';
import { MailerService } from '../mailer/mailer.service';
import { getRepositoryToken } from '@nestjs/typeorm';
import { PasswordResetToken } from './entities/password-reset-token.entity';
import { RefreshToken } from './entities/refresh-token.entity';
import { WalletChallenge } from './entities/wallet-challenge.entity';
import {
  UnauthorizedException,
  ConflictException,
  BadRequestException,
} from '@nestjs/common';
import { CACHE_MANAGER } from '@nestjs/cache-manager';
import { Cache } from 'cache-manager';
import { StellarService } from '../stellar/stellar.service';
import { BruteForceService } from '../common/services/brute-force.service';
import * as bcrypt from 'bcryptjs';

const mockCompare = (result: boolean) =>
  jest
    .spyOn(
      bcrypt as {
        compare: (data: string, encrypted: string) => Promise<boolean>;
      },
      'compare',
    )
    .mockResolvedValue(result);

describe('AuthService', () => {
  let authService: AuthService;
  let auditService: any;
  let usersService: any;
  let jwtService: any;
  let mailerService: any;
  let passwordResetTokenRepository: any;
  let refreshTokenRepository: any;
  let walletChallengeRepository: any;
  let cacheManager: Cache;
  let stellarService: StellarService;
  let bruteForceService: any;

  beforeEach(async () => {
    passwordResetTokenRepository = {
      update: jest.fn(),
      create: jest.fn(),
      save: jest.fn(),
      findOne: jest.fn(),
      update: jest.fn(),
    };

    refreshTokenRepository = {
      create: jest.fn(),
      save: jest.fn(),
      findOne: jest.fn(),
      update: jest.fn(),
    };

    walletChallengeRepository = {
      create: jest.fn(),
      save: jest.fn(),
      findOne: jest.fn(),
    };

    bruteForceService = {
      recordFailedLogin: jest.fn(),
      recordFailedAttempt: jest.fn(),
      reset: jest.fn(),
      isLocked: jest.fn(),
      isLoginLocked: jest.fn(),
    };

    const module: TestingModule = await Test.createTestingModule({
      providers: [
        AuthService,
        {
          provide: UsersService,
          useValue: {
            createUser: jest.fn(),
            findByEmail: jest.fn(),
            findById: jest.fn(),
            updatePassword: jest.fn(),
            updateWallet: jest.fn(),
            update: jest.fn(),
          },
        },
        {
          provide: JwtService,
          useValue: {
            sign: jest.fn(),
          },
        },
        {
          provide: ConfigService,
          useValue: {
            get: jest.fn().mockReturnValue('http://localhost:3000'),
          },
        },
        {
          provide: AuditService,
          useValue: { log: jest.fn() },
        },
        {
          provide: MailerService,
          useValue: {
            send: jest.fn(),
          },
        },
        {
          provide: getRepositoryToken(PasswordResetToken),
          useValue: passwordResetTokenRepository,
        },
        {
          provide: getRepositoryToken(RefreshToken),
          useValue: refreshTokenRepository,
        },
        {
          provide: getRepositoryToken(WalletChallenge),
          useValue: walletChallengeRepository,
        },
        {
          provide: CACHE_MANAGER,
          useValue: {
            get: jest.fn(),
            set: jest.fn(),
            del: jest.fn(),
          },
        },
        {
          provide: StellarService,
          useValue: {
            verifySignature: jest.fn(),
          },
        },
        {
          provide: BruteForceService,
          useValue: bruteForceService,
        },
      ],
    }).compile();

    authService = module.get<AuthService>(AuthService);
    auditService = module.get(AuditService);
    usersService = module.get(UsersService);
    jwtService = module.get(JwtService);
    mailerService = module.get(MailerService);
    passwordResetTokenRepository = module.get(
      getRepositoryToken(PasswordResetToken),
    );
    refreshTokenRepository = module.get(getRepositoryToken(RefreshToken));
    walletChallengeRepository = module.get(getRepositoryToken(WalletChallenge));
    cacheManager = module.get(CACHE_MANAGER);
    stellarService = module.get(StellarService);
    bruteForceService = module.get(BruteForceService);
  });

  afterEach(() => {
    jest.restoreAllMocks();
  });

  it('should be defined', () => {
    expect(authService).toBeDefined();
  });

  describe('register', () => {
    const registerDto = {
      email: 'test@example.com',
      password: 'password123',
    } as any;

    it('should throw ConflictException if createUser throws', async () => {
      usersService.createUser.mockRejectedValue(new ConflictException());
      await expect(authService.register(registerDto)).rejects.toThrow(
        ConflictException,
      );
    });

    it('should return access token and refresh token on success', async () => {
      usersService.createUser.mockResolvedValue({ id: 'user-1', role: 'user' });
      jwtService.sign.mockReturnValue('token');
      refreshTokenRepository.create.mockReturnValue({
        id: 'uuid-1',
        token: 'hash',
      });
      refreshTokenRepository.save.mockResolvedValue({
        id: 'uuid-1',
        token: 'hash',
      });

      const result = await authService.register(registerDto);

      expect(result).toHaveProperty('access_token', 'token');
      expect(result).toHaveProperty('refresh_token');
      expect(usersService.createUser).toHaveBeenCalledWith({
        email: registerDto.email,
        password: registerDto.password,
      });
      expect(jwtService.sign).toHaveBeenCalledWith({
        sub: 'user-1',
        role: 'user',
      });
    });

    it('should ignore an attacker-supplied role during self-service registration', async () => {
      usersService.createUser.mockResolvedValue({
        id: 'user-2',
        role: 'EVENT_GOER',
      });
      jwtService.sign.mockReturnValue('token');
      refreshTokenRepository.create.mockReturnValue({
        id: 'uuid-2',
        token: 'hash',
      });
      refreshTokenRepository.save.mockResolvedValue({
        id: 'uuid-2',
        token: 'hash',
      });

      await authService.register({
        email: 'attacker@example.com',
        password: 'password123',
        role: 'ADMIN',
      } as any);

      expect(usersService.createUser).toHaveBeenCalledWith({
        email: 'attacker@example.com',
        password: 'password123',
      });
      expect(usersService.createUser).not.toHaveBeenCalledWith(
        expect.objectContaining({ role: 'ADMIN' }),
      );
    });
  });

  describe('login', () => {
    const loginDto = {
      email: 'test@example.com',
      password: 'password123',
    } as any;

    it('should throw UnauthorizedException if user not found', async () => {
      jest.spyOn(authService, 'validateUser').mockResolvedValueOnce(null);
      const user = await authService.validateUser(
        loginDto.email,
        loginDto.password,
      );
      expect(user).toBeNull();
    });

    it('should throw UnauthorizedException if password does not match', async () => {
      usersService.findByEmail.mockResolvedValue({
        id: 'user-1',
        passwordHash: 'hash',
      });
      mockCompare(false);

      await expect(
        authService.validateUser(loginDto.email, loginDto.password),
      ).resolves.toBeNull();
    });

    it('should return access token and refresh token on success', async () => {
      jwtService.sign.mockReturnValue('token');
      refreshTokenRepository.create.mockReturnValue({
        id: 'uuid-1',
        token: 'hash',
      });
      refreshTokenRepository.save.mockResolvedValue({
        id: 'uuid-1',
        token: 'hash',
      });

      const result = await authService.login({
        id: 'user-1',
        role: 'user',
        email: 'test@example.com',
      });

      expect(result).toHaveProperty('access_token', 'token');
      expect(result).toHaveProperty('refresh_token');
      expect(jwtService.sign).toHaveBeenCalledWith({
        sub: 'user-1',
        role: 'user',
      });
    });
  });

  describe('forgotPassword', () => {
    it('returns 200 when email not found', async () => {
      usersService.findByEmail.mockResolvedValue(null);

      const result = await authService.forgotPassword({
        email: 'unknown@example.com',
      });

      expect(result).toEqual({
        message:
          'If the email exists, password reset instructions have been sent.',
      });
      expect(mailerService.send).not.toHaveBeenCalled();
    });

    it('creates token and sends mail when user exists', async () => {
      const user = { id: 'user-1', email: 'user@example.com' };
      usersService.findByEmail.mockResolvedValue(user);

      passwordResetTokenRepository.create.mockReturnValue({
        userId: user.id,
        tokenHash: '',
        expiresAt: expect.any(Date),
        used: false,
      });
      passwordResetTokenRepository.save
        .mockResolvedValueOnce({
          id: 'token-1',
          userId: user.id,
          tokenHash: '',
          expiresAt: new Date(Date.now() + 3600000),
          used: false,
        })
        .mockResolvedValueOnce({
          id: 'token-1',
          userId: user.id,
          tokenHash: 'hash',
          expiresAt: new Date(Date.now() + 3600000),
          used: false,
        });

      const result = await authService.forgotPassword({
        email: 'user@example.com',
      });

      expect(result).toEqual({
        message:
          'If the email exists, password reset instructions have been sent.',
      });
      expect(passwordResetTokenRepository.create).toHaveBeenCalledWith({
        userId: user.id,
        tokenHash: '',
        expiresAt: expect.any(Date),
        used: false,
      });
      expect(mailerService.send).toHaveBeenCalledWith(
        expect.objectContaining({
          to: user.email,
          subject: 'Lumentix Password Reset',
          template: 'password-reset',
        }),
      );
    });
  });

  describe('resetPassword', () => {
    it('throws on malformed token', async () => {
      await expect(
        authService.resetPassword({
          token: 'invalid-token',
          newPassword: 'newPass123',
        }),
      ).rejects.toThrow(BadRequestException);
    });

    it('records an IP failure for an invalid token', async () => {
      await expect(
        authService.resetPassword(
          {
            token: 'invalid-token',
            newPassword: 'newPass123',
          },
          '1.2.3.4',
        ),
      ).rejects.toThrow(BadRequestException);
      expect(bruteForceService.recordFailedAttempt).toHaveBeenCalledWith(
        '1.2.3.4',
      );
    });

    it('throws on missing token entity', async () => {
      passwordResetTokenRepository.findOne.mockResolvedValue(null);
      await expect(
        authService.resetPassword({
          token: 'token-1:secret',
          newPassword: 'newPass123',
        }),
      ).rejects.toThrow(BadRequestException);
    });

    it('throws when token already used', async () => {
      passwordResetTokenRepository.findOne.mockResolvedValue({
        id: 'token-1',
        used: true,
        expiresAt: new Date(Date.now() + 3600000),
        tokenHash: 'hash',
        userId: 'user-1',
      });
      await expect(
        authService.resetPassword({
          token: 'token-1:secret',
          newPassword: 'newPass123',
        }),
      ).rejects.toThrow(BadRequestException);
    });

    it('throws when token expired', async () => {
      passwordResetTokenRepository.findOne.mockResolvedValue({
        id: 'token-1',
        used: false,
        expiresAt: new Date(Date.now() - 1000),
        tokenHash: 'hash',
        userId: 'user-1',
      });
      await expect(
        authService.resetPassword({
          token: 'token-1:secret',
          newPassword: 'newPass123',
        }),
      ).rejects.toThrow(BadRequestException);
    });

    it('resets password when token valid', async () => {
      passwordResetTokenRepository.findOne.mockResolvedValue({
        id: 'token-1',
        used: false,
        expiresAt: new Date(Date.now() + 3600000),
        tokenHash: '$2a$10$validhash',
        userId: 'user-1',
      });
      mockCompare(true);
      usersService.updatePassword.mockResolvedValue({ id: 'user-1' });

      const result = await authService.resetPassword({
        token: 'token-1:secret',
        newPassword: 'newPass123',
      });

      expect(result).toEqual({
        message: 'Password has been reset successfully.',
      });
      expect(usersService.updatePassword).toHaveBeenCalledWith(
        'user-1',
        'newPass123',
      );
      expect(passwordResetTokenRepository.save).toHaveBeenCalledWith(
        expect.objectContaining({ used: true }),
      );
      expect(refreshTokenRepository.update).toHaveBeenCalledWith(
        { userId: 'user-1', revoked: false },
        { revoked: true },
      );
      expect(auditService.log).toHaveBeenCalledWith(
        expect.objectContaining({
          action: 'PASSWORD_RESET_COMPLETED',
          userId: 'user-1',
        }),
      );
    });
  });

  describe('refresh', () => {
    it('throws on invalid token format', async () => {
      await expect(authService.refresh('invalid_format')).rejects.toThrow(
        UnauthorizedException,
      );
    });

    it('throws on invalid token', async () => {
      refreshTokenRepository.findOne.mockResolvedValue(null);
      await expect(authService.refresh('id:secret')).rejects.toThrow(
        UnauthorizedException,
      );
    });

    it('refreshes successfully', async () => {
      const expiresAt = new Date();
      expiresAt.setDate(expiresAt.getDate() + 1);

      refreshTokenRepository.findOne.mockResolvedValue({
        id: 'id',
        token: 'hash',
        tokenHash: 'hash',
        userId: 'user-1',
        expiresAt,
        revoked: false,
      });
      mockCompare(true);
      usersService.findById.mockResolvedValue({ id: 'user-1', role: 'user' });
      jwtService.sign.mockReturnValue('new_token');
      refreshTokenRepository.create.mockReturnValue({
        id: 'uuid-2',
        token: 'hash2',
      });
      refreshTokenRepository.save.mockResolvedValue({
        id: 'uuid-2',
        token: 'hash2',
      });

      const result = await authService.refresh('id:secret');
      expect(result).toHaveProperty('access_token', 'new_token');
      expect(result).toHaveProperty('refresh_token');
    });
  });

  describe('logout', () => {
    it('revokes the token', async () => {
      const expiresAt = new Date();
      expiresAt.setDate(expiresAt.getDate() + 1);
      const tokenRecord = {
        id: 'id',
        token: 'hash',
        tokenHash: 'hash',
        userId: 'user-1',
        expiresAt,
        revoked: false,
        expiresAt: new Date(Date.now() + 3600000),
      };
      refreshTokenRepository.findOne.mockResolvedValue(tokenRecord);
      mockCompare(true);

      const result = await authService.logout('user-1', 'id:secret');
      expect(result).toEqual({ message: 'Logged out successfully.' });
      expect(tokenRecord.revoked).toBe(true);
      expect(refreshTokenRepository.save).toHaveBeenCalledWith(tokenRecord);
    });
  });

  describe('wallet-challenge', () => {
    it('should generate a nonce and store it in cache', async () => {
      const userId = 'user-1';
      (stellarService as any).generateNonce = jest
        .fn()
        .mockReturnValue('nonce');
      const result = await authService.generateWalletChallenge(userId);

      expect(result).toHaveProperty('nonce');
      expect(result).toHaveProperty('message');
      expect(cacheManager.set).toHaveBeenCalledWith(
        `wallet-challenge:${userId}`,
        result.nonce,
        300,
      );
    });
  });

  describe('wallet-verify', () => {
    const userId = 'user-1';
    const nonce = 'test-nonce';
    const signature = 'test-signature';
    const publicKey = 'G...';

    const challenge = {
      id: 'challenge-1',
      userId,
      nonce,
      used: false,
      expiresAt: new Date(Date.now() + 60000),
    };

    it('should throw BadRequestException if nonce is invalid', async () => {
      (cacheManager.get as jest.Mock).mockResolvedValue('different-nonce');

      await expect(
        authService.verifyWalletChallenge(userId, nonce, signature, publicKey),
      ).rejects.toThrow(BadRequestException);
    });

    it('should throw UnauthorizedException if signature is invalid', async () => {
      (cacheManager.get as jest.Mock).mockResolvedValue(nonce);
      walletChallengeRepository.findOne.mockResolvedValue({ ...challenge });
      (stellarService.verifySignature as jest.Mock).mockReturnValue(false);

      await expect(
        authService.verifyWalletChallenge(userId, nonce, signature, publicKey),
      ).rejects.toThrow(UnauthorizedException);
    });

    it('should link wallet on valid signature', async () => {
      (cacheManager.get as jest.Mock).mockResolvedValue(nonce);
      walletChallengeRepository.findOne.mockResolvedValue({ ...challenge });
      (stellarService.verifySignature as jest.Mock).mockReturnValue(true);

      const result = await authService.verifyWalletChallenge(
        userId,
        nonce,
        signature,
        publicKey,
      );

      expect(result).toEqual({ linked: true, stellarPublicKey: publicKey });
      expect(usersService.updateWallet).toHaveBeenCalledWith(userId, publicKey);
      expect(cacheManager.del).toHaveBeenCalledWith(
        `wallet-challenge:${userId}`,
      );
    });
  });
});
