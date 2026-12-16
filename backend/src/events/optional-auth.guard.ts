import { ExecutionContext, Injectable, SetMetadata } from '@nestjs/common';
import { AuthGuard } from '@nestjs/passport';

const OPTIONAL_AUTH = 'optionalAuth';

/** Marks a handler that anonymous callers may use; a valid token is still read. */
export const OptionalAuth = () => SetMetadata(OPTIONAL_AUTH, true);

/** JWT guard that only tolerates a missing or bad token on @OptionalAuth handlers. */
@Injectable()
export class EventsAuthGuard extends AuthGuard('jwt') {
  handleRequest<TUser>(err: any, user: any, info: any, context: ExecutionContext, status?: any): TUser {
    if (Reflect.getMetadata(OPTIONAL_AUTH, context.getHandler())) {
      return (user || undefined) as TUser;
    }
    return super.handleRequest(err, user, info, context, status);
  }
}
