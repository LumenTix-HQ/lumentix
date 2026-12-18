import {
  BadRequestException,
  Inject,
  Injectable,
  Logger,
  UnauthorizedException,
} from '@nestjs/common';
import { CACHE_MANAGER } from '@nestjs/cache-manager';
import { Cache } from 'cache-manager';
import { ConfigService } from '@nestjs/config';
import { JwtService } from '@nestjs/jwt';
import { InjectRepository } from '@nestjs/typeorm';
import { LessThan, Repository } from 'typeorm';
import { Cron, CronExpression } from '@nestjs/schedule';
import * as bcrypt from 'bcryptjs';
import * as crypto from 'crypto';
import { UsersService } from '../users/users.service';
import { UserStatus } from '../users/enums/user-status.enum';
import { AuditService } from '../audit/audit.service';
import { AuditAction } from '../audit/entities/audit-log.entity';
import { PasswordResetToken } from './entities/password-reset-token.entity';
import { RefreshToken } from './entities/refresh-token.entity';
import { WalletChallenge } from './entities/wallet-challenge.entity';
import { RegisterDto } from './dto/register.dto';
import { ForgotPasswordDto } from './dto/forgot-password.dto';
import { ResetPasswordDto } from './dto/reset-password.dto';
import { MailerService } from '../mailer/mailer.service';
import { StellarService } from '../stellar/stellar.service';
import { BruteForceService } from '../common/services/brute-force.service';
import { MfaService } from './mfa/mfa.service';
import { MfaMethod, UserMfaConfig } from '../users/entities/user.entity';

const SALT = 10;
const REFRESH_TTL_DAYS = 30;
/** Lifetime of the challenge token returned by a login that still needs MFA. */
export const MFA_CHALLENGE_TTL_SECONDS = 5 * 60;
export const MFA_CHALLENGE_TYPE = 'mfa_challenge';

export interface AuthTokens {
  access_token: string;
  refresh_token: string;
}

/** Returned instead of tokens when the account has MFA enabled. */
export interface MfaChallenge {
  mfa_required: true;
  mfa_token: string;
  mfa_method: MfaMethod;
  expires_in: number;
}

export type LoginResult = AuthTokens | MfaChallenge;

@Injectable()
export class AuthService {
  private readonly logger = new Logger(AuthService.name);

  constructor(
    private readonly usersService: UsersService,
    private readonly jwtService: JwtService,
    private readonly configService: ConfigService,
    private readonly mailerService: MailerService,
    private readonly auditService: AuditService,
    private readonly stellarService: StellarService,
    private readonly bruteForceService: BruteForceService,
    private readonly mfaService: MfaService,
    @InjectRepository(PasswordResetToken)
    private readonly passwordResetTokenRepository: Repository<PasswordResetToken>,
    @InjectRepository(RefreshToken)
    private readonly refreshTokenRepository: Repository<RefreshToken>,
    @InjectRepository(WalletChallenge)
    private readonly walletChallengeRepository: Repository<WalletChallenge>,
    @Inject(CACHE_MANAGER) private readonly cacheManager: Cache,
  ) {}

  async register(
    dto: RegisterDto,
  ): Promise<{ access_token: string; refresh_token: string }> {
    // Self-service registration must never let the caller choose their role:
    // `createUser` defaults to the least-privileged EVENT_GOER role. Privileged
    // roles can only be assigned by an admin through the guarded POST /users.
    const user = await this.usersService.createUser({
      email: dto.email,
      password: dto.password,
    });
    const { access_token } = this.signToken(
      (user as any).id,
      (user as any).role,
    );
    const refresh_token = await this.issueRefreshToken((user as any).id);
    return { access_token, refresh_token };
  }

  /**
   * Validates email/password credentials for the local strategy. Returns the
   * user without its password hash, or null when the credentials are wrong.
   * Blocked and deleted accounts are rejected with 401.
   */
  async validateUser(
    email: string,
    password: string,
  ): Promise<{
    id: string;
    email: string;
    role: string;
    mfaConfig?: UserMfaConfig | null;
  } | null> {
    const user = await this.usersService.findByEmail(email);
    if (!user || !user.passwordHash) return null;

    const matches = await bcrypt.compare(password, user.passwordHash);
    if (!matches) return null;

    if (user.status === UserStatus.BLOCKED) {
      throw new UnauthorizedException('User account is blocked.');
    }
    if ((user as any).deletedAt) {
      throw new UnauthorizedException('User account is deleted.');
    }

    return {
      id: user.id,
      email: user.email,
      role: user.role,
      mfaConfig: user.mfaConfig,
    };
  }

  async getProfile(userId: string) {
    return this.usersService.findById(userId);
  }

  /**
   * First-factor login. Accounts with MFA enabled get a short-lived
   * `mfa_token` instead of tokens; exchange it with a code at
   * POST /auth/mfa/verify-token (see `verifyMfaLogin`).
   */
  async login(user: any): Promise<LoginResult> {
    if (user.googleId) {
      return this.findOrCreateGoogleUser(user);
    }
    return this.completeFirstFactor(user);
  }

  /**
   * Second step of an MFA login: exchange the challenge token and a valid
   * TOTP / SMS / backup code for tokens. Wrong codes count towards a
   * per-account lock (BruteForceService), so a challenge cannot be brute
   * forced across many requests.
   */
  async verifyMfaLogin(
    mfaToken: string,
    code: string,
    ip?: string,
  ): Promise<AuthTokens> {
    let payload: { sub?: string; typ?: string };
    try {
      payload = this.jwtService.verify(mfaToken, {
        secret: this.mfaChallengeSecret(),
      });
    } catch {
      throw new UnauthorizedException('Invalid or expired MFA challenge.');
    }
    if (payload?.typ !== MFA_CHALLENGE_TYPE || !payload.sub) {
      throw new UnauthorizedException('Invalid or expired MFA challenge.');
    }

    const subject = AuthService.mfaSubject(payload.sub);
    if (await this.bruteForceService.isLocked(subject)) {
      throw new UnauthorizedException(
        'Too many invalid MFA codes. Try again later.',
      );
    }

    const user = await this.usersService.findById(payload.sub);
    if (user.status === UserStatus.BLOCKED || (user as any).deletedAt) {
      throw new UnauthorizedException('Account is not active.');
    }

    const valid = await this.mfaService.verifyMfaToken(user.id, code);
    if (!valid) {
      await this.bruteForceService.recordFailedAttempt(subject);
      if (ip) await this.bruteForceService.recordFailedAttempt(ip);
      throw new UnauthorizedException('Invalid MFA code.');
    }

    await this.bruteForceService.reset(subject);
    return this.issueTokens(user.id, user.role, true);
  }

  /**
   * Called right after a user turns MFA on. Revokes every refresh token
   * issued before enrolment, so all remaining sessions of an MFA account
   * were opened with the second factor, and returns an MFA-verified session.
   */
  async startMfaVerifiedSession(userId: string): Promise<AuthTokens> {
    const user = await this.usersService.findById(userId);
    await this.refreshTokenRepository.update(
      { userId, revoked: false },
      { revoked: true },
    );
    return this.issueTokens(user.id, user.role, true);
  }

  async refresh(rawToken: string): Promise<AuthTokens> {
    const record = await this.findValidRefreshToken(rawToken);
    record.revoked = true;
    await this.refreshTokenRepository.save(record);
    const user = await this.usersService.findById(record.userId);
    if (
      !user ||
      (user as any).status === 'blocked' ||
      (user as any).deletedAt
    ) {
      throw new UnauthorizedException('Account is not active.');
    }
    // Refresh tokens of an MFA account are only minted after the second
    // factor (verifyMfaLogin / startMfaVerifiedSession), so the refreshed
    // access token keeps the `mfa` claim.
    return this.issueTokens(
      record.userId,
      (user as any).role,
      MfaService.isEnabled((user as any).mfaConfig),
    );
  }

  async logout(userId: string, rawToken: string): Promise<{ message: string }> {
    const record = await this.findValidRefreshToken(rawToken);
    if (record.userId !== userId) throw new UnauthorizedException();
    record.revoked = true;
    await this.refreshTokenRepository.save(record);
    return { message: 'Logged out successfully.' };
  }

  async forgotPassword(dto: ForgotPasswordDto): Promise<{ message: string }> {
    const user = await this.usersService.findByEmail(dto.email);
    if (!user)
      return {
        message:
          'If the email exists, password reset instructions have been sent.',
      };

    // Invalidate all previous unused tokens for this user (single active token policy)
    await this.passwordResetTokenRepository.update(
      { userId: user.id, used: false },
      { used: true },
    );

    const rawSecret = crypto.randomBytes(32).toString('hex');
    const token = this.passwordResetTokenRepository.create({
      userId: user.id,
      tokenHash: '',
      expiresAt: new Date(Date.now() + 3600000),
      used: false,
    });
    const saved = await this.passwordResetTokenRepository.save(token);
    saved.tokenHash = await bcrypt.hash(rawSecret, SALT);
    await this.passwordResetTokenRepository.save(saved);

    const rawToken = `${saved.id}:${rawSecret}`;
    const base = this.configService.get<string>(
      'FRONTEND_URL',
      'http://localhost:3000',
    );
    const resetUrl = `${base}/reset-password?token=${encodeURIComponent(rawToken)}`;
    await this.mailerService.send({
      to: user.email,
      subject: 'Lumentix Password Reset',
      template: 'password-reset',
      context: { resetUrl },
    });
    return {
      message:
        'If the email exists, password reset instructions have been sent.',
    };
  }

  async resetPassword(
    dto: ResetPasswordDto,
    ip?: string,
  ): Promise<{ message: string }> {
    const [tokenId, secret] = dto.token.split(':');
    if (!tokenId || !secret) {
      await this.recordResetPasswordFailure(ip);
      throw new BadRequestException('Invalid password reset token.');
    }
    const record = await this.passwordResetTokenRepository.findOne({
      where: { id: tokenId },
    });
    if (!record) {
      await this.recordResetPasswordFailure(ip);
      throw new BadRequestException('Invalid password reset token.');
    }
    if (record.used) {
      await this.recordResetPasswordFailure(ip);
      throw new BadRequestException(
        'Password reset token has already been used.',
      );
    }
    if (record.expiresAt.getTime() <= Date.now()) {
      await this.recordResetPasswordFailure(ip);
      throw new BadRequestException('Password reset token has expired.');
    }
    if (!(await bcrypt.compare(secret, record.tokenHash))) {
      await this.recordResetPasswordFailure(ip);
      throw new BadRequestException('Invalid password reset token.');
    }
    await this.usersService.updatePassword(record.userId, dto.newPassword);
    record.used = true;
    await this.passwordResetTokenRepository.save(record);
    await this.refreshTokenRepository.update(
      { userId: record.userId, revoked: false },
      { revoked: true },
    );
    await this.auditService.log({
      action: AuditAction.PASSWORD_RESET_COMPLETED,
      userId: record.userId,
      resourceId: record.userId,
      meta: { reason: 'password_reset' },
    });
    if (ip) {
      await this.bruteForceService.reset(ip);
    }
    return { message: 'Password has been reset successfully.' };
  }

  private async recordResetPasswordFailure(ip?: string): Promise<void> {
    if (ip) {
      await this.bruteForceService.recordFailedAttempt(ip);
    }
  }

  async findOrCreateGoogleUser(googleUser: {
    googleId: string;
    email: string;
    displayName?: string;
  }): Promise<LoginResult> {
    let user = await this.usersService.findByGoogleId(googleUser.googleId);
    if (!user) {
      user = await this.usersService.findByEmail(googleUser.email);
      if (user) {
        await this.usersService.updateGoogleId(user.id, googleUser.googleId);
      } else {
        user = await this.usersService.createGoogleUser({
          email: googleUser.email,
          googleId: googleUser.googleId,
          displayName: googleUser.displayName,
        });
      }
    }
    return this.completeFirstFactor(user as any);
  }

  // ─── Wallet Challenge ──────────────────────────────────────────────────────

  async generateWalletChallenge(
    userId: string,
  ): Promise<{ nonce: string; message: string }> {
    const nonce = this.stellarService.generateNonce();
    const message = `Sign this message to link your Stellar wallet to Lumentix.\nNonce: ${nonce}`;

    const challenge = this.walletChallengeRepository.create({
      userId,
      nonce,
      used: false,
      expiresAt: new Date(Date.now() + 5 * 60 * 1000), // 5 minutes
    });
    await this.walletChallengeRepository.save(challenge);

    await this.cacheManager.set(`wallet-challenge:${userId}`, nonce, 300);
    return { nonce, message };
  }

  async verifyWalletChallenge(
    userId: string,
    nonce: string,
    signature: string,
    publicKey: string,
  ): Promise<{ linked: boolean; stellarPublicKey: string }> {
    const storedNonce = await this.cacheManager.get<string>(
      `wallet-challenge:${userId}`,
    );
    if (storedNonce !== nonce) {
      throw new BadRequestException(
        'Invalid or expired nonce. Please request a new one.',
      );
    }

    // Check for nonce reuse via the WalletChallenge entity
    const challenge = await this.walletChallengeRepository.findOne({
      where: { userId, nonce },
    });

    if (!challenge) {
      throw new BadRequestException(
        'Invalid or expired nonce. Please request a new one.',
      );
    }

    if (challenge.used) {
      await this.auditService.log({
        action: AuditAction.WALLET_NONCE_REPLAY,
        userId,
        resourceId: challenge.id,
        meta: {
          reason: 'Nonce reuse attempt detected',
          publicKey,
          nonce,
        },
      });
      throw new BadRequestException(
        'This nonce has already been used. Please request a new challenge.',
      );
    }

    const message = `Sign this message to link your Stellar wallet to Lumentix.\nNonce: ${nonce}`;
    const isValid = this.stellarService.verifySignature(
      publicKey,
      signature,
      message,
    );
    if (!isValid) {
      throw new UnauthorizedException('Invalid signature. Please try again.');
    }

    // Mark the nonce as used to prevent replay
    challenge.used = true;
    await this.walletChallengeRepository.save(challenge);

    await this.usersService.updateWallet(userId, publicKey);
    await this.cacheManager.del(`wallet-challenge:${userId}`);

    await this.auditService.log({
      action: AuditAction.WALLET_LINKED,
      userId,
      resourceId: userId,
      meta: { publicKey },
    });

    return { linked: true, stellarPublicKey: publicKey };
  }

  // ─── Wallet-based login (unauthenticated) ─────────────────────────────────

  async requestWalletChallenge(
    publicKey: string,
  ): Promise<{ nonce: string; accountAddress: string }> {
    const nonce = crypto.randomBytes(32).toString('hex');
    const expiresAt = new Date(Date.now() + 5 * 60 * 1000);

    await this.walletChallengeRepository.save(
      this.walletChallengeRepository.create({
        userId: publicKey,
        nonce,
        expiresAt,
        used: false,
      }),
    );

    return { nonce, accountAddress: publicKey };
  }

  async walletLogin(
    publicKey: string,
    nonce: string,
    signature: string,
    ip?: string,
  ): Promise<LoginResult> {
    const challenge = await this.walletChallengeRepository.findOne({
      where: { nonce, used: false },
    });
    if (!challenge) {
      if (ip) await this.bruteForceService.recordFailedAttempt(ip);
      throw new BadRequestException(
        'Invalid or expired challenge. Please request a new one.',
      );
    }
    if (challenge.expiresAt.getTime() <= Date.now()) {
      if (ip) await this.bruteForceService.recordFailedAttempt(ip);
      throw new BadRequestException('Challenge has expired.');
    }

    const message = nonce;
    const isValid = this.stellarService.verifySignature(
      publicKey,
      signature,
      message,
    );
    if (!isValid) {
      if (ip) await this.bruteForceService.recordFailedAttempt(ip);
      throw new UnauthorizedException('Invalid Stellar signature.');
    }

    challenge.used = true;
    await this.walletChallengeRepository.save(challenge);

    let user = await this.usersService.findByStellarPublicKey(publicKey);
    if (!user) {
      user = await this.usersService.createWalletUser(publicKey);
    }

    if (ip) await this.bruteForceService.reset(ip);
    return this.completeFirstFactor(user as any);
  }

  // ─── Password reset token cleanup ──────────────────────────────────────────

  @Cron(CronExpression.EVERY_HOUR)
  async cleanupExpiredPasswordResetTokens(): Promise<void> {
    const result = await this.passwordResetTokenRepository.delete({
      used: true,
    });
    const expiredResult = await this.passwordResetTokenRepository.delete({
      expiresAt: LessThan(new Date()),
    });
    const total = (result.affected ?? 0) + (expiredResult.affected ?? 0);
    if (total > 0) {
      this.logger.log(`Cleaned up ${total} password-reset tokens`);
    }
  }

  // ─── Email Verification ─────────────────────────────────────────────────────

  async sendVerificationEmail(userId: string): Promise<void> {
    const user = await this.usersService.findById(userId);
    if (!user) throw new BadRequestException('User not found');
    if (user.emailVerified)
      throw new BadRequestException('Email is already verified');

    const rawToken = crypto.randomBytes(32).toString('hex');
    const tokenHash = await bcrypt.hash(rawToken, SALT);
    const expiresAt = new Date(Date.now() + 24 * 60 * 60 * 1000);

    await this.usersService.update(userId, {
      emailVerificationToken: tokenHash,
      emailVerificationTokenExpiresAt: expiresAt,
    });

    const baseUrl = this.configService.get<string>(
      'FRONTEND_URL',
      'http://localhost:3000',
    );
    const verifyUrl = `${baseUrl}/verify-email?token=${encodeURIComponent(rawToken)}&userId=${encodeURIComponent(userId)}`;

    await this.mailerService.send({
      to: user.email,
      subject: 'Verify your Lumentix email address',
      template: 'email-verification',
      context: { verifyUrl },
    });
  }

  async verifyEmail(
    userId: string,
    rawToken: string,
  ): Promise<{ verified: boolean }> {
    const user = await this.usersService.findById(userId);
    if (!user) throw new BadRequestException('User not found');
    if (user.emailVerified) return { verified: true };

    if (!user.emailVerificationToken || !user.emailVerificationTokenExpiresAt) {
      throw new BadRequestException(
        'No verification token found. Request a new one.',
      );
    }
    if (user.emailVerificationTokenExpiresAt.getTime() <= Date.now()) {
      throw new BadRequestException(
        'Verification token has expired. Request a new one.',
      );
    }

    const isValid = await bcrypt.compare(rawToken, user.emailVerificationToken);
    if (!isValid) throw new BadRequestException('Invalid verification token.');

    await this.usersService.update(userId, {
      emailVerified: true,
      emailVerificationToken: null,
      emailVerificationTokenExpiresAt: null,
    });

    return { verified: true };
  }

  /** Resend a verification email by address. Never reveals whether the address is registered. */
  async resendVerification(email: string): Promise<{ message: string }> {
    const message =
      'If the email exists and is not yet verified, a new verification email has been sent.';
    const user = await this.usersService.findByEmail(email);
    if (!user || user.emailVerified) return { message };
    await this.sendVerificationEmail(user.id);
    return { message };
  }

  async resendVerificationEmail(userId: string): Promise<void> {
    const user = await this.usersService.findById(userId);
    if (!user) throw new BadRequestException('User not found');
    if (user.emailVerified)
      throw new BadRequestException('Email is already verified');
    await this.sendVerificationEmail(userId);
  }

  // ─── Private helpers ────────────────────────────────────────────────────────

  /** Brute-force subject for wrong MFA codes on one account. */
  static mfaSubject(userId: string): string {
    return `mfa:${userId}`;
  }

  /**
   * Issue tokens, or an MFA challenge when the account has MFA enabled.
   * Every first-factor path (password, Google, wallet) goes through here.
   */
  private async completeFirstFactor(user: {
    id: string;
    role: string;
    mfaConfig?: UserMfaConfig | null;
  }): Promise<LoginResult> {
    if (MfaService.isEnabled(user.mfaConfig)) {
      return this.issueMfaChallenge(user.id, user.mfaConfig!.method!);
    }
    return this.issueTokens(user.id, user.role);
  }

  private async issueMfaChallenge(
    userId: string,
    method: MfaMethod,
  ): Promise<MfaChallenge> {
    // Signed with a secret derived from JWT_SECRET, so JwtStrategy can never
    // accept a challenge token as an access token.
    const mfa_token = this.jwtService.sign(
      { sub: userId, typ: MFA_CHALLENGE_TYPE },
      {
        secret: this.mfaChallengeSecret(),
        expiresIn: MFA_CHALLENGE_TTL_SECONDS,
      },
    );
    if (method === 'sms') {
      await this.mfaService.sendLoginSmsCode(userId);
    }
    return {
      mfa_required: true,
      mfa_token,
      mfa_method: method,
      expires_in: MFA_CHALLENGE_TTL_SECONDS,
    };
  }

  private mfaChallengeSecret(): string {
    const secret = this.configService.get<string>('JWT_SECRET');
    if (!secret) throw new Error('JWT_SECRET is not configured');
    return `${secret}:${MFA_CHALLENGE_TYPE}`;
  }

  private async issueTokens(
    userId: string,
    role: string,
    mfaVerified = false,
  ): Promise<AuthTokens> {
    const { access_token } = this.signToken(userId, role, mfaVerified);
    const refresh_token = await this.issueRefreshToken(userId);
    return { access_token, refresh_token };
  }

  private signToken(
    userId: string,
    role: string,
    mfaVerified = false,
  ): { access_token: string } {
    const payload = mfaVerified
      ? { sub: userId, role, mfa: true }
      : { sub: userId, role };
    return { access_token: this.jwtService.sign(payload) };
  }

  private async issueRefreshToken(userId: string): Promise<string> {
    const raw = crypto.randomBytes(48).toString('hex');
    const tokenHash = await bcrypt.hash(raw, SALT);
    const expiresAt = new Date(Date.now() + REFRESH_TTL_DAYS * 86400000);
    const saved = await this.refreshTokenRepository.save(
      this.refreshTokenRepository.create({
        userId,
        tokenHash,
        expiresAt,
        revoked: false,
      }),
    );
    return `${saved.id}:${raw}`;
  }

  /**
   * Parses an `id:secret` refresh token, verifies it is not revoked or expired.
   *
   * Replay attack detection: if the token is already marked revoked, all active
   * sessions for that user are revoked and an audit record is written before
   * throwing — this limits the blast radius of a stolen refresh token.
   */
  private async findValidRefreshToken(rawToken: string): Promise<RefreshToken> {
    const [tokenId, secret] = rawToken.split(':');
    if (!tokenId || !secret)
      throw new UnauthorizedException('Invalid refresh token.');

    const record = await this.refreshTokenRepository.findOne({
      where: { id: tokenId },
    });
    if (!record) throw new UnauthorizedException('Invalid refresh token.');

    if (record.revoked) {
      await this.refreshTokenRepository.update(
        { userId: record.userId, revoked: false },
        { revoked: true },
      );
      await this.auditService.log({
        action: AuditAction.SUSPICIOUS_REFRESH_REPLAY,
        userId: record.userId,
        resourceId: tokenId,
        meta: { reason: 'Revoked refresh token was replayed' },
      });
      throw new UnauthorizedException(
        'Session invalidated due to suspicious activity. Please log in again.',
      );
    }

    if (record.expiresAt.getTime() <= Date.now()) {
      throw new UnauthorizedException('Refresh token has expired.');
    }

    const isValid = await bcrypt.compare(secret, record.tokenHash);
    if (!isValid) throw new UnauthorizedException('Invalid refresh token.');

    return record;
  }
}
