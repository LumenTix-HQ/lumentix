import { ExecutionContext } from '@nestjs/common';
import { ThrottlerException } from '@nestjs/throttler';
import { BruteForceGuard } from './brute-force.guard';

describe('BruteForceGuard', () => {
  let guard: BruteForceGuard;
  const bruteForceServiceMock = {
    isLocked: jest.fn(),
    isLoginLocked: jest.fn(),
  };

  beforeEach(() => {
    jest.resetAllMocks();
    bruteForceServiceMock.isLocked.mockResolvedValue(false);
    bruteForceServiceMock.isLoginLocked.mockResolvedValue(false);
    guard = new BruteForceGuard(bruteForceServiceMock as any);
  });

  it('denies request when IP is locked', async () => {
    bruteForceServiceMock.isLocked.mockResolvedValueOnce(true);
    bruteForceServiceMock.isLoginLocked.mockResolvedValueOnce(true);

    const context = {
      switchToHttp: () => ({
        getRequest: () => ({ ip: '1.2.3.4' }),
      }),
    } as unknown as ExecutionContext;

    await expect(guard.canActivate(context)).rejects.toThrow(
      ThrottlerException,
    );
  });

  it('allows request when IP is not locked', async () => {
    bruteForceServiceMock.isLocked.mockResolvedValueOnce(false);
    bruteForceServiceMock.isLoginLocked.mockResolvedValueOnce(false);

    const context = {
      switchToHttp: () => ({
        getRequest: () => ({ ip: '1.2.3.4' }),
      }),
    } as unknown as ExecutionContext;

    await expect(guard.canActivate(context)).resolves.toBe(true);
  });

  it('checks the submitted account before credentials are verified', async () => {
    bruteForceServiceMock.isLoginLocked.mockResolvedValueOnce(true);

    const context = {
      switchToHttp: () => ({
        getRequest: () => ({
          ip: '1.2.3.4',
          body: { email: ' User@Example.com ' },
        }),
      }),
    } as unknown as ExecutionContext;

    await expect(guard.canActivate(context)).rejects.toThrow(
      ThrottlerException,
    );
    expect(bruteForceServiceMock.isLoginLocked).toHaveBeenCalledWith(
      'User@Example.com',
      '1.2.3.4',
    );
    expect(bruteForceServiceMock.isLocked).not.toHaveBeenCalled();
  });
});
