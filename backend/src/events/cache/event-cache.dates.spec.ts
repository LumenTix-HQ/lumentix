import { EventCacheService } from './event-cache.service';

describe('EventCacheService dates', () => {
  it('returns Date objects after a round trip', async () => {
    const store = new Map<string, string>();
    const cache = new EventCacheService({
      set: jest.fn(async (k: string, v: string) => store.set(k, v)),
      get: jest.fn(async (k: string) => store.get(k) ?? null),
    } as never);

    await cache.cacheEventMetadata('e1', {
      startDate: new Date('2030-01-01T00:00:00Z'),
      endDate: new Date('2030-01-02T00:00:00Z'),
    });
    const read = await cache.fetchCachedMetadata('e1');

    expect(read.startDate.getTime()).toBe(Date.UTC(2030, 0, 1));
    expect(new Date() < read.endDate).toBe(true);
  });
});
