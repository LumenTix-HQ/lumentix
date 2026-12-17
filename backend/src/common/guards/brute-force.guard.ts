import { CanActivate, ExecutionContext, Injectable } from '@nestjs/common';
import { ThrottlerException } from '@nestjs/throttler';
import { BruteForceService } from '../services/brute-force.service';

@Injectable()
export class BruteForceGuard implements CanActivate {
  constructor(private readonly bruteForceService: BruteForceService) {}

  async canActivate(context: ExecutionContext): Promise<boolean> {
    const request = context.switchToHttp().getRequest<Record<string, any>>();
    const ip = this.getIp(request);
    if (!ip) {
      return true;
    }

    const email = this.getEmail(request);
    const locked = email
      ? await this.bruteForceService.isLoginLocked(email, ip)
      : await this.bruteForceService.isLocked(ip);
    if (locked) {
      throw new ThrottlerException(
        'Too many requests from this IP, try again later.',
      );
    }

    return true;
  }

  private getIp(request: Record<string, any> | undefined): string {
    const forwarded = request?.headers?.['x-forwarded-for'];
    if (typeof forwarded === 'string' && forwarded.trim()) {
      return forwarded.split(',')[0].trim();
    }
    return String(
      request?.ip ?? request?.connection?.remoteAddress ?? '',
    ).trim();
  }

  private getEmail(
    request: Record<string, any> | undefined,
  ): string | undefined {
    const email = request?.body?.email;
    if (typeof email !== 'string') return undefined;
    const trimmed = email.trim();
    return trimmed ? trimmed : undefined;
  }
}
