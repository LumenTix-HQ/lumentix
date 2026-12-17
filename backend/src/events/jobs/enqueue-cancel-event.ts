import type { Queue } from 'bull';

/**
 * The one way to queue post-cancellation work (refunds, notifications).
 * jobId is the event id, so repeat calls are ignored by Bull and
 * getCancellationStatus can look the job up.
 */
export function enqueueCancelEvent(queue: Queue, eventId: string) {
  return queue.add(
    'cancel-event',
    { eventId },
    { jobId: eventId, attempts: 5, backoff: { type: 'exponential', delay: 5000 } },
  );
}
