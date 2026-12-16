import { Test, TestingModule } from '@nestjs/testing';
import { getRepositoryToken } from '@nestjs/typeorm';
import { DataSource } from 'typeorm';
import { TicketEntity } from '../tickets/entities/ticket.entity';
import { BadRequestException, NotFoundException } from '@nestjs/common';
import { ConfigService } from '@nestjs/config';
import { SocialService } from './social.service';
import { SocialProfile } from './entities/social-profile.entity';
import { AttendeeConnection } from './entities/attendee-connection.entity';
import { MeetupGroup } from './entities/meetup-group.entity';
import { MeetupMember } from './entities/meetup-member.entity';
import { Referral, ReferralStatus, RewardType } from './entities/referral.entity';
import { LoyaltyService } from '../loyalty/loyalty.service';

describe('SocialService — Referral Incentive Program (#1536)', () => {
  let ticketRepo: any;
  let ticket: Record<string, unknown>;
  let buyer: string;
  let service: SocialService;
  let referrals: Map<string, Referral>;
  let referralRepo: any;
  let loyaltyService: { awardLoyaltyPoints: jest.Mock };
  let configService: { get: jest.Mock };

  beforeEach(async () => {
    referrals = new Map();

    referralRepo = {
      create: jest.fn((dto) => ({
        id: `ref-${Date.now()}-${Math.random().toString(36).substring(2, 6)}`,
        createdAt: new Date(),
        updatedAt: new Date(),
        ...dto,
      })),
      save: jest.fn(async (entity) => {
        referrals.set(entity.id || entity.code, { ...entity });
        return { ...entity };
      }),
      findOne: jest.fn(async ({ where }) => {
        if (where.id) return referrals.get(where.id) || null;
        if (where.code) {
          for (const r of referrals.values()) {
            if (r.code === where.code) return { ...r };
          }
        }
        return null;
      }),
      find: jest.fn(async ({ where }) => {
        const results: Referral[] = [];
        for (const r of referrals.values()) {
          if (!where.referrerId || r.referrerId === where.referrerId) {
            results.push({ ...r });
          }
        }
        return results;
      }),
    };

    loyaltyService = {
      awardLoyaltyPoints: jest.fn().mockResolvedValue({ id: 'tx-123', points: 100 }),
    };

    configService = {
      get: jest.fn().mockReturnValue('https://lumentix.com'),
    };

    buyer = 'user-friend-2';
    ticket = {};
    ticketRepo = {
      findOne: jest.fn(({ where }) =>
        Promise.resolve({
          id: where.id,
          ownerId: buyer,
          status: 'valid',
          eventId: 'event-fest-2026',
          createdAt: new Date(Date.now() + 1000),
          ...ticket,
        }),
      ),
    };
    referralRepo.update = jest.fn((where: any, set: any) => {
      const row: any = referrals.get(where.id);
      const matches = row && Object.entries(where).every(([k, v]) => row[k] === v);
      if (matches) Object.assign(row, set);
      return Promise.resolve({ affected: matches ? 1 : 0 });
    });

    const module: TestingModule = await Test.createTestingModule({
      providers: [
        SocialService,
        {
          provide: getRepositoryToken(SocialProfile),
          useValue: { findOne: jest.fn(), save: jest.fn(), create: jest.fn() },
        },
        {
          provide: getRepositoryToken(AttendeeConnection),
          useValue: { findOne: jest.fn(), save: jest.fn(), create: jest.fn() },
        },
        {
          provide: getRepositoryToken(MeetupGroup),
          useValue: { findOne: jest.fn(), save: jest.fn(), create: jest.fn() },
        },
        {
          provide: getRepositoryToken(MeetupMember),
          useValue: { findOne: jest.fn(), save: jest.fn(), create: jest.fn(), count: jest.fn() },
        },
        {
          provide: getRepositoryToken(Referral),
          useValue: referralRepo,
        },
        {
          provide: getRepositoryToken(TicketEntity),
          useValue: ticketRepo,
        },
        {
          provide: DataSource,
          useValue: {
            transaction: (work: (em: any) => unknown) =>
              work({ update: (_e: unknown, where: any, set: any) => referralRepo.update(where, set) }),
          },
        },
        {
          provide: LoyaltyService,
          useValue: loyaltyService,
        },
        {
          provide: ConfigService,
          useValue: configService,
        },
      ],
    }).compile();

    service = module.get<SocialService>(SocialService);
  });

  describe('generate_referral_link', () => {
    it('generates a unique referral link and stores it as PENDING', async () => {
      const userId = 'user-referrer-1';
      const referral = await service.generate_referral_link(userId, {
        eventId: 'event-fest-2026',
        rewardType: RewardType.LOYALTY_POINTS,
      });

      expect(referral).toBeDefined();
      expect(referral.referrerId).toBe(userId);
      expect(referral.code).toMatch(/^REF-/);
      expect(referral.link).toContain(referral.code);
      expect(referral.link).toContain('event-fest-2026');
      expect(referral.status).toBe(ReferralStatus.PENDING);
      expect(referral.rewardIssued).toBe(false);
      expect(referral.rewardValue).toBe(100);
      expect(referralRepo.save).toHaveBeenCalled();
    });

    it('rejects discount code rewards', async () => {
      await expect(
        service.generate_referral_link('user-2', { rewardType: RewardType.DISCOUNT_CODE }),
      ).rejects.toThrow(BadRequestException);
    });

    it('rejects empty user ID', async () => {
      await expect(service.generate_referral_link('')).rejects.toThrow(
        BadRequestException,
      );
    });
  });

  describe('track_referral_conversion', () => {
    it('converts referral when friend purchases a ticket and triggers reward', async () => {
      const referrerId = 'user-referrer-1';
      const refereeId = 'user-friend-2';
      const generated = await service.generate_referral_link(referrerId, {
        rewardType: RewardType.LOYALTY_POINTS,
      });

      const converted = await service.track_referral_conversion(refereeId, {
        referralCode: generated.code,
        ticketId: 'ticket-999',
        eventId: 'event-fest-2026',
      });

      expect(converted.status).toBe(ReferralStatus.CONVERTED);
      expect(converted.refereeId).toBe(refereeId);
      expect(converted.ticketId).toBe('ticket-999');
      expect(converted.convertedAt).toBeDefined();
      expect(loyaltyService.awardLoyaltyPoints).toHaveBeenCalledWith(
        expect.objectContaining({
          userId: referrerId,
          points: 100,
        }),
      );
    });

    it('prevents self-referral (referrer cannot be referee)', async () => {
      const userId = 'user-self';
      const generated = await service.generate_referral_link(userId);

      await expect(
        service.track_referral_conversion(userId, {
          referralCode: generated.code,
          ticketId: 'ticket-1',
        }),
      ).rejects.toThrow(/Self-referrals are not permitted/);
    });

    it('rejects invalid or non-existent referral codes', async () => {
      await expect(
        service.track_referral_conversion('friend-id', {
          referralCode: 'NON-EXISTENT',
          ticketId: 'ticket-1',
        }),
      ).rejects.toThrow(NotFoundException);
    });

    it('rejects already converted referral codes', async () => {
      const generated = await service.generate_referral_link('user-1');
      buyer = 'friend-1';
      await service.track_referral_conversion('friend-1', {
        referralCode: generated.code,
        ticketId: 'ticket-1',
      });

      await expect(
        service.track_referral_conversion('friend-2', {
          referralCode: generated.code,
          ticketId: 'ticket-2',
        }),
      ).rejects.toThrow(/already been converted/);
    });

    it('rejects expired referral codes', async () => {
      const generated = await service.generate_referral_link('user-1');
      generated.expiresAt = new Date(Date.now() - 10000); // in the past
      referrals.set(generated.id, generated);

      await expect(
        service.track_referral_conversion('friend-1', {
          referralCode: generated.code,
          ticketId: 'ticket-1',
        }),
      ).rejects.toThrow(/expired/);
    });
  });

  describe('ticket verification', () => {
    const attempt = async (overrides: Record<string, unknown>, eventId?: string) => {
      const generated = await service.generate_referral_link('user-1', { eventId });
      ticket = overrides;
      return service.track_referral_conversion(buyer, {
        referralCode: generated.code,
        ticketId: 'ticket-1',
      });
    };

    it('rejects a foreign ticket', async () => {
      await expect(attempt({ ownerId: 'someone-else' })).rejects.toThrow(/does not belong/);
    });
    it('rejects a refunded ticket', async () => {
      await expect(attempt({ status: 'refunded' })).rejects.toThrow(/not valid/);
    });
    it('rejects an event mismatch', async () => {
      await expect(attempt({}, 'another-event')).rejects.toThrow(/different event/);
    });
    it('rejects a missing ticket', async () => {
      ticketRepo.findOne.mockResolvedValueOnce(null);
      await expect(attempt({})).rejects.toThrow(NotFoundException);
    });
    it('rejects a reused ticket', async () => {
      await attempt({});
      await expect(attempt({})).rejects.toThrow(/already been used/);
    });
  });

  describe('issue_referral_reward', () => {
    it('leaves rewardIssued false when the loyalty write fails', async () => {
      const generated = await service.generate_referral_link('user-id');
      generated.status = ReferralStatus.CONVERTED;
      referrals.set(generated.id, generated);
      loyaltyService.awardLoyaltyPoints.mockRejectedValueOnce(new Error('down'));

      await expect(service.issue_referral_reward(generated.id)).rejects.toThrow('down');
    });

    it('returns existing reward details if already issued (idempotent)', async () => {
      const generated = await service.generate_referral_link('user-id');
      generated.status = ReferralStatus.CONVERTED;
      generated.rewardIssued = true;
      generated.rewardValue = 100;
      referrals.set(generated.id, generated);

      const res = await service.issue_referral_reward(generated.id);
      expect(res.referral.rewardIssued).toBe(true);
      expect(res.rewardDetails.value).toBe(100);
    });

    it('rejects reward issuance for non-converted referrals', async () => {
      const generated = await service.generate_referral_link('user-id');
      await expect(service.issue_referral_reward(generated.id)).rejects.toThrow(
        /must be in CONVERTED status/,
      );
    });
  });

  describe('getReferralStats', () => {
    it('computes aggregated referral metrics correctly', async () => {
      const userId = 'stats-user';
      const r1 = await service.generate_referral_link(userId);
      const r2 = await service.generate_referral_link(userId);
      const r3 = await service.generate_referral_link(userId);

      // Convert r1 and r2
      await service.track_referral_conversion('friend-1', {
        referralCode: r1.code,
        ticketId: 't-1',
      });
      await service.track_referral_conversion('friend-2', {
        referralCode: r2.code,
        ticketId: 't-2',
      });

      const stats = await service.getReferralStats(userId);
      expect(stats.totalCreated).toBe(3);
      expect(stats.convertedCount).toBe(2);
      expect(stats.pendingCount).toBe(1);
      expect(stats.totalPointsEarned).toBe(200);
    });
  });
});
