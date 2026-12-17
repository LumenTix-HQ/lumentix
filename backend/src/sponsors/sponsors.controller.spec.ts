import { autoMock } from '../test-utils/auto-mock';
import { Test, TestingModule } from '@nestjs/testing';
import { Reflector } from '@nestjs/core';
import {
  EventSponsorsController,
  SponsorProfileController,
  SponsorsController,
} from './sponsors.controller';
import { SponsorsService } from './sponsors.service';
import { ContributionsService } from './contributions.service';
import { IdempotencyInterceptor } from '../common/interceptors/idempotency.interceptor';

describe('SponsorsController', () => {
  let controller: SponsorsController;

  beforeEach(async () => {
    const module: TestingModule = await Test.createTestingModule({
      controllers: [SponsorsController],
      providers: [
        { provide: SponsorsService, useValue: {} },
        { provide: ContributionsService, useValue: {} },
      ],
    })
      .useMocker(autoMock)
      .compile();

    controller = module.get<SponsorsController>(SponsorsController);
  });

  it('should be defined', () => {
    expect(controller).toBeDefined();
  });

  it('distributeEscrow() should have IdempotencyInterceptor', () => {
    const reflector = new Reflector();
    const interceptors = reflector.get(
      '__interceptors__',
      controller.distributeEscrow,
    );
    expect(interceptors).toContain(IdempotencyInterceptor);
  });
});

describe('EventSponsorsController', () => {
  let sponsorsService: {
    rotateSponsorBanners: jest.Mock;
    updateSponsorBanner: jest.Mock;
    generateSponsorReport: jest.Mock;
  };
  let controller: EventSponsorsController;

  beforeEach(() => {
    sponsorsService = {
      rotateSponsorBanners: jest.fn(),
      updateSponsorBanner: jest.fn(),
      generateSponsorReport: jest.fn(),
    };
    controller = new EventSponsorsController(sponsorsService as any);
  });

  it('returns the rotated sponsor banners for an event', () => {
    const banners = [{ id: 'sp-1', displayName: 'Stellar Co' }];
    sponsorsService.rotateSponsorBanners.mockReturnValue(banners);

    expect(controller.getBanners('e1')).toBe(banners);
    expect(sponsorsService.rotateSponsorBanners).toHaveBeenCalledWith('e1');
  });

  it('delegates banner configuration to the organizer-scoped service method', () => {
    const updated = { id: 'sp-1', weight: 5, isActive: false };
    sponsorsService.updateSponsorBanner.mockReturnValue(updated);
    const dto = { weight: 5, isActive: false };
    const req = { user: { id: 'org-1' } } as any;

    expect(controller.updateBanner('e1', 'sp-1', dto, req)).toBe(updated);
    expect(sponsorsService.updateSponsorBanner).toHaveBeenCalledWith(
      'e1',
      'sp-1',
      dto,
      'org-1',
    );
  });

  it('generates the sponsor report for the authenticated organizer', () => {
    const report = { eventId: 'e1', totalImpressions: 10 };
    sponsorsService.generateSponsorReport.mockReturnValue(report);
    const req = { user: { id: 'org-1' } } as any;

    expect(controller.getReport('e1', req)).toBe(report);
    expect(sponsorsService.generateSponsorReport).toHaveBeenCalledWith(
      'e1',
      'org-1',
    );
  });
});

describe('SponsorProfileController', () => {
  let sponsorsService: {
    getSponsorProfile: jest.Mock;
    recordSponsorImpression: jest.Mock;
    recordSponsorClick: jest.Mock;
  };
  let controller: SponsorProfileController;

  beforeEach(() => {
    sponsorsService = {
      getSponsorProfile: jest.fn(),
      recordSponsorImpression: jest.fn().mockResolvedValue(undefined),
      recordSponsorClick: jest.fn().mockResolvedValue(undefined),
    };
    controller = new SponsorProfileController(sponsorsService as any);
  });

  it('returns the sponsor profile', () => {
    const profile = { userId: 'sponsor-1', events: [] };
    sponsorsService.getSponsorProfile.mockReturnValue(profile);

    expect(controller.getProfile('sponsor-1')).toBe(profile);
    expect(sponsorsService.getSponsorProfile).toHaveBeenCalledWith('sponsor-1');
  });

  it('records banner impressions and clicks', async () => {
    await controller.recordImpression('sp-1');
    await controller.recordClick('sp-1');

    expect(sponsorsService.recordSponsorImpression).toHaveBeenCalledWith(
      'sp-1',
    );
    expect(sponsorsService.recordSponsorClick).toHaveBeenCalledWith('sp-1');
  });
});
