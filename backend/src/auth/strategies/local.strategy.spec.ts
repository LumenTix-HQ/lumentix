import { UnauthorizedException } from '@nestjs/common';
import { LocalStrategy } from './local.strategy';

describe('LocalStrategy', () => {
  let strategy: LocalStrategy;
  const authServiceMock = { validateUser: jest.fn() };
  const bruteForceServiceMock = {
    recordFailedLogin: jest.fn(),
    reset: jest.fn(),
  };

  beforeEach(() => {
    jest.clearAllMocks();
    strategy = new LocalStrategy(
      authServiceMock as any,
      bruteForceServiceMock as any,
    );
  });

  const request = {
    ip: '1.2.3.4',
    headers: {},
    socket: { remoteAddress: '1.2.3.4' },
  } as any;

  it('records failed credentials against account and IP', async () => {
    authServiceMock.validateUser.mockResolvedValueOnce(null);

    await expect(
      strategy.validate(request, 'user@example.com', 'wrong'),
    ).rejects.toThrow(UnauthorizedException);
    expect(bruteForceServiceMock.recordFailedLogin).toHaveBeenCalledWith(
      'user@example.com',
      '1.2.3.4',
    );
  });

  it('resets account and IP counters after a successful login', async () => {
    const user = { id: 'user-1', email: 'user@example.com', role: 'user' };
    authServiceMock.validateUser.mockResolvedValueOnce(user);

    await expect(
      strategy.validate(request, 'user@example.com', 'correct'),
    ).resolves.toBe(user);
    expect(bruteForceServiceMock.reset).toHaveBeenCalledWith(
      'account:user@example.com',
    );
    expect(bruteForceServiceMock.reset).toHaveBeenCalledWith('1.2.3.4');
  });
});
