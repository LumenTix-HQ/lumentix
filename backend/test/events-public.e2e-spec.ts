import { ExecutionContext } from '@nestjs/common';
import { EventsAuthGuard } from '../src/events/optional-auth.guard';
import { EventsController } from '../src/events/events.controller';

// Guard-level check that the two read handlers accept a missing token.
describe('public event reads (#1772)', () => {
  const guard = new EventsAuthGuard();
  const ctx = (handler: unknown) =>
    ({ getHandler: () => handler }) as unknown as ExecutionContext;

  it('lets GET /events and GET /events/:id through without a user', () => {
    for (const handler of [EventsController.prototype.list, EventsController.prototype.getById]) {
      expect(guard.handleRequest(null, false, null, ctx(handler))).toBeUndefined();
    }
  });

  it('still rejects anonymous writes', () => {
    expect(() =>
      guard.handleRequest(null, false, null, ctx(EventsController.prototype.create)),
    ).toThrow();
  });
});
