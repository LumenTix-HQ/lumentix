import { Injectable, UnauthorizedException } from '@nestjs/common';
import { ConfigService } from '@nestjs/config';
import { PassportStrategy } from '@nestjs/passport';
import { ExtractJwt, Strategy } from 'passport-jwt';
import { UsersService } from '../../users/users.service';
import { UserStatus } from '../../users/enums/user-status.enum';
import { MfaService } from '../mfa/mfa.service';

export interface JwtPayload {
  sub: string;
  role: string;
  /** Set when the session was opened with a second factor. */
  mfa?: boolean;
  /** Only special-purpose tokens (e.g. MFA challenges) carry a type. */
  typ?: string;
}

@Injectable()
export class JwtStrategy extends PassportStrategy(Strategy) {
  constructor(
    private readonly usersService: UsersService,
    configService: ConfigService,
  ) {
    super({
      jwtFromRequest: ExtractJwt.fromAuthHeaderAsBearerToken(),
      ignoreExpiration: false,
      secretOrKey: configService.getOrThrow<string>('JWT_SECRET'),
    });
  }

  async validate(payload: JwtPayload) {
    // Access tokens never carry `typ`; refuse anything that does.
    if (payload.typ) {
      throw new UnauthorizedException();
    }
    // findById throws NotFoundException if user doesn't exist
    const user = await this.usersService.findById(payload.sub);
    if (!user) {
      throw new UnauthorizedException();
    }
    if (user.status === UserStatus.BLOCKED) {
      throw new UnauthorizedException('User account is blocked.');
    }

    if ((user as any).deletedAt) {
      throw new UnauthorizedException('User account is deleted.');
    }

    // This is attached to request.user on protected routes. `mfa` is only
    // true while the account still has MFA on, so disabling MFA takes effect
    // at once rather than when the token expires.
    return {
      id: payload.sub,
      role: String((user as any).role).toLowerCase(),
      mfa: payload.mfa === true && MfaService.isEnabled(user.mfaConfig),
    };
  }
}
