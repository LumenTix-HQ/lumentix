import {
  BadRequestException,
  Inject,
  Injectable,
  NotFoundException,
  UnauthorizedException,
} from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { Repository } from 'typeorm';
import * as crypto from 'crypto';
import * as speakeasy from 'speakeasy';
import * as QRCode from 'qrcode';
import {
  MfaMethod,
  User,
  UserMfaConfig,
} from '../../users/entities/user.entity';
import { EncryptionService } from '../../common/encryption/encryption.service';
import { MFA_SMS_SENDER, MfaSmsSender } from './mfa-sms.sender';

/** Seconds per TOTP time step (RFC 6238 default, what authenticator apps use). */
export const TOTP_STEP_SECONDS = 30;
/** Accept the previous and next step too (±30s clock drift), nothing wider. */
export const TOTP_WINDOW = 1;
export const SMS_CODE_TTL_SECONDS = 5 * 60;
/** An unconfirmed enrolment (secret shown, no code entered yet) expires. */
export const MFA_SETUP_TTL_SECONDS = 15 * 60;
export const BACKUP_CODE_COUNT = 10;

const E164 = /^\+[1-9]\d{6,14}$/;

export interface MfaStatus {
  enabled: boolean;
  method: MfaMethod | null;
  verifiedAt: string | null;
  backupCodesRemaining: number;
  setupPending: boolean;
}

/**
 * TOTP / SMS second factor for user accounts.
 *
 * Enrolment is two-step: `initiateTotpSetup` / `initiateSmsSetup` stores a
 * pending secret, `enableMfa` (enable_mfa) turns MFA on once the user proves
 * they hold it. `verifyMfaToken` (verify_mfa_token) checks a TOTP, SMS or
 * backup code for an enrolled user; `disableMfa` (disable_mfa) needs a valid
 * current code.
 */
@Injectable()
export class MfaService {
  constructor(
    @InjectRepository(User)
    private readonly userRepository: Repository<User>,
    private readonly encryptionService: EncryptionService,
    @Inject(MFA_SMS_SENDER)
    private readonly smsSender: MfaSmsSender,
  ) {}

  static isEnabled(config: UserMfaConfig | null | undefined): boolean {
    return config?.enabled === true && !!config.method;
  }

  // ─── Enrolment ──────────────────────────────────────────────────────────────

  /**
   * Start TOTP enrolment. The secret is returned here, once, so the user can
   * add it to an authenticator app; it is stored encrypted and never returned
   * again.
   */
  async initiateTotpSetup(userId: string): Promise<{
    secret: string;
    qrCode: string;
    manualEntryKey: string;
  }> {
    const user = await this.loadUser(userId);
    this.assertNotEnabled(user);

    const secret = speakeasy.generateSecret({
      name: `LumenTix (${user.email})`,
      issuer: 'LumenTix',
      length: 20,
    });
    if (!secret.otpauth_url) {
      throw new BadRequestException('Could not build the authenticator URL');
    }
    const qrCode = await QRCode.toDataURL(secret.otpauth_url);

    user.mfaConfig = {
      enabled: false,
      method: null,
      pending: {
        method: 'totp',
        totpSecret: this.encryptionService.encrypt(secret.base32),
        createdAt: new Date().toISOString(),
      },
    };
    await this.userRepository.save(user);

    return {
      secret: secret.base32,
      qrCode,
      manualEntryKey: secret.base32,
    };
  }

  /** Start SMS enrolment: store the phone number and text it a code. */
  async initiateSmsSetup(
    userId: string,
    phoneNumber: string,
  ): Promise<{ verificationCodeSent: boolean; expiresInSeconds: number }> {
    if (!E164.test(phoneNumber)) {
      throw new BadRequestException(
        'Phone number must be in E.164 format, e.g. +14155550123',
      );
    }
    const user = await this.loadUser(userId);
    this.assertNotEnabled(user);

    const code = this.generateNumericCode();
    user.mfaConfig = {
      enabled: false,
      method: null,
      pending: {
        method: 'sms',
        phoneNumber: this.encryptionService.encrypt(phoneNumber),
        createdAt: new Date().toISOString(),
      },
      smsCode: this.buildSmsCode(code),
    };
    await this.userRepository.save(user);
    await this.smsSender.send(phoneNumber, this.smsMessage(code));

    return {
      verificationCodeSent: true,
      expiresInSeconds: SMS_CODE_TTL_SECONDS,
    };
  }

  /**
   * enable_mfa: confirm the pending enrolment with a code from the
   * authenticator app (TOTP) or the SMS just sent, then turn MFA on.
   * Returns the backup codes; this is the only time they are shown.
   */
  async enableMfa(
    userId: string,
    code: string,
  ): Promise<{ method: MfaMethod; backupCodes: string[] }> {
    const user = await this.loadUser(userId);
    this.assertNotEnabled(user);

    const pending = user.mfaConfig?.pending;
    if (!pending) {
      throw new BadRequestException('No MFA setup is in progress');
    }
    if (
      Date.now() - new Date(pending.createdAt).getTime() >
      MFA_SETUP_TTL_SECONDS * 1000
    ) {
      throw new BadRequestException('MFA setup has expired; start again');
    }

    const config: UserMfaConfig = user.mfaConfig ?? {};
    let lastTotpStep: number | undefined;
    if (pending.method === 'totp') {
      const step = this.matchTotpStep(
        this.decrypt(pending.totpSecret),
        code,
        undefined,
      );
      if (step === null) {
        throw new BadRequestException('Invalid verification code');
      }
      lastTotpStep = step;
    } else if (!this.matchSmsCode(config, code)) {
      throw new BadRequestException('Invalid or expired verification code');
    }

    const backupCodes = this.generateBackupCodes();
    user.mfaConfig = {
      enabled: true,
      method: pending.method,
      totpSecret: pending.totpSecret,
      phoneNumber: pending.phoneNumber,
      backupCodes: backupCodes.map((c) => this.hashCode(c)),
      verifiedAt: new Date().toISOString(),
      lastTotpStep,
      pending: null,
      smsCode: null,
    };
    await this.userRepository.save(user);

    return { method: pending.method, backupCodes };
  }

  // ─── Verification ───────────────────────────────────────────────────────────

  /**
   * verify_mfa_token: check a second-factor code for a user with MFA on.
   * Accepts the current TOTP code (or the SMS code last sent) or an unused
   * backup code. TOTP codes and backup codes are single-use.
   */
  async verifyMfaToken(userId: string, code: string): Promise<boolean> {
    const user = await this.loadUser(userId);
    const config = user.mfaConfig;
    if (!config || !MfaService.isEnabled(config)) {
      throw new BadRequestException('MFA is not enabled for this user');
    }
    const candidate = String(code ?? '').trim();
    if (!candidate) return false;

    if (config.method === 'totp') {
      const step = this.matchTotpStep(
        this.decrypt(config.totpSecret),
        candidate,
        config.lastTotpStep,
      );
      if (step !== null) {
        config.lastTotpStep = step;
        await this.persistConfig(user, config);
        return true;
      }
    } else if (
      config.method === 'sms' &&
      this.matchSmsCode(config, candidate)
    ) {
      config.smsCode = null;
      await this.persistConfig(user, config);
      return true;
    }

    const backupHash = this.hashCode(this.normalizeBackupCode(candidate));
    const backupCodes = config.backupCodes ?? [];
    const index = backupCodes.findIndex((h) => this.safeEqual(h, backupHash));
    if (index >= 0) {
      config.backupCodes = backupCodes.filter((_, i) => i !== index);
      await this.persistConfig(user, config);
      return true;
    }
    return false;
  }

  /** Text a fresh login code to a user whose second factor is SMS. */
  async sendLoginSmsCode(userId: string): Promise<void> {
    const user = await this.loadUser(userId);
    const config = user.mfaConfig;
    if (!config || !MfaService.isEnabled(config) || config.method !== 'sms') {
      return;
    }
    const code = this.generateNumericCode();
    config.smsCode = this.buildSmsCode(code);
    await this.persistConfig(user, config);
    await this.smsSender.send(
      this.decrypt(config.phoneNumber),
      this.smsMessage(code),
    );
  }

  // ─── Management ─────────────────────────────────────────────────────────────

  /** disable_mfa: turn MFA off. Requires a valid current code. */
  async disableMfa(userId: string, code: string): Promise<void> {
    if (!(await this.verifyMfaToken(userId, code))) {
      throw new UnauthorizedException('Invalid MFA code');
    }
    const user = await this.loadUser(userId);
    user.mfaConfig = null;
    user.mfaSessions = null;
    await this.userRepository.save(user);
  }

  /** Replace all backup codes. Requires a valid current code. */
  async regenerateBackupCodes(userId: string, code: string): Promise<string[]> {
    if (!(await this.verifyMfaToken(userId, code))) {
      throw new UnauthorizedException('Invalid MFA code');
    }
    const user = await this.loadUser(userId);
    const config = user.mfaConfig ?? {};
    const backupCodes = this.generateBackupCodes();
    config.backupCodes = backupCodes.map((c) => this.hashCode(c));
    await this.persistConfig(user, config);
    return backupCodes;
  }

  /** Status for the account settings page. Never includes secrets. */
  async getMfaStatus(userId: string): Promise<MfaStatus> {
    const user = await this.loadUser(userId);
    const config = user.mfaConfig;
    const enabled = MfaService.isEnabled(config);
    return {
      enabled,
      method: enabled ? (config?.method ?? null) : null,
      verifiedAt: enabled ? (config?.verifiedAt ?? null) : null,
      backupCodesRemaining: enabled ? (config?.backupCodes?.length ?? 0) : 0,
      setupPending: !enabled && !!config?.pending,
    };
  }

  // ─── Helpers ────────────────────────────────────────────────────────────────

  private async loadUser(userId: string): Promise<User> {
    const user = await this.userRepository.findOne({ where: { id: userId } });
    if (!user) throw new NotFoundException('User not found');
    return user;
  }

  private assertNotEnabled(user: User): void {
    if (MfaService.isEnabled(user.mfaConfig)) {
      throw new BadRequestException('MFA is already enabled for this user');
    }
  }

  /** jsonb columns are only written when the object reference changes. */
  private async persistConfig(
    user: User,
    config: UserMfaConfig,
  ): Promise<void> {
    user.mfaConfig = { ...config };
    await this.userRepository.save(user);
  }

  private decrypt(value: string | undefined): string {
    if (!value) throw new UnauthorizedException('MFA secret not found');
    return this.encryptionService.decrypt(value);
  }

  /**
   * Returns the time step the code belongs to, or null when it does not
   * match. A step at or before `lastStep` is rejected so a code cannot be
   * replayed inside its validity window.
   */
  private matchTotpStep(
    secret: string,
    code: string,
    lastStep: number | undefined,
  ): number | null {
    if (!/^\d{6}$/.test(code)) return null;
    const delta = speakeasy.totp.verifyDelta({
      secret,
      encoding: 'base32',
      token: code,
      window: TOTP_WINDOW,
      step: TOTP_STEP_SECONDS,
    });
    if (!delta) return null;
    const step =
      Math.floor(Date.now() / 1000 / TOTP_STEP_SECONDS) + delta.delta;
    if (lastStep !== undefined && step <= lastStep) return null;
    return step;
  }

  private matchSmsCode(config: UserMfaConfig, code: string): boolean {
    const sms = config.smsCode;
    if (!sms || !/^\d{6}$/.test(code)) return false;
    if (new Date(sms.expiresAt).getTime() <= Date.now()) return false;
    return this.safeEqual(sms.hash, this.hashCode(code));
  }

  private buildSmsCode(code: string): { hash: string; expiresAt: string } {
    return {
      hash: this.hashCode(code),
      expiresAt: new Date(
        Date.now() + SMS_CODE_TTL_SECONDS * 1000,
      ).toISOString(),
    };
  }

  private smsMessage(code: string): string {
    return `Your LumenTix verification code is ${code}. It expires in ${SMS_CODE_TTL_SECONDS / 60} minutes.`;
  }

  private generateNumericCode(): string {
    return crypto.randomInt(0, 1_000_000).toString().padStart(6, '0');
  }

  /** 10 hex characters shown as XXXXX-XXXXX. */
  private generateBackupCodes(): string[] {
    return Array.from({ length: BACKUP_CODE_COUNT }, () => {
      const raw = crypto.randomBytes(5).toString('hex').toUpperCase();
      return `${raw.slice(0, 5)}-${raw.slice(5)}`;
    });
  }

  private normalizeBackupCode(code: string): string {
    const raw = code.replace(/[\s-]/g, '').toUpperCase();
    return raw.length === 10 ? `${raw.slice(0, 5)}-${raw.slice(5)}` : raw;
  }

  private hashCode(code: string): string {
    return crypto.createHash('sha256').update(code).digest('hex');
  }

  private safeEqual(a: string, b: string): boolean {
    const left = Buffer.from(a);
    const right = Buffer.from(b);
    return left.length === right.length && crypto.timingSafeEqual(left, right);
  }
}
