import { ExecutionContext, ForbiddenException } from '@nestjs/common';
import { ConfigService } from '@nestjs/config';
import { Reflector } from '@nestjs/core';
import { Role, Roles } from '../../common/decorators/roles.decorator';
import {
  isMfaRequiredForOrganizers,
  OrganizerMfaGuard,
} from './organizer-mfa.guard';

class Routes {
  @Roles(Role.ORGANIZER)
  manage() {}

  @Roles(Role.ORGANIZER, Role.ADMIN)
  shared() {}

  @Roles(Role.ADMIN)
  adminOnly() {}

  open() {}
}

function contextFor(
  handler: keyof Routes,
  user?: Record<string, unknown>,
): ExecutionContext {
  return {
    getHandler: () => Routes.prototype[handler],
    getClass: () => Routes,
    switchToHttp: () => ({ getRequest: () => ({ user }) }),
  } as unknown as ExecutionContext;
}

function configWith(values: Record<string, unknown>): ConfigService {
  return { get: (key: string) => values[key] } as unknown as ConfigService;
}

describe('OrganizerMfaGuard', () => {
  const guard = (values: Record<string, unknown> = {}) =>
    new OrganizerMfaGuard(new Reflector(), configWith(values));

  it('rejects an organizer whose session was not MFA-verified', () => {
    expect(() =>
      guard().canActivate(
        contextFor('manage', { id: 'o', role: 'organizer', mfa: false }),
      ),
    ).toThrow(ForbiddenException);
  });

  it('returns a machine-readable MFA_REQUIRED code', () => {
    try {
      guard().canActivate(contextFor('manage', { id: 'o', role: 'organizer' }));
      fail('expected ForbiddenException');
    } catch (error) {
      expect((error as ForbiddenException).getResponse()).toMatchObject({
        error: 'MFA_REQUIRED',
      });
    }
  });

  it('allows an organizer with an MFA-verified session', () => {
    expect(
      guard().canActivate(
        contextFor('manage', { id: 'o', role: 'organizer', mfa: true }),
      ),
    ).toBe(true);
  });

  it('only applies to organizers', () => {
    expect(
      guard().canActivate(contextFor('shared', { id: 'a', role: 'admin' })),
    ).toBe(true);
  });

  it('ignores routes that do not require the organizer role', () => {
    const user = { id: 'o', role: 'organizer', mfa: false };
    expect(guard().canActivate(contextFor('adminOnly', user))).toBe(true);
    expect(guard().canActivate(contextFor('open', user))).toBe(true);
  });

  it('lets anonymous requests through for the auth guards to decide', () => {
    expect(guard().canActivate(contextFor('manage'))).toBe(true);
  });

  it('can be switched off with MFA_REQUIRED_FOR_ORGANIZERS=false', () => {
    expect(
      guard({ MFA_REQUIRED_FOR_ORGANIZERS: 'false' }).canActivate(
        contextFor('manage', { id: 'o', role: 'organizer' }),
      ),
    ).toBe(true);
  });

  describe('isMfaRequiredForOrganizers', () => {
    it.each([
      [{}, true],
      [{ NODE_ENV: 'production' }, true],
      [{ NODE_ENV: 'development' }, true],
      [{ NODE_ENV: 'test' }, false],
      [{ NODE_ENV: 'test', MFA_REQUIRED_FOR_ORGANIZERS: 'true' }, true],
      [{ NODE_ENV: 'production', MFA_REQUIRED_FOR_ORGANIZERS: false }, false],
      [{ MFA_REQUIRED_FOR_ORGANIZERS: true }, true],
    ])('%j -> %s', (values, expected) => {
      expect(isMfaRequiredForOrganizers(configWith(values))).toBe(expected);
    });
  });
});
