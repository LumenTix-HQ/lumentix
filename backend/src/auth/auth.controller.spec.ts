import { autoMock } from '../test-utils/auto-mock';
/* eslint-disable @typescript-eslint/unbound-method */
import { Test, TestingModule } from '@nestjs/testing';
import { UnauthorizedException } from '@nestjs/common';
import { Request } from 'express';
import { AuthController } from './auth.controller';
import { AuthService } from './auth.service';
import { UsersService } from '../users/users.service';
import { JwtService } from '@nestjs/jwt';
import { ConfigService } from '@nestjs/config';
import { MailerService } from '../mailer/mailer.service';
import { BruteForceService } from '../common/services/brute-force.service';
import { BruteForceGuard } from '../common/guards/brute-force.guard';
import { getRepositoryToken } from '@nestjs/typeorm';
import { PasswordResetToken } from './entities/password-reset-token.entity';
import { RefreshToken } from './entities/refresh-token.entity';
import { WalletChallenge } from './entities/wallet-challenge.entity';
import { AuditService } from '../audit/audit.service';
import { StellarService } from '../stellar/stellar.service';
import { CACHE_MANAGER } from '@nestjs/cache-manager';

describe('AuthController', () => {
  let controller: AuthController;
  let module: TestingModule;

  beforeEach(async () => {
    module = await Test.createTestingModule({
      controllers: [AuthController],
      providers: [
        AuthService,
        BruteForceGuard,
        {
          provide: UsersService,
          useValue: {
            findByEmail: jest.fn(),
            findById: jest.fn(),
            createUser: jest.fn(),
            updatePassword: jest.fn(),
            updateWallet: jest.fn(),
            update: jest.fn(),
          },
        },
        {
          provide: JwtService,
          useValue: {
            sign: jest.fn(),
            verify: jest.fn(),
          },
        },
        {
          provide: ConfigService,
          useValue: {
            get: jest.fn().mockReturnValue('http://localhost:3000'),
          },
        },
        {
          provide: MailerService,
          useValue: {
            send: jest.fn(),
          },
        },
        {
          provide: AuditService,
          useValue: { log: jest.fn() },
        },
        {
          provide: StellarService,
          useValue: { verifySignature: jest.fn() },
        },
        {
          provide: CACHE_MANAGER,
          useValue: { get: jest.fn(), set: jest.fn(), del: jest.fn() },
        },
        {
          provide: BruteForceService,
          useValue: {
            reset: jest.fn(),
            recordFailedAttempt: jest.fn(),
          },
        },
        {
          provide: getRepositoryToken(PasswordResetToken),
          useValue: {
            create: jest.fn(),
            save: jest.fn(),
            findOne: jest.fn(),
          },
        },
        {
          provide: getRepositoryToken(RefreshToken),
          useValue: {
            create: jest.fn(),
            save: jest.fn(),
            findOne: jest.fn(),
          },
        },
        {
          provide: getRepositoryToken(WalletChallenge),
          useValue: {
            create: jest.fn(),
            save: jest.fn(),
            findOne: jest.fn(),
          },
        },
      ],
    })
      .useMocker(autoMock)
      .compile();

    controller = module.get<AuthController>(AuthController);
  });

  it('should be defined', () => {
    expect(controller).toBeDefined();
  });

  it('should include login and register endpoints', () => {
    expect(AuthController.prototype.register).toBeDefined();
    expect(AuthController.prototype.login).toBeDefined();
  });

  it('should return tokens from the authenticated user', async () => {
    const authService = module.get<AuthService>(AuthService);
    const tokens = { access_token: 'token', refresh_token: 'refresh' };
    jest.spyOn(authService, 'login').mockResolvedValue(tokens as any);

    const request = {
      user: { id: 'user-1', email: 'x', role: 'user' },
    } as unknown as any;

    await expect(controller.login(request)).resolves.toBe(tokens);
  });

  it('should propagate an unauthorized login error', async () => {
    const authService = module.get<AuthService>(AuthService);
    jest
      .spyOn(authService, 'login')
      .mockRejectedValueOnce(new UnauthorizedException());

    const request = {
      user: { id: 'user-1', email: 'x', role: 'user' },
    } as unknown as any;

    await expect(controller.login(request)).rejects.toThrow(
      UnauthorizedException,
    );
  it('logs in the user the guard authenticated', async () => {
    const authService = module.get<AuthService>(AuthService);
    jest
      .spyOn(authService, 'login')
      .mockResolvedValue({ accessToken: 'token', refreshToken: 'refresh' } as any);

    const user = { id: 'u1' };
    const result = await controller.login({ user } as any);

    expect(authService.login).toHaveBeenCalledWith(user);
    expect(result).toEqual({ accessToken: 'token', refreshToken: 'refresh' });
  });
});
