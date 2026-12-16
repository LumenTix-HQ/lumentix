import type { Event, EventFilters } from '@/types/event';

const API_BASE = process.env.NEXT_PUBLIC_API_URL ?? 'http://localhost:8000';
export const ITEMS_PER_PAGE = 12;

export async function fetchEventsFromAPI(filters: EventFilters, page: number): Promise<Event[]> {
  const params = new URLSearchParams({ page: String(page), limit: String(ITEMS_PER_PAGE) });
  if (filters.search) params.set('search', filters.search);
  if (filters.categories?.length) params.set('categoryIds', filters.categories.join(','));
  if (filters.status) params.set('status', filters.status);
  if (filters.dateFrom) params.set('startAfter', `${filters.dateFrom}T00:00:00.000Z`);
  if (filters.dateTo) params.set('startBefore', `${filters.dateTo}T23:59:59.999Z`);
  const res = await fetch(`${API_BASE}/events?${params}`);
  if (!res.ok) throw new Error('Failed to fetch events');
  const data = await res.json();
  return Array.isArray(data) ? data : (data.data ?? []);
}
