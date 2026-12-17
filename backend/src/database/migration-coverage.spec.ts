import * as fs from 'fs';
import * as path from 'path';

/** Tables that still have no migration (#1726). This list may only shrink. */
const MISSING_BASELINE = new Set([
  'achievements',
  'arbitrators',
  'audit_logs',
  'bridge_transfers',
  'challenge_participations',
  'challenges',
  'currencies',
  'dispute_arbitrations',
  'event_reviews',
  'event_series',
  'events',
  'exchange_rates',
  'gamification_badges',
  'gamification_profiles',
  'gamification_user_badges',
  'iot_sensors',
  'leaderboard_entries',
  'organizer_reputations',
  'payments',
  'refund_disputes',
  'registrations',
  'reviews',
  'seats',
  'social_referrals',
  'sponsor_contributions',
  'sponsor_tiers',
  'streaming_configs',
  'tax_receipts',
  'tickets',
  'transactions',
  'user_achievements',
  'users',
  'venue_capacity_snapshots',
  'venue_sections',
  'venues',
  'viewer_stream_sessions',
  'vip_assignments',
  'vip_tiers',
  'wallet_challenges',
]);

const SRC = path.join(__dirname, '..');
const read = (file: string) => fs.readFileSync(path.join(SRC, file), 'utf8');
const files = fs.readdirSync(SRC, { recursive: true }) as string[];

const created = new Set<string>();
for (const file of files) {
  if (!file.startsWith(path.join('database', 'migrations'))) continue;
  if (!file.endsWith('.ts')) continue;
  const source = read(file);
  for (const pattern of [
    /CREATE TABLE\s+(?:IF NOT EXISTS\s+)?"?(?:public"?\."?)?(\w+)/gi,
    /new Table\(\{\s*name:\s*'(\w+)'/g,
  ]) {
    for (const match of source.matchAll(pattern)) created.add(match[1]!);
  }
}

const tables = files
  .filter((file) => file.endsWith('.entity.ts'))
  .flatMap((file) => [
    ...read(file).matchAll(/@Entity\(\s*(?:\{\s*name:\s*)?'([^']+)'/g),
  ])
  .map((match) => match[1]!);

describe('migration coverage', () => {
  it('has a migration for every new entity', () => {
    expect(
      tables.filter((t) => !created.has(t) && !MISSING_BASELINE.has(t)),
    ).toEqual([]);
  });

  it('drops tables from the missing list once they are migrated', () => {
    expect([...MISSING_BASELINE].filter((t) => created.has(t))).toEqual([]);
  });
});
