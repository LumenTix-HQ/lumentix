import { describe, it, expect, vi } from 'vitest';
import { fetchEventsFromAPI } from '@/lib/events/fetch-events';
import type { EventFilters } from '@/types/event';

const none: EventFilters = {
  search: '',
  categories: [],
  dateFrom: '',
  dateTo: '',
  priceMin: '',
  priceMax: '',
  status: '',
};

async function queryFor(filters: Partial<EventFilters>) {
  const fetchMock = vi.fn().mockResolvedValue({ ok: true, json: async () => ({ data: [] }) });
  vi.stubGlobal('fetch', fetchMock);
  await fetchEventsFromAPI({ ...none, ...filters }, 1);
  vi.unstubAllGlobals();
  return new URL(fetchMock.mock.calls[0][0]).search;
}

describe('fetchEventsFromAPI (#1784)', () => {
  it('sends category ids', async () => {
    expect(await queryFor({ categories: ['a', 'b'] })).toBe('?page=1&limit=12&categoryIds=a%2Cb');
  });

  it('sends the date range', async () => {
    expect(await queryFor({ dateFrom: '2027-01-01', dateTo: '2027-01-31' })).toBe(
      '?page=1&limit=12&startAfter=2027-01-01T00%3A00%3A00.000Z&startBefore=2027-01-31T23%3A59%3A59.999Z',
    );
  });

  it('sends the status', async () => {
    expect(await queryFor({ status: 'published' as EventFilters['status'] })).toBe(
      '?page=1&limit=12&status=published',
    );
  });
});
