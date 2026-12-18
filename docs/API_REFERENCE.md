# Lumentix API Reference

This is the entry-point reference for building against Lumentix: the NestJS
REST API, the Soroban smart contract, the events both surfaces emit, and how
the pieces fit together. It links out to the deeper documents that already
exist in this repo (`contract/ERRORS.md`, `contract/USAGE_EXAMPLES.md`)
instead of duplicating them.

## Contents

- [Architecture overview](#architecture-overview)
- [REST API](#rest-api)
  - [Authentication](#authentication)
  - [Multi-factor authentication (MFA)](#multi-factor-authentication-mfa)
  - [Endpoint groups](#endpoint-groups)
  - [Error format](#error-format)
  - [Rate limiting](#rate-limiting)
- [Smart contract interface](#smart-contract-interface)
  - [Core lifecycle functions](#core-lifecycle-functions)
  - [Group bookings: batch ticket transfer](#group-bookings-batch-ticket-transfer)
  - [Promo codes with usage limits](#promo-codes-with-usage-limits)
  - [Errors](#errors)
  - [Events](#events)
- [Integration guidelines](#integration-guidelines)
- [Code samples](#code-samples)
- [Runnable sandboxes](#runnable-sandboxes)

---

## Architecture overview

```
frontend (Next.js)  ──HTTP──>  backend (NestJS, /backend)  ──DB/Redis──> Postgres, Redis
       │                              │
       │                              └──RPC──> Soroban contract (/contract) on Stellar
       └────────────────────wallet signing (Freighter/Albedo)────────────────────┘
```

- The **backend** (`backend/`) is the system of record for accounts, event
  metadata, off-chain analytics, notifications, etc. It talks to the chain
  where a feature is inherently on-chain (ticket ownership, escrow, payments).
- The **contract** (`contract/`) is the Soroban smart contract
  (`LumentixContract` in `contract/src/lumentix_contract.rs`) that owns
  ticket issuance, escrow, and every feature that needs trustless
  verification.
- The **frontend** (`frontend/`) is the reference client for both surfaces —
  see `frontend/lib/api-client.ts` for the REST client and
  `frontend/lib/stellar.ts` for contract invocation helpers.

---

## REST API

### Base URLs

| Environment | URL |
|---|---|
| Local dev | `http://localhost:3000` |
| Staging/Production | set via your deployment's `API_BASE_URL` |

Interactive, always-current Swagger docs are mounted at **`/api`** whenever
`NODE_ENV !== 'production'` (see `backend/src/main.ts`). Use Swagger for the
authoritative, per-endpoint request/response schema — the tables below are a
map of what exists, not a full schema dump.

### Authentication

Two authentication schemes are supported:

1. **Email/password + JWT** — standard bearer token flow.
2. **Wallet signature challenge** — for wallet-first clients that never send
   a password.

```
POST /auth/register          { email, password, name }        → 201 user created
POST /auth/login             { email, password }               → { access_token, refresh_token }, or an MFA challenge (below)
POST /auth/refresh           { refreshToken }                   → { access_token, refresh_token }
GET  /auth/me                Authorization: Bearer <token>      → current user
POST /auth/logout            Authorization: Bearer <token>       → 200
POST /auth/verify-email      { token }                          → 200
POST /auth/resend-verification { email }                        → 200
POST /auth/forgot-password   { email }                          → 200 (always, to avoid email enumeration)
POST /auth/reset-password    { token, newPassword }             → 200
POST /auth/wallet-challenge  { publicKey }                       → { challenge } — sign this with your wallet
POST /auth/wallet-verify     { publicKey, signature }            → { accessToken, refreshToken }
GET  /auth/google            → redirects to Google OAuth
GET  /auth/google/callback   → OAuth callback, issues JWT
```

Send the JWT on every subsequent request:

```
Authorization: Bearer <accessToken>
```

Wallet-signature flow in short: request a challenge string tied to your
public key, sign it locally with your wallet (Freighter, Albedo, etc.),
then POST the signature back to receive a session JWT — the backend never
sees your secret key.

### Multi-factor authentication (MFA)

Organizers and admins can protect their accounts with a second factor: a
TOTP authenticator app or an SMS code. When MFA is on, every first-factor
login (password, wallet signature or Google) stops halfway and returns a
challenge instead of tokens:

```
POST /auth/login  { email, password }
→ 200 { mfa_required: true, mfa_token: "<5-minute challenge>", mfa_method: "totp" | "sms", expires_in: 300 }
```

Finish the login by exchanging the challenge and a code (a TOTP code, the
texted SMS code, or one of the backup codes):

```
POST /auth/mfa/verify-token  { mfaToken, code }  → { access_token, refresh_token }
```

The resulting access token carries an `mfa: true` claim. The challenge token
can't be used as an access token. Wrong codes count toward a per-account and
per-IP lockout, and the endpoint is rate-limited to 10 requests a minute.

**Organizer enforcement.** Organizer-only event-management routes (the
`/events` controller) reject organizers whose session wasn't MFA-verified
with `403 { error: "MFA_REQUIRED" }`. Send the organizer through MFA setup
when you see that error. Admins and attendee or public routes are not
affected. The check is on by default and turned off with
`MFA_REQUIRED_FOR_ORGANIZERS=false` (it is also off when `NODE_ENV=test`).

All routes below need a bearer token except `verify-token`:

| Endpoint | Body | Returns |
|---|---|---|
| `POST /auth/mfa/enable-totp/init` | — | `{ secret, qrCode, manualEntryKey }`, shown only this once |
| `POST /auth/mfa/enable-totp/verify` | `{ code }` | `{ method, backupCodes, access_token, refresh_token }`: MFA is on and older sessions are revoked |
| `POST /auth/mfa/enable-sms` | `{ phoneNumber }` | `{ verificationCodeSent, expiresInSeconds }` |
| `POST /auth/mfa/enable-sms/verify` | `{ code }` | Same as `enable-totp/verify` |
| `POST /auth/mfa/verify-token` | `{ mfaToken, code }` | `{ access_token, refresh_token }` |
| `GET /auth/mfa/status` | — | `{ enabled, method, verifiedAt, backupCodesRemaining, setupPending }`, never secrets |
| `POST /auth/mfa/regenerate-backup-codes` | `{ code }` | `{ backupCodes }` |
| `POST /auth/mfa/disable` | `{ code }` | `{ message }`; needs a valid current code |

The enable routes are limited to organizers and admins. Backup codes (10)
are shown once, are single-use, and are stored hashed. TOTP secrets and phone
numbers are encrypted at rest, and each TOTP code works only once. SMS
delivery needs a provider bound to the `MFA_SMS_SENDER` provider token;
without one, SMS codes are not delivered, so use TOTP. Enabling, disabling
and regenerating backup codes are written to the audit log.

### Endpoint groups

Full CRUD/detail schemas live in Swagger (`/api`); this table is the map of
what each router covers so you know where to look.

| Prefix | Module | Covers |
|---|---|---|
| `/auth` | `auth` | Registration, login, JWT refresh, wallet challenge auth, OAuth |
| `/auth/mfa` | `auth/mfa` | TOTP/SMS second factor: setup, login verification, backup codes, disable |
| `/users` | `users` | Profile CRUD, preferences |
| `/events` | `events` | Event CRUD, publish/cancel/complete lifecycle, images, series, emergency/weather alerts, stats |
| `/events/:eventId/tickets` | `events` | Tickets for a given event + sales summary |
| `/events/:eventId/accessibility` | `accessibility` | Accessibility accommodation booking |
| `/events/:eventId/impact` | `impact` | Environmental/carbon impact tracking |
| `/events/:eventId/venues` | `venues` | Venue/seat layout for an event |
| `/events/:eventId/vip-tiers` | `vip` | VIP tier configuration |
| `/events/:eventId/capacity` | `venues` (`iot-capacity`) | Real-time IoT capacity feed |
| `/events/:eventId/sponsors`, `/events/:eventId/tiers` | `sponsors` | Sponsor tier registration & contributions |
| `/tickets` | `tickets` | Issue, transfer, verify (QR), resale status |
| `/tickets` (dynamic QR) | `tickets/dynamic-qr` | Rotating QR codes for check-in |
| `/tickets` (verification) | `tickets/verification` | Gate-side ticket verification |
| `/resale`, `/resale/marketplace` | `tickets/resale` | Secondary market listings |
| `/payments` | `payments` | Payment intents, confirmation, refunds, history, season passes |
| `/payments/analytics` | `payments` | Payment analytics |
| `/payments/multisig` | `payments/multisig` | Multi-sig escrow release approvals |
| `/refunds` | `payments/refunds` | Bulk refund pipeline |
| `/mobile-payments` | `mobile-payments` | Mobile money / carrier billing |
| `/reviews` | `reviews` | Event reviews & organizer reputation |
| `/insurance` | `insurance` | Ticket insurance purchase & claims |
| `/sponsors` | `sponsors` | Cross-event sponsor management |
| `/venues` | `venues` | Venue directory |
| `/vip` | `vip` | Cross-event VIP management |
| `/streaming` | `streaming` | Hybrid/virtual event streaming access |
| `/loyalty` | `loyalty` | Points, tiers, rewards |
| `/gamification` | `gamification` | Badges, challenges, leaderboards |
| `/recommendations` | `recommendations` | Personalized event recommendations |
| `/scheduling` | `scheduling` | AI scheduling optimization |
| `/social` | `social` | Social sharing/collab features |
| `/collaboration` | `collaboration` | Multi-organizer collaboration |
| `/analytics` | `analytics` | Event/organizer analytics |
| `/performance/events` | `performance` | Performance monitoring |
| `/currencies`, `/exchange-rates` | `currencies`, `exchange-rates` | Multi-currency pricing |
| `/wallet` | `wallet` | Wallet linking to user accounts |
| `/stellar` | `stellar` | Stellar network helpers (fees, network passphrase, etc.) |
| `/decentralized-storage` (`/storage`) | `decentralized-storage` | IPFS/Arweave asset pinning |
| `/categories` | `categories` | Event category taxonomy |
| `/chat` | `chat` | In-app messaging |
| `/transactions` | `transactions` | Cross-cutting transaction ledger |
| `/admin`, `/admin/audit` | `admin`, `audit` | Admin console + audit log |
| `/age-verification` | `age-verification` | Server-signed age proofs + age-gated event compliance |
| `/events/:eventId/terms-of-service` | `terms-of-service` | Organizer ToS templates, custom waivers, checkout ToS agreement validation |
| `/telemetry` | `telemetry` | Real-time system health, API latency metrics, error telemetry |
| `/scan-analytics` | `scan-analytics` | Ticket scanning rates and entrance velocity analytics |
| `/pass-packages` | `pass-packages` | Cross-event multi-pass packages and bundles |
| `/merch-preorder` | `merch-preorder` | Ticket checkout merchandise pre-ordering |
| `/privacy` | `privacy` | GDPR data export requests and account deletion compliance |
| `/health` | `health` | Liveness/readiness probes |
| `/internal/*` | `internal` | Service-to-service only — see `docs/internal-api.md` |
| `/webhooks` | `webhooks` | Inbound webhook receivers (payment providers, etc.) |

### Telemetry and platform health

The admin console at `/admin/telemetry` polls platform telemetry every 15
seconds. It displays the latest five-minute response latency, API request
volume, server error rate, process uptime, and per-node heartbeat status.
Requests outside `/telemetry` and `/health` are sampled automatically; node
heartbeats are recorded once a minute.

| Endpoint | Access | Description |
|---|---|---|
| `GET /telemetry/health` | Admin | Recent API metrics and node heartbeat status |
| `GET /telemetry/status?hoursBack=1` | Admin | Up to 1,000 recent metric samples; `hoursBack` accepts 1–168 |
| `POST /telemetry/metrics` | Admin | Record a metric sample |
| `GET /health` | Public | Live DB, Redis, Stellar, and SMTP dependency checks |

Telemetry samples are stored in `telemetry_metrics`; run the backend database
migrations before enabling telemetry collection.

### Error format

Every error response (from `HttpExceptionFilter`) has this shape regardless
of which module threw it:

```json
{
  "statusCode": 404,
  "message": "Event not found",
  "allMessages": ["Event not found"],
  "error": "Not Found",
  "timestamp": "2026-07-29T12:00:00.000Z",
  "path": "/events/123",
  "method": "GET"
}
```

`allMessages` is always an array — for `class-validator` DTO failures it
contains every field error, while `message` holds just the first one for
convenience.

### Rate limiting

A global Redis-backed limiter allows **100 requests per 60 seconds** per
client by default (`ThrottlerModule` in `backend/src/app.module.ts`).
Individual routes may apply a stricter `@Throttle(...)` (e.g. `auth/login`).
Exceeding the limit returns `429 Too Many Requests`.

---

## Smart contract interface

The contract lives at `contract/src/lumentix_contract.rs` (entry point
`LumentixContract`) plus a smaller standalone `TicketContract` in
`contract/src/contract/mod.rs` used for the original escrow/validator demo
flow. Types are in `contract/src/types.rs`, storage helpers in
`contract/src/storage.rs`, errors in `contract/src/error.rs`, and events in
`contract/src/events/mod.rs`.

For the exhaustive, code-sample-driven walkthrough see
**`contract/USAGE_EXAMPLES.md`**, and for a full per-error breakdown see
**`contract/ERRORS.md`**. This section is the map of what's there.

### Core lifecycle functions

| Function | Purpose |
|---|---|
| `initialize(admin)` | One-time contract setup |
| `create_event(...)`, `update_event`, `update_event_status`, `cancel_event`, `complete_event` | Event lifecycle |
| `purchase_ticket`, `batch_purchase_tickets`, `mint_batch_tickets` | Ticket issuance |
| `use_ticket`, `batch_use_tickets`, `revoke_ticket` | Check-in / gate control |
| `transfer_ticket`, `batch_transfer_tickets`, `batch_transfer_to_recipients` | Peer-to-peer ticket transfer, single or batched (see [below](#group-bookings-batch-ticket-transfer)) |
| `refund_ticket` | Refunds for cancelled events |
| `release_escrow`, `get_escrow_balance` | Organizer payout |
| `submit_event_review`, `validate_reviewer_attendance`, `calculate_reputation_score` | Attendance-gated reviews & organizer reputation |
| `propose_upgrade`, `vote_on_upgrade`, `execute_upgrade` | Governance-gated contract upgrades |
| `purchase_insurance`, `process_insurance_claim` | Optional ticket insurance |
| `create_venue_layout`, `select_seat` | Seat-map based venues |
| `create_pass_package`, `deduct_pass_allowance`, `check_pass_balance` | Cross-event pass packages (e.g. any 3 of 10 events) |
| `submit_anonymous_survey`, `verify_attendance_proof`, `compile_survey_results` | Attendance-gated anonymous feedback surveys |
| `initialize_schedule_vote`, `cast_schedule_vote`, `tally_vote_results` | Ticket-holder voting on schedule slots |
| `create_promo_code`, `apply_promo_code_discount`, `validate_promo_code_limits`, `deactivate_promo_code`, `get_promo_code`, `get_promo_code_user_usage` | Promo codes with expiry, global and per-user limits (see [below](#promo-codes-with-usage-limits)) |

Every mutating call that requires authorization calls
`<address>.require_auth()` before touching storage — always simulate first
(`try_<fn>` in the generated client) to catch `LumentixError`s without
spending network fees.

### Group bookings: batch ticket transfer

One wallet can move several tickets in a single transaction, which costs
less than one `transfer_ticket` call per ticket and is all-or-nothing.

| Function | Signature | Use it for |
|---|---|---|
| `batch_transfer_tickets` | `(ticket_ids: Vec<u64>, to: Address, from: Address)` | Every ticket goes to the same recipient |
| `batch_transfer_to_recipients` | `(ticket_ids: Vec<u64>, recipients: Vec<Address>, from: Address)` | `recipients[i]` gets `ticket_ids[i]` (one ticket per guest) |

Both call `from.require_auth()` once for the whole batch. Before writing
anything, an internal `validate_batch_recipients` check rejects the batch if:

- `ticket_ids` is empty, contains the same ID twice, or its length differs
  from `recipients` → `InvalidAmount`
- it holds more than `MAX_BATCH_TRANSFER_SIZE` (20) tickets →
  `BatchTransferLimitExceeded`
- any recipient is `from` → `InvalidAddress`
- any single ticket fails the checks `transfer_ticket` applies (wrong owner,
  already used, revoked, event status, transfer blackout) → that ticket's error

If one ticket fails, no ticket moves. On success each ticket is recorded
exactly as a single transfer would record it, and one summary event is
published: `BatchTicketsTransferred` (topic `batchtrn`, data
`(from, to, ticket_ids)`) or `BatchTicketsDistributed` (topic `batchdst`,
data `(from, ticket_ids, recipients)`).

```rust
// Group organizer bought 3 tickets and hands one to each guest.
let tickets = vec![&env, t1, t2, t3];
let guests = vec![&env, alice.clone(), bob.clone(), carol.clone()];
client.batch_transfer_to_recipients(&tickets, &guests, &organizer_wallet);

// Or move all of them to one co-host.
client.batch_transfer_tickets(&tickets, &co_host, &organizer_wallet);
```

### Promo codes with usage limits

Promo codes are scoped to one event and keyed by `(event_id, code)`.

| Function | Who signs | Description |
|---|---|---|
| `create_promo_code(organizer, event_id, code, discount_bps, expires_at, max_global_uses, max_uses_per_user)` | Event organizer | Creates an active code. `discount_bps` is 1–10,000 (100 bps = 1%). `expires_at` is a ledger timestamp in seconds and must be in the future. `0` for either limit means unlimited. |
| `validate_promo_code_limits(event_id, code, user)` | Nobody (read-only) | `Ok(())` if `user` could redeem the code right now, otherwise the error below. Use it to show "code applied" in checkout before payment. |
| `apply_promo_code_discount(event_id, code, user, amount) -> i128` | `user` | Validates, records one use for the code and one for `user`, and returns the discounted amount. The discount is rounded down, so rounding never lowers the price. |
| `deactivate_promo_code(organizer, event_id, code)` | Event organizer | Turns the code off. Existing redemptions are unaffected. |
| `get_promo_code(event_id, code)` / `get_promo_code_user_usage(event_id, code, user)` | Nobody (read-only) | Current `PromoCode` record (including `total_uses`) / how many times `user` has used it |

A code is redeemable only while all of these hold; the checks run in this order:

| Check | Error |
|---|---|
| The code exists for this event | `PromoCodeNotFound` |
| It is active | `PromoCodeInactive` |
| `now <= expires_at` (the expiry second itself still works) | `PromoCodeExpired` |
| `max_global_uses == 0` or `total_uses < max_global_uses` | `PromoCodeGlobalLimitReached` |
| `max_uses_per_user == 0` or the user's uses `< max_uses_per_user` | `PromoCodeUserLimitReached` |

Creation errors: `Unauthorized` (caller isn't the event organizer),
`InvalidPromoDiscount`, `InvalidTimeRange` (expiry not in the future),
`PromoCodeAlreadyExists`. Events: `PromoCodeCreated` (`promocrea`),
`PromoCodeApplied` (`promoappl`, includes original and discounted amounts),
`PromoCodeDeactivated` (`promodeac`).

```rust
// 20% off, valid for 7 days, 100 redemptions in total, 2 per buyer.
let code = String::from_str(&env, "EARLYBIRD");
let expires_at = env.ledger().timestamp() + 7 * 24 * 60 * 60;
client.create_promo_code(&organizer, &event_id, &code, &2_000u32, &expires_at, &100u32, &2u32);

// At checkout: check first, then redeem when paying.
client.validate_promo_code_limits(&event_id, &code, &buyer);
let price = client.apply_promo_code_discount(&event_id, &code, &buyer, &10_000_000i128);
assert_eq!(price, 8_000_000);
```

### Errors

All contract errors are a single `LumentixError` enum (`contracterror`,
`u32` codes) — see `contract/src/error.rs` for the full, numbered list and
`contract/ERRORS.md` for a per-error "when it occurs / how to resolve"
writeup. Client-side, prefer the `try_*` variant of any call so failures come
back as a typed `Result` instead of a failed transaction:

```rust
match client.try_purchase_ticket(&buyer, &event_id, &payment) {
    Ok(Ok(ticket_id)) => { /* success */ }
    Ok(Err(LumentixError::EventSoldOut)) => { /* handle */ }
    Err(_) => { /* host/network error */ }
}
```

### Events

The contract publishes a topic-tagged event for nearly every state
transition (ticket transfers, check-ins, reviews, upgrades, insurance
claims, etc.) — see the full list exported from `contract/src/lib.rs` and
implemented in `contract/src/events/mod.rs`. Each event struct exposes a
static `emit(&env, ...)` and publishes under a short (≤9 char) topic symbol,
e.g.:

```rust
pub struct TicketPurchased;
impl TicketPurchased {
    pub fn emit(env: &Env, ticket_id: u64, event_id: u64, buyer: Address, price: i128) { ... }
}
```

Index these from an off-chain indexer via `getEvents` on the Soroban RPC,
filtering by contract ID and topic.

Events emitted by the pass package, survey and schedule voting functions:

| Event | Emitted by |
|---|---|
| `PassPackageCreated` | `create_pass_package` |
| `PassAllowanceDeducted` | `deduct_pass_allowance` |
| `AnonymousSurveySubmitted` | `submit_anonymous_survey` (never includes the respondent's address or ticket) |
| `SurveyResultsCompiled` | `compile_survey_results` |
| `ScheduleVoteInitialized` | `initialize_schedule_vote` |
| `ScheduleVoteCast` | `cast_schedule_vote` |
| `ScheduleVoteFinalized` | `tally_vote_results` |

Events emitted by batch transfer and promo codes:

| Event | Topic | Emitted by |
|---|---|---|
| `BatchTicketsTransferred` | `batchtrn` | `batch_transfer_tickets` |
| `BatchTicketsDistributed` | `batchdst` | `batch_transfer_to_recipients` |
| `PromoCodeCreated` | `promocrea` | `create_promo_code` |
| `PromoCodeApplied` | `promoappl` | `apply_promo_code_discount` |
| `PromoCodeDeactivated` | `promodeac` | `deactivate_promo_code` |

---

## Integration guidelines

1. **Pick the right surface.** Anything that must be independently
   verifiable on-chain (ticket ownership, payment escrow, attendance proofs)
   belongs in the contract. Everything else (search, notifications,
   analytics, recommendations) belongs in the backend.
2. **Simulate before you send.** Use `try_*` contract calls and the
   backend's validation-pipe error responses to fail fast in development.
3. **Auth once, reuse everywhere.** A single wallet-verify or
   email/password login gives you a JWT valid for both the backend and, via
   `frontend/contexts/WalletContext.tsx`, wallet session state for signing
   contract transactions.
4. **Respect the rate limiter.** Batch reads where possible; the default
   budget is 100 req/min per client.
5. **Watch contract events, don't poll contract state.** Polling `get_*`
   view functions for every ticket is wasteful — subscribe to the relevant
   emitted event instead.
6. **Non-production only tooling.** Swagger (`/api`) and any `/testing/*`
   routes are unavailable when `NODE_ENV=production` — don't build a
   production integration against them.

---

## Code samples

### REST: purchase flow (TypeScript)

```typescript
const api = 'http://localhost:3000';

const { accessToken } = await fetch(`${api}/auth/login`, {
  method: 'POST',
  headers: { 'Content-Type': 'application/json' },
  body: JSON.stringify({ email, password }),
}).then((r) => r.json());

const intent = await fetch(`${api}/payments/intent`, {
  method: 'POST',
  headers: {
    'Content-Type': 'application/json',
    Authorization: `Bearer ${accessToken}`,
  },
  body: JSON.stringify({ eventId, quantity: 1 }),
}).then((r) => r.json());

// Sign `intent.xdr` with the user's wallet, then confirm:
await fetch(`${api}/payments/confirm`, {
  method: 'POST',
  headers: {
    'Content-Type': 'application/json',
    Authorization: `Bearer ${accessToken}`,
  },
  body: JSON.stringify({ paymentId: intent.id, signedXdr }),
});
```

### Contract: purchase + check-in (Rust test harness style)

```rust
let admin = Address::generate(&env);
let organizer = Address::generate(&env);
let buyer = Address::generate(&env);

client.initialize(&admin);
let event_id = client.create_event(
    &organizer, &name, &description, &location,
    &start_time, &end_time, &ticket_price, &max_tickets,
);

let ticket_id = client.purchase_ticket(&buyer, &event_id, &ticket_price);
client.use_ticket(&ticket_id, &organizer); // gate check-in
```

### Contract: pass packages, surveys and schedule votes (Rust test harness style)

```rust
// Organizer sells a pass for any 2 of 3 events; the holder redeems one entry.
let events = vec![&env, event_a, event_b, event_c];
let package_id = client.create_pass_package(&organizer, &holder, &events, &2u32, &expires_at);
let remaining = client.deduct_pass_allowance(&holder, &package_id, &event_a);
let (remaining, eligible) = client.check_pass_balance(&package_id);

// After a completed event, a checked-in attendee submits 1-5 ratings anonymously.
let survey_id = client.submit_anonymous_survey(
    &event_id, &ticket_id, &attendee, &signature, &vec![&env, 5u32, 4u32], &comment,
);
let results = client.compile_survey_results(&event_id); // averages x100

// Ticket holders pick who plays a slot; anyone can tally after the deadline.
let vote_id = client.initialize_schedule_vote(
    &organizer, &event_id, &slot_name, &candidates, &voting_deadline,
);
client.cast_schedule_vote(&ticket_holder, &vote_id, &0u32);
let finalized = client.tally_vote_results(&vote_id);
```

### Contract: JS client (soroban-client / stellar-sdk)

```typescript
import { Contract, SorobanRpc, TransactionBuilder, Networks } from '@stellar/stellar-sdk';

const server = new SorobanRpc.Server('https://soroban-testnet.stellar.org');
const contract = new Contract(CONTRACT_ID);

const tx = new TransactionBuilder(sourceAccount, {
  fee: '1000000',
  networkPassphrase: Networks.TESTNET,
})
  .addOperation(contract.call('purchase_ticket', buyerAddr, eventIdU64, priceI128))
  .setTimeout(30)
  .build();

const simulated = await server.simulateTransaction(tx);
// inspect simulated.result / simulated.error before signing + submitting
```

---

## Runnable sandboxes

Live-hosted CodeSandbox links aren't checked into source control (URLs would
go stale and can't be verified from this repo), but the snippets below are
self-contained CodeSandbox/StackBlitz-ready projects — paste each into a new
sandbox to get an interactive playground.

### Sandbox 1 — REST client (Node + `sandbox.config.json` for CodeSandbox)

```json
// sandbox.config.json
{ "template": "node" }
```

```json
// package.json
{
  "name": "lumentix-rest-sandbox",
  "version": "1.0.0",
  "main": "index.js",
  "scripts": { "start": "node index.js" },
  "dependencies": { "node-fetch": "^3.3.0" }
}
```

```javascript
// index.js
import fetch from 'node-fetch';

const API = process.env.LUMENTIX_API ?? 'http://localhost:3000';

async function main() {
  const events = await fetch(`${API}/events`).then((r) => r.json());
  console.log('Upcoming events:', events);
}

main().catch(console.error);
```

### Sandbox 2 — Wallet-signed contract call (browser + Freighter)

```json
// package.json
{
  "name": "lumentix-contract-sandbox",
  "version": "1.0.0",
  "dependencies": {
    "@stellar/stellar-sdk": "^12.0.0",
    "@stellar/freighter-api": "^2.0.0"
  }
}
```

```typescript
// index.ts
import * as Freighter from '@stellar/freighter-api';
import { Contract, SorobanRpc, TransactionBuilder, Networks } from '@stellar/stellar-sdk';

async function purchaseTicket(eventId: bigint, price: bigint) {
  const { address } = await Freighter.requestAccess();
  const server = new SorobanRpc.Server('https://soroban-testnet.stellar.org');
  const account = await server.getAccount(address);
  const contract = new Contract(process.env.CONTRACT_ID!);

  const tx = new TransactionBuilder(account, {
    fee: '1000000',
    networkPassphrase: Networks.TESTNET,
  })
    .addOperation(contract.call('purchase_ticket', address, eventId, price))
    .setTimeout(30)
    .build();

  const { signedTxXdr } = await Freighter.signTransaction(tx.toXDR(), {
    networkPassphrase: Networks.TESTNET,
  });

  return server.sendTransaction(TransactionBuilder.fromXDR(signedTxXdr, Networks.TESTNET));
}
```

### Sandbox 3 — Organizer ToS Configuration & Checkout Validation

```typescript
// checkout-tos.ts
import axios from 'axios';

const API_BASE = process.env.API_BASE_URL || 'http://localhost:3000';

async function verifyCheckoutTos(eventId: string, agreedVersion: number) {
  // 1. Fetch active terms to render for user agreement
  const { data: tos } = await axios.get(`${API_BASE}/events/${eventId}/terms-of-service`);
  console.log(`Active ToS Version: ${tos.version}`);
  console.log(`Terms: ${tos.termsContent}`);

  // 2. Validate agreement version prior to payment execution
  const { data: isValid } = await axios.post(
    `${API_BASE}/events/${eventId}/terms-of-service/validate/${agreedVersion}`
  );

  if (!isValid) {
    throw new Error('The agreed Terms of Service version is no longer active.');
  }

  console.log('Terms of Service validated successfully.');
  return true;
}
```

### Sandbox 4 — Organizer login with MFA

```typescript
// organizer-mfa-login.ts
import axios from 'axios';
import * as readline from 'node:readline/promises';

const API_BASE = process.env.API_BASE_URL || 'http://localhost:3000';

async function organizerLogin(email: string, password: string) {
  const { data } = await axios.post(`${API_BASE}/auth/login`, { email, password });
  if (!data.mfa_required) return data; // { access_token, refresh_token }

  const rl = readline.createInterface({ input: process.stdin, output: process.stdout });
  const code = await rl.question(`Enter your ${data.mfa_method.toUpperCase()} code: `);
  rl.close();

  const { data: tokens } = await axios.post(`${API_BASE}/auth/mfa/verify-token`, {
    mfaToken: data.mfa_token,
    code,
  });
  return tokens; // access token now carries mfa: true
}

organizerLogin(process.env.EMAIL!, process.env.PASSWORD!).then((t) =>
  console.log('Signed in:', Object.keys(t)),
);
```

All four sandboxes assume a locally running backend (`backend/README.md`) and/or
a deployed testnet contract (`contract/SETUP.md`).
