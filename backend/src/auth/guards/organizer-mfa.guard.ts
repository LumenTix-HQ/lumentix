import {
  CanActivate,
  ExecutionContext,
  ForbiddenException,
  Injectable,
} from '@nestjs/common';
import { ConfigService } from '@nestjs/config';
import { Reflector } from '@nestjs/core';
import { ROLES_KEY, Role } from '../../common/decorators/roles.decorator';
import { AuthenticatedRequest } from '../../common/interfaces/authenticated-request.interface';

export const MFA_REQUIRED_ERROR_CODE = 'MFA_REQUIRED';

/**
 * MFA_REQUIRED_FOR_ORGANIZERS turns enforcement on or off. When it is unset,
 * enforcement is on everywhere except NODE_ENV=test, so existing test suites
 * that drive organizer routes keep working without enrolling MFA.
 */
export function isMfaRequiredForOrganizers(config: ConfigService): boolean {
  const raw = config.get<string | boolean>('MFA_REQUIRED_FOR_ORGANIZERS');
  if (raw === undefined || raw === null || raw === '') {
    return config.get<string>('NODE_ENV') !== 'test';
  }
  return raw === true || String(raw).trim().toLowerCase() === 'true';
}

/**
 * Requires organizers to have signed in with a second factor before they
 * can use organizer-only routes (handlers whose @Roles include ORGANIZER).
 *
 * Apply after the JWT guard and RolesGuard. Routes without an organizer
 * role requirement, anonymous requests and other roles pass through; the
 * other guards decide those.
 */
@Injectable()
export class OrganizerMfaGuard implements CanActivate {
  constructor(
    private readonly reflector: Reflector,
    private readonly configService: ConfigService,
  ) {}

  canActivate(context: ExecutionContext): boolean {
    if (!isMfaRequiredForOrganizers(this.configService)) return true;

    const requiredRoles = this.reflector.getAllAndOverride<string[]>(
      ROLES_KEY,
      [context.getHandler(), context.getClass()],
    );
    if (!requiredRoles?.includes(Role.ORGANIZER)) return true;

    const { user } = context.switchToHttp().getRequest<AuthenticatedRequest>();
    if (!user || String(user.role).toLowerCase() !== String(Role.ORGANIZER)) {
      return true;
    }
    if (user.mfa === true) return true;

    throw new ForbiddenException({
      statusCode: 403,
      // `error` survives the global HttpExceptionFilter; clients can branch
      // on it to send the organizer to MFA enrolment.
      error: MFA_REQUIRED_ERROR_CODE,
      message:
        'Organizers must enable multi-factor authentication and sign in with it to manage events.',
    });
  }
}
