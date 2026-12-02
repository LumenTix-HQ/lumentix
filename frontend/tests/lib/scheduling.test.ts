import { describe, it, expect, vi, beforeEach } from 'vitest';
import { schedulingService } from '@/lib/scheduling';
import { EventCategory } from '@/types/event';
import * as apiClient from '@/lib/api-client';

describe('SchedulingService', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
  });

  it('delegates analyzeOptimalTiming to apiRequest without reading localStorage', async () => {
    const mockAnalysis = {
      recommendedStartDate: '2026-06-15T10:00:00Z',
      recommendedEndDate: '2026-06-15T12:00:00Z',
      confidence: 0.91,
      factors: {
        seasonalScore: 0.88,
        competitionScore: 0.9,
        demographicScore: 0.85,
        historicalPerformance: 0.94,
      },
      reasoning: ['Strong demand window'],
    };

    const requestSpy = vi
      .spyOn(apiClient, 'apiRequest')
      .mockResolvedValueOnce(mockAnalysis);

    const payload = {
      category: EventCategory.CONFERENCE,
      location: 'Istanbul',
      duration: 2,
      targetAudience: 'Developers',
    };

    const result = await schedulingService.analyzeOptimalTiming(payload);

    expect(requestSpy).toHaveBeenCalledWith('/scheduling/analyze-optimal-timing', {
      method: 'POST',
      body: JSON.stringify(payload),
    });
    expect(result).toEqual(mockAnalysis);
  });

  it('delegates suggestEventSchedule to apiRequest and returns live suggestions', async () => {
    const mockSuggestions = [
      {
        timeSlot: {
          startDate: '2026-06-20T14:00:00Z',
          endDate: '2026-06-20T16:00:00Z',
        },
        expectedAttendance: 220,
        revenueProjection: 11000,
        competitionLevel: 'low' as const,
        seasonalFactor: 0.87,
        confidence: 0.89,
      },
    ];

    const requestSpy = vi
      .spyOn(apiClient, 'apiRequest')
      .mockResolvedValueOnce(mockSuggestions);

    const payload = {
      category: EventCategory.WORKSHOP,
      location: 'Ankara',
      duration: 2,
      dateRange: {
        start: '2026-06-15T00:00:00Z',
        end: '2026-06-30T00:00:00Z',
      },
    };

    const result = await schedulingService.suggestEventSchedule(payload);

    expect(requestSpy).toHaveBeenCalledWith('/scheduling/suggest-schedule', {
      method: 'POST',
      body: JSON.stringify(payload),
    });
    expect(result).toEqual(mockSuggestions);
  });

  it('propagates apiRequest errors to callers', async () => {
    vi.spyOn(apiClient, 'apiRequest').mockRejectedValueOnce(new Error('Unauthorized'));

    await expect(
      schedulingService.analyzeOptimalTiming({
        category: EventCategory.CONCERT,
        location: 'Izmir',
        duration: 3,
      }),
    ).rejects.toThrow('Unauthorized');
  });
});
