import { describe, it, expect, vi, beforeEach } from 'vitest';
import { apiClient } from '@/lib/api-client';
import { SensorType } from '@/types/iot-capacity';

const mockFetch = vi.fn();
global.fetch = mockFetch;

const cases: Array<[string, () => Promise<unknown>, string, string]> = [
  ['getEventAnalyticsDashboard', () => apiClient.getEventAnalyticsDashboard('e1'), 'GET', '/analytics/events/e1/dashboard'],
  ['listEmailCampaigns', () => apiClient.listEmailCampaigns(), 'GET', '/campaigns'],
  ['createEmailCampaign', () => apiClient.createEmailCampaign({ subject: 's', bodyHtml: 'b' }), 'POST', '/campaigns'],
  ['getEmailCampaignAnalytics', () => apiClient.getEmailCampaignAnalytics('c1'), 'GET', '/campaigns/c1/analytics'],
  ['sendMarketingEmails', () => apiClient.sendMarketingEmails('c1'), 'POST', '/campaigns/c1/send'],
  ['cancelEmailCampaign', () => apiClient.cancelEmailCampaign('c1'), 'POST', '/campaigns/c1/cancel'],
  ['registerSensor', () => apiClient.registerSensor('e1', { name: 'n', type: SensorType.OCCUPANCY }), 'POST', '/events/e1/capacity/sensors'],
  ['updateCapacityLimits', () => apiClient.updateCapacityLimits('e1', { maxAttendees: 1 }), 'PUT', '/events/e1/capacity/limits'],
  ['monitorVenueCapacity', () => apiClient.monitorVenueCapacity('e1'), 'GET', '/events/e1/capacity/monitor'],
  ['optimizeSpaceUsage', () => apiClient.optimizeSpaceUsage('e1'), 'GET', '/events/e1/capacity/optimize'],
  ['getCapacityHistory', () => apiClient.getCapacityHistory('e1', undefined, 30), 'GET', '/events/e1/capacity/history?limit=30'],
];

describe('organizer API client methods', () => {
  beforeEach(() => {
    mockFetch.mockReset();
    mockFetch.mockResolvedValue({
      ok: true,
      status: 200,
      json: () => Promise.resolve({}),
    });
  });

  it.each(cases)('%s uses the proxied route', async (_name, call, method, path) => {
    await call();

    const [url, options] = mockFetch.mock.calls[0];
    expect(url).toBe(`/api/proxy${path}`);
    expect(options?.method ?? 'GET').toBe(method);
  });
});
