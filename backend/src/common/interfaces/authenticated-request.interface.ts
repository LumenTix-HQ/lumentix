import { Request } from 'express';
import { Role } from 'src/common/decorators/roles.decorator';

export interface AuthenticatedUser {
  id: string;
  role: Role;
  email?: string;
  /** True when the access token was issued after a second-factor check. */
  mfa?: boolean;
}

export interface AuthenticatedRequest extends Request {
  user: AuthenticatedUser;
}
