/**
 * For `Test.createTestingModule(...).useMocker(autoMock)`: any dependency a spec
 * does not provide gets a mock whose methods are created on first use, so a new
 * constructor argument no longer breaks every suite.
 */
const NOT_MOCKED = new Set([
  'then', // otherwise the mock looks like a promise
  'onModuleInit',
  'onModuleDestroy',
  'onApplicationBootstrap',
  'onApplicationShutdown',
  'beforeApplicationShutdown',
]);

export function autoMock(): unknown {
  const methods = new Map<string, jest.Mock>();
  return new Proxy(
    {},
    {
      get(_target, key) {
        if (typeof key !== 'string' || NOT_MOCKED.has(key)) return undefined;
        if (!methods.has(key)) methods.set(key, jest.fn());
        return methods.get(key);
      },
    },
  );
}
