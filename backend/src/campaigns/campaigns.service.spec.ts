import { BadRequestException } from '@nestjs/common';
import { CampaignsService } from './campaigns.service';

describe('CampaignsService A/B testing', () => {
  let service: CampaignsService;
  let campaignRepository: { findOne: jest.Mock; save: jest.Mock };
  let variantRepository: { find: jest.Mock; save: jest.Mock };
  let recipientRepository: { create: jest.Mock; save: jest.Mock };
  let eventRepository: { findOne: jest.Mock };
  let ticketRepository: { find: jest.Mock };
  let usersService: { find: jest.Mock };
  let mailerService: { queueEmail: jest.Mock };

  beforeEach(() => {
    campaignRepository = {
      findOne: jest.fn(),
      save: jest
        .fn()
        .mockImplementation((campaign) => Promise.resolve(campaign)),
      update: jest.fn().mockResolvedValue({ affected: 1 }),
    } as any;
    variantRepository = {
      find: jest.fn(),
      save: jest.fn(),
    };
    recipientRepository = {
      create: jest.fn((recipient) => recipient),
      save: jest.fn().mockResolvedValue(undefined),
    };
    eventRepository = { findOne: jest.fn() };
    ticketRepository = { find: jest.fn().mockResolvedValue([]) };
    usersService = { find: jest.fn().mockResolvedValue([]) };
    mailerService = { queueEmail: jest.fn().mockResolvedValue(undefined) };

    service = new CampaignsService(
      campaignRepository as any,
      variantRepository as any,
      recipientRepository as any,
      mailerService as any,
      eventRepository as any,
      ticketRepository as any,
      usersService as any,
    );
  });

  it('rejects weights for variants outside the campaign', async () => {
    campaignRepository.findOne.mockResolvedValue({
      id: 'campaign-1',
      organizerId: 'organizer-1',
      status: 'draft',
    });
    variantRepository.find.mockResolvedValue([
      { id: 'variant-a', label: 'A' },
      { id: 'variant-b', label: 'B' },
    ]);

    await expect(
      service.splitAudience(
        'campaign-1',
        {
          recipientUserIds: ['user-1'],
          variantWeights: { 'unknown-variant': 100 },
        },
        'organizer-1',
      ),
    ).rejects.toThrow(BadRequestException);
    expect(usersService.find).not.toHaveBeenCalled();
    expect(recipientRepository.save).not.toHaveBeenCalled();
  });

  it('selects the variant with the strongest weighted open and click rates', async () => {
    const campaign = {
      id: 'campaign-1',
      organizerId: 'organizer-1',
      status: 'testing',
    };
    const variants = [
      {
        id: 'variant-a',
        label: 'A',
        sentCount: 100,
        openCount: 90,
        clickCount: 10,
      },
      {
        id: 'variant-b',
        label: 'B',
        sentCount: 100,
        openCount: 40,
        clickCount: 50,
      },
    ];
    campaignRepository.findOne.mockResolvedValue(campaign);
    variantRepository.find.mockResolvedValue(variants);

    const result = await service.selectWinningVariant(
      'campaign-1',
      'organizer-1',
    );

    expect(result.winner.id).toBe('variant-b');
    expect(campaign.winningVariantId).toBe('variant-b');
    expect(campaign.status).toBe('completed');
  });

  describe('access control (#1766)', () => {
    const draft = { id: 'c', organizerId: 'organizer-1', eventId: 'e', status: 'draft' };
    const variants = [{ id: 'a' }, { id: 'b' }];

    it('rejects a foreign reader', async () => {
      campaignRepository.findOne.mockResolvedValue(draft);
      await expect(
        service.getCampaignForRequester('c', { id: 'intruder' }),
      ).rejects.toThrow();
    });

    it('rejects a foreign event on create', async () => {
      eventRepository.findOne.mockResolvedValue({ organizerId: 'someone-else' });
      await expect(
        service.createCampaign({ name: 'n', eventId: 'e' }, 'organizer-1'),
      ).rejects.toThrow('do not own');
    });

    it('rejects a non-attendee recipient', async () => {
      campaignRepository.findOne.mockResolvedValue(draft);
      variantRepository.find.mockResolvedValue(variants);
      await expect(
        service.splitAudience('c', { recipientUserIds: ['u'] }, 'organizer-1'),
      ).rejects.toThrow('valid ticket');
      expect(mailerService.queueEmail).not.toHaveBeenCalled();
    });

    it('does not send twice', async () => {
      campaignRepository.findOne.mockResolvedValue(draft);
      variantRepository.find.mockResolvedValue(variants);
      ticketRepository.find.mockResolvedValue([{ ownerId: 'u' }]);
      usersService.find.mockResolvedValue([{ id: 'u', email: 'u@example.com' }]);
      (campaignRepository as any).update.mockResolvedValue({ affected: 0 });
      await expect(
        service.splitAudience('c', { recipientUserIds: ['u'] }, 'organizer-1'),
      ).rejects.toThrow('already been split');
      expect(mailerService.queueEmail).not.toHaveBeenCalled();
    });
  });
});
