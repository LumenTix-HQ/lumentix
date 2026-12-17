import * as dns from 'dns/promises';
import { assertPublicHttpsUrl, isBlockedIp, safeLookup } from './safe-url';

jest.mock('dns/promises', () => ({ lookup: jest.fn() }));

describe('isBlockedIp', () => {
  it.each([
    '127.0.0.1',
    '10.1.2.3',
    '172.20.0.1',
    '192.168.1.1',
    '169.254.169.254',
    '::1',
    'fd00::1',
    '::ffff:10.0.0.1',
    '::ffff:7f00:1',
    '64:ff9b::a9fe:a9fe',
    '2002:7f00:1::',
    'ff02::1',
    '::',
  ])('blocks %s', (ip) => {
    expect(isBlockedIp(ip)).toBe(true);
  });

  it('allows public addresses', () => {
    expect(isBlockedIp('8.8.8.8')).toBe(false);
    expect(isBlockedIp('2606:4700:4700::1111')).toBe(false);
  });
});

describe('assertPublicHttpsUrl', () => {
  it('rejects non-https and internal targets', async () => {
    await expect(assertPublicHttpsUrl('http://example.com')).rejects.toThrow();
    await expect(
      assertPublicHttpsUrl('https://169.254.169.254/latest'),
    ).rejects.toThrow();
    await expect(assertPublicHttpsUrl('https://localhost/x')).rejects.toThrow();
  });

  it('accepts a public literal address', async () => {
    await expect(assertPublicHttpsUrl('https://8.8.8.8/hook')).resolves.toBeInstanceOf(URL);
  });
});

describe('safeLookup', () => {
  it('refuses a name that now resolves to an internal address', (done) => {
    (dns.lookup as jest.Mock).mockResolvedValue([{ address: '127.0.0.1', family: 4 }]);
    safeLookup('rebind.example', {}, (error) => {
      expect(error?.message).toContain('blocked');
      done();
    });
  });
});
