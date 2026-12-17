import { lookup } from 'dns/promises';
import type { LookupAddress } from 'dns';
import { Agent } from 'https';
import { BlockList, isIP } from 'net';

const BLOCKED_V4: Array<[string, number]> = [
  ['0.0.0.0', 8],
  ['10.0.0.0', 8],
  ['100.64.0.0', 10],
  ['127.0.0.0', 8],
  ['169.254.0.0', 16], // link-local incl. cloud metadata
  ['172.16.0.0', 12],
  ['192.0.0.0', 24],
  ['192.168.0.0', 16],
  ['198.18.0.0', 15],
  ['224.0.0.0', 4],
  ['240.0.0.0', 4],
];

const BLOCKED_V6: Array<[string, number]> = [
  ['::', 96], // unspecified, loopback, IPv4-compatible
  ['::ffff:0:0', 96], // IPv4-mapped, in dotted or hex spelling
  ['::ffff:0:0:0', 96], // IPv4-translated
  ['64:ff9b::', 96], // NAT64
  ['64:ff9b:1::', 48],
  ['100::', 64],
  ['2001::', 32], // Teredo
  ['2001:db8::', 32],
  ['2002::', 16], // 6to4
  ['fc00::', 7],
  ['fe80::', 10],
  ['fec0::', 10],
  ['ff00::', 8], // multicast
];

// Kept apart: one list would compare IPv4 against the mapped IPv6 range.
const blockedV4 = new BlockList();
for (const [base, bits] of BLOCKED_V4) blockedV4.addSubnet(base, bits, 'ipv4');
const blockedV6 = new BlockList();
for (const [base, bits] of BLOCKED_V6) blockedV6.addSubnet(base, bits, 'ipv6');

/** True for private, loopback, link-local, metadata and reserved addresses. */
export function isBlockedIp(ip: string): boolean {
  const version = isIP(ip);
  if (version === 4) return blockedV4.check(ip, 'ipv4');
  if (version === 6) return blockedV6.check(ip, 'ipv6');
  return true;
}

/**
 * DNS lookup for the outbound socket itself, so the address that was checked is
 * the address that is contacted (no rebinding between check and connect).
 */
export function safeLookup(
  hostname: string,
  options: { all?: boolean },
  callback: (
    error: Error | null,
    address?: string | LookupAddress[],
    family?: number,
  ) => void,
): void {
  lookup(hostname, { all: true }).then(
    (addresses) => {
      if (!addresses.length || addresses.some((a) => isBlockedIp(a.address))) {
        callback(new Error('URL resolves to a blocked address'));
      } else if (options.all) {
        callback(null, addresses);
      } else {
        callback(null, addresses[0]!.address, addresses[0]!.family);
      }
    },
    (error) => callback(error),
  );
}

export const publicOnlyHttpsAgent = new Agent({ lookup: safeLookup as never });

/**
 * Throws unless `rawUrl` is an https URL whose host resolves only to public
 * addresses. Call again right before every outbound request (DNS can change
 * between configuration and delivery).
 */
export async function assertPublicHttpsUrl(rawUrl: string): Promise<URL> {
  let url: URL;
  try {
    url = new URL(rawUrl);
  } catch {
    throw new Error('Invalid URL');
  }
  if (url.protocol !== 'https:') throw new Error('Only https URLs are allowed');

  const host = url.hostname.replace(/^\[|\]$/g, '');
  if (host === 'localhost' || host.endsWith('.localhost')) {
    throw new Error('URL host is not allowed');
  }

  const addresses = isIP(host)
    ? [{ address: host }]
    : await lookup(host, { all: true });
  if (addresses.length === 0 || addresses.some((a) => isBlockedIp(a.address))) {
    throw new Error('URL resolves to a blocked address');
  }
  return url;
}
