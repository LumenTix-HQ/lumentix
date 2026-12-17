import {
  Injectable,
  NotFoundException,
  BadRequestException,
  ForbiddenException,
  Inject,
  Logger,
} from '@nestjs/common';
import { ConfigService } from '@nestjs/config';
import { InjectRepository } from '@nestjs/typeorm';
import { Repository } from 'typeorm';
import * as crypto from 'crypto';
import * as qrcode from 'qrcode';
import Redis from 'ioredis';
import { TicketEntity } from '../entities/ticket.entity';
import { Event } from '../../events/entities/event.entity';
import { AuditService } from '../../audit/audit.service';
import { REDIS_CLIENT } from '../../common/redis/redis.provider';

@Injectable()
export class DynamicQrService {
  private readonly logger = new Logger(DynamicQrService.name);
  private readonly STEP_SECONDS = 30;
  private readonly OTP_DIGITS = 6;
  private readonly DRIFT_TOLERANCE_MS = 5000; // 5 seconds
  private readonly OTP_EXPIRY_TTL_SECONDS = 180; // 3 minutes TTL for used OTP counter
  private readonly MAX_FAILED_ATTEMPTS = 5;

  constructor(
    @InjectRepository(TicketEntity)
    private readonly ticketRepository: Repository<TicketEntity>,
    private readonly configService: ConfigService,
    @Inject(REDIS_CLIENT)
    private readonly redis: Redis,
    @InjectRepository(Event)
    private readonly eventRepository: Repository<Event>,
    private readonly auditService: AuditService,
  ) {}

  private getTicketSecret(ticketId: string): Buffer {
    const signingSecret = this.configService.get<string>('TICKET_SIGNING_SECRET');
    if (!signingSecret) {
      throw new Error('TICKET_SIGNING_SECRET is not configured');
    }
    return crypto
      .createHmac('sha256', signingSecret)
      .update(ticketId)
      .digest();
  }

  generateOtp(counter: number, secret: Buffer): string {
    const hmac = crypto.createHmac('sha1', secret);
    const buf = Buffer.alloc(8);
    buf.writeBigInt64BE(BigInt(counter));
    const digest = hmac.update(buf).digest();

    const offset = digest[digest.length - 1] & 0xf;
    const code =
      ((digest[offset] & 0x7f) << 24) |
      ((digest[offset + 1] & 0xff) << 16) |
      ((digest[offset + 2] & 0xff) << 8) |
      (digest[offset + 3] & 0xff);

    return (code % Math.pow(10, this.OTP_DIGITS))
      .toString()
      .padStart(this.OTP_DIGITS, '0');
  }

  getCurrentCounter(timestampMs?: number): number {
    const ts = timestampMs || Date.now();
    return Math.floor(ts / 1000 / this.STEP_SECONDS);
  }

  async generateDynamicQr(ticketId: string, requesterId: string): Promise<{
    qrCodeDataUrl: string;
    otp: string;
    expiresAt: number;
    refreshInSeconds: number;
  }> {
    const ticket = await this.ticketRepository.findOne({ where: { id: ticketId } });

    if (!ticket) {
      throw new NotFoundException(`Ticket with id "${ticketId}" not found`);
    }

    if (ticket.ownerId !== requesterId) {
      throw new BadRequestException('You do not own this ticket');
    }

    if (ticket.status !== 'valid') {
      throw new BadRequestException(`Ticket status is "${ticket.status}", must be "valid"`);
    }

    const secret = this.getTicketSecret(ticketId);
    const counter = this.getCurrentCounter();
    const otp = this.generateOtp(counter, secret);

    const expiresAtMs = (counter + 1) * this.STEP_SECONDS * 1000;
    const nowMs = Date.now();
    const refreshInSeconds = Math.ceil((expiresAtMs - nowMs) / 1000);

    const qrPayload = {
      ticketId,
      otp,
      counter,
      expiresAtMs,
    };

    const qrCodeDataUrl = await qrcode.toDataURL(JSON.stringify(qrPayload));

    this.logger.debug(`Generated dynamic QR for ticket ${ticketId}`);

    return {
      qrCodeDataUrl,
      otp,
      expiresAt: expiresAtMs,
      refreshInSeconds,
    };
  }

  async validateTimeOtp(
    ticketId: string,
    otp: string,
    actor: { id: string; role: string },
    validatorIp?: string,
  ): Promise<{
    valid: boolean;
    counter: number;
    message: string;
  }> {
    const rateLimitKey = validatorIp
      ? `rate-limit:otp-attempts:${validatorIp}:${ticketId}`
      : `rate-limit:otp-attempts:${ticketId}`;

    if (this.redis) {
      const attemptsStr = await this.redis.get(rateLimitKey);
      const attempts = attemptsStr ? parseInt(attemptsStr, 10) : 0;
      if (attempts >= this.MAX_FAILED_ATTEMPTS) {
        throw new BadRequestException('Too many failed OTP attempts. Please wait before retrying.');
      }
    }

    const ticket = await this.ticketRepository.findOne({ where: { id: ticketId } });

    if (!ticket) {
      throw new NotFoundException(`Ticket with id "${ticketId}" not found`);
    }

    const event = await this.eventRepository.findOne({
      where: { id: ticket.eventId },
    });
    if (actor.role !== 'admin' && event?.organizerId !== actor.id) {
      throw new ForbiddenException('You cannot check in attendees for this event');
    }

    if (ticket.status === 'used') {
      return {
        valid: false,
        counter: this.getCurrentCounter(),
        message: 'Ticket has already been used',
      };
    }

    if (ticket.status !== 'valid') {
      return {
        valid: false,
        counter: this.getCurrentCounter(),
        message: `Ticket is no longer valid (status: ${ticket.status})`,
      };
    }

    const secret = this.getTicketSecret(ticketId);
    // Server time only: a client clock would let an old screenshot replay.
    const counter = this.getCurrentCounter();

    const candidates = [
      { step: counter - 1, otpVal: parseInt(this.generateOtp(counter - 1, secret), 10) },
      { step: counter, otpVal: parseInt(this.generateOtp(counter, secret), 10) },
      { step: counter + 1, otpVal: parseInt(this.generateOtp(counter + 1, secret), 10) },
    ];

    const inputOtp = parseInt(otp, 10);
    const matched = candidates.find((c) => c.otpVal === inputOtp);

    if (!matched) {
      if (this.redis) {
        await this.redis.incr(rateLimitKey);
        await this.redis.expire(rateLimitKey, 60);
      }
      this.logger.debug(
        `OTP validation failed for ticket ${ticketId}: Invalid or expired OTP (counter: ${counter})`,
      );
      return {
        valid: false,
        counter,
        message: 'Invalid or expired OTP',
      };
    }

    // Atomically mark (ticketId, counter) as consumed via SETNX with TTL
    const otpUsedKey = `ticket:otp-used:${ticketId}:${matched.step}`;
    const setNxResult = await this.redis.set(otpUsedKey, '1', 'EX', this.OTP_EXPIRY_TTL_SECONDS, 'NX');
    if (setNxResult !== 'OK') {
      this.logger.warn(`OTP replay attempt detected for ticket ${ticketId} at counter ${matched.step}`);
      return {
        valid: false,
        counter: matched.step,
        message: 'OTP has already been used',
      };
    }

    // Transition ticket check-in status to 'used', ensuring consistency with verifyTicket()
    const updated = await this.ticketRepository.update(
      { id: ticket.id, status: 'valid' },
      { status: 'used' },
    );
    if (updated.affected !== 1) {
      return {
        valid: false,
        counter: matched.step,
        message: 'Ticket has already been used',
      };
    }
    await this.auditService.log({
      action: 'TICKET_CHECKED_IN' as never,
      userId: actor.id,
      resourceId: ticket.id,
      meta: { eventId: ticket.eventId, method: 'dynamic_qr' },
    });

    // Reset rate-limit counter upon successful check-in
    if (this.redis) {
      await this.redis.del(rateLimitKey);
    }

    this.logger.debug(
      `OTP validated and ticket checked in for ticket ${ticketId} (counter: ${matched.step})`,
    );

    return {
      valid: true,
      counter: matched.step,
      message: 'OTP is valid',
    };
  }

  async syncValidatorClock(validatorIp: string, validatorTimestampMs: number): Promise<{
    serverTimeMs: number;
    driftMs: number;
    stepSeconds: number;
    maxDriftMs: number;
  }> {
    const serverTimeMs = Date.now();
    const driftMs = serverTimeMs - validatorTimestampMs;

    const driftKey = `clock:drift:${validatorIp}`;
    await this.redis.set(driftKey, driftMs.toString(), 'EX', 3600);

    const maxDriftMs = this.DRIFT_TOLERANCE_MS;
    const syncStatus = Math.abs(driftMs) <= maxDriftMs ? 'SYNCED' : 'OUT_OF_SYNC';

    this.logger.debug(
      `Validator ${validatorIp} clock sync: drift=${driftMs}ms, status=${syncStatus}`,
    );

    return {
      serverTimeMs,
      driftMs,
      stepSeconds: this.STEP_SECONDS,
      maxDriftMs,
    };
  }

  async getValidatorClockDrift(validatorIp: string): Promise<number | null> {
    const driftKey = `clock:drift:${validatorIp}`;
    const drift = await this.redis.get(driftKey);
    return drift ? parseInt(drift, 10) : null;
  }
}
