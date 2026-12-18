import { UnauthorizedException } from '@nestjs/common';
import { ConfigService } from '@nestjs/config';
import { JwtStrategy } from './jwt.strategy';

describe('JwtStrategy', () => {
  let strategy: JwtStrategy;
  const usersServiceMock = { findById: jest.fn() };

  beforeEach(() => {
    jest.clearAllMocks();
    strategy = new JwtStrategy(
      usersServiceMock as any,
      {
        getOrThrow: jest
          .fn()
          .mockReturnValue('test-secret-that-is-long-enough'),
      } as unknown as ConfigService,
    );
  });

  it('uses the role from the database rather than the token', async () => {
    usersServiceMock.findById.mockResolvedValueOnce({
      id: 'user-1',
      role: 'EVENT_GOER',
      status: 'active',
    });

    const result = await strategy.validate({
      sub: 'user-1',
      role: 'ADMIN',
    });

    expect(result).toEqual({ id: 'user-1', role: 'event_goer', mfa: false });
  });

  it('rejects a blocked user', async () => {
    usersServiceMock.findById.mockResolvedValueOnce({
      id: 'user-1',
      role: 'ADMIN',
      status: 'blocked',
    });

    await expect(
      strategy.validate({ sub: 'user-1', role: 'ADMIN' }),
    ).rejects.toThrow(UnauthorizedException);
  });
});
