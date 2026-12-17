# Changelog

All notable changes to Lumentix are documented here.

---

## [Unreleased]

### Added

#### Attendee heatmap visualization for venue layouts
Closes #1820

Real-time crowd density overlays on interactive venue maps so organizers can monitor congestion zones.

**Contract (`contract/src/heatmap.rs`)**
- `aggregate_scan_positions` — folds a batch of scanner (x, y) positions into spatial grid tiles; supports full-snapshot (`reset=true`) and incremental modes; rejects out-of-bounds, empty, or oversized batches
- `generate_heatmap_tiles` — returns occupied tiles with a 0–4 density level (level 4 = congested)
- `stream_heatmap_updates` — returns only tiles changed after a client-supplied sequence cursor, keeping WebSocket payloads minimal

**Frontend (`frontend/lib/heatmap.ts`, `frontend/components/venues/AttendeeHeatmap.tsx`)**
- Canvas-based SVG overlay with live colour-coded density rings
- Backoff-aware WebSocket subscription and ARIA-labelled accessibility layer
- Full unit and accessibility test suite (`frontend/tests/lib/heatmap.test.ts`, `frontend/tests/components/venues/AttendeeHeatmap.test.tsx`)

---

#### Automatic currency conversion at checkout
Closes #1821

Buyers pay in their preferred currency; organizers receive settlement in their chosen currency.

**Contract (`contract/src/currency_conversion.rs`)**
- `fetch_live_exchange_rate` — queries registered on-chain oracles (7-decimal fixed-point); rejects unregistered currencies and stale feeds older than one hour
- `lock_exchange_rate` — pins the rate for a buyer/event pair for 5 minutes; each lock is single-use
- `convert_checkout_currency` — prices the ticket in the buyer's currency using the locked or live rate; rounds up; returns both buyer amount and organizer settlement amount

**Backend (`backend/src/currencies/checkout-currency.service.ts`, `currencies.controller.ts`)**
- REST endpoints: `GET /currencies/rate`, `POST /currencies/lock-rate`, `POST /currencies/convert`
- Rate caching with configurable TTL; organizer settlement currency stored per event

---

#### Event livestream chat moderation tools
Closes #1823

Real-time moderation controls for organizers managing livestream event chats.

**Contract (`contract/src/chat_moderation.rs`)**
- `moderate_chat_message` — checks messages against the event's word blocklist and auto-flags violations
- `set_slow_mode` — enforces a per-user posting delay (seconds) for a given event; organizer-only
- `ban_chat_user` — records a timed or permanent ban; subsequent messages from banned users are rejected

**Backend (`backend/src/chat/chat.service.ts`, `chat.controller.ts`)**
- Service methods mirror the contract functions; ban records persisted to the database
- Organizer-only guards on slow-mode and ban endpoints via JWT role check

---

#### Achievement badge NFTs for gamification milestones
Closes #1824

Soulbound (non-transferable) NFT badges minted on-chain when attendees reach gamification milestones.

**Contract (`contract/src/achievement_badge.rs`)**
- `check_milestone_eligibility` — evaluates attendee stats against configured thresholds (e.g. 10 events attended, 1000 loyalty points earned); prevents duplicate active badges
- `mint_achievement_badge` — issues a soulbound `AchievementBadge` record on-chain with typed contract events; admin/organizer authorization required
- `revoke_expired_badge` — burns badges whose validity window has lapsed while preserving the ledger audit trail
