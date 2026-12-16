import {
  BadRequestException,
  ConflictException,
  ForbiddenException,
  Injectable,
  Logger,
  NotFoundException,
  Optional,
} from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { DataSource, Repository } from 'typeorm';
import { TicketEntity } from '../tickets/entities/ticket.entity';
import { ConfigService } from '@nestjs/config';
import { randomBytes, randomInt } from 'crypto';
import {
  ProfileVisibility,
  SocialProfile,
} from './entities/social-profile.entity';
import {
  AttendeeConnection,
  ConnectionStatus,
} from './entities/attendee-connection.entity';
import {
  MeetupGroup,
  MeetupGroupStatus,
} from './entities/meetup-group.entity';
import { MeetupMember, MeetupMemberRole } from './entities/meetup-member.entity';
import { Referral, ReferralStatus, RewardType } from './entities/referral.entity';
import { EnableSocialFeaturesDto } from './dto/enable-social-features.dto';
import { ConnectAttendeesDto } from './dto/connect-attendees.dto';
import { CreateMeetupGroupDto } from './dto/create-meetup-group.dto';
import { GenerateReferralLinkDto } from './dto/generate-referral-link.dto';
import { TrackReferralConversionDto } from './dto/track-referral-conversion.dto';
import { LoyaltyService } from '../loyalty/loyalty.service';

@Injectable()
export class SocialService {
  private readonly logger = new Logger(SocialService.name);

  constructor(
    @InjectRepository(SocialProfile)
    private readonly profileRepo: Repository<SocialProfile>,
    @InjectRepository(AttendeeConnection)
    private readonly connectionRepo: Repository<AttendeeConnection>,
    @InjectRepository(MeetupGroup)
    private readonly meetupGroupRepo: Repository<MeetupGroup>,
    @InjectRepository(MeetupMember)
    private readonly meetupMemberRepo: Repository<MeetupMember>,
    @InjectRepository(Referral)
    private readonly referralRepo: Repository<Referral>,
    @InjectRepository(TicketEntity)
    private readonly ticketRepo: Repository<TicketEntity>,
    private readonly dataSource: DataSource,
    @Optional()
    private readonly loyaltyService?: LoyaltyService,
    @Optional()
    private readonly configService?: ConfigService,
  ) {}

  // ── Enable / Update Social Features ───────────────────────────────────────

  /**
   * Opt a user into social features by creating or updating their social profile.
   * Idempotent — calling again updates the existing profile.
   */
  async enableSocialFeatures(
    userId: string,
    dto: EnableSocialFeaturesDto,
  ): Promise<SocialProfile> {
    let profile = await this.profileRepo.findOne({ where: { userId } });

    if (!profile) {
      profile = this.profileRepo.create({ userId });
      this.logger.log(`Creating social profile for user ${userId}`);
    }

    if (dto.displayName !== undefined) profile.displayName = dto.displayName;
    if (dto.bio !== undefined) profile.bio = dto.bio;
    if (dto.title !== undefined) profile.title = dto.title;
    if (dto.socialLinks !== undefined) profile.socialLinks = dto.socialLinks;
    if (dto.interests !== undefined) profile.interests = dto.interests;
    if (dto.visibility !== undefined) profile.visibility = dto.visibility;
    if (dto.showInAttendeeList !== undefined)
      profile.showInAttendeeList = dto.showInAttendeeList;
    if (dto.acceptConnectionRequests !== undefined)
      profile.acceptConnectionRequests = dto.acceptConnectionRequests;
    if (dto.allowDirectMessages !== undefined)
      profile.allowDirectMessages = dto.allowDirectMessages;

    return this.profileRepo.save(profile);
  }

  /**
   * Disable social features — sets profile to private and hides from attendee lists.
   */
  async disableSocialFeatures(userId: string): Promise<void> {
    const profile = await this.profileRepo.findOne({ where: { userId } });
    if (!profile) return;

    profile.visibility = ProfileVisibility.PRIVATE;
    profile.showInAttendeeList = false;
    profile.acceptConnectionRequests = false;
    profile.allowDirectMessages = false;
    await this.profileRepo.save(profile);
  }

  /**
   * Get a user's own social profile.
   */
  async getMyProfile(userId: string): Promise<SocialProfile | null> {
    return this.profileRepo.findOne({ where: { userId } });
  }

  // ── Attendee List for an Event ─────────────────────────────────────────────

  /**
   * Returns the public attendee list for an event.
   * Only includes users who have opted in and set showInAttendeeList = true.
   * Respects visibility settings — PRIVATE profiles are excluded.
   * CONNECTIONS_ONLY profiles are shown only to accepted connections of the viewer.
   */
  async getEventAttendeeList(
    eventId: string,
    viewerUserId: string,
    registeredUserIds: string[],
  ): Promise<SocialProfile[]> {
    if (registeredUserIds.length === 0) return [];

    // Fetch all opted-in profiles for registered users
    const profiles = await this.profileRepo
      .createQueryBuilder('sp')
      .where('sp.userId IN (:...userIds)', { userIds: registeredUserIds })
      .andWhere('sp.showInAttendeeList = true')
      .andWhere('sp.visibility != :private', {
        private: ProfileVisibility.PRIVATE,
      })
      .getMany();

    // Get viewer's accepted connections for CONNECTIONS_ONLY filtering
    const viewerConnections = await this.connectionRepo.find({
      where: [
        { requesterId: viewerUserId, status: ConnectionStatus.ACCEPTED },
        { recipientId: viewerUserId, status: ConnectionStatus.ACCEPTED },
      ],
    });

    const connectedUserIds = new Set(
      viewerConnections.map((c) =>
        c.requesterId === viewerUserId ? c.recipientId : c.requesterId,
      ),
    );

    return profiles.filter((p) => {
      if (p.userId === viewerUserId) return true; // always show own profile
      if (p.visibility === ProfileVisibility.PUBLIC) return true;
      if (
        p.visibility === ProfileVisibility.CONNECTIONS_ONLY &&
        connectedUserIds.has(p.userId)
      )
        return true;
      return false;
    });
  }

  // ── Connect Attendees ──────────────────────────────────────────────────────

  /**
   * Send a connection request from one attendee to another.
   * Both users must have social features enabled.
   * The recipient must have acceptConnectionRequests = true.
   */
  async connectAttendees(
    requesterId: string,
    dto: ConnectAttendeesDto,
  ): Promise<AttendeeConnection> {
    const { recipientId, message, eventId } = dto;

    if (requesterId === recipientId) {
      throw new BadRequestException('You cannot connect with yourself');
    }

    // Verify both users have social profiles
    const [requesterProfile, recipientProfile] = await Promise.all([
      this.profileRepo.findOne({ where: { userId: requesterId } }),
      this.profileRepo.findOne({ where: { userId: recipientId } }),
    ]);

    if (!requesterProfile) {
      throw new BadRequestException(
        'You must enable social features before connecting with others',
      );
    }

    if (!recipientProfile) {
      throw new NotFoundException(
        'The user you are trying to connect with has not enabled social features',
      );
    }

    if (!recipientProfile.acceptConnectionRequests) {
      throw new ForbiddenException(
        'This user is not accepting connection requests',
      );
    }

    // Check for existing connection
    const existing = await this.connectionRepo.findOne({
      where: [
        { requesterId, recipientId },
        { requesterId: recipientId, recipientId: requesterId },
      ],
    });

    if (existing) {
      if (existing.status === ConnectionStatus.ACCEPTED) {
        throw new ConflictException('You are already connected with this user');
      }
      if (existing.status === ConnectionStatus.PENDING) {
        throw new ConflictException(
          'A connection request is already pending with this user',
        );
      }
      if (existing.status === ConnectionStatus.BLOCKED) {
        throw new ForbiddenException('Unable to connect with this user');
      }
      // If declined, allow re-requesting
      existing.status = ConnectionStatus.PENDING;
      existing.message = message ?? null;
      existing.eventId = eventId ?? null;
      return this.connectionRepo.save(existing);
    }

    const connection = this.connectionRepo.create({
      requesterId,
      recipientId,
      status: ConnectionStatus.PENDING,
      message: message ?? null,
      eventId: eventId ?? null,
    });

    const saved = await this.connectionRepo.save(connection);
    this.logger.log(
      `Connection request from ${requesterId} to ${recipientId}`,
    );
    return saved;
  }

  /**
   * Accept or decline a connection request.
   */
  async respondToConnection(
    connectionId: string,
    userId: string,
    accept: boolean,
  ): Promise<AttendeeConnection> {
    const connection = await this.connectionRepo.findOne({
      where: { id: connectionId },
    });

    if (!connection) {
      throw new NotFoundException('Connection request not found');
    }

    if (connection.recipientId !== userId) {
      throw new ForbiddenException(
        'You can only respond to connection requests sent to you',
      );
    }

    if (connection.status !== ConnectionStatus.PENDING) {
      throw new BadRequestException(
        `Connection request is already ${connection.status}`,
      );
    }

    connection.status = accept
      ? ConnectionStatus.ACCEPTED
      : ConnectionStatus.DECLINED;

    return this.connectionRepo.save(connection);
  }

  /**
   * Block a user — prevents future connection requests.
   */
  async blockUser(
    blockerId: string,
    targetUserId: string,
  ): Promise<void> {
    if (blockerId === targetUserId) {
      throw new BadRequestException('You cannot block yourself');
    }

    const existing = await this.connectionRepo.findOne({
      where: [
        { requesterId: blockerId, recipientId: targetUserId },
        { requesterId: targetUserId, recipientId: blockerId },
      ],
    });

    if (existing) {
      existing.status = ConnectionStatus.BLOCKED;
      // Normalize so blocker is always the requester for clarity
      existing.requesterId = blockerId;
      existing.recipientId = targetUserId;
      await this.connectionRepo.save(existing);
    } else {
      await this.connectionRepo.save(
        this.connectionRepo.create({
          requesterId: blockerId,
          recipientId: targetUserId,
          status: ConnectionStatus.BLOCKED,
          message: null,
          eventId: null,
        }),
      );
    }
  }

  /**
   * Get all accepted connections for a user.
   */
  async getMyConnections(userId: string): Promise<AttendeeConnection[]> {
    return this.connectionRepo.find({
      where: [
        { requesterId: userId, status: ConnectionStatus.ACCEPTED },
        { recipientId: userId, status: ConnectionStatus.ACCEPTED },
      ],
      order: { updatedAt: 'DESC' },
    });
  }

  /**
   * Get pending incoming connection requests.
   */
  async getPendingRequests(userId: string): Promise<AttendeeConnection[]> {
    return this.connectionRepo.find({
      where: { recipientId: userId, status: ConnectionStatus.PENDING },
      order: { createdAt: 'DESC' },
    });
  }

  // ── Meetup Groups ──────────────────────────────────────────────────────────

  /**
   * Create a meetup group for an event.
   * The creator must have social features enabled and be registered for the event.
   */
  async createMeetupGroup(
    creatorId: string,
    dto: CreateMeetupGroupDto,
  ): Promise<{ group: MeetupGroup; membership: MeetupMember }> {
    const creatorProfile = await this.profileRepo.findOne({
      where: { userId: creatorId },
    });

    if (!creatorProfile) {
      throw new BadRequestException(
        'You must enable social features before creating a meetup group',
      );
    }

    const group = await this.meetupGroupRepo.save(
      this.meetupGroupRepo.create({
        eventId: dto.eventId,
        creatorId,
        name: dto.name,
        description: dto.description ?? null,
        meetingPoint: dto.meetingPoint ?? null,
        meetingTime: dto.meetingTime ? new Date(dto.meetingTime) : null,
        maxMembers: dto.maxMembers ?? null,
        topics: dto.topics ?? null,
        status: MeetupGroupStatus.OPEN,
      }),
    );

    // Auto-add creator as a member with CREATOR role
    const membership = await this.meetupMemberRepo.save(
      this.meetupMemberRepo.create({
        groupId: group.id,
        userId: creatorId,
        role: MeetupMemberRole.CREATOR,
      }),
    );

    this.logger.log(
      `Meetup group "${group.name}" created by ${creatorId} for event ${dto.eventId}`,
    );

    return { group, membership };
  }

  /**
   * Join an existing meetup group.
   */
  async joinMeetupGroup(
    groupId: string,
    userId: string,
  ): Promise<MeetupMember> {
    const group = await this.meetupGroupRepo.findOne({ where: { id: groupId } });

    if (!group) throw new NotFoundException('Meetup group not found');

    if (group.status !== MeetupGroupStatus.OPEN) {
      throw new BadRequestException(
        `This meetup group is ${group.status} and not accepting new members`,
      );
    }

    const userProfile = await this.profileRepo.findOne({ where: { userId } });
    if (!userProfile) {
      throw new BadRequestException(
        'You must enable social features before joining a meetup group',
      );
    }

    const existing = await this.meetupMemberRepo.findOne({
      where: { groupId, userId },
    });
    if (existing) {
      throw new ConflictException('You are already a member of this group');
    }

    if (group.maxMembers !== null) {
      const memberCount = await this.meetupMemberRepo.count({
        where: { groupId },
      });
      if (memberCount >= group.maxMembers) {
        throw new BadRequestException('This meetup group is full');
      }
    }

    return this.meetupMemberRepo.save(
      this.meetupMemberRepo.create({
        groupId,
        userId,
        role: MeetupMemberRole.MEMBER,
      }),
    );
  }

  /**
   * Leave a meetup group.
   */
  async leaveMeetupGroup(groupId: string, userId: string): Promise<void> {
    const member = await this.meetupMemberRepo.findOne({
      where: { groupId, userId },
    });

    if (!member) throw new NotFoundException('You are not a member of this group');

    if (member.role === MeetupMemberRole.CREATOR) {
      throw new BadRequestException(
        'Group creators cannot leave. Close the group instead.',
      );
    }

    await this.meetupMemberRepo.remove(member);
  }

  /**
   * Close a meetup group (creator only).
   */
  async closeMeetupGroup(groupId: string, userId: string): Promise<MeetupGroup> {
    const group = await this.meetupGroupRepo.findOne({ where: { id: groupId } });
    if (!group) throw new NotFoundException('Meetup group not found');

    if (group.creatorId !== userId) {
      throw new ForbiddenException('Only the group creator can close the group');
    }

    group.status = MeetupGroupStatus.CLOSED;
    return this.meetupGroupRepo.save(group);
  }

  /**
   * List all meetup groups for an event.
   */
  async listMeetupGroupsForEvent(eventId: string): Promise<
    (MeetupGroup & { memberCount: number })[]
  > {
    const groups = await this.meetupGroupRepo.find({
      where: { eventId, status: MeetupGroupStatus.OPEN },
      order: { createdAt: 'ASC' },
    });

    const enriched = await Promise.all(
      groups.map(async (g) => {
        const memberCount = await this.meetupMemberRepo.count({
          where: { groupId: g.id },
        });
        return { ...g, memberCount };
      }),
    );

    return enriched;
  }

  /**
   * Get members of a meetup group.
   */
  async getMeetupGroupMembers(groupId: string): Promise<MeetupMember[]> {
    const group = await this.meetupGroupRepo.findOne({ where: { id: groupId } });
    if (!group) throw new NotFoundException('Meetup group not found');

    return this.meetupMemberRepo.find({
      where: { groupId },
      order: { joinedAt: 'ASC' },
    });
  }

  // ── Social Referral Incentive Program (#1536) ──────────────────────────────

  /**
   * Generates a unique, collision-resistant referral code.
   */
  private generateUniqueReferralCode(): string {
    const chars = 'ABCDEFGHJKLMNPQRSTUVWXYZ23456789';
    let code = 'REF-';
    for (let i = 0; i < 6; i++) {
      code += chars.charAt(randomInt(0, chars.length));
    }
    return code;
  }

  /**
   * Generates a unique social share referral link for a user.
   * Rewarding users when their shared links result in new ticket purchases.
   */
  async generate_referral_link(
    userId: string,
    dto: GenerateReferralLinkDto = {},
  ): Promise<Referral> {
    if (!userId) {
      throw new BadRequestException('User ID is required to generate a referral link');
    }

    let code = '';
    let isUnique = false;
    for (let attempt = 0; attempt < 10; attempt++) {
      code = this.generateUniqueReferralCode();
      const existing = await this.referralRepo.findOne({ where: { code } });
      if (!existing) {
        isUnique = true;
        break;
      }
    }

    if (!isUnique) {
      code = `REF-${randomBytes(4).toString('hex').toUpperCase()}`;
    }

    const baseUrl =
      this.configService?.get<string>('FRONTEND_URL') ||
      process.env.FRONTEND_URL ||
      'https://lumentix.com';

    const queryParams = new URLSearchParams({ ref: code });
    if (dto.eventId) {
      queryParams.set('eventId', dto.eventId);
    }
    const link = `${baseUrl}/tickets?${queryParams.toString()}`;

    const expiresAt = new Date(Date.now() + 30 * 24 * 60 * 60 * 1000); // 30 days validity

    // Discount-code rewards were never redeemable at checkout, so they are not offered.
    if (dto.rewardType === RewardType.DISCOUNT_CODE) {
      throw new BadRequestException('Discount code rewards are not supported');
    }
    const rewardType = RewardType.LOYALTY_POINTS;
    const rewardValue = 100;

    const referral = this.referralRepo.create({
      referrerId: userId,
      code,
      link,
      status: ReferralStatus.PENDING,
      rewardIssued: false,
      rewardType,
      rewardValue,
      eventId: dto.eventId ?? null,
      expiresAt,
    });

    const saved = await this.referralRepo.save(referral);
    this.logger.log(`Generated referral link ${code} for user ${userId}`);
    return saved;
  }

  /**
   * Tracks a conversion when a referred friend purchases a ticket.
   * Enforces that referrers cannot refer themselves and codes are not expired.
   */
  async track_referral_conversion(
    refereeId: string,
    dto: TrackReferralConversionDto,
  ): Promise<Referral> {
    if (!refereeId) {
      throw new BadRequestException('Referee ID is required');
    }

    const referral = await this.referralRepo.findOne({
      where: { code: dto.referralCode },
    });

    if (!referral) {
      throw new NotFoundException(`Referral code "${dto.referralCode}" not found`);
    }

    if (referral.referrerId === refereeId) {
      throw new BadRequestException('Self-referrals are not permitted; referrer cannot be referee');
    }

    if (referral.status === ReferralStatus.CONVERTED) {
      // Idempotent for the same buyer and ticket.
      if (referral.refereeId === refereeId && referral.ticketId === dto.ticketId) {
        return referral;
      }
      throw new BadRequestException('Referral code has already been converted');
    }

    if (referral.expiresAt && referral.expiresAt.getTime() < Date.now()) {
      referral.status = ReferralStatus.EXPIRED;
      await this.referralRepo.save(referral);
      throw new BadRequestException('Referral code has expired');
    }

    const ticket = await this.ticketRepo.findOne({ where: { id: dto.ticketId } });
    if (!ticket) {
      throw new NotFoundException('Ticket not found');
    }
    if (ticket.ownerId !== refereeId) {
      throw new ForbiddenException('Ticket does not belong to you');
    }
    if (ticket.status !== 'valid') {
      throw new BadRequestException('Ticket is not valid');
    }
    if (ticket.createdAt.getTime() < referral.createdAt.getTime()) {
      throw new BadRequestException('Ticket was purchased before the referral was created');
    }
    if (referral.eventId && ticket.eventId !== referral.eventId) {
      throw new BadRequestException('Ticket is for a different event');
    }
    if (await this.referralRepo.findOne({ where: { ticketId: ticket.id } })) {
      throw new BadRequestException('Ticket has already been used for a referral');
    }

    // Conditional update so that only one caller can convert the code.
    const claim = await this.referralRepo.update(
      { id: referral.id, status: ReferralStatus.PENDING },
      {
        refereeId,
        ticketId: ticket.id,
        eventId: referral.eventId ?? ticket.eventId,
        status: ReferralStatus.CONVERTED,
        convertedAt: new Date(),
      },
    );
    if (!claim.affected) {
      throw new BadRequestException('Referral code has already been converted');
    }

    this.logger.log(
      `Referral ${referral.code} converted for ticket ${ticket.id} by referee ${refereeId}`,
    );

    try {
      await this.issue_referral_reward(referral.id);
    } catch (err) {
      // rewardIssued was rolled back, so an admin can retry.
      this.logger.warn(
        `Automated reward issuance postponed for referral ${referral.id}: ${(err as Error).message}`,
      );
    }

    return (await this.referralRepo.findOne({ where: { id: referral.id } }))!;
  }

  /**
   * Awards the referrer's loyalty points exactly once. The claim and the loyalty
   * write share a transaction, so a failed award leaves rewardIssued = false.
   */
  async issue_referral_reward(
    referralId: string,
  ): Promise<{
    referral: Referral;
    rewardDetails: { type: RewardType; value: number };
  }> {
    const referral = await this.referralRepo.findOne({ where: { id: referralId } });
    if (!referral) {
      throw new NotFoundException(`Referral with ID "${referralId}" not found`);
    }

    if (referral.status !== ReferralStatus.CONVERTED) {
      throw new BadRequestException('Referral must be in CONVERTED status before issuing reward');
    }

    const value = referral.rewardValue || 100;
    const result = {
      referral,
      rewardDetails: { type: RewardType.LOYALTY_POINTS, value },
    };
    if (referral.rewardIssued) return result;
    if (!this.loyaltyService) {
      throw new BadRequestException('Loyalty service is unavailable');
    }
    const loyalty = this.loyaltyService;

    await this.dataSource.transaction(async (em) => {
      const claim = await em.update(
        Referral,
        { id: referral.id, rewardIssued: false },
        { rewardIssued: true },
      );
      if (!claim.affected) return;
      await loyalty.awardLoyaltyPoints(
        {
          userId: referral.referrerId,
          points: value,
          eventId: referral.eventId ?? undefined,
          description: `Referral bonus for code ${referral.code}`,
        },
        em,
      );
    });

    referral.rewardIssued = true;
    return result;
  }

  // CamelCase aliases
  generateReferralLink = this.generate_referral_link.bind(this);
  trackReferralConversion = this.track_referral_conversion.bind(this);
  issueReferralReward = this.issue_referral_reward.bind(this);

  /**
   * Retrieves all referrals created by a specific user.
   */
  async getMyReferrals(userId: string): Promise<Referral[]> {
    return this.referralRepo.find({
      where: { referrerId: userId },
      order: { createdAt: 'DESC' },
    });
  }

  /**
   * Validates and retrieves referral info by code.
   */
  async getReferralByCode(code: string): Promise<Referral> {
    const referral = await this.referralRepo.findOne({ where: { code } });
    if (!referral) {
      throw new NotFoundException(`Referral code "${code}" not found`);
    }
    return referral;
  }

  /**
   * Retrieves summary statistics of referrals and earned rewards for a user.
   */
  async getReferralStats(userId: string): Promise<{
    totalCreated: number;
    convertedCount: number;
    pendingCount: number;
    totalPointsEarned: number;
    discountCodesEarned: number;
  }> {
    const referrals = await this.getMyReferrals(userId);
    const converted = referrals.filter((r) => r.status === ReferralStatus.CONVERTED);
    const pending = referrals.filter((r) => r.status === ReferralStatus.PENDING);
    const pointsRewards = converted.filter(
      (r) => r.rewardIssued && r.rewardType === RewardType.LOYALTY_POINTS,
    );
    const discountRewards = converted.filter(
      (r) => r.rewardIssued && r.rewardType === RewardType.DISCOUNT_CODE,
    );

    const totalPointsEarned = pointsRewards.reduce((sum, r) => sum + (r.rewardValue || 0), 0);

    return {
      totalCreated: referrals.length,
      convertedCount: converted.length,
      pendingCount: pending.length,
      totalPointsEarned,
      discountCodesEarned: discountRewards.length,
    };
  }
}
