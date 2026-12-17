import { verifyStellarSignature } from './stellar-signature';
import { approvalMessage } from './approval-message';
import {
  Injectable,
  BadRequestException,
  NotFoundException,
  ConflictException,
  Logger,
} from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { Repository } from 'typeorm';
import { ConfigService } from '@nestjs/config';
import * as crypto from 'crypto';
import { MultisigPayout, PayoutStatus } from './entities/multisig-payout.entity';
import { InitiatePayoutDto } from './dto/initiate-payout.dto';
import { Event, EventStatus } from '../../events/entities/event.entity';
import { EscrowService } from '../services/escrow.service';
import { StellarService } from '../../stellar/stellar.service';
import { AuditService } from '../../audit/audit.service';
import { AuditAction } from '../../audit/entities/audit-log.entity';

@Injectable()
export class MultisigService {
  private readonly logger = new Logger(MultisigService.name);

  constructor(
    @InjectRepository(MultisigPayout)
    private readonly payoutRepository: Repository<MultisigPayout>,
    @InjectRepository(Event)
    private readonly eventRepository: Repository<Event>,
    private readonly escrowService: EscrowService,
    private readonly stellarService: StellarService,
    private readonly auditService: AuditService,
    private readonly configService: ConfigService,
  ) {}

  async initiateMultisigPayout(
    dto: InitiatePayoutDto,
    initiatorId: string,
  ): Promise<MultisigPayout> {
    const event = await this.eventRepository.findOne({
      where: { id: dto.eventId },
    });

    if (!event) {
      throw new NotFoundException(`Event with id "${dto.eventId}" not found`);
    }

    if (event.status !== EventStatus.COMPLETED) {
      throw new BadRequestException('Event must be completed before dispersing funds');
    }

    if (!event.escrowPublicKey) {
      throw new BadRequestException('Event has no escrow account');
    }

    const payout = this.payoutRepository.create({
      eventId: dto.eventId,
      organizerWallet: dto.organizerWallet,
      amount: String(dto.amount),
      currency: dto.currency || 'XLM',
      requiredSignatures: dto.requiredSignatures || 2,
      signatures: {},
      nonce: crypto.randomBytes(16).toString('hex'),
      status: PayoutStatus.PENDING,
    });

    const saved = await this.payoutRepository.save(payout);

    await this.auditService.log({
      action: AuditAction.PAYOUT_INITIATED,
      userId: initiatorId,
      resourceId: saved.id,
      meta: { eventId: dto.eventId, amount: dto.amount },
    });

    return saved;
  }

  async approvePayoutSignature(
    payoutId: string,
    coordinatorId: string,
    signatureHex: string,
  ): Promise<MultisigPayout> {
    const payout = await this.payoutRepository.findOne({ where: { id: payoutId } });

    if (!payout) {
      throw new NotFoundException(`Payout with id "${payoutId}" not found`);
    }

    if (payout.status !== PayoutStatus.PENDING) {
      throw new ConflictException(
        `Cannot approve payout with status "${payout.status}"`,
      );
    }

    if (payout.signatures[coordinatorId]) {
      throw new ConflictException(`Coordinator ${coordinatorId} has already approved`);
    }

    // Verify the signature cryptographically against the coordinator's public key
    const coordinatorPublicKey = this.configService.get<string>(
      `COORDINATOR_PUBLIC_KEY_${coordinatorId}`,
    );
    if (!coordinatorPublicKey) {
      throw new BadRequestException(
        `No public key registered for coordinator "${coordinatorId}"`,
      );
    }

    if (payout.signatures[coordinatorId]) {
      throw new BadRequestException(
        `Coordinator "${coordinatorId}" has already signed this payout`,
      );
    }

    const isValid = this.verifyEd25519Signature(
      approvalMessage(payout),
      signatureHex,
      coordinatorPublicKey,
    );
    if (!isValid) {
      this.logger.warn(
        `Invalid signature from coordinator ${coordinatorId} for payout ${payoutId}`,
      );
      throw new BadRequestException(
        'Signature verification failed. The provided signature is invalid for this payout.',
      );
    }

    // Append under a row lock so concurrent approvals cannot overwrite each other.
    const saved = await this.payoutRepository.manager.transaction(
      async (manager) => {
        const locked = await manager.findOne(MultisigPayout, {
          where: { id: payoutId },
          lock: { mode: 'pessimistic_write' },
        });
        if (!locked || locked.status !== PayoutStatus.PENDING) {
          throw new ConflictException('Payout is no longer awaiting approval');
        }
        if (locked.signatures[coordinatorId]) {
          throw new ConflictException(
            `Coordinator ${coordinatorId} has already approved`,
          );
        }
        locked.signatures = {
          ...locked.signatures,
          [coordinatorId]: signatureHex,
        };
        if (Object.keys(locked.signatures).length >= locked.requiredSignatures) {
          locked.status = PayoutStatus.APPROVED;
        }
        return manager.save(locked);
      },
    );

    await this.auditService.log({
      action: AuditAction.PAYOUT_APPROVED,
      userId: coordinatorId,
      resourceId: payoutId,
      meta: { signaturesCount: Object.keys(saved.signatures).length },
    });

    return saved;
  }

  /** Delegates to the shared Stellar signature check (decoded strkey). */
  private verifyEd25519Signature(
    message: string,
    signatureHex: string,
    publicKey: string,
  ): boolean {
    return verifyStellarSignature(message, signatureHex, publicKey);
  }

  async executePayout(payoutId: string, executorId: string): Promise<MultisigPayout> {
    const payout = await this.payoutRepository.findOne({ where: { id: payoutId } });

    if (!payout) {
      throw new NotFoundException(`Payout with id "${payoutId}" not found`);
    }

    if (payout.status !== PayoutStatus.APPROVED) {
      throw new ConflictException(
        `Cannot execute payout with status "${payout.status}". Status must be "approved".`,
      );
    }

    const event = await this.eventRepository.findOne({
      where: { id: payout.eventId },
    });

    if (!event || !event.escrowSecretEncrypted) {
      throw new NotFoundException('Event or escrow secret not found');
    }

    // Claim before sending: only one caller can flip APPROVED -> EXECUTING.
    const claim = await this.payoutRepository.update(
      { id: payoutId, status: PayoutStatus.APPROVED },
      { status: PayoutStatus.EXECUTING },
    );
    if (claim.affected !== 1) {
      throw new ConflictException('Payout is already being executed');
    }

    try {
      const escrowSecret = await this.escrowService.decryptEscrowSecret(
        event.escrowSecretEncrypted,
      );

      // Send exactly the amount that was signed, not the whole escrow.
      const result = await this.stellarService.sendPayment(
        escrowSecret,
        payout.organizerWallet,
        payout.amount,
        payout.currency,
      );
      const txHash = result.hash;

      payout.status = PayoutStatus.EXECUTED;
      payout.transactionHash = txHash;
      const saved = await this.payoutRepository.save(payout);

      await this.auditService.log({
        action: AuditAction.PAYOUT_EXECUTED,
        userId: executorId,
        resourceId: payoutId,
        meta: { transactionHash: txHash },
      });

      return saved;
    } catch (error) {
      this.logger.error(`Payout execution failed: ${error.message}`, error);
      // Only a 4xx from Horizon proves nothing was sent. On anything else the
      // payout stays EXECUTING for an operator to check on-chain.
      const status = error.response?.status;
      if (typeof status === 'number' && status >= 400 && status < 500) {
        await this.payoutRepository.update(
          { id: payoutId },
          { status: PayoutStatus.APPROVED },
        );
      }

      await this.auditService.log({
        action: AuditAction.PAYOUT_FAILED,
        userId: executorId,
        resourceId: payoutId,
        meta: { error: error.message },
      });

      throw new BadRequestException(`Payout execution failed: ${error.message}`);
    }
  }

  async getPayoutById(payoutId: string): Promise<MultisigPayout> {
    const payout = await this.payoutRepository.findOne({ where: { id: payoutId } });
    if (!payout) {
      throw new NotFoundException(`Payout with id "${payoutId}" not found`);
    }
    return payout;
  }

  async listPayoutsByEvent(eventId: string): Promise<MultisigPayout[]> {
    return this.payoutRepository.find({
      where: { eventId },
      order: { createdAt: 'DESC' },
    });
  }
}
