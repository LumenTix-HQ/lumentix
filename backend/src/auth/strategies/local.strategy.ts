import { Injectable, UnauthorizedException } from '@nestjs/common';
import { PassportStrategy } from '@nestjs/passport';
import { Strategy } from 'passport-local';
import { Request } from 'express';
import { AuthService } from '../auth.service';
import { BruteForceService } from '../../common/services/brute-force.service';

@Injectable()
export class LocalStrategy extends PassportStrategy(Strategy) {
  constructor(
    private readonly authService: AuthService,
    private readonly bruteForceService: BruteForceService,
  ) {
    super({ usernameField: 'email', passReqToCallback: true });
  }

  async validate(req: Request, email: string, password: string) {
    const ip = this.getIp(req);
    const user = await this.authService.validateUser(email, password);
    if (!user) {
      if (ip) {
        await this.bruteForceService.recordFailedLogin(email, ip);
      }
      throw new UnauthorizedException('Invalid credentials');
    }
    if (ip) {
      await Promise.all([
        this.bruteForceService.reset(BruteForceService.accountSubject(email)),
        this.bruteForceService.reset(ip),
      ]);
    }
    return user;
  }

  private getIp(request: Request): string {
    const forwarded = request.headers?.['x-forwarded-for'];
    if (typeof forwarded === 'string' && forwarded.trim()) {
      return forwarded.split(',')[0].trim();
    }
    return String(request.ip ?? request.socket?.remoteAddress ?? '').trim();
  }
}
