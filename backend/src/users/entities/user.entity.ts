import {
  Entity,
  PrimaryGeneratedColumn,
  Column,
  CreateDateColumn,
  UpdateDateColumn,
  Index,
} from 'typeorm';
import { Exclude } from 'class-transformer';
import { UserRole } from '../enums/user-role.enum';
import { UserStatus } from '../enums/user-status.enum';

export type MfaMethod = 'totp' | 'sms';

export interface UserMfaConfig {
  enabled?: boolean;
  method?: MfaMethod | null;
  totpSecret?: string;
  phoneNumber?: string;
  backupCodes?: string[];
  verifiedAt?: string;
  lastTotpStep?: number;
  pending?: {
    method: MfaMethod;
    totpSecret?: string;
    phoneNumber?: string;
    createdAt: string;
  } | null;
  smsCode?: { hash: string; expiresAt: string } | null;
}

@Entity('users')
export class User {
  @PrimaryGeneratedColumn('uuid')
  id: string;

  @Index()
  @Column({ unique: true })
  email: string;

  @Exclude()
  @Column()
  passwordHash: string;

  @Column({
    type: 'enum',
    enum: UserRole,
    default: UserRole.EVENT_GOER,
  })
  role: UserRole;

  @Column({
    type: 'enum',
    enum: UserStatus,
    default: UserStatus.ACTIVE,
  })
  status: UserStatus;

  @Column({ nullable: true, type: 'varchar', unique: true })
  @Exclude()
  googleId: string | null;

  @Column({ nullable: true, type: 'varchar' })
  stellarPublicKey: string | null;

  /**
   * JSONB map of currency code → balance amount.
   * e.g. { "XLM": 1500.50, "USDC": 250.00 }
   * Populated and updated by the reconciliation job after confirmed payments/refunds.
   */
  @Column({ type: 'jsonb', nullable: true, default: null })
  balances: Record<string, number> | null;

  /**
   * Set by the reconciliation job each time it writes to `balances`.
   */
  @Column({ type: 'timestamptz', nullable: true, default: null })
  balancesUpdatedAt: Date | null;

  @Column({ default: false })
  emailOptOut: boolean;

  @Column({
    type: 'jsonb',
    default: {
      ticketIssued: true,
      paymentFailed: true,
      eventCancelled: true,
      sponsorConfirmed: true,
      eventCompleted: true,
    },
  })
  notificationPreferences: Record<string, boolean>;

  /**
   * User's refund preferences.
   * Default: full refunds preferred, immediate processing, no store credit.
   */
  @Column({
    type: 'jsonb',
    default: {
      preferFullRefund: true,
      preferInstantProcessing: true,
      acceptStoreCredit: false,
      acceptVouchers: true,
      minRefundAmount: null,
    },
    nullable: true,
  })
  refundPreferences: {
    preferFullRefund?: boolean;
    preferInstantProcessing?: boolean;
    acceptStoreCredit?: boolean;
    acceptVouchers?: boolean;
    minRefundAmount?: number | null;
  } | null;

  /**
   * Per-channel, per-category notification opt-in/out.
   * Shape: { push: { <category>: boolean }, email: {...}, sms: {...}, in_app: {...} }
   * A missing category for a channel defaults to enabled.
   */
  @Column({
    type: 'jsonb',
    default: { push: {}, email: {}, sms: {}, in_app: {} },
  })
  channelNotificationPreferences: Record<string, Record<string, boolean>>;

  /**
   * Quiet hours during which non-critical notifications are suppressed.
   * `start`/`end` are "HH:mm" in the given IANA `timezone`; an overnight
   * range (start > end) wraps past midnight.
   */
  @Column({
    type: 'jsonb',
    default: { enabled: false, start: '22:00', end: '08:00', timezone: 'UTC' },
  })
  quietHours: { enabled: boolean; start: string; end: string; timezone: string };

  @CreateDateColumn()
  createdAt: Date;

  @UpdateDateColumn()
  updatedAt: Date;

  @Column({ default: false })
  emailVerified: boolean;

  @Column({ nullable: true, type: 'varchar' })
  @Exclude()
  emailVerificationToken: string | null;

  @Column({ nullable: true, type: 'timestamptz' })
  @Exclude()
  emailVerificationTokenExpiresAt: Date | null;

  @Column({ type: 'timestamptz', nullable: true, default: null })
  deletedAt: Date | null;

  @Column({ nullable: true })
  displayName: string;

  @Column({ nullable: true })
  logoUrl: string;

  /**
   * MFA configuration (see MfaService). Secrets never leave the server:
   * - totpSecret / phoneNumber are AES-256-GCM encrypted (EncryptionService)
   * - backupCodes are SHA-256 hashes; the plaintext is shown once at enrolment
   * - pending holds an enrolment that has not been confirmed with a code yet
   * - smsCode is the hash + expiry of the last SMS code sent
   * - lastTotpStep is the last accepted TOTP time step (replay protection)
   */
  @Column({
    type: 'jsonb',
    nullable: true,
    default: null,
  })
  @Exclude()
  mfaConfig: UserMfaConfig | null;

  /**
   * Active MFA sessions with their creation and last verified timestamps
   */
  @Column({
    type: 'jsonb',
    nullable: true,
    default: null,
  })
  @Exclude()
  mfaSessions: Array<{
    sessionId: string;
    createdAt: string;
    verifiedAt: string;
    method: 'totp' | 'sms';
  }> | null;
}