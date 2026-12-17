import { WebhookDeliveryJob } from './webhook-delivery.job';

describe('WebhookDeliveryJob blocked target', () => {
  it('dead-letters without sending', async () => {
    process.env.WEBHOOK_SECRET = 'secret';
    const http = { post: jest.fn() };
    const job = new WebhookDeliveryJob(
      {} as never,
      {} as never,
      { findOne: jest.fn().mockResolvedValue({ webhookUrl: 'https://[::ffff:7f00:1]/' }) } as never,
      http as never,
      {} as never,
    );
    const deadLetter = jest
      .spyOn(job as never, 'moveToDeadLetter')
      .mockResolvedValue(undefined as never);

    await job.handle({ data: { eventId: 'e', paymentId: 'p', payload: {} } } as never);

    expect(deadLetter).toHaveBeenCalled();
    expect(http.post).not.toHaveBeenCalled();
  });
});
