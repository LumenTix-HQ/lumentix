import { BadRequestException, UnauthorizedException } from '@nestjs/common';
import { ConfigService } from '@nestjs/config';
import * as speakeasy from 'speakeasy';
import { MfaService, TOTP_STEP_SECONDS } from './mfa.service';
import { EncryptionService } from '../../common/encryption/encryption.service';
import { LocalEncryptionProvider } from '../../common/encryption/providers/local-encryption.provider';
import { User } from '../../users/entities/user.entity';

// QR rendering is slow and not what these tests are about.
jest.mock('qrcode', () => ({
  toDataURL: jest.fn().mockResolvedValue('data:image/png;base64,QR'),
}));

describe('MfaService', () => {
  let service: MfaService;
  let user: User;
  let userRepository: { findOne: jest.Mock; save: jest.Mock };
  let smsSender: { send: jest.Mock };
  let encryption: EncryptionService;

  const totpAt = (secret: string, offsetSteps = 0) =>
    speakeasy.totp({
      secret,
      encoding: 'base32',
      time: Math.floor(Date.now() / 1000) + offsetSteps * TOTP_STEP_SECONDS,
    });

  const lastSmsCode = () => {
    const message: string = smsSender.send.mock.calls.at(-1)[1];
    return /(\d{6})/.exec(message)![1];
  };

  async function enrolTotp(): Promise<{
    secret: string;
    backupCodes: string[];
  }> {
    const { secret } = await service.initiateTotpSetup('user-1');
    const { backupCodes } = await service.enableMfa('user-1', totpAt(secret));
    return { secret, backupCodes };
  }

  beforeEach(() => {
    user = {
      id: 'user-1',
      email: 'org@example.com',
      mfaConfig: null,
      mfaSessions: null,
    } as User;
    userRepository = {
      findOne: jest.fn().mockImplementation(() => Promise.resolve(user)),
      save: jest.fn().mockImplementation((u: User) => {
        user = u;
        return Promise.resolve(u);
      }),
    };
    smsSender = { send: jest.fn().mockResolvedValue(undefined) };
    encryption = new EncryptionService(
      new LocalEncryptionProvider({
        get: () => 'test-encryption-secret',
      } as unknown as ConfigService),
    );
    service = new MfaService(userRepository as any, encryption, smsSender);
  });

  describe('TOTP enrolment (enable_mfa)', () => {
    it('stores the pending secret encrypted and keeps MFA off', async () => {
      const result = await service.initiateTotpSetup('user-1');

      expect(result.secret).toMatch(/^[A-Z2-7]+$/);
      expect(result.qrCode).toMatch(/^data:image\/png;base64,/);
      expect(user.mfaConfig?.enabled).toBe(false);
      expect(user.mfaConfig?.pending?.totpSecret).not.toEqual(result.secret);
      expect(encryption.decrypt(user.mfaConfig!.pending!.totpSecret!)).toBe(
        result.secret,
      );
    });

    it('enables MFA with a valid code and returns backup codes once', async () => {
      const { secret, backupCodes } = await enrolTotp();

      expect(backupCodes).toHaveLength(10);
      expect(user.mfaConfig).toMatchObject({ enabled: true, method: 'totp' });
      expect(user.mfaConfig?.pending).toBeNull();
      // Secret encrypted at rest, backup codes hashed.
      expect(user.mfaConfig?.totpSecret).not.toContain(secret);
      expect(user.mfaConfig?.backupCodes).not.toContain(backupCodes[0]);
    });

    it('rejects a wrong code and leaves MFA off', async () => {
      await service.initiateTotpSetup('user-1');

      await expect(service.enableMfa('user-1', '000000')).rejects.toThrow(
        BadRequestException,
      );
      expect(user.mfaConfig?.enabled).toBe(false);
    });

    it('rejects enabling without a setup in progress', async () => {
      await expect(service.enableMfa('user-1', '123456')).rejects.toThrow(
        'No MFA setup is in progress',
      );
    });

    it('rejects an expired setup', async () => {
      const { secret } = await service.initiateTotpSetup('user-1');
      user.mfaConfig!.pending!.createdAt = new Date(
        Date.now() - 60 * 60 * 1000,
      ).toISOString();

      await expect(service.enableMfa('user-1', totpAt(secret))).rejects.toThrow(
        'expired',
      );
    });

    it('refuses to start a new setup while MFA is on', async () => {
      await enrolTotp();

      await expect(service.initiateTotpSetup('user-1')).rejects.toThrow(
        BadRequestException,
      );
    });

    it('never exposes secrets in the status', async () => {
      await enrolTotp();

      const status = await service.getMfaStatus('user-1');

      expect(status).toEqual({
        enabled: true,
        method: 'totp',
        verifiedAt: expect.any(String),
        backupCodesRemaining: 10,
        setupPending: false,
      });
    });
  });

  describe('verifyMfaToken (verify_mfa_token)', () => {
    it('accepts a code from the next time step', async () => {
      const { secret } = await enrolTotp();

      await expect(
        service.verifyMfaToken('user-1', totpAt(secret, 1)),
      ).resolves.toBe(true);
    });

    it('rejects a code outside the ±1 step window', async () => {
      const { secret } = await enrolTotp();

      await expect(
        service.verifyMfaToken('user-1', totpAt(secret, 3)),
      ).resolves.toBe(false);
    });

    it('rejects a replayed TOTP code', async () => {
      const { secret } = await enrolTotp();
      const code = totpAt(secret, 1);

      await expect(service.verifyMfaToken('user-1', code)).resolves.toBe(true);
      await expect(service.verifyMfaToken('user-1', code)).resolves.toBe(false);
    });

    it('accepts each backup code once', async () => {
      const { backupCodes } = await enrolTotp();
      const code = backupCodes[0].replace('-', '').toLowerCase();

      await expect(service.verifyMfaToken('user-1', code)).resolves.toBe(true);
      await expect(service.verifyMfaToken('user-1', code)).resolves.toBe(false);
      expect(user.mfaConfig?.backupCodes).toHaveLength(9);
    });

    it('throws when MFA is not enabled', async () => {
      await expect(service.verifyMfaToken('user-1', '123456')).rejects.toThrow(
        BadRequestException,
      );
    });
  });

  describe('SMS', () => {
    it('only enables after the texted code is entered', async () => {
      await service.initiateSmsSetup('user-1', '+14155550123');

      expect(smsSender.send).toHaveBeenCalledWith(
        '+14155550123',
        expect.stringMatching(/\d{6}/),
      );
      expect(user.mfaConfig?.enabled).toBe(false);
      expect(user.mfaConfig?.pending?.phoneNumber).not.toContain('4155550123');

      await service.enableMfa('user-1', lastSmsCode());

      expect(user.mfaConfig).toMatchObject({ enabled: true, method: 'sms' });
    });

    it('rejects a phone number that is not E.164', async () => {
      await expect(
        service.initiateSmsSetup('user-1', '4155550123'),
      ).rejects.toThrow(BadRequestException);
    });

    it('does not accept an arbitrary 6-digit code', async () => {
      await service.initiateSmsSetup('user-1', '+14155550123');
      const wrong = lastSmsCode() === '111111' ? '222222' : '111111';

      await expect(service.enableMfa('user-1', wrong)).rejects.toThrow(
        BadRequestException,
      );
    });

    it('verifies a login code once and rejects it after expiry', async () => {
      await service.initiateSmsSetup('user-1', '+14155550123');
      await service.enableMfa('user-1', lastSmsCode());

      await service.sendLoginSmsCode('user-1');
      const code = lastSmsCode();
      await expect(service.verifyMfaToken('user-1', code)).resolves.toBe(true);
      await expect(service.verifyMfaToken('user-1', code)).resolves.toBe(false);

      await service.sendLoginSmsCode('user-1');
      user.mfaConfig!.smsCode!.expiresAt = new Date(
        Date.now() - 1000,
      ).toISOString();
      await expect(
        service.verifyMfaToken('user-1', lastSmsCode()),
      ).resolves.toBe(false);
    });
  });

  describe('disableMfa (disable_mfa)', () => {
    it('requires a valid current code', async () => {
      await enrolTotp();

      await expect(service.disableMfa('user-1', '000000')).rejects.toThrow(
        UnauthorizedException,
      );
      expect(user.mfaConfig?.enabled).toBe(true);
    });

    it('clears the configuration with a valid code', async () => {
      const { secret } = await enrolTotp();

      await service.disableMfa('user-1', totpAt(secret, 1));

      expect(user.mfaConfig).toBeNull();
      await expect(service.getMfaStatus('user-1')).resolves.toMatchObject({
        enabled: false,
      });
    });
  });

  describe('regenerateBackupCodes', () => {
    it('replaces the codes after a valid code', async () => {
      const { secret, backupCodes } = await enrolTotp();

      const fresh = await service.regenerateBackupCodes(
        'user-1',
        totpAt(secret, 1),
      );

      expect(fresh).toHaveLength(10);
      await expect(
        service.verifyMfaToken('user-1', backupCodes[0]),
      ).resolves.toBe(false);
      await expect(service.verifyMfaToken('user-1', fresh[0])).resolves.toBe(
        true,
      );
    });
  });
});
