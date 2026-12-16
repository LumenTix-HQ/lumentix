import { useEffect, useState } from 'react';
import { apiGet } from '@/lib/api-client';

const DEFAULT_BASE_DELAY_MS = 3000;
const DEFAULT_MAX_DELAY_MS = 30000;
const DEFAULT_MAX_ATTEMPTS = 10;

const TERMINAL_STATUSES = new Set(['CONFIRMED', 'FAILED']);

export interface UsePaymentStatusOptions {
  maxAttempts?: number;
  baseDelayMs?: number;
  maxDelayMs?: number;
}

/**
 * Exponential backoff delay for a given attempt (0-indexed), capped at maxDelay.
 * e.g. 3s, 6s, 12s, 24s, 30s, 30s, …
 */
export function getBackoffDelay(
  attempt: number,
  baseDelayMs = DEFAULT_BASE_DELAY_MS,
  maxDelayMs = DEFAULT_MAX_DELAY_MS,
): number {
  return Math.min(baseDelayMs * 2 ** attempt, maxDelayMs);
}

export default function usePaymentStatus(
  paymentId: string | null,
  options: UsePaymentStatusOptions = {},
) {
  const {
    maxAttempts = DEFAULT_MAX_ATTEMPTS,
    baseDelayMs = DEFAULT_BASE_DELAY_MS,
    maxDelayMs = DEFAULT_MAX_DELAY_MS,
  } = options;

  const [status, setStatus] = useState<string | null>(null);
  const [isPolling, setIsPolling] = useState(false);
  const [timedOut, setTimedOut] = useState(false);

  useEffect(() => {
    if (!paymentId) return;

    let cancelled = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let attempt = 0;

    setTimedOut(false);
    setIsPolling(true);

    const scheduleNext = () => {
      if (cancelled) return;
      // Stop polling once we've exhausted the attempt budget; surface a
      // "still processing" fallback instead of polling forever.
      if (attempt >= maxAttempts) {
        setIsPolling(false);
        setTimedOut(true);
        return;
      }
      const delay = getBackoffDelay(attempt, baseDelayMs, maxDelayMs);
      attempt += 1;
      timer = setTimeout(tick, delay);
    };

    const tick = async () => {
      if (cancelled) return;
      try {
        const data = await apiGet<{ status: string }>(`/payments/${paymentId}/status`);
        if (cancelled) return;
        const next = String(data.status).toUpperCase();
        setStatus(next);
        if (TERMINAL_STATUSES.has(next)) {
          setIsPolling(false);
          return;
        }
      } catch {
        // ignore transient network errors; the backoff will retry
      }
      scheduleNext();
    };

    // Poll immediately, then back off exponentially.
    tick();

    return () => {
      cancelled = true;
      if (timer) clearTimeout(timer);
    };
  }, [paymentId, maxAttempts, baseDelayMs, maxDelayMs]);

  return { status, isPolling, timedOut };
}
