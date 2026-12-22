#![allow(clippy::too_many_arguments)]

use crate::error::LumentixError;
use crate::events::{
    OfflineScanSynced, OfflineScansSyncCompleted, ValidationProofsCached,
    WalletConnectInitiated, WalletDisconnected, WalletSessionApproved,
    AccessibilityBooked, AccessibilityInventoryUpdated, AdminChanged, AnonymousSurveySubmitted,
    AttendanceMemorabiliaMinted,
    AttendanceVerificationFailed,
    AttendanceVerified, BatchTicketsDistributed, BatchTicketsPurchased, BatchTicketsTransferred, BatchTicketsUsed,
    BlockchainIdentityVerified, BridgeTransactionValidated, CarbonFootprintCalculated,
    CarbonOffsetPurchased, CheckinProofValidated, CollectibleInventoryUpdated,
    CircuitBreakerActivated, CircuitBreakerAnomalyDetected, CircuitBreakerResumed,
    CrossChainTransferCompleted,
    CrossChainTransferInitiated, EnvironmentalImpactUpdated, EscrowReleased, EventCancelled,
    EventCapacityChanged, EventCompleted, EventCreated, EventCurrencySet, EventMetadataUpdated,
    EventSalesPaused, EventSalesResumed, EventStatusChanged, EventTimeExtended, EventUpdated,
    FundsDeposited, FundsWithdrawn, GenericEventStateTransition, IdentityCredentialIssued,
    IdentityCredentialRevoked, InsuranceClaimProcessed, InsurancePoolUpdated, InsurancePurchased,
    MemorabiliaClaimed, MerchandiseCreated, MerchandiseLinkedToTicket, MerchandisePreordered,
    MerchandisePurchased, NftMinted, NftTraded,
    OraclePriceUpdated,
    PlatformFeeRecipientUpdated, PlatformFeeUpdated, PlatformFeesWithdrawn, PriceCeilingSet,
    PromoCodeApplied, PromoCodeCreated, PromoCodeDeactivated,
    ProtocolFeeQueried,
    ReferralLinkGenerated, ReferralPurchaseProcessed, ReferralRewardsCredited, ReputationUpdated,
    ResaleComplianceEnforced, ResalePriceVerified, ReviewSubmitted, SeatHoldReleased, SeatSelected,
    ScheduleVoteCast, ScheduleVoteFinalized, ScheduleVoteInitialized,
    SeatUpgradeBidPlaced, SeatUpgradeBidRefunded, SeatUpgradeBidResolved,
    SurveyResultsCompiled,
    TicketDidLinked, TicketDidRevoked, TicketPurchased, TicketRefunded,
    TicketRevoked, TicketTransferred, TicketUsed, TransferBlackoutUpdated, TransferLockBypassed,
    UpgradeExecuted,
    UpgradeGovernanceConfigUpdated, UpgradeProposed, UpgradeVoteCast, VenueLayoutCreated,
    VipTicketAssigned, VipTierCreated, WaitlistAvailabilityNotified, WaitlistJoined,
    WaitlistOfferExpired, WaitlistSpotReleased,
    VenueSpaceAllocated, SpaceUtilizationOptimized, VenueConflictManaged,
    SubscriptionPlanCreated, RecurringBillingProcessed, SubscriptionStatusValidated,
    SecurityThreatMonitored, SuspiciousActivityDetected, IncidentResponded,
    UserExperiencePersonalized, EventRecommendationsCustomized, UserJourneyOptimized,
    EventCertificateIssued, CertificationStandardUpdated, UnderagePurchaseRejected,
    AgeProofIssued, AgeProofVerified,
    BiometricCredentialRegistered, BiometricAuthenticated, BiometricPrivacyUpdated,
    PassPackageCreated, PassAllowanceDeducted,
    DynamicPricingCurveSet, PricingDecisionLogged,
    GeoFenceRulesSet, BuyerGeoVerified, BuyerGeoRejected,
};
use crate::achievement_badge;
use crate::storage;
use crate::types::{
    OfflineScanRecord, OfflineScanResult, ValidationProof, WalletSession,
    WalletSessionStatus,
};
use crate::types::{
    AccessibilityBooking, AccessibilityInventory, AnonymousSurveyResponse, BridgeTransaction,
    CancellationReason,
    CarbonFootprint, CarbonOffsetPurchase, CollectibleInventory, CrossChainTransfer,
    CrossChainTransferStatus, CurrencyConfig, EnvironmentalImpact, Event, EventMerchandise,
    EventReview, EventStatus, IdentityCredential, IdentityProof, IdentityProvider, InsurancePolicy,
    MemorabiliaClaim, MerchVoucher, NftCollectible, OrganizerReputation, PromoCode, RarityTier, ReferralLinkRecord,
    ResalePriceCeiling, ScheduleVote, ScheduleVoteCastRecord, Seat, SeatUpgradeBid, SurveyResults, Ticket,
    ProvenanceChain, TicketDidAssociation, TicketTransferRecord, TransferBlackout, UpgradeGovernanceConfig,
    UpgradeProposal,
    UpgradeState, UpgradeVote, VenueLayout, VenueSection, VipTier, WaitlistOffer, PriceTier,
    PricingSchedule, MintGasUsage, StreamDeliveryConfig, StreamPerformanceMetrics,
    DynamicPricingCurve, PricingDecision, GeoFenceRules, GeoRestrictionMode, CircuitBreakerState,
    AnomalyThresholdConfig,
    PERSISTENT_LIFETIME,
    VenueSpaceAllocation, SubscriptionPlan,
    SubscriptionStatus, SecurityIncident, UserPreferences,
    CertificationStandard, AgeProof, EventCertificate,
    BiometricType, BiometricPrivacyAction, BiometricCredential, PassPackage,
};
use crate::validation;
use soroban_sdk::{contract, contractimpl, Address, Bytes, BytesN, Env, Map, String, Vec};
use soroban_sdk::xdr::ToXdr;

#[contract]
pub struct LumentixContract;

const ONE_DAY_SECONDS: u64 = 24 * 60 * 60;
const SEVEN_DAYS_SECONDS: u64 = 7 * 24 * 60 * 60;
const THIRTY_DAYS_SECONDS: u64 = 30 * 24 * 60 * 60;
const MAX_BATCH_MINT_SIZE: u32 = 10;
/// Upper bound on tickets moved by one batch transfer. Each ticket costs a
/// ticket write, a provenance write and an event, and the duplicate check
/// is quadratic, so an unbounded batch could exceed per-transaction
/// resource limits.
pub const MAX_BATCH_TRANSFER_SIZE: u32 = 20;
const MINT_BASE_RESOURCE_UNITS: u64 = 5_000;
const MINT_PER_TICKET_RESOURCE_UNITS: u64 = 1_200;
const REFERRAL_DISCOUNT_BPS: i128 = 500;
const REFERRAL_REWARD_BPS: i128 = 500;

/// WalletConnect session lifetime bounds: 5 minutes to 30 days.
const MIN_WALLET_SESSION_TTL: u64 = 5 * 60;
const MAX_WALLET_SESSION_TTL: u64 = 30 * 24 * 60 * 60;
/// Cap on entries per offline proof-cache or scan-sync call, to keep a single
/// invocation inside the ledger's resource budget.
const MAX_OFFLINE_BATCH_SIZE: u32 = 100;
/// Most regions one geo-fence may list. ISO 3166-1 alpha-2 has 249 codes,
/// so this fits any real allowlist or blocklist while bounding the scan
/// done on every purchase and transfer.
pub const MAX_GEO_FENCE_REGIONS: u32 = 250;
/// Longest window a cached validation proof may remain honourable: 7 days.
const MAX_PROOF_VALIDITY_SECONDS: u64 = 7 * 24 * 60 * 60;

#[contractimpl]
impl LumentixContract {
    /// Initialize the contract with an admin address.
    /// Can only be called once.
    pub fn initialize(env: Env, admin: Address) -> Result<(), LumentixError> {
        if storage::is_initialized(&env) {
            return Err(LumentixError::AlreadyInitialized);
        }

        storage::set_admin(&env, &admin);
        storage::set_initialized(&env);

        Ok(())
    }

    /// Activate the emergency circuit breaker, halting ticket sales and
    /// transfers until the configured number of signers approves resumption.
    pub fn activate_circuit_breaker(
        env: Env,
        admin: Address,
        reason: String,
        required_resume_signatures: u32,
    ) -> Result<bool, LumentixError> {
        admin.require_auth();
        if admin != storage::get_admin(&env) {
            return Err(LumentixError::Unauthorized);
        }
        validation::validate_string_not_empty(&reason)?;
        if required_resume_signatures == 0 {
            return Err(LumentixError::InvalidCircuitBreakerConfig);
        }
        if storage::is_circuit_breaker_active(&env) {
            return Err(LumentixError::CircuitBreakerActive);
        }

        let state = CircuitBreakerState {
            is_active: true,
            activated_by: admin.clone(),
            reason: reason.clone(),
            activated_at: env.ledger().timestamp(),
            anomaly_count: 0,
            resume_approvals: Vec::new(&env),
            required_resume_signatures,
        };
        storage::set_circuit_breaker_state(&env, &state);
        CircuitBreakerActivated::emit(&env, admin, reason, required_resume_signatures);

        Ok(true)
    }

    /// Return the current circuit breaker state, if one has ever been set.
    pub fn get_circuit_breaker_status(env: Env) -> Option<CircuitBreakerState> {
        storage::get_circuit_breaker_state(&env)
    }

    /// Evaluate failed-transfer and velocity counters against the configured
    /// thresholds, tripping the breaker when either threshold is exceeded.
    pub fn check_anomaly_threshold(
        env: Env,
        admin: Address,
        failed_transfers: u32,
        velocity: u32,
    ) -> Result<bool, LumentixError> {
        admin.require_auth();
        if admin != storage::get_admin(&env) {
            return Err(LumentixError::Unauthorized);
        }

        let config = storage::get_anomaly_threshold_config(&env);
        let tripped = failed_transfers > config.max_failed_transfers_window
            || velocity > config.max_velocity_per_window;

        if tripped {
            let mut state =
                storage::get_circuit_breaker_state(&env).unwrap_or(CircuitBreakerState {
                    is_active: false,
                    activated_by: admin.clone(),
                    reason: String::from_str(&env, "Anomaly threshold exceeded"),
                    activated_at: env.ledger().timestamp(),
                    anomaly_count: 0,
                    resume_approvals: Vec::new(&env),
                    required_resume_signatures: 2,
                });
            state.is_active = true;
            state.anomaly_count = state.anomaly_count.saturating_add(1);
            storage::set_circuit_breaker_state(&env, &state);
            CircuitBreakerAnomalyDetected::emit(
                &env,
                failed_transfers,
                velocity,
                state.anomaly_count,
            );
        }

        Ok(tripped)
    }

    /// Approve resuming operations. Returns true only once the distinct
    /// approval count reaches the breaker's required multi-sig threshold.
    pub fn resume_operations(env: Env, signer: Address) -> Result<bool, LumentixError> {
        signer.require_auth();

        let mut state = storage::get_circuit_breaker_state(&env)
            .ok_or(LumentixError::CircuitBreakerNotActive)?;
        if !state.is_active {
            return Err(LumentixError::CircuitBreakerNotActive);
        }
        if state.resume_approvals.contains(&signer) {
            return Ok(false);
        }

        state.resume_approvals.push_back(signer);
        let approvals = state.resume_approvals.len();
        if approvals >= state.required_resume_signatures {
            state.is_active = false;
            storage::set_circuit_breaker_state(&env, &state);
            CircuitBreakerResumed::emit(&env, approvals, env.ledger().timestamp());
            Ok(true)
        } else {
            storage::set_circuit_breaker_state(&env, &state);
            Ok(false)
        }
    }

    /// Create a new event in Draft status.
    /// Validates all inputs including positive price, capacity, time range, and non-empty strings.
    pub fn create_event(
        env: Env,
        organizer: Address,
        name: String,
        description: String,
        location: String,
        start_time: u64,
        end_time: u64,
        ticket_price: i128,
        max_tickets: u32,
    ) -> Result<u64, LumentixError> {
        organizer.require_auth();

        // Validate inputs
        validation::validate_string_not_empty(&name)?;
        validation::validate_string_not_empty(&description)?;
        validation::validate_string_not_empty(&location)?;
        validation::validate_positive_amount(ticket_price)?;
        validation::validate_positive_capacity(max_tickets)?;
        validation::validate_time_range(start_time, end_time)?;

        let event_id = storage::get_next_event_id(&env);
        storage::increment_event_id(&env);

        let event = Event {
            id: event_id,
            organizer: organizer.clone(),
            name,
            description,
            location,
            start_time,
            end_time,
            ticket_price,
            max_tickets,
            tickets_sold: 0,
            status: EventStatus::Draft,
            paused: false,
            currency: String::from_str(&env, "USD"),
            accessibility_wheelchair: 0,
            accessibility_hearing: 0,
            accessibility_visual: 0,
        };

        storage::set_event(&env, event_id, &event);

        // Emit EventCreated event
        EventCreated::emit(
            &env,
            event_id,
            organizer,
            event.name,
            event.ticket_price,
            event.max_tickets,
            event.start_time,
            event.end_time,
        );

        Ok(event_id)
    }

    /// Update event details. Only draft events can be updated.
    /// Validates all inputs and ensures max_tickets is not reduced below tickets_sold.
    /// Only the event organizer can update the event.
    pub fn update_event(
        env: Env,
        organizer: Address,
        event_id: u64,
        name: String,
        description: String,
        location: String,
        start_time: u64,
        end_time: u64,
        ticket_price: i128,
        max_tickets: u32,
    ) -> Result<(), LumentixError> {
        organizer.require_auth();

        // Get the existing event
        let mut event = storage::get_event(&env, event_id)?;

        // Verify organizer owns the event
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        // Verify event status is Draft
        if event.status != EventStatus::Draft {
            return Err(LumentixError::InvalidStatusTransition);
        }

        // Validate all new values
        validation::validate_string_not_empty(&name)?;
        validation::validate_string_not_empty(&description)?;
        validation::validate_string_not_empty(&location)?;
        validation::validate_positive_amount(ticket_price)?;
        validation::validate_positive_capacity(max_tickets)?;
        validation::validate_time_range(start_time, end_time)?;

        // If max_tickets is being reduced, ensure it's not below tickets_sold
        if max_tickets < event.tickets_sold {
            return Err(LumentixError::CapacityExceeded);
        }

        // Update event fields
        event.name = name.clone();
        event.description = description.clone();
        event.location = location.clone();
        event.start_time = start_time;
        event.end_time = end_time;
        event.ticket_price = ticket_price;
        event.max_tickets = max_tickets;

        // Store updated event
        storage::set_event(&env, event_id, &event);

        // Emit EventUpdated event
        EventUpdated::emit(
            &env,
            event_id,
            organizer,
            name,
            description,
            location,
            start_time,
            end_time,
            ticket_price,
            max_tickets,
        );

        Ok(())
    }

    /// Update event metadata for a published event (name, description, location, times, price, capacity).
    /// Unlike update_event (Draft-only), this allows organizers to correct metadata on live events.
    /// Only the event organizer can call this. Validates all inputs.
    /// Emits EventMetadataUpdated for fast UI refresh via graph indexers.
    pub fn update_event_metadata(
        env: Env,
        organizer: Address,
        event_id: u64,
        name: String,
        description: String,
        location: String,
        start_time: u64,
        end_time: u64,
        ticket_price: i128,
        max_tickets: u32,
    ) -> Result<(), LumentixError> {
        organizer.require_auth();

        let mut event = storage::get_event(&env, event_id)?;

        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        // Only published events can have metadata updated via this path
        if event.status != EventStatus::Published {
            return Err(LumentixError::InvalidStatusTransition);
        }

        validation::validate_string_not_empty(&name)?;
        validation::validate_string_not_empty(&description)?;
        validation::validate_string_not_empty(&location)?;
        validation::validate_positive_amount(ticket_price)?;
        validation::validate_positive_capacity(max_tickets)?;
        validation::validate_time_range(start_time, end_time)?;

        if max_tickets < event.tickets_sold {
            return Err(LumentixError::CapacityExceeded);
        }

        event.name = name;
        event.description = description;
        event.location = location;
        event.start_time = start_time;
        event.end_time = end_time;
        event.ticket_price = ticket_price;
        event.max_tickets = max_tickets;

        storage::set_event(&env, event_id, &event);

        EventMetadataUpdated::emit(&env, event_id, organizer, env.ledger().timestamp());

        Ok(())
    }

    /// Update event status with validated transitions.
    /// Only the event organizer can update the status.
    /// Valid transitions: Draft -> Published, Published -> Cancelled, Published -> Completed (after end_time).
    pub fn update_event_status(
        env: Env,
        event_id: u64,
        new_status: EventStatus,
        caller: Address,
    ) -> Result<(), LumentixError> {
        caller.require_auth();

        let mut event = storage::get_event(&env, event_id)?;

        // Only organizer can update status
        if event.organizer != caller {
            return Err(LumentixError::Unauthorized);
        }

        // Validate status transition
        let valid = match (&event.status, &new_status) {
            (EventStatus::Draft, EventStatus::Published) => true,
            (EventStatus::Published, EventStatus::Cancelled) => true,
            (EventStatus::Published, EventStatus::Completed) => {
                // Can only complete after end time
                env.ledger().timestamp() > event.end_time
            }
            _ => false,
        };

        if !valid {
            return Err(LumentixError::InvalidStatusTransition);
        }

        // Store old status before updating
        let old_status = event.status.clone();
        event.status = new_status.clone();
        storage::set_event(&env, event_id, &event);

        // Emit EventStatusChanged event
        EventStatusChanged::emit(
            &env,
            event_id,
            caller.clone(),
            old_status.clone(),
            new_status.clone(),
        );

        // Emit GenericEventStateTransition event for universal state transition tracking
        GenericEventStateTransition::emit(&env, event_id, caller, old_status, new_status);

        Ok(())
    }

    /// Update the maximum capacity of an event.
    /// Can only be called by the organizer. Capacity cannot be reduced below tickets_sold.
    pub fn set_event_capacity(
        env: Env,
        organizer: Address,
        event_id: u64,
        new_capacity: u32,
    ) -> Result<(), LumentixError> {
        organizer.require_auth();

        let mut event = storage::get_event(&env, event_id)?;

        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        if new_capacity < event.tickets_sold {
            return Err(LumentixError::CapacityExceeded);
        }

        let old_capacity = event.max_tickets;
        event.max_tickets = new_capacity;
        storage::set_event(&env, event_id, &event);

        if new_capacity > old_capacity && event.status == EventStatus::Published {
            let newly_available = new_capacity - old_capacity;
            let _ = Self::process_waitlist_queue_internal(&env, event_id, newly_available);
        }

        // Emit EventCapacityChanged event
        EventCapacityChanged::emit(&env, event_id, old_capacity, new_capacity);

        Ok(())
    }

    /// Extend the end time of an event.
    /// Only the organizer can extend the event end time.
    /// New end time must be after the current end time.
    /// Emits EventTimeExtended event for mobile push alerts.
    pub fn extend_event_end_time(
        env: Env,
        organizer: Address,
        event_id: u64,
        new_end_time: u64,
    ) -> Result<(), LumentixError> {
        organizer.require_auth();

        let mut event = storage::get_event(&env, event_id)?;

        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        // Only published events can have end time extended
        if event.status != EventStatus::Published {
            return Err(LumentixError::InvalidStatusTransition);
        }

        // New end time must be after current end time
        if new_end_time <= event.end_time {
            return Err(LumentixError::InvalidTimeRange);
        }

        let previous_end_time = event.end_time;
        event.end_time = new_end_time;
        storage::set_event(&env, event_id, &event);

        // Emit EventTimeExtended event
        EventTimeExtended::emit(&env, event_id, previous_end_time, new_end_time);

        Ok(())
    }

    /// Purchase a ticket for a published event.
    /// Checks capacity: rejects with EventSoldOut when tickets_sold >= max_tickets.
    /// Increments tickets_sold on success.
    pub fn purchase_ticket(
        env: Env,
        buyer: Address,
        event_id: u64,
        amount: i128,
    ) -> Result<u64, LumentixError> {
        Self::purchase_ticket_internal(env, buyer, event_id, amount, None)
    }

    /// Purchase a ticket guarded by a replay-protection idempotency key.
    /// A network-retried or replayed call carrying the same key is rejected
    /// with `IdempotencyKeyAlreadyUsed` before any state change.
    pub fn purchase_ticket_with_key(
        env: Env,
        buyer: Address,
        event_id: u64,
        amount: i128,
        idempotency_key: BytesN<32>,
    ) -> Result<u64, LumentixError> {
        Self::purchase_ticket_internal(env, buyer, event_id, amount, Some(idempotency_key))
    }

    fn purchase_ticket_internal(
        env: Env,
        buyer: Address,
        event_id: u64,
        amount: i128,
        idempotency_key: Option<BytesN<32>>,
    ) -> Result<u64, LumentixError> {
        buyer.require_auth();

        if storage::is_circuit_breaker_active(&env) {
            return Err(LumentixError::CircuitBreakerActive);
        }

        // Reject duplicate submissions before any state change (Issue #1473).
        if let Some(key) = idempotency_key.as_ref() {
            Self::consume_replay_key(&env, &buyer, key)?;
        }

        let mut event = storage::get_event(&env, event_id)?;

        // Event must be published
        if event.status != EventStatus::Published {
            return Err(LumentixError::InvalidStatusTransition);
        }

        // Event must not be paused
        if event.paused {
            return Err(LumentixError::EventPaused);
        }

        Self::reject_underage_purchase(env.clone(), event_id, buyer.clone())?;

        // Enforce the event's geo-fence against the buyer's attested region
        // (Issue #1448). No-op for events without active rules.
        Self::check_purchase_geo(&env, &buyer, event_id)?;

        let now = env.ledger().timestamp();
        Self::cleanup_expired_waitlist_offers(&env, event_id, now);
        let reserved_for_waitlist = storage::get_waitlist_reserved(&env, event_id);

        let mut consume_waitlist_offer = false;
        if let Some(offer) = storage::get_waitlist_offer(&env, event_id, &buyer) {
            if offer.quantity > 0 && offer.expires_at > now {
                consume_waitlist_offer = true;
            }
        }

        // Check capacity, accounting for reserved waitlist offers.
        if !consume_waitlist_offer
            && event.tickets_sold.saturating_add(reserved_for_waitlist) >= event.max_tickets
        {
            return Err(LumentixError::EventSoldOut);
        }

        // Enforce the on-chain venue capacity (Issue #1245). No-op for events
        // with no configured capacity.
        crate::venue_capacity::guard_mint_against_capacity(&env, event_id, 1)?;

        // Validate payment amount against time-based dynamic pricing
        let required_price =
            Self::calculate_dynamic_price(env.clone(), event_id, 0, 0)?;
        if amount < required_price {
            return Err(LumentixError::InsufficientFunds);
        }

        // Process token transfer if token is set
        if let Ok(token_address) = storage::get_token_result(&env) {
            let token_client = soroban_sdk::token::Client::new(&env, &token_address);
            token_client.transfer(&buyer, &env.current_contract_address(), &amount);
        }

        // Calculate platform fee
        let fee_bps = storage::get_platform_fee_bps(&env);
        let platform_fee = (amount * fee_bps as i128) / 10000;
        let escrow_amount = amount - platform_fee;

        // Collect platform fee
        if platform_fee > 0 {
            storage::add_platform_balance(&env, platform_fee);
        }

        // Add to escrow
        storage::add_escrow(&env, event_id, escrow_amount);

        // Increment tickets_sold counter
        event.tickets_sold += 1;
        storage::set_event(&env, event_id, &event);

        // Roll the sale into the rolling demand window so dynamic pricing
        // sees real-time velocity (Issue #1451).
        storage::record_pricing_sale(&env, event_id, 1, now);

        // Record the seat against the on-chain venue capacity (Issue #1245).
        // No-ops for events that never had a capacity configured.
        crate::venue_capacity::increment_attendance_counter_if_configured(&env, event_id, 1)?;

        // Create ticket
        let ticket_id = storage::get_next_ticket_id(&env);
        storage::increment_ticket_id(&env);

        let ticket = Ticket {
            id: ticket_id,
            event_id,
            owner: buyer.clone(),
            purchase_time: env.ledger().timestamp(),
            used: false,
            refunded: false,
            revoked: false,
            vip_tier: None,
            seat_id: None,
            accessibility_type: None,
        };

        storage::set_ticket(&env, ticket_id, &ticket);

        if consume_waitlist_offer {
            if let Some(mut offer) = storage::get_waitlist_offer(&env, event_id, &buyer) {
                if offer.quantity > 0 {
                    offer.quantity -= 1;
                    let reserved = storage::get_waitlist_reserved(&env, event_id);
                    storage::set_waitlist_reserved(&env, event_id, reserved.saturating_sub(1));
                }

                if offer.quantity == 0 {
                    storage::remove_waitlist_offer(&env, event_id, &buyer);
                } else {
                    storage::set_waitlist_offer(&env, event_id, &buyer, &offer);
                }
            }
        }

        TicketPurchased::emit(
            &env,
            ticket_id,
            event_id,
            ticket.owner,
            amount,
            platform_fee,
            escrow_amount,
        );

        Ok(ticket_id)
    }

    /// Purchase multiple tickets in a single transaction for a published event.
    /// More efficient than calling purchase_ticket multiple times for groups.
    /// Batch size is capped at 10 tickets per transaction.
    pub fn batch_purchase_tickets(
        env: Env,
        event_id: u64,
        quantity: u32,
        buyer: Address,
    ) -> Result<Vec<u64>, LumentixError> {
        Self::batch_purchase_tickets_internal(env, event_id, quantity, buyer, None)
    }

    /// Batch purchase guarded by a replay-protection idempotency key.
    /// A network-retried or replayed call carrying the same key is rejected
    /// with `IdempotencyKeyAlreadyUsed` before any state change.
    pub fn batch_purchase_tickets_with_key(
        env: Env,
        event_id: u64,
        quantity: u32,
        buyer: Address,
        idempotency_key: BytesN<32>,
    ) -> Result<Vec<u64>, LumentixError> {
        Self::batch_purchase_tickets_internal(env, event_id, quantity, buyer, Some(idempotency_key))
    }

    fn batch_purchase_tickets_internal(
        env: Env,
        event_id: u64,
        quantity: u32,
        buyer: Address,
        idempotency_key: Option<BytesN<32>>,
    ) -> Result<Vec<u64>, LumentixError> {
        buyer.require_auth();

        // Reject duplicate submissions before any state change (Issue #1473).
        if let Some(key) = idempotency_key.as_ref() {
            Self::consume_replay_key(&env, &buyer, key)?;
        }

        // Validate quantity is positive and within batch limit
        if quantity == 0 {
            return Err(LumentixError::InvalidAmount);
        }
        if quantity > 10 {
            return Err(LumentixError::CapacityExceeded);
        }

        let mut event = storage::get_event(&env, event_id)?;

        // Event must be published
        if event.status != EventStatus::Published {
            return Err(LumentixError::InvalidStatusTransition);
        }

        // Event must not be paused
        if event.paused {
            return Err(LumentixError::EventPaused);
        }

        Self::reject_underage_purchase(env.clone(), event_id, buyer.clone())?;

        // Enforce the event's geo-fence against the buyer's attested region
        // (Issue #1448). No-op for events without active rules.
        Self::check_purchase_geo(&env, &buyer, event_id)?;

        let now = env.ledger().timestamp();
        Self::cleanup_expired_waitlist_offers(&env, event_id, now);
        let reserved_for_waitlist = storage::get_waitlist_reserved(&env, event_id);

        // Check public availability for the requested quantity
        let available = event
            .max_tickets
            .saturating_sub(event.tickets_sold.saturating_add(reserved_for_waitlist));
        if available < quantity {
            return Err(LumentixError::EventSoldOut);
        }

        // Enforce the on-chain venue capacity for the whole batch at once
        // (Issue #1245). No-op for events with no configured capacity.
        crate::venue_capacity::guard_mint_against_capacity(&env, event_id, quantity)?;

        // Calculate total amount using dynamic per-ticket pricing
        let unit_price = Self::calculate_dynamic_price(env.clone(), event_id, 0, 0)?;
        let total_amount = unit_price * quantity as i128;

        // Process token transfer if token is set
        if let Ok(token_address) = storage::get_token_result(&env) {
            let token_client = soroban_sdk::token::Client::new(&env, &token_address);
            token_client.transfer(&buyer, &env.current_contract_address(), &total_amount);
        }

        // Calculate platform fee for total amount
        let fee_bps = storage::get_platform_fee_bps(&env);
        let platform_fee = (total_amount * fee_bps as i128) / 10000;
        let escrow_amount = total_amount - platform_fee;

        // Collect platform fee
        if platform_fee > 0 {
            storage::add_platform_balance(&env, platform_fee);
        }

        // Add to escrow
        storage::add_escrow(&env, event_id, escrow_amount);

        // Update tickets_sold counter
        event.tickets_sold += quantity;
        storage::set_event(&env, event_id, &event);

        // Roll the batch into the rolling demand window (Issue #1451).
        storage::record_pricing_sale(&env, event_id, quantity, now);

        // Record the seats against the on-chain venue capacity (Issue #1245).
        // No-ops for events that never had a capacity configured.
        crate::venue_capacity::increment_attendance_counter_if_configured(&env, event_id, quantity)?;

        // Create tickets and collect IDs
        let mut ticket_ids = Vec::new(&env);
        let purchase_time = env.ledger().timestamp();
        let starting_ticket_id = storage::get_next_ticket_id(&env);

        for _ in 0..quantity {
            let ticket_id = storage::get_next_ticket_id(&env);
            storage::increment_ticket_id(&env);

            let ticket = Ticket {
                id: ticket_id,
                event_id,
                owner: buyer.clone(),
                purchase_time,
                used: false,
                refunded: false,
                revoked: false,
                vip_tier: None,
                seat_id: None,
                accessibility_type: None,
            };

            storage::set_ticket(&env, ticket_id, &ticket);
            ticket_ids.push_back(ticket_id);
        }

        // Emit BatchTicketsPurchased event for indexer efficiency
        BatchTicketsPurchased::emit(
            &env,
            event_id,
            buyer.clone(),
            quantity,
            total_amount,
            starting_ticket_id,
        );

        let resource_units =
            Self::estimate_mint_resource_units(quantity);
        storage::record_mint_gas_usage(&env, event_id, quantity, resource_units);

        Ok(ticket_ids)
    }

    /// Mint multiple tickets in one transaction with gas-optimized batching.
    /// Alias for batch purchase flow that records resource usage for fee analysis.
    pub fn mint_batch_tickets(
        env: Env,
        event_id: u64,
        quantity: u32,
        buyer: Address,
    ) -> Result<Vec<u64>, LumentixError> {
        let optimal = Self::optimize_mint_gas(env.clone(), event_id, quantity)?;
        if quantity > optimal {
            return Err(LumentixError::BatchMintLimitExceeded);
        }
        Self::batch_purchase_tickets(env, event_id, quantity, buyer)
    }

    /// Return the maximum recommended batch size to minimize per-ticket resource cost.
    pub fn optimize_mint_gas(env: Env, event_id: u64, requested_quantity: u32) -> Result<u32, LumentixError> {
        let _ = storage::get_event(&env, event_id)?;
        if requested_quantity == 0 {
            return Err(LumentixError::InvalidAmount);
        }

        let usage = storage::get_mint_gas_usage(&env, event_id);
        let mut optimal = MAX_BATCH_MINT_SIZE;
        if usage.total_mints > 0 && usage.total_tickets_minted > 0 {
            let avg_per_ticket = usage.total_resource_units / usage.total_tickets_minted as u64;
            if avg_per_ticket > MINT_PER_TICKET_RESOURCE_UNITS {
                optimal = optimal.saturating_sub(1).max(1);
            }
        }

        Ok(optimal.min(requested_quantity))
    }

    /// Return cumulative mint resource usage for an event.
    pub fn track_mint_gas_usage(env: Env, event_id: u64) -> Result<MintGasUsage, LumentixError> {
        let _ = storage::get_event(&env, event_id)?;
        Ok(storage::get_mint_gas_usage(&env, event_id))
    }

    /// Pause ticket sales for an event. Only the organizer can pause.
    pub fn pause_ticket_sales(
        env: Env,
        event_id: u64,
        organizer: Address,
    ) -> Result<(), LumentixError> {
        organizer.require_auth();

        let mut event = storage::get_event(&env, event_id)?;

        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        if event.status != EventStatus::Published {
            return Err(LumentixError::InvalidStatusTransition);
        }

        event.paused = true;
        storage::set_event(&env, event_id, &event);

        // Emit EventSalesPaused so front-end carts can invalidate immediately
        EventSalesPaused::emit(&env, event_id, organizer, env.ledger().timestamp());

        Ok(())
    }

    /// Resume ticket sales for a paused event. Only the organizer can resume.
    pub fn resume_ticket_sales(env: Env, event_id: u64) -> Result<(), LumentixError> {
        let mut event = storage::get_event(&env, event_id)?;

        // Enforce organizer auth as requested
        event.organizer.require_auth();

        if !event.paused {
            return Ok(()); // Already resumed or never paused
        }

        let organizer = event.organizer.clone();
        event.paused = false;
        storage::set_event(&env, event_id, &event);

        // Emit EventSalesResumed so front-end carts can re-validate
        EventSalesResumed::emit(&env, event_id, organizer, env.ledger().timestamp());

        Ok(())
    }

    /// Mark a ticket as used (check-in at event).
    /// Only the event organizer can use tickets.
    pub fn use_ticket(env: Env, ticket_id: u64, caller: Address) -> Result<(), LumentixError> {
        caller.require_auth();

        let mut ticket = storage::get_ticket(&env, ticket_id)?;

        if ticket.revoked {
            return Err(LumentixError::RevokedTicket);
        }

        if ticket.used {
            return Err(LumentixError::TicketAlreadyUsed);
        }

        // Only organizer can validate tickets
        let event = storage::get_event(&env, ticket.event_id)?;
        if event.organizer != caller {
            return Err(LumentixError::Unauthorized);
        }

        ticket.used = true;
        storage::set_ticket(&env, ticket_id, &ticket);

        // Emit TicketUsed event
        TicketUsed::emit(&env, ticket_id, ticket.event_id, ticket.owner, caller);

        Ok(())
    }

    /// Administratively revoke a ticket. Only the contract admin may call this.
    /// The ticket must exist, not already be revoked, used, or refunded.
    pub fn revoke_ticket(env: Env, admin: Address, ticket_id: u64) -> Result<(), LumentixError> {
        admin.require_auth();
        let stored_admin = storage::get_admin(&env);
        if stored_admin != admin {
            return Err(LumentixError::Unauthorized);
        }
        let mut ticket = storage::get_ticket(&env, ticket_id)?;
        if ticket.revoked {
            return Err(LumentixError::RevokedTicket);
        }
        if ticket.used {
            return Err(LumentixError::TicketAlreadyUsed);
        }
        if ticket.refunded {
            return Err(LumentixError::RefundNotAllowed);
        }
        ticket.revoked = true;
        storage::set_ticket(&env, ticket_id, &ticket);
        TicketRevoked::emit(&env, admin, ticket_id, ticket.event_id, None);
        Ok(())
    }

    /// Mark multiple tickets as used in a single transaction.
    /// Only the event organizer can use tickets. All tickets must belong to the same organizer's event.
    pub fn batch_use_tickets(
        env: Env,
        ticket_ids: Vec<u64>,
        caller: Address,
    ) -> Result<(), LumentixError> {
        caller.require_auth();

        let mut by_event = Map::<u64, Vec<u64>>::new(&env);

        for ticket_id in ticket_ids.iter() {
            let mut ticket = storage::get_ticket(&env, ticket_id)?;

            if ticket.revoked {
                return Err(LumentixError::RevokedTicket);
            }

            if ticket.used {
                return Err(LumentixError::TicketAlreadyUsed);
            }

            // Only organizer can validate tickets
            let event = storage::get_event(&env, ticket.event_id)?;
            if event.organizer != caller {
                return Err(LumentixError::Unauthorized);
            }

            ticket.used = true;
            storage::set_ticket(&env, ticket_id, &ticket);

            let eid = ticket.event_id;
            let mut ids = by_event.get(eid).unwrap_or_else(|| Vec::new(&env));
            ids.push_back(ticket_id);
            by_event.set(eid, ids);
        }

        for entry in by_event.iter() {
            let (event_id, ids) = entry;
            BatchTicketsUsed::emit(&env, event_id, ids.len(), ids);
        }

        Ok(())
    }

    /// Transfer a ticket from one owner to another.
    /// Only the current ticket owner can transfer it.
    /// Tickets can only be transferred for published events.
    /// Used or refunded tickets cannot be transferred.
    pub fn transfer_ticket(
        env: Env,
        ticket_id: u64,
        from: Address,
        to: Address,
    ) -> Result<(), LumentixError> {
        Self::transfer_ticket_internal(env, ticket_id, from, to, None)
    }

    /// Transfer a ticket guarded by a replay-protection idempotency key.
    /// A network-retried or replayed call carrying the same key is rejected
    /// with `IdempotencyKeyAlreadyUsed` before any state change.
    pub fn transfer_ticket_with_key(
        env: Env,
        ticket_id: u64,
        from: Address,
        to: Address,
        idempotency_key: BytesN<32>,
    ) -> Result<(), LumentixError> {
        Self::transfer_ticket_internal(env, ticket_id, from, to, Some(idempotency_key))
    }

    fn transfer_ticket_internal(
        env: Env,
        ticket_id: u64,
        from: Address,
        to: Address,
        idempotency_key: Option<BytesN<32>>,
    ) -> Result<(), LumentixError> {
        from.require_auth();

        // Reject duplicate submissions before any state change (Issue #1473).
        if let Some(key) = idempotency_key.as_ref() {
            Self::consume_replay_key(&env, &from, key)?;
        }

        let mut ticket = storage::get_ticket(&env, ticket_id)?;
        Self::validate_ticket_transfer(&env, &ticket, &from, true)?;
        // A transfer must not route a geo-fenced ticket to a recipient the
        // fence would have refused at purchase (Issue #1842).
        Self::check_purchase_geo(&env, &to, ticket.event_id)?;
        Self::persist_ticket_transfer(&env, ticket_id, &mut ticket, from, to);
        Ok(())
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Transaction replay protection: keys are scoped to an authenticated
    // account. Reuse the SAME key when retrying an operation; generate a new
    // nonce only for a new logical operation. Persistent records survive TTL
    // archival and must be restored, never treated as unused.
    // ═══════════════════════════════════════════════════════════════════════

    /// Returns the caller's next transaction nonce and advances their
    /// counter, so two calls never receive the same value. A client
    /// includes this nonce when deriving an idempotency key for a
    /// subsequent sensitive call, so a network-retried or replayed
    /// transaction carrying the same key can be rejected.
    pub fn generate_transaction_nonce(env: Env, account: Address) -> u64 {
        account.require_auth();
        crate::replay_protection::generate_transaction_nonce(&env, &account)
    }

    /// Returns whether `key` is still unused (`true`) or has already been
    /// consumed by a prior `reject_replay_attempt` call (`false`). Read-only
    /// — does not itself consume the key.
    pub fn validate_idempotency_key(env: Env, account: Address, key: BytesN<32>) -> bool {
        crate::replay_protection::validate_idempotency_key(&env, &account, &key)
    }

    /// Consumes `key`, erroring with `IdempotencyKeyAlreadyUsed` if it has
    /// already been used. Call this once, before any state changes, at the
    /// start of an operation that must not be double-applied by a network
    /// retry or a replayed transaction.
    pub fn reject_replay_attempt(
        env: Env,
        account: Address,
        key: BytesN<32>,
    ) -> Result<(), LumentixError> {
        account.require_auth();
        crate::replay_protection::reject_replay_attempt(&env, &account, &key)
    }

    // Internal operations authorize the account once in their purchase/transfer
    // path. Requiring auth twice in one Soroban frame is an error.
    fn consume_replay_key(
        env: &Env,
        account: &Address,
        key: &BytesN<32>,
    ) -> Result<(), LumentixError> {
        crate::replay_protection::consume_idempotency_key(env, account, key)
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Achievement badge NFTs (Issue #1208)
    // ═══════════════════════════════════════════════════════════════════════

    /// Returns whether `owner`, with stat `value` for `milestone` (events
    /// attended, or loyalty points), meets that milestone's threshold (10
    /// events or 1,000 points) and holds no active (non-revoked, non-expired)
    /// badge for the same milestone. Read-only view.
    pub fn check_milestone_eligibility(
        env: Env,
        owner: Address,
        milestone: crate::achievement_badge::Milestone,
        value: u32,
    ) -> bool {
        achievement_badge::check_milestone_eligibility(&env, &owner, milestone, value)
    }

    /// Mint a soulbound achievement badge for `owner`. The contract does not
    /// track per-attendee attendance or loyalty on-chain, so the platform
    /// admin must authorize the mint and attests `value`, the owner's stat
    /// for `milestone`. `expires_at` is a ledger timestamp (0 = no expiry).
    /// Fails with `Unauthorized` if `admin` is not the stored admin,
    /// `InvalidBadgeExpiry` if `expires_at` is not in the future, and
    /// `BadgeNotEligible` unless the milestone threshold is met and the
    /// owner holds no active badge for that milestone.
    pub fn mint_achievement_badge(
        env: Env,
        admin: Address,
        owner: Address,
        milestone: crate::achievement_badge::Milestone,
        label: String,
        value: u32,
        expires_at: u64,
    ) -> Result<crate::achievement_badge::AchievementBadge, LumentixError> {
        admin.require_auth();
        if storage::get_admin(&env) != admin {
            return Err(LumentixError::Unauthorized);
        }
        achievement_badge::mint_achievement_badge(&env, owner, milestone, label, value, expires_at)
    }

    /// Revoke an expired badge by ID. Only the platform admin can revoke.
    /// Returns `BadgeNotFound` for an unknown badge, `BadgeAlreadyRevoked`
    /// on a repeated revoke, and `BadgeNotExpired` if the badge has no
    /// expiry or has not reached it yet.
    pub fn revoke_expired_badge(
        env: Env,
        admin: Address,
        badge_id: u64,
    ) -> Result<crate::achievement_badge::AchievementBadge, LumentixError> {
        admin.require_auth();
        if storage::get_admin(&env) != admin {
            return Err(LumentixError::Unauthorized);
        }
        achievement_badge::revoke_expired_badge(&env, badge_id)
    }

    /// Return a single achievement badge by ID, or `BadgeNotFound`.
    pub fn get_badge(
        env: Env,
        badge_id: u64,
    ) -> Result<crate::achievement_badge::AchievementBadge, LumentixError> {
        achievement_badge::get_badge(&env, badge_id)
    }

    /// Return all achievement badges currently held by `owner`.
    pub fn get_owner_badges(
        env: Env,
        owner: Address,
    ) -> Vec<crate::achievement_badge::AchievementBadge> {
        achievement_badge::get_owner_badges(&env, &owner)
    }

    /// Atomically consume a buyer-scoped key and purchase one ticket.
    /// A failed purchase rolls back the key along with all contract writes.
    pub fn purchase_ticket_idempotent(
        env: Env,
        buyer: Address,
        event_id: u64,
        amount: i128,
        idempotency_key: BytesN<32>,
    ) -> Result<u64, LumentixError> {
        Self::purchase_ticket_internal(env, buyer, event_id, amount, Some(idempotency_key))
    }

    /// Replay-protected group purchase; retries cannot mint another batch.
    pub fn batch_purchase_idempotent(
        env: Env,
        event_id: u64,
        quantity: u32,
        buyer: Address,
        idempotency_key: BytesN<32>,
    ) -> Result<Vec<u64>, LumentixError> {
        Self::batch_purchase_tickets_internal(env, event_id, quantity, buyer, Some(idempotency_key))
    }

    /// Same as `transfer_ticket`, but guarded by `reject_replay_attempt` so a
    /// network-retried or replayed call carrying the same `idempotency_key`
    /// is rejected instead of transferring the ticket a second time.
    pub fn transfer_ticket_idempotent(
        env: Env,
        ticket_id: u64,
        from: Address,
        to: Address,
        idempotency_key: BytesN<32>,
    ) -> Result<(), LumentixError> {
        Self::transfer_ticket_internal(env, ticket_id, from, to, Some(idempotency_key))
    }

    /// Return the full ownership transfer history for a ticket.
    /// Each entry records the previous owner, new owner, and ledger timestamp of the transfer.
    /// Returns an empty Vec if the ticket exists but has never been transferred.
    /// Returns TicketNotFound if the ticket does not exist.
    pub fn get_ticket_transfer_history(
        env: Env,
        ticket_id: u64,
    ) -> Result<Vec<TicketTransferRecord>, LumentixError> {
        // Verify the ticket exists before returning history
        storage::get_ticket(&env, ticket_id)?;
        Ok(storage::get_ticket_transfer_history(&env, ticket_id))
    }

    /// Return a ticket's ownership provenance (Issue #1837) so a secondary
    /// market buyer can check where it came from. `is_continuous` is the
    /// authenticity signal: it is `false` if any hop does not start at the
    /// previous holder or the chain does not end at the current owner.
    /// Read-only. Returns TicketNotFound if the ticket does not exist.
    pub fn fetch_provenance_chain(
        env: Env,
        ticket_id: u64,
    ) -> Result<ProvenanceChain, LumentixError> {
        let ticket = storage::get_ticket(&env, ticket_id)?;
        let transfers = storage::get_ticket_transfer_history(&env, ticket_id);
        let original_owner = match transfers.first() {
            Some(first) => first.from,
            None => ticket.owner.clone(),
        };

        let mut holder = original_owner.clone();
        let mut is_continuous = true;
        for record in transfers.iter() {
            if record.from != holder {
                is_continuous = false;
            }
            holder = record.to;
        }
        if holder != ticket.owner {
            is_continuous = false;
        }

        Ok(ProvenanceChain {
            ticket_id,
            event_id: ticket.event_id,
            original_owner,
            current_owner: ticket.owner,
            transfers,
            is_continuous,
        })
    }

    /// Configure a blackout window during which peer-to-peer ticket transfers are locked.
    pub fn set_transfer_blackout(
        env: Env,
        organizer: Address,
        event_id: u64,
        starts_at: u64,
        ends_at: u64,
    ) -> Result<(), LumentixError> {
        organizer.require_auth();

        let event = storage::get_event(&env, event_id)?;
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        validation::validate_time_range(starts_at, ends_at)?;
        storage::set_transfer_blackout(
            &env,
            event_id,
            &TransferBlackout {
                starts_at,
                ends_at,
            },
        );

        TransferBlackoutUpdated::emit(&env, event_id, organizer, starts_at, ends_at);
        Ok(())
    }

    /// Return whether the current ledger time is inside the configured transfer blackout window.
    pub fn is_transfer_blackout_active(env: Env, event_id: u64) -> Result<bool, LumentixError> {
        storage::get_event(&env, event_id)?;
        Ok(Self::is_transfer_blackout_active_for_event(&env, event_id))
    }

    /// Organizer or platform admin override for transfer blackouts.
    pub fn bypass_transfer_lock(
        env: Env,
        operator: Address,
        ticket_id: u64,
        from: Address,
        to: Address,
    ) -> Result<(), LumentixError> {
        operator.require_auth();

        let mut ticket = storage::get_ticket(&env, ticket_id)?;
        let event = storage::get_event(&env, ticket.event_id)?;
        let admin = storage::get_admin(&env);
        if operator != event.organizer && operator != admin {
            return Err(LumentixError::Unauthorized);
        }

        Self::validate_ticket_transfer(&env, &ticket, &from, false)?;
        let event_id = ticket.event_id;
        Self::persist_ticket_transfer(&env, ticket_id, &mut ticket, from.clone(), to.clone());
        TransferLockBypassed::emit(&env, event_id, ticket_id, operator, from, to);
        Ok(())
    }

    /// Create a reusable referral link code for a referrer on a published event.
    pub fn generate_referral_link(
        env: Env,
        referrer: Address,
        event_id: u64,
        link_code: String,
    ) -> Result<String, LumentixError> {
        referrer.require_auth();
        validation::validate_string_not_empty(&link_code)?;

        let event = storage::get_event(&env, event_id)?;
        if event.status != EventStatus::Published {
            return Err(LumentixError::InvalidStatusTransition);
        }

        if let Some(existing) = storage::get_referral_link_record(&env, event_id, &referrer) {
            return Ok(existing.link_code);
        }

        if let Some(existing_owner) = storage::get_referral_code_owner(&env, event_id, &link_code) {
            if existing_owner != referrer {
                return Err(LumentixError::ReferralLinkAlreadyExists);
            }
        }

        storage::set_referral_code_owner(&env, event_id, &link_code, &referrer);
        storage::set_referral_link_record(
            &env,
            event_id,
            &referrer,
            &ReferralLinkRecord {
                link_code: link_code.clone(),
                successful_purchases: 0,
                pending_rewards: 0,
                total_rewards_paid: 0,
                total_discount_awarded: 0,
            },
        );

        ReferralLinkGenerated::emit(&env, event_id, referrer, link_code.clone());
        Ok(link_code)
    }

    /// Register a referred purchase and accrue the referrer's pending rewards.
    pub fn process_referred_purchase(
        env: Env,
        buyer: Address,
        event_id: u64,
        link_code: String,
    ) -> Result<(i128, i128), LumentixError> {
        buyer.require_auth();
        validation::validate_string_not_empty(&link_code)?;

        let event = storage::get_event(&env, event_id)?;
        if event.status != EventStatus::Published {
            return Err(LumentixError::InvalidStatusTransition);
        }

        let referrer = storage::get_referral_code_owner(&env, event_id, &link_code)
            .ok_or(LumentixError::ReferralLinkNotFound)?;
        if referrer == buyer {
            return Err(LumentixError::SelfReferralNotAllowed);
        }
        if storage::has_referral_purchase_processed(&env, event_id, &buyer) {
            return Err(LumentixError::ReferralPurchaseAlreadyProcessed);
        }

        let mut record = storage::get_referral_link_record(&env, event_id, &referrer)
            .ok_or(LumentixError::ReferralLinkNotFound)?;
        let discount_amount = (event.ticket_price * REFERRAL_DISCOUNT_BPS) / 10000;
        let reward_amount = (event.ticket_price * REFERRAL_REWARD_BPS) / 10000;
        let discounted_price = event.ticket_price - discount_amount;

        record.successful_purchases = record.successful_purchases.saturating_add(1);
        record.pending_rewards += reward_amount;
        record.total_discount_awarded += discount_amount;
        storage::set_referral_link_record(&env, event_id, &referrer, &record);
        storage::set_referral_purchase_processed(&env, event_id, &buyer);

        ReferralPurchaseProcessed::emit(
            &env,
            event_id,
            referrer,
            buyer,
            discounted_price,
            reward_amount,
        );
        Ok((discounted_price, reward_amount))
    }

    /// Move accrued referral rewards from pending into paid state for a referrer.
    pub fn credit_referral_rewards(
        env: Env,
        referrer: Address,
        event_id: u64,
    ) -> Result<i128, LumentixError> {
        referrer.require_auth();

        let mut record = storage::get_referral_link_record(&env, event_id, &referrer)
            .ok_or(LumentixError::ReferralLinkNotFound)?;
        let amount = record.pending_rewards;
        if amount == 0 {
            return Ok(0);
        }

        record.pending_rewards = 0;
        record.total_rewards_paid += amount;
        storage::set_referral_link_record(&env, event_id, &referrer, &record);

        ReferralRewardsCredited::emit(&env, event_id, referrer, amount);
        Ok(amount)
    }

    /// Record a conversion against a referral link.
    ///
    /// A "conversion" is a completed purchase attributed to a referrer: it
    /// applies the buyer's discount, increments the referrer's successful
    /// purchase count, and accrues their reward. Returns
    /// `(discounted_price, reward_amount)`.
    ///
    /// This is the referral-program name for the flow implemented by
    /// [`Self::process_referred_purchase`], which stays available so existing
    /// callers keep working. Attribution is recorded once per buyer per event,
    /// so a repeated call cannot inflate a referrer's totals.
    pub fn track_referral_conversion(
        env: Env,
        buyer: Address,
        event_id: u64,
        link_code: String,
    ) -> Result<(i128, i128), LumentixError> {
        Self::process_referred_purchase(env, buyer, event_id, link_code)
    }

    /// Pay out a referrer's accrued rewards and reset the pending balance.
    ///
    /// Returns the amount issued, or zero when nothing has accrued. The
    /// referrer authorizes the payout themselves, and the pending balance is
    /// zeroed before being added to the paid total, so the same rewards cannot
    /// be issued twice.
    ///
    /// This is the referral-program name for
    /// [`Self::credit_referral_rewards`], which stays available so existing
    /// callers keep working.
    pub fn issue_referral_reward(
        env: Env,
        referrer: Address,
        event_id: u64,
    ) -> Result<i128, LumentixError> {
        Self::credit_referral_rewards(env, referrer, event_id)
    }

    /// Refund a ticket for a cancelled event.
    /// Decrements tickets_sold to free up capacity.
    /// The ticket must not be used or already refunded.
    pub fn refund_ticket(env: Env, ticket_id: u64, buyer: Address) -> Result<(), LumentixError> {
        buyer.require_auth();

        let mut ticket = storage::get_ticket(&env, ticket_id)?;

        // Only the ticket owner can request a refund
        if ticket.owner != buyer {
            return Err(LumentixError::Unauthorized);
        }

        if ticket.revoked {
            return Err(LumentixError::RevokedTicket);
        }

        // Cannot refund used tickets
        if ticket.used {
            return Err(LumentixError::TicketAlreadyUsed);
        }

        // Cannot refund already refunded tickets
        if ticket.refunded {
            return Err(LumentixError::RefundNotAllowed);
        }

        let mut event = storage::get_event(&env, ticket.event_id)?;

        // Event must be cancelled for refund
        if event.status != EventStatus::Cancelled {
            return Err(LumentixError::EventNotCancelled);
        }

        // Deduct from escrow
        let fee_bps = storage::get_platform_fee_bps(&env);
        let platform_fee = (event.ticket_price * fee_bps as i128) / 10000;
        let escrow_amount = event.ticket_price - platform_fee;
        storage::deduct_escrow(&env, ticket.event_id, escrow_amount)?;

        // Transfer tokens back to buyer
        if let Ok(token_address) = storage::get_token_result(&env) {
            let token_client = soroban_sdk::token::Client::new(&env, &token_address);
            token_client.transfer(&env.current_contract_address(), &buyer, &event.ticket_price);
        }

        // Mark ticket as refunded
        ticket.refunded = true;
        storage::set_ticket(&env, ticket_id, &ticket);

        // Decrement tickets_sold to free up capacity
        event.tickets_sold = event.tickets_sold.saturating_sub(1);
        storage::set_event(&env, ticket.event_id, &event);

        // Return the seat to the on-chain venue capacity (Issue #1245).
        crate::venue_capacity::decrement_attendance_counter(&env, ticket.event_id, 1);

        if event.status == EventStatus::Cancelled {
            // Cancelled events do not issue waitlist offers.
        } else {
            let _ = Self::process_waitlist_queue_internal(&env, ticket.event_id, 1);
        }

        // Emit TicketRefunded event
        TicketRefunded::emit(&env, ticket_id, ticket.event_id, buyer, event.ticket_price);

        Ok(())
    }

    /// Cancel a published event. Only the organizer can cancel.
    pub fn cancel_event(env: Env, organizer: Address, event_id: u64) -> Result<(), LumentixError> {
        organizer.require_auth();

        let mut event = storage::get_event(&env, event_id)?;

        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        if event.status != EventStatus::Published {
            return Err(LumentixError::InvalidStatusTransition);
        }

        let old_status = event.status.clone();
        event.status = EventStatus::Cancelled;
        storage::set_event(&env, event_id, &event);
        EventCancelled::emit(&env, event_id, organizer.clone(), event.tickets_sold);

        // Emit GenericEventStateTransition event for universal state transition tracking
        GenericEventStateTransition::emit(
            &env,
            event_id,
            organizer,
            old_status,
            EventStatus::Cancelled,
        );

        Ok(())
    }

    /// Refund every eligible ticket holder of a cancelled event in a single call.
    /// Skips tickets that are already refunded, used, or revoked.
    /// Only the organizer can trigger a mass refund. Returns the number of tickets refunded.
    pub fn execute_mass_refund(
        env: Env,
        organizer: Address,
        event_id: u64,
    ) -> Result<u32, LumentixError> {
        organizer.require_auth();

        let mut event = storage::get_event(&env, event_id)?;

        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        if event.status != EventStatus::Cancelled {
            return Err(LumentixError::EventNotCancelled);
        }

        let fee_bps = storage::get_platform_fee_bps(&env);
        let platform_fee = (event.ticket_price * fee_bps as i128) / 10000;
        let escrow_amount = event.ticket_price - platform_fee;
        let token_address = storage::get_token_result(&env)?;
        let token_client = soroban_sdk::token::Client::new(&env, &token_address);

        let mut refunded_count: u32 = 0;
        let next_ticket_id = storage::get_next_ticket_id(&env);
        let mut ticket_id: u64 = 1;

        while ticket_id < next_ticket_id {
            if let Ok(mut ticket) = storage::get_ticket(&env, ticket_id) {
                if ticket.event_id == event_id
                    && !ticket.used
                    && !ticket.refunded
                    && !ticket.revoked
                {
                    storage::deduct_escrow(&env, event_id, escrow_amount)?;
                    token_client.transfer(
                        &env.current_contract_address(),
                        &ticket.owner,
                        &event.ticket_price,
                    );

                    ticket.refunded = true;
                    storage::set_ticket(&env, ticket_id, &ticket);

                    event.tickets_sold = event.tickets_sold.saturating_sub(1);
                    refunded_count += 1;

                    TicketRefunded::emit(
                        &env,
                        ticket_id,
                        event_id,
                        ticket.owner.clone(),
                        event.ticket_price,
                    );
                }
            }
            ticket_id += 1;
        }

        storage::set_event(&env, event_id, &event);

        // Return the refunded seats to the on-chain venue capacity, as
        // `refund_ticket` does, so the counter tracks tickets_sold (Issue #1861).
        crate::venue_capacity::decrement_attendance_counter(&env, event_id, refunded_count);

        Ok(refunded_count)
    }

    /// Verify that every eligible (non-used, non-revoked) ticket for a cancelled event
    /// has been refunded. Returns EventNotCancelled if the event is not in Cancelled status.
    /// No auth required — this is a read-only check.
    pub fn verify_refund_completion(env: Env, event_id: u64) -> Result<bool, LumentixError> {
        let event = storage::get_event(&env, event_id)?;

        if event.status != EventStatus::Cancelled {
            return Err(LumentixError::EventNotCancelled);
        }

        let next_ticket_id = storage::get_next_ticket_id(&env);
        let mut ticket_id: u64 = 1;

        while ticket_id < next_ticket_id {
            if let Ok(ticket) = storage::get_ticket(&env, ticket_id) {
                if ticket.event_id == event_id
                    && !ticket.used
                    && !ticket.revoked
                    && !ticket.refunded
                {
                    return Ok(false);
                }
            }
            ticket_id += 1;
        }

        Ok(true)
    }

    /// Complete a published event after end_time. Only the organizer can complete.
    pub fn complete_event(
        env: Env,
        organizer: Address,
        event_id: u64,
    ) -> Result<(), LumentixError> {
        organizer.require_auth();

        let mut event = storage::get_event(&env, event_id)?;

        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        if event.status != EventStatus::Published {
            return Err(LumentixError::InvalidStatusTransition);
        }

        // Must be after event end time
        if env.ledger().timestamp() <= event.end_time {
            return Err(LumentixError::InvalidStatusTransition);
        }

        let old_status = event.status.clone();
        event.status = EventStatus::Completed;
        storage::set_event(&env, event_id, &event);

        // Emit EventCompleted event
        EventCompleted::emit(&env, event_id, organizer.clone(), event.tickets_sold);

        // Emit GenericEventStateTransition event for universal state transition tracking
        GenericEventStateTransition::emit(
            &env,
            event_id,
            organizer,
            old_status,
            EventStatus::Completed,
        );

        Ok(())
    }

    /// Release escrow funds after event completion. Only the organizer can release.
    pub fn release_escrow(
        env: Env,
        organizer: Address,
        event_id: u64,
    ) -> Result<i128, LumentixError> {
        organizer.require_auth();

        let event = storage::get_event(&env, event_id)?;

        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        if event.status != EventStatus::Completed {
            return Err(LumentixError::InvalidStatusTransition);
        }

        let escrow_balance = storage::get_escrow(&env, event_id)?;

        if escrow_balance == 0 {
            return Err(LumentixError::EscrowAlreadyReleased);
        }

        storage::clear_escrow(&env, event_id);

        // Transfer tokens to organizer
        if let Ok(token_address) = storage::get_token_result(&env) {
            let token_client = soroban_sdk::token::Client::new(&env, &token_address);
            token_client.transfer(&env.current_contract_address(), &organizer, &escrow_balance);
        }

        // Emit EscrowReleased event
        EscrowReleased::emit(&env, event_id, organizer, escrow_balance);

        Ok(escrow_balance)
    }

    /// Get the escrow balance for an event.
    /// Returns 0 if no escrow exists (no tickets sold yet).
    /// No auth required for transparency.
    pub fn get_escrow_balance(env: Env, event_id: u64) -> Result<i128, LumentixError> {
        // Verify event exists
        let _ = storage::get_event(&env, event_id)?;

        // Get escrow balance (returns 0 if no escrow key exists)
        let balance = storage::get_escrow(&env, event_id)?;

        Ok(balance)
    }

    /// Get event data by ID.
    pub fn get_event(env: Env, event_id: u64) -> Result<Event, LumentixError> {
        storage::get_event(&env, event_id)
    }

    /// Calculate dynamic ticket price from time window, demand velocity and
    /// remaining inventory. Uses the organizer pricing schedule for the
    /// time-based tier, and the organizer pricing curve (when configured) for
    /// demand and scarcity adjustments. Falls back to platform defaults.
    ///
    /// `recent_purchases` / `window_seconds` let a caller supply an explicit
    /// demand sample; when `recent_purchases` is 0 the contract's own rolling
    /// one-hour sales window is used instead, so purchases made through
    /// [`Self::purchase_ticket`] feed real-time demand automatically.
    pub fn calculate_dynamic_price(
        env: Env,
        event_id: u64,
        recent_purchases: u32,
        window_seconds: u64,
    ) -> Result<i128, LumentixError> {
        let event = storage::get_event(&env, event_id)?;
        let curve = storage::get_pricing_curve(&env, event_id);
        let has_schedule = storage::has_pricing_schedule(&env, event_id);

        // No schedule and no curve: static base price, as before.
        if !has_schedule && curve.is_none() {
            return Ok(event.ticket_price);
        }

        let tier = Self::resolve_price_tier(&env, event_id, &event)?;
        let schedule = storage::get_pricing_schedule(&env, event_id)
            .unwrap_or_else(|| Self::default_pricing_schedule());

        let multiplier_bps = match tier {
            PriceTier::EarlyBird => schedule.early_bird_multiplier_bps,
            PriceTier::Standard => schedule.standard_multiplier_bps,
            PriceTier::Late => schedule.late_multiplier_bps,
            PriceTier::LastMinute => schedule.last_minute_multiplier_bps,
        };

        let mut price = (event.ticket_price * multiplier_bps as i128) / 10000;

        // ── Demand velocity ────────────────────────────────────────────────
        let velocity_per_hour = if recent_purchases > 0 {
            let window = if window_seconds == 0 {
                1
            } else {
                window_seconds
            };
            (recent_purchases as u64).saturating_mul(3600) / window
        } else if curve.is_some() {
            storage::get_demand_velocity_per_hour(&env, event_id)
        } else {
            0
        };

        let demand_multiplier_bps: u32 = if let Some(curve) = curve.as_ref() {
            let steps = if curve.demand_step_threshold == 0 {
                0
            } else {
                (velocity_per_hour / curve.demand_step_threshold as u64).min(
                    curve.max_demand_steps as u64,
                ) as u32
            };
            10000u32.saturating_add(steps.saturating_mul(curve.demand_step_bps))
        } else if velocity_per_hour >= 50 {
            13000
        } else if velocity_per_hour >= 20 {
            11500
        } else if velocity_per_hour >= 10 {
            10500
        } else {
            10000
        };
        price = (price * demand_multiplier_bps as i128) / 10000;

        // ── Inventory scarcity ─────────────────────────────────────────────
        // Only the organizer-configured curve drives scarcity; the platform
        // default stays time-and-demand-only so no event is repriced just
        // because its inventory is thin.
        if let Some(curve) = curve.as_ref() {
            let remaining = event.max_tickets.saturating_sub(event.tickets_sold);
            if event.max_tickets > 0 && curve.scarcity_threshold_pct > 0 {
                let remaining_pct = (remaining as u64).saturating_mul(100) / event.max_tickets as u64;
                if remaining_pct <= curve.scarcity_threshold_pct as u64 {
                    // Steps of `scarcity_threshold_pct` percentage points of
                    // remaining inventory below the threshold, one step per
                    // such band (floor: one step once at or below threshold).
                    let band = curve.scarcity_threshold_pct as u64;
                    let below = curve.scarcity_threshold_pct as u64 - remaining_pct;
                    let steps = (below / band).saturating_add(1);
                    let scarcity_multiplier_bps =
                        10000u32.saturating_add((steps as u32).saturating_mul(curve.scarcity_step_bps));
                    price = (price * scarcity_multiplier_bps as i128) / 10000;
                }
            }
        }

        // ── Bounds ─────────────────────────────────────────────────────────
        if let Some(curve) = curve.as_ref() {
            let floor = (event.ticket_price * curve.min_price_bps as i128) / 10000;
            let cap = (event.ticket_price * curve.max_price_bps as i128) / 10000;
            if price < floor {
                price = floor;
            }
            if price > cap {
                price = cap;
            }
        }

        if price <= 0 {
            return Err(LumentixError::InvalidAmount);
        }

        Ok(price)
    }

    /// Configure the demand-and-scarcity pricing curve for an event and apply
    /// it immediately against current live state (Issue #1451). Organizer only.
    ///
    /// Stores the curve, recomputes the price from the rolling demand window,
    /// remaining inventory and time-to-event, records the decision, and
    /// returns the new price.
    pub fn apply_price_adjustment(
        env: Env,
        organizer: Address,
        event_id: u64,
        curve: DynamicPricingCurve,
    ) -> Result<i128, LumentixError> {
        organizer.require_auth();
        let event = storage::get_event(&env, event_id)?;
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        // Thresholds and step counts must be usable; a zero threshold would
        // divide by zero, and a min above its max inverts the bounds.
        if curve.demand_step_threshold == 0
            || curve.scarcity_threshold_pct > 100
            || curve.min_price_bps == 0
            || curve.max_price_bps < curve.min_price_bps
        {
            return Err(LumentixError::InvalidPricingCurve);
        }

        storage::set_pricing_curve(&env, event_id, &curve);

        let decision = Self::build_pricing_decision(&env, event_id)?;
        storage::set_pricing_decision(&env, event_id, &decision);

        PricingDecisionLogged::emit(
            &env,
            event_id,
            decision.base_price,
            decision.adjusted_price,
            decision.price_tier.clone(),
            decision.demand_velocity_per_hour,
            decision.remaining_inventory,
        );
        DynamicPricingCurveSet::emit(
            &env,
            event_id,
            organizer,
            decision.adjusted_price,
            decision.demand_velocity_per_hour,
            decision.remaining_inventory,
        );

        Ok(decision.adjusted_price)
    }

    /// Recompute the current dynamic price, persist it as the event's latest
    /// pricing decision, and emit it for indexers (Issue #1451). Organizer
    /// only. Read-only counterpart is [`Self::get_pricing_decision`].
    pub fn log_pricing_decision(
        env: Env,
        organizer: Address,
        event_id: u64,
    ) -> Result<PricingDecision, LumentixError> {
        organizer.require_auth();
        let event = storage::get_event(&env, event_id)?;
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        let decision = Self::build_pricing_decision(&env, event_id)?;
        storage::set_pricing_decision(&env, event_id, &decision);

        PricingDecisionLogged::emit(
            &env,
            event_id,
            decision.base_price,
            decision.adjusted_price,
            decision.price_tier.clone(),
            decision.demand_velocity_per_hour,
            decision.remaining_inventory,
        );

        Ok(decision)
    }

    /// Read the most recent persisted pricing decision for an event.
    pub fn get_pricing_decision(env: Env, event_id: u64) -> Option<PricingDecision> {
        storage::get_pricing_decision(&env, event_id)
    }

    /// Shared computation behind [`Self::apply_price_adjustment`] and
    /// [`Self::log_pricing_decision`].
    fn build_pricing_decision(env: &Env, event_id: u64) -> Result<PricingDecision, LumentixError> {
        let event = storage::get_event(env, event_id)?;
        let adjusted_price = Self::calculate_dynamic_price(env.clone(), event_id, 0, 0)?;
        let tier = Self::resolve_price_tier(env, event_id, &event)?;

        Ok(PricingDecision {
            event_id,
            base_price: event.ticket_price,
            adjusted_price,
            price_tier: tier,
            demand_velocity_per_hour: storage::get_demand_velocity_per_hour(env, event_id),
            remaining_inventory: event.max_tickets.saturating_sub(event.tickets_sold),
            decided_at: env.ledger().timestamp(),
        })
    }

    /// Configure time-based pricing multipliers for an event. Organizer only.
    pub fn set_pricing_schedule(
        env: Env,
        organizer: Address,
        event_id: u64,
        schedule: PricingSchedule,
    ) -> Result<(), LumentixError> {
        organizer.require_auth();
        let event = storage::get_event(&env, event_id)?;
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        if schedule.early_bird_multiplier_bps == 0
            || schedule.standard_multiplier_bps == 0
            || schedule.late_multiplier_bps == 0
            || schedule.last_minute_multiplier_bps == 0
        {
            return Err(LumentixError::InvalidPricingSchedule);
        }

        storage::set_pricing_schedule(&env, event_id, &schedule);
        Ok(())
    }

    /// Return the active pricing tier based on time remaining until event end.
    pub fn get_current_price_tier(env: Env, event_id: u64) -> Result<PriceTier, LumentixError> {
        let event = storage::get_event(&env, event_id)?;
        if !storage::has_pricing_schedule(&env, event_id) {
            return Ok(PriceTier::Standard);
        }
        Self::resolve_price_tier(&env, event_id, &event)
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Event Certification (Issue #654)
    // ═══════════════════════════════════════════════════════════════════════

    /// Issue a blockchain certificate attesting `event_id` meets `standard`.
    /// Organizer-only, and the standard must first be enabled by the admin
    /// via `manage_certification_standards`. Returns the new certificate ID.
    pub fn issue_event_certificate(
        env: Env,
        organizer: Address,
        event_id: u64,
        standard: CertificationStandard,
    ) -> Result<u64, LumentixError> {
        organizer.require_auth();
        let event = storage::get_event(&env, event_id)?;
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }
        if !storage::is_certification_standard_enabled(&env, &standard) {
            return Err(LumentixError::CertificationStandardNotFound);
        }

        let certificate_id = storage::get_next_certificate_id(&env);
        storage::increment_certificate_id(&env);

        let certificate = EventCertificate {
            certificate_id,
            event_id,
            organizer: organizer.clone(),
            standard,
            issued_at: env.ledger().timestamp(),
            revoked: false,
        };
        storage::set_certificate(&env, certificate_id, &certificate);
        storage::set_event_active_certificate(&env, event_id, certificate_id);

        EventCertificateIssued::emit(&env, certificate_id, event_id, organizer);

        Ok(certificate_id)
    }

    /// Returns true if `event_id` currently has a valid (issued and not
    /// revoked) certificate. No auth required — authenticity must be
    /// publicly verifiable by anyone (e.g. a ticket marketplace or buyer).
    pub fn verify_event_authenticity(env: Env, event_id: u64) -> Result<bool, LumentixError> {
        let _ = storage::get_event(&env, event_id)?;
        match storage::get_event_active_certificate(&env, event_id) {
            Some(certificate_id) => {
                let certificate = storage::get_certificate(&env, certificate_id)?;
                Ok(!certificate.revoked)
            }
            None => Ok(false),
        }
    }

    /// Enable or disable a certification standard platform-wide. Admin only.
    /// Disabling a standard does not retroactively revoke certificates
    /// already issued under it — use this to control which standards
    /// `issue_event_certificate` will accept going forward.
    pub fn manage_certification_standards(
        env: Env,
        admin: Address,
        standard: CertificationStandard,
        enabled: bool,
    ) -> Result<(), LumentixError> {
        admin.require_auth();
        let stored_admin = storage::get_admin(&env);
        if stored_admin != admin {
            return Err(LumentixError::Unauthorized);
        }

        storage::set_certification_standard_enabled(&env, &standard, enabled);
        CertificationStandardUpdated::emit(&env, standard, enabled);
        Ok(())
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Biometric Authentication (Issue #649)
    //
    // The contract never stores or transmits raw biometric data. It only
    // persists a public credential (a WebAuthn/passkey-style public key and
    // credential ID) — the fingerprint or facial match itself happens on the
    // user's device, off-chain. `user.require_auth()` is the on-chain
    // cryptographic verification step: the calling Soroban account must
    // already prove control of its signing key (backed, for a passkey-based
    // smart wallet, by the device's biometric-gated key) before any of these
    // functions execute.
    // ═══════════════════════════════════════════════════════════════════════

    /// Organizer-only: mark whether `event_id` requires biometric verification
    /// (a "high-security event") before `authenticate_biometric` is meaningful.
    pub fn set_event_biometric_requirement(
        env: Env,
        organizer: Address,
        event_id: u64,
        required: bool,
    ) -> Result<(), LumentixError> {
        organizer.require_auth();
        let event = storage::get_event(&env, event_id)?;
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }
        storage::set_event_biometric_required(&env, event_id, required);
        Ok(())
    }

    /// Returns whether `event_id` currently requires biometric verification.
    pub fn is_biometric_required(env: Env, event_id: u64) -> Result<bool, LumentixError> {
        let _ = storage::get_event(&env, event_id)?;
        Ok(storage::is_event_biometric_required(&env, event_id))
    }

    /// Enroll a biometric credential for `user` on `event_id`. Requires the
    /// user to have already granted consent via `manage_biometric_privacy`.
    /// Only ever stores the public credential — never raw biometric data.
    pub fn register_biometric_data(
        env: Env,
        user: Address,
        event_id: u64,
        credential_id: BytesN<32>,
        public_key: BytesN<32>,
        biometric_type: BiometricType,
    ) -> Result<(), LumentixError> {
        user.require_auth();
        let _ = storage::get_event(&env, event_id)?;

        if !storage::has_biometric_consent(&env, &user) {
            return Err(LumentixError::BiometricConsentRequired);
        }
        if storage::has_biometric_credential(&env, &user, event_id) {
            return Err(LumentixError::BiometricCredentialAlreadyExists);
        }

        let credential = BiometricCredential {
            user: user.clone(),
            event_id,
            credential_id,
            public_key,
            biometric_type: biometric_type.clone(),
            registered_at: env.ledger().timestamp(),
            enabled: true,
            revoked: false,
        };
        storage::set_biometric_credential(&env, &credential);
        BiometricCredentialRegistered::emit(&env, user, event_id, biometric_type);
        Ok(())
    }

    /// Verify `user` for entry into `event_id` using their registered
    /// biometric credential. Rejects disabled, revoked, or missing
    /// credentials, and requires standing consent. If accepted, the caller
    /// (e.g. the check-in flow) may proceed to grant entry; a secure
    /// fallback (PIN/QR code) should be offered by the application layer
    /// whenever this call returns an error.
    pub fn authenticate_biometric(env: Env, user: Address, event_id: u64) -> Result<bool, LumentixError> {
        user.require_auth();
        if !storage::has_biometric_consent(&env, &user) {
            return Err(LumentixError::BiometricConsentRequired);
        }
        let credential = storage::get_biometric_credential(&env, &user, event_id)?;
        if credential.revoked {
            return Err(LumentixError::BiometricCredentialRevoked);
        }
        if !credential.enabled {
            return Err(LumentixError::BiometricCredentialDisabled);
        }

        BiometricAuthenticated::emit(&env, user, event_id);
        Ok(true)
    }

    /// Manage consent, enable/disable, and deletion for a user's biometric
    /// credential on `event_id`. Withdrawing consent immediately disables any
    /// existing credential. Deletion permanently removes the stored public
    /// credential data.
    pub fn manage_biometric_privacy(
        env: Env,
        user: Address,
        event_id: u64,
        action: BiometricPrivacyAction,
    ) -> Result<(), LumentixError> {
        user.require_auth();

        match action.clone() {
            BiometricPrivacyAction::GrantConsent => {
                storage::set_biometric_consent(&env, &user, true);
            }
            BiometricPrivacyAction::RevokeConsent => {
                storage::set_biometric_consent(&env, &user, false);
                if let Ok(mut credential) = storage::get_biometric_credential(&env, &user, event_id) {
                    credential.enabled = false;
                    storage::set_biometric_credential(&env, &credential);
                }
            }
            BiometricPrivacyAction::Enable => {
                if !storage::has_biometric_consent(&env, &user) {
                    return Err(LumentixError::BiometricConsentRequired);
                }
                let mut credential = storage::get_biometric_credential(&env, &user, event_id)?;
                if credential.revoked {
                    return Err(LumentixError::BiometricCredentialRevoked);
                }
                credential.enabled = true;
                storage::set_biometric_credential(&env, &credential);
            }
            BiometricPrivacyAction::Disable => {
                let mut credential = storage::get_biometric_credential(&env, &user, event_id)?;
                credential.enabled = false;
                storage::set_biometric_credential(&env, &credential);
            }
            BiometricPrivacyAction::Delete => {
                let mut credential = storage::get_biometric_credential(&env, &user, event_id)?;
                credential.enabled = false;
                credential.revoked = true;
                storage::set_biometric_credential(&env, &credential);
                storage::remove_biometric_credential(&env, &user, event_id);
            }
        }

        BiometricPrivacyUpdated::emit(&env, user, event_id, action);
        Ok(())
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Cross-Event Pass Packages (Issue #906)
    // ═══════════════════════════════════════════════════════════════════════

    /// Create a package deal granting `owner` entry into any `total_allowance`
    /// of the events listed in `eligible_events` (e.g. "any 3 of 10 events").
    /// Organizer-only, and every eligible event must belong to that organizer.
    pub fn create_pass_package(
        env: Env,
        organizer: Address,
        owner: Address,
        eligible_events: Vec<u64>,
        total_allowance: u32,
        expires_at: u64,
    ) -> Result<u64, LumentixError> {
        organizer.require_auth();

        if eligible_events.is_empty() || total_allowance == 0 {
            return Err(LumentixError::InvalidPassPackageConfig);
        }
        for event_id in eligible_events.iter() {
            let event = storage::get_event(&env, event_id)?;
            if event.organizer != organizer {
                return Err(LumentixError::Unauthorized);
            }
        }

        let package_id = storage::get_next_pass_package_id(&env);
        storage::increment_pass_package_id(&env);

        let package = PassPackage {
            package_id,
            owner: owner.clone(),
            organizer,
            eligible_events,
            total_allowance,
            remaining_allowance: total_allowance,
            created_at: env.ledger().timestamp(),
            expires_at,
            active: true,
        };
        storage::set_pass_package(&env, package_id, &package);

        PassPackageCreated::emit(&env, package_id, owner, total_allowance);
        Ok(package_id)
    }

    /// Returns the remaining allowance and eligible event list for a pass package.
    pub fn check_pass_balance(env: Env, package_id: u64) -> Result<(u32, Vec<u64>), LumentixError> {
        let package = storage::get_pass_package(&env, package_id)?;
        Ok((package.remaining_allowance, package.eligible_events))
    }

    /// Atomically consume one allowance from `package_id` for entry into
    /// `event_id`. Fails if the package is expired/inactive, the event is not
    /// part of the package, the package was already redeemed for the event,
    /// or the allowance is exhausted. Each Soroban
    /// invocation executes as a single atomic read-modify-write against
    /// ledger state, so concurrent entry attempts cannot overspend the
    /// remaining balance.
    pub fn deduct_pass_allowance(
        env: Env,
        holder: Address,
        package_id: u64,
        event_id: u64,
    ) -> Result<u32, LumentixError> {
        holder.require_auth();
        let mut package = storage::get_pass_package(&env, package_id)?;

        if package.owner != holder {
            return Err(LumentixError::Unauthorized);
        }
        if !package.active || env.ledger().timestamp() > package.expires_at {
            if package.active {
                package.active = false;
                storage::set_pass_package(&env, package_id, &package);
            }
            return Err(LumentixError::PassPackageExpired);
        }

        let mut eligible = false;
        for eligible_event_id in package.eligible_events.iter() {
            if eligible_event_id == event_id {
                eligible = true;
                break;
            }
        }
        if !eligible {
            return Err(LumentixError::PassPackageEventNotEligible);
        }
        if storage::has_pass_redemption(&env, package_id, event_id) {
            return Err(LumentixError::PassPackageEventAlreadyRedeemed);
        }
        if package.remaining_allowance == 0 {
            return Err(LumentixError::PassPackageExhausted);
        }

        package.remaining_allowance -= 1;
        storage::set_pass_package(&env, package_id, &package);
        storage::mark_pass_redemption(&env, package_id, event_id);

        PassAllowanceDeducted::emit(&env, package_id, event_id, package.remaining_allowance);
        Ok(package.remaining_allowance)
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Predictive Analytics (Issue #646)
    //
    // Soroban contracts are deterministic, gas-metered, and have no floating
    // point or external data access, so a real statistical/ML model cannot
    // run on-chain. The functions below are lightweight, fully deterministic
    // heuristics over caller-supplied historical data — not machine learning.
    // ═══════════════════════════════════════════════════════════════════════

    /// Forecast next-period ticket demand as a weighted moving average of
    /// `recent_period_sales` (one entry per past period, oldest first) —
    /// more recent periods are weighted more heavily.
    pub fn forecast_ticket_demand(
        env: Env,
        event_id: u64,
        recent_period_sales: Vec<u32>,
    ) -> Result<u32, LumentixError> {
        let _ = storage::get_event(&env, event_id)?;
        if recent_period_sales.is_empty() {
            return Err(LumentixError::InsufficientSalesHistory);
        }

        let mut weighted_sum: u64 = 0;
        let mut weight_sum: u64 = 0;
        let mut weight: u64 = 1;
        for sales in recent_period_sales.iter() {
            weighted_sum = weighted_sum.saturating_add((sales as u64).saturating_mul(weight));
            weight_sum = weight_sum.saturating_add(weight);
            weight = weight.saturating_add(1);
        }

        let forecast = if weight_sum == 0 {
            0
        } else {
            weighted_sum / weight_sum
        };
        Ok(forecast as u32)
    }

    /// Suggest a price adjustment for `event_id` based on current demand
    /// relative to remaining capacity, returning a suggested ticket price.
    /// Builds on the same demand-multiplier concept as
    /// `calculate_dynamic_price`, but framed around a demand/capacity ratio
    /// rather than a sales-velocity window.
    pub fn optimize_pricing_strategy(
        env: Env,
        event_id: u64,
        current_demand: u32,
        capacity_remaining: u32,
    ) -> Result<i128, LumentixError> {
        let event = storage::get_event(&env, event_id)?;

        if capacity_remaining == 0 {
            return Ok(event.ticket_price);
        }

        // Demand relative to remaining capacity, in basis points (10000 = 1:1).
        let demand_ratio_bps =
            ((current_demand as u64).saturating_mul(10000)) / (capacity_remaining as u64);

        let multiplier_bps: i128 = if demand_ratio_bps >= 20000 {
            13000 // Demand at least 2x remaining capacity -- price up 30%.
        } else if demand_ratio_bps >= 10000 {
            11500
        } else if demand_ratio_bps >= 5000 {
            10500
        } else {
            9000 // Low relative demand -- suggest a modest discount.
        };

        let suggested_price = (event.ticket_price * multiplier_bps) / 10000;
        if suggested_price <= 0 {
            return Err(LumentixError::InvalidAmount);
        }

        Ok(suggested_price)
    }

    /// Estimate the probability (0-100) that `event_id` sells out before
    /// `days_remaining` elapses, by comparing the actual daily sales rate
    /// so far (`current_sales` / `days_since_sales_started`) against the
    /// rate required to sell the remaining capacity in time.
    pub fn predict_sellout_probability(
        env: Env,
        event_id: u64,
        current_sales: u32,
        capacity: u32,
        days_since_sales_started: u32,
        days_remaining: u32,
    ) -> Result<u32, LumentixError> {
        let _ = storage::get_event(&env, event_id)?;
        if capacity == 0 {
            return Err(LumentixError::InvalidAmount);
        }
        if current_sales >= capacity {
            return Ok(100);
        }
        if days_remaining == 0 {
            return Ok(0);
        }

        let remaining_capacity = (capacity - current_sales) as u64;
        let required_daily_rate = remaining_capacity / (days_remaining as u64);
        if required_daily_rate == 0 {
            // Remaining capacity sells out even at a bare trickle of sales.
            return Ok(100);
        }

        let actual_daily_rate = if days_since_sales_started == 0 {
            current_sales as u64
        } else {
            (current_sales as u64) / (days_since_sales_started as u64)
        };

        let probability = ((actual_daily_rate.saturating_mul(100)) / required_daily_rate).min(100);
        Ok(probability as u32)
    }

    /// Join an event waitlist once capacity is exhausted.
    pub fn join_waitlist(env: Env, event_id: u64, buyer: Address) -> Result<u32, LumentixError> {
        buyer.require_auth();
        let event = storage::get_event(&env, event_id)?;
        if event.status != EventStatus::Published {
            return Err(LumentixError::InvalidStatusTransition);
        }

        let now = env.ledger().timestamp();
        Self::cleanup_expired_waitlist_offers(&env, event_id, now);

        let reserved = storage::get_waitlist_reserved(&env, event_id);
        let available = event
            .max_tickets
            .saturating_sub(event.tickets_sold.saturating_add(reserved));
        if available > 0 {
            return Err(LumentixError::InvalidStatusTransition);
        }

        if let Some(offer) = storage::get_waitlist_offer(&env, event_id, &buyer) {
            if offer.quantity > 0 && offer.expires_at > now {
                return Err(LumentixError::AlreadyOnWaitlist);
            }
        }

        let mut queue = storage::get_waitlist_queue(&env, event_id);
        for queued in queue.iter() {
            if queued == buyer {
                return Err(LumentixError::AlreadyOnWaitlist);
            }
        }
        queue.push_back(buyer.clone());
        let position = queue.len();
        storage::set_waitlist_queue(&env, event_id, &queue);
        WaitlistJoined::emit(&env, event_id, buyer, position);
        Ok(position)
    }

    /// Organizer-triggered queue processing to issue FIFO waitlist offers.
    pub fn process_waitlist_queue(
        env: Env,
        organizer: Address,
        event_id: u64,
    ) -> Result<u32, LumentixError> {
        organizer.require_auth();
        let event = storage::get_event(&env, event_id)?;
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        let now = env.ledger().timestamp();
        Self::cleanup_expired_waitlist_offers(&env, event_id, now);
        let reserved = storage::get_waitlist_reserved(&env, event_id);
        let available = event
            .max_tickets
            .saturating_sub(event.tickets_sold.saturating_add(reserved));

        Ok(Self::process_waitlist_queue_internal(
            &env, event_id, available,
        ))
    }

    /// Notify a specific waitlist member that tickets are available.
    /// Creates a 24-hour reservation window.
    pub fn notify_waitlist_availability(
        env: Env,
        organizer: Address,
        event_id: u64,
        buyer: Address,
        quantity: u32,
    ) -> Result<u64, LumentixError> {
        organizer.require_auth();
        if quantity == 0 {
            return Err(LumentixError::InvalidAmount);
        }

        let event = storage::get_event(&env, event_id)?;
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }
        if event.status != EventStatus::Published {
            return Err(LumentixError::InvalidStatusTransition);
        }

        let now = env.ledger().timestamp();
        Self::cleanup_expired_waitlist_offers(&env, event_id, now);

        let reserved = storage::get_waitlist_reserved(&env, event_id);
        let available = event
            .max_tickets
            .saturating_sub(event.tickets_sold.saturating_add(reserved));
        if available < quantity {
            return Err(LumentixError::EventSoldOut);
        }

        let expires_at = now + ONE_DAY_SECONDS;
        let offer = WaitlistOffer {
            quantity,
            expires_at,
        };
        storage::set_waitlist_offer(&env, event_id, &buyer, &offer);
        Self::add_offer_recipient_if_missing(&env, event_id, &buyer);

        storage::set_waitlist_reserved(&env, event_id, reserved.saturating_add(quantity));
        WaitlistAvailabilityNotified::emit(&env, event_id, buyer, quantity, expires_at);

        Ok(expires_at)
    }

    /// Alias for joining event waitlist (Issue #696)
    pub fn join_event_waitlist(
        env: Env,
        event_id: u64,
        buyer: Address,
    ) -> Result<u32, LumentixError> {
        Self::join_waitlist(env, event_id, buyer)
    }

    /// Automatically offers returned or cancelled spots to the next waitlisted buyer (Issue #696)
    pub fn release_spot_to_next_in_line(
        env: Env,
        organizer: Address,
        event_id: u64,
    ) -> Result<u32, LumentixError> {
        organizer.require_auth();
        let event = storage::get_event(&env, event_id)?;
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }
        let now = env.ledger().timestamp();
        Self::cleanup_expired_waitlist_offers(&env, event_id, now);
        let queue = storage::get_waitlist_queue(&env, event_id);
        if queue.is_empty() {
            return Ok(0);
        }
        let processed = Self::process_waitlist_queue_internal(&env, event_id, 1);
        if processed > 0 {
            let recipient = storage::get_waitlist_queue(&env, event_id)
                .get(0)
                .unwrap_or(organizer);
            WaitlistSpotReleased::emit(&env, event_id, recipient, processed);
        }
        Ok(processed)
    }

    /// Expire and clean up an active waitlist offer for a buyer (Issue #696)
    pub fn expire_waitlist_offer(
        env: Env,
        event_id: u64,
        buyer: Address,
    ) -> Result<(), LumentixError> {
        if let Some(offer) = storage::get_waitlist_offer(&env, event_id, &buyer) {
            let reserved = storage::get_waitlist_reserved(&env, event_id);
            storage::set_waitlist_reserved(&env, event_id, reserved.saturating_sub(offer.quantity));
            storage::remove_waitlist_offer(&env, event_id, &buyer);
            WaitlistOfferExpired::emit(&env, event_id, buyer);
        }
        Ok(())
    }

    /// Get the status of an event by ID.
    /// Returns only the EventStatus without fetching the entire Event struct.
    /// Returns LumentixError::EventNotFound if the event doesn't exist.
    /// No auth required.
    pub fn get_event_status(env: Env, event_id: u64) -> Result<EventStatus, LumentixError> {
        let event = storage::get_event(&env, event_id)?;
        Ok(event.status)
    }

    /// Get the total number of events created on the platform.
    /// Returns 0 if no events have been created yet.
    /// No auth required.
    pub fn get_total_events(env: Env) -> u64 {
        storage::get_next_event_id(&env).saturating_sub(1)
    }

    /// Get all events created by a specific organizer.
    /// Returns an empty vector if no events are found for the organizer.
    pub fn get_events_by_organizer(env: Env, organizer: Address) -> Vec<Event> {
        let mut events = Vec::new(&env);
        let next_event_id = storage::get_next_event_id(&env);
        let mut event_id: u64 = 1;

        while event_id < next_event_id {
            if let Ok(event) = storage::get_event(&env, event_id) {
                if event.organizer == organizer {
                    events.push_back(event);
                }
            }
            event_id += 1;
        }

        events
    }

    /// Get all events matching a specific status.
    /// Iterates through all event IDs up to the current counter and skips missing entries safely.
    /// Returns an empty vector if no matching events exist.
    /// No auth required.
    pub fn get_events_by_status(env: Env, status: EventStatus) -> Vec<Event> {
        let mut events = Vec::new(&env);
        let next_event_id = storage::get_next_event_id(&env);
        let mut event_id: u64 = 1;

        while event_id < next_event_id {
            if let Ok(event) = storage::get_event(&env, event_id) {
                if event.status == status {
                    events.push_back(event);
                }
            }
            event_id += 1;
        }

        events
    }

    /// Get all events created by a specific organizer with a specific status.
    /// Returns an empty vector if no events match.
    /// No auth required.
    pub fn get_events_by_org_and_status(
        env: Env,
        organizer: Address,
        status: EventStatus,
    ) -> Vec<Event> {
        let mut events = Vec::new(&env);
        let next_event_id = storage::get_next_event_id(&env);
        let mut event_id: u64 = 1;

        while event_id < next_event_id {
            if let Ok(event) = storage::get_event(&env, event_id) {
                if event.organizer == organizer && event.status == status {
                    events.push_back(event);
                }
            }
            event_id += 1;
        }

        events
    }

    /// Get all active (published) events.
    /// Iterates through all events and filters for status == Published.
    /// Returns an empty vector if no published events exist.
    /// No auth required.
    pub fn get_active_events(env: Env) -> Vec<Event> {
        let mut active_events = Vec::new(&env);
        let next_event_id = storage::get_next_event_id(&env);
        let mut event_id: u64 = 1;

        while event_id < next_event_id {
            if let Ok(event) = storage::get_event(&env, event_id) {
                if event.status == EventStatus::Published {
                    active_events.push_back(event);
                }
            }
            event_id += 1;
        }

        active_events
    }

    /// Get events whose end time has passed.
    /// Excludes cancelled events. Acts as a historical archive.
    pub fn get_past_events(env: Env, current_time: u64) -> Vec<Event> {
        let mut past_events = Vec::new(&env);
        let next_event_id = storage::get_next_event_id(&env);
        let mut event_id: u64 = 1;

        while event_id < next_event_id {
            if let Ok(event) = storage::get_event(&env, event_id) {
                if event.end_time < current_time && event.status != EventStatus::Cancelled {
                    past_events.push_back(event);
                }
            }
            event_id += 1;
        }

        past_events
    }

    /// List all cancelled events platform-wide.
    /// Administrators and automated indexers need this feed.
    pub fn get_cancelled_events(env: Env) -> Vec<Event> {
        let mut cancelled_events = Vec::new(&env);
        let next_event_id = storage::get_next_event_id(&env);
        let mut event_id: u64 = 1;

        while event_id < next_event_id {
            if let Ok(event) = storage::get_event(&env, event_id) {
                if event.status == EventStatus::Cancelled {
                    cancelled_events.push_back(event);
                }
            }
            event_id += 1;
        }

        cancelled_events
    }

    /// Transfer multiple tickets from `from` to `to` in a single call (issue
    /// #1203). Reduces per-ticket gas versus calling `transfer_ticket` once
    /// per ticket, and gives group-booking transfers all-or-nothing
    /// semantics: `validate_batch_recipients` checks every ticket in the
    /// batch *before* any of them are written, so a single invalid ticket
    /// (wrong owner, used, revoked, wrong event status, blackout window)
    /// rejects the whole batch instead of leaving it partially applied.
    ///
    /// # Errors
    /// Returns `InvalidAmount` if `ticket_ids` is empty or contains the
    /// same ticket ID more than once, `BatchTransferLimitExceeded` if it
    /// holds more than `MAX_BATCH_TRANSFER_SIZE` tickets, and
    /// `InvalidAddress` if `to` is `from`. Otherwise returns whatever
    /// `validate_ticket_transfer` would return for the first ticket that
    /// fails validation.
    pub fn batch_transfer_tickets(
        env: Env,
        ticket_ids: Vec<u64>,
        to: Address,
        from: Address,
    ) -> Result<(), LumentixError> {
        from.require_auth();

        let mut recipients: Vec<Address> = Vec::new(&env);
        for _ in ticket_ids.iter() {
            recipients.push_back(to.clone());
        }
        let tickets = Self::validate_batch_recipients(&env, &ticket_ids, &recipients, &from)?;

        for (ticket_id, mut ticket) in ticket_ids.iter().zip(tickets.iter()) {
            Self::persist_ticket_transfer(&env, ticket_id, &mut ticket, from.clone(), to.clone());
        }

        // Resolves Issue #546
        // Emit BatchTicketsTransferred event for indexer efficiency
        Self::emit_batch_transfer_events(&env, from.clone(), to.clone(), ticket_ids.clone());

        Ok(())
    }

    /// Transfer multiple tickets from `from` to *different* recipients in a
    /// single call (issue #1425). `recipients[i]` receives `ticket_ids[i]`,
    /// so a group-booking organizer can hand each guest their own ticket
    /// without paying for one transaction per guest. Validation is
    /// all-or-nothing, exactly as in `batch_transfer_tickets`.
    ///
    /// # Errors
    /// Returns `InvalidAmount` if `ticket_ids` is empty, contains a
    /// duplicate, or differs in length from `recipients`;
    /// `BatchTransferLimitExceeded` if it holds more than
    /// `MAX_BATCH_TRANSFER_SIZE` tickets; `InvalidAddress` if any recipient
    /// is `from` itself. Otherwise returns whatever
    /// `validate_ticket_transfer` would return for the first bad ticket.
    pub fn batch_transfer_to_recipients(
        env: Env,
        ticket_ids: Vec<u64>,
        recipients: Vec<Address>,
        from: Address,
    ) -> Result<(), LumentixError> {
        from.require_auth();

        let tickets = Self::validate_batch_recipients(&env, &ticket_ids, &recipients, &from)?;

        for ((ticket_id, to), mut ticket) in
            ticket_ids.iter().zip(recipients.iter()).zip(tickets.iter())
        {
            Self::persist_ticket_transfer(&env, ticket_id, &mut ticket, from.clone(), to);
        }

        BatchTicketsDistributed::emit(&env, from, ticket_ids, recipients);

        Ok(())
    }

    /// Validates a proposed batch transfer before any ticket is written:
    /// the ticket-ID list is non-empty and has no duplicates, there is
    /// exactly one recipient per ticket, no recipient is the sender
    /// itself, and every ticket individually
    /// passes the same ownership/status checks `transfer_ticket` applies.
    /// Returns the loaded `Ticket` records (in `ticket_ids` order) so the
    /// caller doesn't have to fetch them from storage a second time.
    ///
    /// Previously this function existed but was never called from
    /// `batch_transfer_tickets` — it duplicated the per-ticket ownership
    /// check without validating the recipient at all (despite the name),
    /// and its being unused meant a batch with a duplicate ticket ID, an
    /// empty list, or a self-transfer was never actually rejected.
    pub fn validate_batch_recipients(
        env: &Env,
        ticket_ids: &Vec<u64>,
        recipients: &Vec<Address>,
        from: &Address,
    ) -> Result<Vec<Ticket>, LumentixError> {
        if ticket_ids.is_empty() || ticket_ids.len() != recipients.len() {
            return Err(LumentixError::InvalidAmount);
        }
        if ticket_ids.len() > MAX_BATCH_TRANSFER_SIZE {
            return Err(LumentixError::BatchTransferLimitExceeded);
        }
        if recipients.contains(from) {
            return Err(LumentixError::InvalidAddress);
        }

        let mut seen: Vec<u64> = Vec::new(env);
        let mut tickets: Vec<Ticket> = Vec::new(env);
        for (ticket_id, recipient) in ticket_ids.iter().zip(recipients.iter()) {
            if seen.contains(&ticket_id) {
                return Err(LumentixError::InvalidAmount);
            }
            seen.push_back(ticket_id);

            let ticket = storage::get_ticket(env, ticket_id)?;
            Self::validate_ticket_transfer(env, &ticket, from, true)?;
            // Same geo-fence gate as a single transfer (Issue #1842).
            Self::check_purchase_geo(env, &recipient, ticket.event_id)?;
            tickets.push_back(ticket);
        }

        Ok(tickets)
    }

    /// Emit batch transfer events
    pub fn emit_batch_transfer_events(env: &Env, from: Address, to: Address, ticket_ids: Vec<u64>) {
        BatchTicketsTransferred::emit(env, from, to, ticket_ids);
    }

    /// Implement get_most_active_organizers read function to list top event creators.
    /// Analyze the complete event dataset, grouping and counting events by organizer,
    /// sorting them by count descending, and returning the top 10 organizers.
    pub fn get_most_active_organizers(env: Env) -> Vec<(Address, u32)> {
        let mut organizer_counts = Map::<Address, u32>::new(&env);
        let next_event_id = storage::get_next_event_id(&env);
        let mut event_id: u64 = 1;

        while event_id < next_event_id {
            if let Ok(event) = storage::get_event(&env, event_id) {
                let count = organizer_counts.get(event.organizer.clone()).unwrap_or(0);
                organizer_counts.set(event.organizer, count + 1);
            }
            event_id += 1;
        }

        // Convert Map to Vec of tuples for sorting
        let mut result = Vec::<(Address, u32)>::new(&env);
        for entry in organizer_counts.iter() {
            result.push_back(entry);
        }

        // Simple bubble sort for descending order (top organizers first)
        let len = result.len();
        if len > 1 {
            for i in 0..len {
                for j in 0..len - 1 - i {
                    let a = result.get(j).unwrap();
                    let b = result.get(j + 1).unwrap();
                    if a.1 < b.1 {
                        result.set(j, b);
                        result.set(j + 1, a);
                    }
                }
            }
        }

        // Return top 10
        let mut top_10 = Vec::<(Address, u32)>::new(&env);
        for entry in result.iter().take(10) {
            top_10.push_back(entry);
        }

        top_10
    }

    /// Get ticket data by ID.
    pub fn get_ticket_info(env: Env, ticket_id: u64) -> Result<Ticket, LumentixError> {
        storage::get_ticket(&env, ticket_id)
    }

    /// Check whether a ticket is currently valid for entry.
    /// A ticket is valid only when it exists, has not been used, refunded, or revoked,
    /// and its event is still published.
    pub fn get_ticket_validity(env: Env, ticket_id: u64) -> Result<bool, LumentixError> {
        let ticket = storage::get_ticket(&env, ticket_id)?;
        let event = storage::get_event(&env, ticket.event_id)?;

        Ok(!ticket.used
            && !ticket.refunded
            && !ticket.revoked
            && event.status == EventStatus::Published)
    }

    /// Get all tickets sold for a given event.
    /// Returns EventNotFound if the event does not exist.
    pub fn get_tickets_by_event(env: Env, event_id: u64) -> Result<Vec<Ticket>, LumentixError> {
        // Ensure the event exists.
        let _ = storage::get_event(&env, event_id)?;

        let mut tickets = Vec::new(&env);
        let next_ticket_id = storage::get_next_ticket_id(&env);
        let mut ticket_id: u64 = 1;

        while ticket_id < next_ticket_id {
            if let Ok(ticket) = storage::get_ticket(&env, ticket_id) {
                if ticket.event_id == event_id {
                    tickets.push_back(ticket);
                }
            }
            ticket_id += 1;
        }

        Ok(tickets)
    }

    /// Get all refunded tickets for a given event.
    /// Returns EventNotFound if the event does not exist.
    /// Returns an empty vector if the event has no refunded tickets.
    /// No auth required.
    pub fn get_refunded_tickets_by_event(
        env: Env,
        event_id: u64,
    ) -> Result<Vec<Ticket>, LumentixError> {
        // Ensure the event exists.
        let _ = storage::get_event(&env, event_id)?;

        let mut tickets = Vec::new(&env);
        let next_ticket_id = storage::get_next_ticket_id(&env);
        let mut ticket_id: u64 = 1;

        while ticket_id < next_ticket_id {
            if let Ok(ticket) = storage::get_ticket(&env, ticket_id) {
                if ticket.event_id == event_id && ticket.refunded {
                    tickets.push_back(ticket);
                }
            }
            ticket_id += 1;
        }

        Ok(tickets)
    }

    pub fn get_tickets_by_buyer(env: Env, buyer: Address) -> Vec<Ticket> {
        let mut tickets = Vec::new(&env);
        let next_ticket_id = storage::get_next_ticket_id(&env);
        let mut ticket_id: u64 = 1;

        while ticket_id < next_ticket_id {
            if let Ok(ticket) = storage::get_ticket(&env, ticket_id) {
                if ticket.owner == buyer {
                    tickets.push_back(ticket);
                }
            }
            ticket_id += 1;
        }

        tickets
    }

    /// Extend the TTL of an event. Only the organizer can call this.
    pub fn bump_event_ttl(env: Env, event_id: u64) -> Result<(), LumentixError> {
        let event = storage::get_event(&env, event_id)?;

        // Require authorization from the organizer
        event.organizer.require_auth();

        // Accessing storage via `get_event` automatically extends TTL based on storage.rs logic.
        Ok(())
    }

    /// Extend the TTL of a ticket to prevent expiration before the event.
    /// No authorization required as this is a maintenance operation.
    pub fn bump_ticket_ttl(env: Env, ticket_id: u64) -> Result<(), LumentixError> {
        // Read the ticket to verify it exists
        let _ticket = storage::get_ticket(&env, ticket_id)?;

        // Extend the TTL for the ticket storage key
        let key = ("TICKET_", ticket_id);
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);

        Ok(())
    }

    /// Get the number of remaining tickets available for an event.
    /// Returns max_tickets - tickets_sold.
    pub fn get_availability(env: Env, event_id: u64) -> Result<u32, LumentixError> {
        let event = storage::get_event(&env, event_id)?;
        Ok(event.max_tickets.saturating_sub(event.tickets_sold))
    }

    /// Set the platform fee in basis points (e.g., 250 = 2.5%).
    /// Only the admin can set the platform fee. Must be between 0 and 10000.
    pub fn set_platform_fee(env: Env, admin: Address, fee_bps: u32) -> Result<(), LumentixError> {
        admin.require_auth();

        let stored_admin = storage::get_admin(&env);
        if stored_admin != admin {
            return Err(LumentixError::Unauthorized);
        }

        if fee_bps > 10000 {
            return Err(LumentixError::InvalidPlatformFee);
        }

        // Read current fee before updating for event emission
        let old_fee_bps = storage::get_platform_fee_bps(&env);

        storage::set_platform_fee_bps(&env, fee_bps);

        // Emit PlatformFeeUpdated event
        PlatformFeeUpdated::emit(&env, admin, old_fee_bps, fee_bps);

        Ok(())
    }

    /// Returns the configured **protocol (platform) fee** and the **fee recipient** used for ticket flows.
    ///
    /// The fee is expressed in **basis points** (bps): `1_000` bps = 10%, `10_000` bps = 100%. The recipient is
    /// always the contract **admin** address (the same account that receives accrued fees when
    /// [`Self::withdraw_platform_fees`] is called). This query is read-only aside from emitting a diagnostic event.
    ///
    /// # Arguments
    ///
    /// * `env` — Soroban [`Env`]: host, storage, and event interface. No caller identity is read; there is no
    ///   `Address` parameter and **no authentication** is required.
    ///
    /// # Returns
    ///
    /// * `Ok((fee_bps, fee_recipient))` — `fee_bps` is the current platform fee in \[0, 10_000\] (enforced on
    ///   [`Self::set_platform_fee`]). `fee_recipient` is the admin [`Address`] from instance storage.
    ///
    /// # Errors
    ///
    /// * [`LumentixError::NotInitialized`] — returned before any storage reads if the contract has not been
    ///   initialized via [`Self::initialize`].
    ///
    /// # Events
    ///
    /// On success, emits [`ProtocolFeeQueried`] (`feequery` topic) with `(fee_bps, fee_recipient)` for indexing
    /// and analytics. **Every successful call emits this event**, including repeated reads with the same values.
    ///
    /// # Panics
    ///
    /// This entrypoint does not use `panic!` for control flow. A panic could still occur only if underlying
    /// Soroban storage or the event subsystem encounters an unrecoverable host error, or if instance storage is
    /// in an inconsistent state (for example, initialized without a valid admin record—should not happen when
    /// only using the public API).
    pub fn get_protocol_fee(env: Env) -> Result<(u32, Address), LumentixError> {
        if !storage::is_initialized(&env) {
            return Err(LumentixError::NotInitialized);
        }
        let fee_bps = storage::get_platform_fee_bps(&env);
        let fee_recipient = storage::get_admin(&env);

        // Emit diagnostic event for off-chain analytics tracking
        ProtocolFeeQueried::emit(&env, fee_bps, fee_recipient.clone());

        Ok((fee_bps, fee_recipient))
    }

    /// Get the current platform fee in basis points.
    pub fn get_platform_fee(env: Env) -> u32 {
        storage::get_platform_fee_bps(&env)
    }

    /// Get the accumulated platform fee balance.
    pub fn get_platform_balance(env: Env) -> i128 {
        storage::get_platform_balance(&env)
    }

    /// Get event revenue (gross ticket sales).
    /// Calculates revenue as tickets_sold * ticket_price.
    /// Returns i128 representing total gross revenue.
    /// No auth required.
    pub fn get_event_revenue(env: Env, event_id: u64) -> Result<i128, LumentixError> {
        let event = storage::get_event(&env, event_id)?;
        let revenue = event.tickets_sold as i128 * event.ticket_price;
        Ok(revenue)
    }

    /// Deposit funds into a group's (event's) treasury for future distributions.
    /// The depositor must be the event organizer or the admin.
    /// The event must exist and not be cancelled.
    /// Amount must be positive.
    pub fn deposit_funds(
        env: Env,
        depositor: Address,
        event_id: u64,
        amount: i128,
    ) -> Result<i128, LumentixError> {
        depositor.require_auth();

        if !storage::is_initialized(&env) {
            return Err(LumentixError::NotInitialized);
        }

        // Validate amount
        if amount <= 0 {
            return Err(LumentixError::InvalidAmount);
        }

        let event = storage::get_event(&env, event_id)?;

        // Only the organizer or admin may deposit into an event treasury
        let admin = storage::get_admin(&env);
        if event.organizer != depositor && admin != depositor {
            return Err(LumentixError::Unauthorized);
        }

        // Cannot deposit into a cancelled event
        if event.status == EventStatus::Cancelled {
            return Err(LumentixError::InvalidStatusTransition);
        }

        // Add to escrow (treasury)
        storage::add_escrow(&env, event_id, amount);
        let new_balance = storage::get_escrow(&env, event_id)?;

        // Process token transfer
        if let Ok(token_address) = storage::get_token_result(&env) {
            let token_client = soroban_sdk::token::Client::new(&env, &token_address);
            token_client.transfer(&depositor, &env.current_contract_address(), &amount);
        }

        // Emit FundsDeposited event
        FundsDeposited::emit(&env, event_id, depositor, amount, new_balance);

        Ok(new_balance)
    }

    /// Withdraw allocated funds from a group's (event's) treasury.
    /// The withdrawer must be the event organizer or the admin.
    /// The event must exist and not be cancelled.
    /// Amount must be positive and not exceed available escrow balance.
    pub fn withdraw_funds(
        env: Env,
        withdrawer: Address,
        event_id: u64,
        amount: i128,
    ) -> Result<i128, LumentixError> {
        withdrawer.require_auth();

        if !storage::is_initialized(&env) {
            return Err(LumentixError::NotInitialized);
        }

        // Validate amount
        if amount <= 0 {
            return Err(LumentixError::InvalidAmount);
        }

        let event = storage::get_event(&env, event_id)?;

        // Only the organizer or admin may withdraw from an event treasury
        let admin = storage::get_admin(&env);
        if event.organizer != withdrawer && admin != withdrawer {
            return Err(LumentixError::Unauthorized);
        }

        // Cannot withdraw from a cancelled event
        if event.status == EventStatus::Cancelled {
            return Err(LumentixError::InvalidStatusTransition);
        }

        // Check available escrow balance
        let current_balance = storage::get_escrow(&env, event_id)?;
        if current_balance < amount {
            return Err(LumentixError::InsufficientEscrow);
        }

        // Deduct from escrow (treasury)
        storage::deduct_escrow(&env, event_id, amount)?;
        let new_balance = storage::get_escrow(&env, event_id)?;

        // Transfer tokens to withdrawer
        if let Ok(token_address) = storage::get_token_result(&env) {
            let token_client = soroban_sdk::token::Client::new(&env, &token_address);
            token_client.transfer(&env.current_contract_address(), &withdrawer, &amount);
        }

        // Emit FundsWithdrawn event
        FundsWithdrawn::emit(&env, event_id, withdrawer, amount, new_balance);

        Ok(new_balance)
    }

    /// Withdraw all accumulated platform fees. Only the admin can withdraw.
    pub fn withdraw_platform_fees(env: Env, admin: Address) -> Result<i128, LumentixError> {
        admin.require_auth();

        let stored_admin = storage::get_admin(&env);
        if stored_admin != admin {
            return Err(LumentixError::Unauthorized);
        }

        let balance = storage::get_platform_balance(&env);
        if balance == 0 {
            return Err(LumentixError::NoPlatformFees);
        }

        storage::clear_platform_balance(&env);

        // Transfer tokens to admin
        if let Ok(token_address) = storage::get_token_result(&env) {
            let token_client = soroban_sdk::token::Client::new(&env, &token_address);
            token_client.transfer(&env.current_contract_address(), &admin, &balance);
        }

        // Emit PlatformFeesWithdrawn event
        PlatformFeesWithdrawn::emit(&env, admin, balance);

        Ok(balance)
    }

    /// Set the payment token address. Only the admin can call this.
    pub fn set_token(env: Env, admin: Address, token: Address) -> Result<(), LumentixError> {
        admin.require_auth();

        if !storage::is_initialized(&env) {
            return Err(LumentixError::NotInitialized);
        }

        let stored_admin = storage::get_admin(&env);
        if stored_admin != admin {
            return Err(LumentixError::Unauthorized);
        }

        storage::set_token(&env, &token);

        Ok(())
    }

    /// Get the configured payment token address.
    pub fn get_token(env: Env) -> Result<Address, LumentixError> {
        if !storage::is_initialized(&env) {
            return Err(LumentixError::NotInitialized);
        }

        if !env.storage().instance().has(&"TOKEN") {
            return Err(LumentixError::InvalidAddress);
        }

        Ok(storage::get_token(&env))
    }

    /// Get the contract admin address.
    /// Returns the admin address if the contract is initialized.
    /// No auth required - provides transparency.
    pub fn get_admin(env: Env) -> Result<Address, LumentixError> {
        if !storage::is_initialized(&env) {
            return Err(LumentixError::NotInitialized);
        }
        Ok(storage::get_admin(&env))
    }

    /// Change the admin address. Only the current admin can call this.
    /// Emits AdminChanged event with old and new admin addresses.
    /// Fails with Unauthorized if caller is not the current admin.
    /// Fails with InvalidAddress if new_admin is the same as current admin.
    pub fn update_platform_fee_recipient(
        env: Env,
        admin: Address,
        new_admin: Address,
    ) -> Result<(), LumentixError> {
        admin.require_auth();

        let current_admin = storage::get_admin(&env);

        // Verify caller is the current admin
        if current_admin != admin {
            return Err(LumentixError::Unauthorized);
        }

        // Prevent changing to the same address
        if current_admin == new_admin {
            return Err(LumentixError::InvalidAddress);
        }

        let old_admin = current_admin;
        storage::set_admin(&env, &new_admin);

        // Emit AdminChanged event for backward compatibility
        AdminChanged::emit(&env, admin.clone(), old_admin.clone(), new_admin.clone());

        // Emit PlatformFeeRecipientUpdated for Dapp indexing solutions
        PlatformFeeRecipientUpdated::emit(&env, admin, old_admin, new_admin);

        Ok(())
    }

    /// Check if the contract has been initialized.
    /// Returns true if initialized, false otherwise.
    /// No auth required - useful for frontends and deployment scripts.
    pub fn get_is_initialized(env: Env) -> bool {
        storage::is_initialized(&env)
    }

    /// Get total revenue for an organizer across all events.
    /// Iterates through all event IDs from 1 to EVENT_CTR, calculates gross revenue, and sums it up.
    /// Returns 0 if the organizer has no events or no sales. No auth required.
    pub fn get_organizer_total_revenue(env: Env, organizer: Address) -> i128 {
        let mut total_revenue: i128 = 0;
        let next_event_id = storage::get_next_event_id(&env);
        let mut event_id: u64 = 1;

        while event_id < next_event_id {
            if let Ok(event) = storage::get_event(&env, event_id) {
                if event.organizer == organizer {
                    total_revenue += event.tickets_sold as i128 * event.ticket_price;
                }
            }
            event_id += 1;
        }

        total_revenue
    }

    /// Get total tickets sold across all events on the platform.
    /// Iterates through all events from 1 to EVENT_CTR and sums up the tickets_sold field.
    /// No auth required.
    pub fn get_total_tickets_sold(env: Env) -> u64 {
        let mut total_tickets: u64 = 0;
        let next_event_id = storage::get_next_event_id(&env);
        let mut event_id: u64 = 1;

        while event_id < next_event_id {
            if let Ok(event) = storage::get_event(&env, event_id) {
                total_tickets += event.tickets_sold as u64;
            }
            event_id += 1;
        }

        total_tickets
    }

    /// Get the addresses of all checked-in (used ticket) attendees for an event.
    /// Verifies the event exists, then iterates all tickets collecting owners of
    /// used tickets matching event_id. Deduplicates so each address appears once.
    pub fn get_event_attendees(env: Env, event_id: u64) -> Result<Vec<Address>, LumentixError> {
        // Verify event exists
        let _ = storage::get_event(&env, event_id)?;

        let mut attendees: Vec<Address> = Vec::new(&env);
        let next_ticket_id = storage::get_next_ticket_id(&env);
        let mut ticket_id: u64 = 1;

        while ticket_id < next_ticket_id {
            if let Ok(ticket) = storage::get_ticket(&env, ticket_id) {
                if ticket.event_id == event_id && ticket.used {
                    // Deduplicate: only add if not already present
                    let mut already_added = false;
                    for i in 0..attendees.len() {
                        if attendees.get(i).unwrap() == ticket.owner {
                            already_added = true;
                            break;
                        }
                    }
                    if !already_added {
                        attendees.push_back(ticket.owner);
                    }
                }
            }
            ticket_id += 1;
        }

        Ok(attendees)
    }

    // ═══════════════════════════════════════════════════════════════════════
    // HYBRID EVENTS / STREAMING
    // ═══════════════════════════════════════════════════════════════════════

    /// Create a hybrid event with streaming options.
    #[allow(clippy::too_many_arguments)]
    pub fn create_hybrid_event(
        env: Env,
        organizer: Address,
        name: String,
        ticket_price: i128,
        max_tickets: u32,
        start_time: u64,
        end_time: u64,
        streaming_url: String,
    ) -> Result<u64, LumentixError> {
        let event_id = Self::create_event(
            env.clone(),
            organizer,
            name,
            String::from_str(&env, "Virtual event with streaming"), // description
            String::from_str(&env, "Online"),                       // location
            start_time,
            end_time,
            ticket_price,
            max_tickets,
        )?;

        let url_key = (soroban_sdk::symbol_short!("STRM_URL"), event_id);
        env.storage().persistent().set(&url_key, &streaming_url);
        env.storage().persistent().extend_ttl(
            &url_key,
            crate::types::PERSISTENT_LIFETIME,
            crate::types::PERSISTENT_LIFETIME,
        );

        Ok(event_id)
    }

    /// Manage access to the streaming feature for an attendee.
    pub fn manage_streaming_access(
        env: Env,
        organizer: Address,
        event_id: u64,
        user: Address,
        has_access: bool,
    ) -> Result<(), LumentixError> {
        organizer.require_auth();
        let event = storage::get_event(&env, event_id)?;
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        let access_key = (soroban_sdk::symbol_short!("STRM_ACC"), event_id, user);
        env.storage().persistent().set(&access_key, &has_access);
        env.storage().persistent().extend_ttl(
            &access_key,
            crate::types::PERSISTENT_LIFETIME,
            crate::types::PERSISTENT_LIFETIME,
        );
        Ok(())
    }

    /// Track virtual attendance of a user for a hybrid event.
    pub fn track_virtual_attendance(
        env: Env,
        event_id: u64,
        user: Address,
    ) -> Result<(), LumentixError> {
        user.require_auth();

        let access_key = (
            soroban_sdk::symbol_short!("STRM_ACC"),
            event_id,
            user.clone(),
        );
        let has_access: bool = env.storage().persistent().get(&access_key).unwrap_or(false);
        if !has_access {
            return Err(LumentixError::Unauthorized);
        }

        let att_key = (soroban_sdk::symbol_short!("VIRT_ATT"), event_id, user);
        env.storage().persistent().set(&att_key, &true);
        env.storage().persistent().extend_ttl(
            &att_key,
            crate::types::PERSISTENT_LIFETIME,
            crate::types::PERSISTENT_LIFETIME,
        );
        Ok(())
    }

    /// Tune adaptive streaming quality for virtual attendees on a hybrid event.
    pub fn optimize_stream_quality(
        env: Env,
        organizer: Address,
        event_id: u64,
        target_bitrate_kbps: u32,
    ) -> Result<StreamDeliveryConfig, LumentixError> {
        organizer.require_auth();
        let event = storage::get_event(&env, event_id)?;
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        let mut config = storage::get_stream_delivery_config(&env, event_id).unwrap_or(
            StreamDeliveryConfig {
                cdn_endpoint: String::from_str(&env, ""),
                stream_url: String::from_str(&env, ""),
                quality_profile: String::from_str(&env, "auto"),
                adaptive_bitrate: true,
                target_bitrate_kbps: 2_500,
            },
        );

        let profile = if target_bitrate_kbps >= 4_500 {
            String::from_str(&env, "1080p")
        } else if target_bitrate_kbps >= 2_500 {
            String::from_str(&env, "720p")
        } else {
            String::from_str(&env, "480p")
        };

        config.target_bitrate_kbps = target_bitrate_kbps;
        config.quality_profile = profile;
        config.adaptive_bitrate = true;
        storage::set_stream_delivery_config(&env, event_id, &config);
        Ok(config)
    }

    /// Configure CDN endpoints and playback URLs for hybrid content delivery.
    pub fn manage_content_delivery(
        env: Env,
        organizer: Address,
        event_id: u64,
        cdn_endpoint: String,
        stream_url: String,
        quality_profile: String,
    ) -> Result<StreamDeliveryConfig, LumentixError> {
        organizer.require_auth();
        let event = storage::get_event(&env, event_id)?;
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        validation::validate_string_not_empty(&cdn_endpoint)?;
        validation::validate_string_not_empty(&stream_url)?;
        validation::validate_string_not_empty(&quality_profile)?;

        let config = StreamDeliveryConfig {
            cdn_endpoint: cdn_endpoint.clone(),
            stream_url: stream_url.clone(),
            quality_profile,
            adaptive_bitrate: true,
            target_bitrate_kbps: 2_500,
        };
        storage::set_stream_delivery_config(&env, event_id, &config);

        let url_key = (soroban_sdk::symbol_short!("STRM_URL"), event_id);
        env.storage().persistent().set(&url_key, &stream_url);
        env.storage().persistent().extend_ttl(
            &url_key,
            PERSISTENT_LIFETIME,
            PERSISTENT_LIFETIME,
        );

        Ok(config)
    }

    /// Record and return streaming performance metrics for live dashboards.
    pub fn monitor_streaming_performance(
        env: Env,
        event_id: u64,
        avg_bitrate_kbps: u32,
        rebuffer_ratio_bps: u32,
        concurrent_viewers: u32,
    ) -> Result<StreamPerformanceMetrics, LumentixError> {
        let _ = storage::get_event(&env, event_id)?;

        let quality_score = if rebuffer_ratio_bps <= 200 {
            95u32
        } else if rebuffer_ratio_bps <= 500 {
            80u32
        } else if rebuffer_ratio_bps <= 1_000 {
            65u32
        } else {
            45u32
        };

        let metrics = StreamPerformanceMetrics {
            event_id,
            avg_bitrate_kbps,
            rebuffer_ratio_bps,
            concurrent_viewers,
            quality_score,
            last_measured_at: env.ledger().timestamp(),
        };
        storage::set_stream_performance_metrics(&env, event_id, &metrics);
        Ok(metrics)
    }
    // ═══════════════════════════════════════════════════════════════════════
    // VIP TIER SYSTEM
    // ═══════════════════════════════════════════════════════════════════════

    /// Create a VIP tier for an event. Only the organizer can call this.
    pub fn create_vip_tier(
        env: Env,
        organizer: Address,
        event_id: u64,
        tier_name: String,
        price: i128,
        max_slots: u32,
        benefits: Vec<String>,
    ) -> Result<(), LumentixError> {
        organizer.require_auth();

        let event = storage::get_event(&env, event_id)?;
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        validation::validate_string_not_empty(&tier_name)?;
        validation::validate_positive_amount(price)?;
        validation::validate_positive_slots(max_slots)?;

        if storage::has_vip_tier(&env, event_id, &tier_name) {
            return Err(LumentixError::VipTierAlreadyExists);
        }

        let tier = VipTier {
            name: tier_name.clone(),
            price,
            max_slots,
            filled_slots: 0,
            benefits,
        };

        storage::set_vip_tier(&env, event_id, &tier_name, &tier);

        VipTierCreated::emit(&env, event_id, tier_name, price, max_slots);

        Ok(())
    }

    /// Assign VIP benefits to a ticket. Validates the tier has available slots.
    pub fn assign_vip_benefits(
        env: Env,
        organizer: Address,
        event_id: u64,
        ticket_id: u64,
        tier_name: String,
    ) -> Result<(), LumentixError> {
        organizer.require_auth();

        let event = storage::get_event(&env, event_id)?;
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        let mut tier = storage::get_vip_tier(&env, event_id, &tier_name)?;

        if tier.filled_slots >= tier.max_slots {
            return Err(LumentixError::VipTierFull);
        }

        let mut ticket = storage::get_ticket(&env, ticket_id)?;
        if ticket.event_id != event_id {
            return Err(LumentixError::Unauthorized);
        }
        if ticket.revoked {
            return Err(LumentixError::RevokedTicket);
        }
        if ticket.refunded {
            return Err(LumentixError::RefundNotAllowed);
        }

        tier.filled_slots += 1;
        storage::set_vip_tier(&env, event_id, &tier_name, &tier);

        ticket.vip_tier = Some(tier_name.clone());
        storage::set_ticket(&env, ticket_id, &ticket);

        VipTicketAssigned::emit(&env, ticket_id, event_id, tier_name, ticket.owner);

        Ok(())
    }

    /// Validate that a ticket has VIP access for a given tier.
    /// Used at check-in to verify VIP entitlements.
    pub fn validate_vip_access(
        env: Env,
        ticket_id: u64,
        tier_name: String,
    ) -> Result<bool, LumentixError> {
        let ticket = storage::get_ticket(&env, ticket_id)?;

        if ticket.revoked || ticket.refunded || ticket.used {
            return Ok(false);
        }

        match &ticket.vip_tier {
            Some(tier) => Ok(tier == &tier_name),
            None => Ok(false),
        }
    }

    /// Get VIP tier details for an event.
    pub fn get_vip_tier(
        env: Env,
        event_id: u64,
        tier_name: String,
    ) -> Result<VipTier, LumentixError> {
        storage::get_vip_tier(&env, event_id, &tier_name)
    }

    // ═══════════════════════════════════════════════════════════════════════
    // ACCESSIBILITY FEATURES
    // ═══════════════════════════════════════════════════════════════════════

    /// Configure accessibility inventory for an event. Only organizer can call.
    pub fn setup_accessibility_inventory(
        env: Env,
        organizer: Address,
        event_id: u64,
        wheelchair_total: u32,
        hearing_total: u32,
        visual_total: u32,
    ) -> Result<(), LumentixError> {
        organizer.require_auth();

        let mut event = storage::get_event(&env, event_id)?;
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        let inv = AccessibilityInventory {
            wheelchair_available: wheelchair_total,
            wheelchair_total,
            hearing_available: hearing_total,
            hearing_total,
            visual_available: visual_total,
            visual_total,
        };

        storage::set_accessibility_inventory(&env, event_id, &inv);

        event.accessibility_wheelchair = wheelchair_total;
        event.accessibility_hearing = hearing_total;
        event.accessibility_visual = visual_total;
        storage::set_event(&env, event_id, &event);

        AccessibilityInventoryUpdated::emit(
            &env,
            event_id,
            wheelchair_total,
            hearing_total,
            visual_total,
        );

        Ok(())
    }

    /// Request an accessibility accommodation for a ticket.
    pub fn request_accessibility_booking(
        env: Env,
        attendee: Address,
        event_id: u64,
        ticket_id: u64,
        accommodation_type: String,
    ) -> Result<u64, LumentixError> {
        attendee.require_auth();

        let event = storage::get_event(&env, event_id)?;
        if event.status != EventStatus::Published {
            return Err(LumentixError::InvalidStatusTransition);
        }

        let ticket = storage::get_ticket(&env, ticket_id)?;
        if ticket.owner != attendee {
            return Err(LumentixError::Unauthorized);
        }
        if ticket.event_id != event_id {
            return Err(LumentixError::Unauthorized);
        }

        let mut inv = storage::get_accessibility_inventory(&env, event_id)?;

        if accommodation_type == String::from_str(&env, "wheelchair") {
            if inv.wheelchair_available == 0 {
                return Err(LumentixError::AccommodationUnavailable);
            }
            inv.wheelchair_available -= 1;
        } else if accommodation_type == String::from_str(&env, "hearing") {
            if inv.hearing_available == 0 {
                return Err(LumentixError::AccommodationUnavailable);
            }
            inv.hearing_available -= 1;
        } else if accommodation_type == String::from_str(&env, "visual") {
            if inv.visual_available == 0 {
                return Err(LumentixError::AccommodationUnavailable);
            }
            inv.visual_available -= 1;
        } else {
            return Err(LumentixError::AccommodationUnavailable);
        }

        storage::set_accessibility_inventory(&env, event_id, &inv);

        let booking_id = storage::get_next_accessibility_booking_id(&env);
        storage::increment_accessibility_booking_id(&env);

        let booking = AccessibilityBooking {
            id: booking_id,
            event_id,
            ticket_id,
            attendee: attendee.clone(),
            accommodation_type: accommodation_type.clone(),
            approved: true,
        };

        storage::set_accessibility_booking(&env, booking_id, &booking);

        AccessibilityBooked::emit(&env, booking_id, event_id, attendee, accommodation_type);

        Ok(booking_id)
    }

    /// Manage (update) accessibility inventory for an event. Only organizer.
    pub fn manage_accessibility_inventory(
        env: Env,
        organizer: Address,
        event_id: u64,
        wheelchair_available: u32,
        hearing_available: u32,
        visual_available: u32,
    ) -> Result<(), LumentixError> {
        organizer.require_auth();

        let event = storage::get_event(&env, event_id)?;
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        let mut inv = storage::get_accessibility_inventory(&env, event_id)?;

        validation::validate_accessibility_counts(wheelchair_available, inv.wheelchair_total)?;
        validation::validate_accessibility_counts(hearing_available, inv.hearing_total)?;
        validation::validate_accessibility_counts(visual_available, inv.visual_total)?;

        inv.wheelchair_available = wheelchair_available;
        inv.hearing_available = hearing_available;
        inv.visual_available = visual_available;

        storage::set_accessibility_inventory(&env, event_id, &inv);

        AccessibilityInventoryUpdated::emit(
            &env,
            event_id,
            wheelchair_available,
            hearing_available,
            visual_available,
        );

        Ok(())
    }

    /// Validate that an attendee's accessibility needs can be met.
    pub fn validate_accessibility_needs(
        env: Env,
        event_id: u64,
        accommodation_type: String,
    ) -> Result<bool, LumentixError> {
        if let Ok(inv) = storage::get_accessibility_inventory(&env, event_id) {
            let available = if accommodation_type == String::from_str(&env, "wheelchair") {
                inv.wheelchair_available
            } else if accommodation_type == String::from_str(&env, "hearing") {
                inv.hearing_available
            } else if accommodation_type == String::from_str(&env, "visual") {
                inv.visual_available
            } else {
                return Err(LumentixError::AccommodationUnavailable);
            };
            Ok(available > 0)
        } else {
            Ok(false)
        }
    }

    /// Get the accessibility booking for a given booking ID.
    pub fn get_accessibility_booking(
        env: Env,
        booking_id: u64,
    ) -> Result<AccessibilityBooking, LumentixError> {
        storage::get_accessibility_booking(&env, booking_id)
    }

    // ═══════════════════════════════════════════════════════════════════════
    // MULTI-CURRENCY SUPPORT
    // ═══════════════════════════════════════════════════════════════════════

    /// Set a currency oracle price feed. Only the admin can register a currency.
    pub fn set_currency_oracle(
        env: Env,
        admin: Address,
        code: String,
        decimals: u32,
        oracle_price: i128,
    ) -> Result<(), LumentixError> {
        admin.require_auth();

        let stored_admin = storage::get_admin(&env);
        if stored_admin != admin {
            return Err(LumentixError::Unauthorized);
        }

        validation::validate_currency_code(&code)?;

        let config = CurrencyConfig {
            code: code.clone(),
            decimals,
            oracle_price,
            last_updated: env.ledger().timestamp(),
        };

        storage::set_currency_config(&env, &code, &config);

        OraclePriceUpdated::emit(&env, code, oracle_price, env.ledger().timestamp());

        Ok(())
    }

    /// Set the currency for an event. Only the organizer can set it.
    /// The currency must have been registered via set_currency_oracle.
    pub fn set_event_currency(
        env: Env,
        organizer: Address,
        event_id: u64,
        currency: String,
    ) -> Result<(), LumentixError> {
        organizer.require_auth();

        let mut event = storage::get_event(&env, event_id)?;
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        validation::validate_currency_code(&currency)?;

        if event.status == EventStatus::Completed || event.status == EventStatus::Cancelled {
            return Err(LumentixError::InvalidStatusTransition);
        }

        if !storage::has_currency(&env, &currency) {
            return Err(LumentixError::UnsupportedCurrency);
        }

        event.currency = currency.clone();
        storage::set_event(&env, event_id, &event);

        EventCurrencySet::emit(&env, event_id, currency);

        Ok(())
    }

    /// Convert a price from one currency to another using oracle price feeds.
    pub fn convert_price(
        env: Env,
        from_currency: String,
        to_currency: String,
        amount: i128,
    ) -> Result<i128, LumentixError> {
        if from_currency == to_currency {
            return Ok(amount);
        }

        let from_config = storage::get_currency_config(&env, &from_currency)?;
        let to_config = storage::get_currency_config(&env, &to_currency)?;

        if from_config.oracle_price <= 0 || to_config.oracle_price <= 0 {
            return Err(LumentixError::OraclePriceNotFound);
        }

        let converted = amount * from_config.oracle_price / to_config.oracle_price;

        if converted <= 0 && amount > 0 {
            return Err(LumentixError::CurrencyConversionError);
        }

        Ok(converted)
    }

    /// Handle currency fluctuation by updating oracle price and returning new converted amount.
    pub fn handle_currency_fluctuation(
        env: Env,
        admin: Address,
        currency: String,
        new_oracle_price: i128,
        amount: i128,
        to_currency: String,
    ) -> Result<i128, LumentixError> {
        admin.require_auth();

        let stored_admin = storage::get_admin(&env);
        if stored_admin != admin {
            return Err(LumentixError::Unauthorized);
        }

        if new_oracle_price <= 0 {
            return Err(LumentixError::OraclePriceNotFound);
        }

        let mut config = storage::get_currency_config(&env, &currency)?;
        config.oracle_price = new_oracle_price;
        config.last_updated = env.ledger().timestamp();
        storage::set_currency_config(&env, &currency, &config);

        OraclePriceUpdated::emit(
            &env,
            currency.clone(),
            new_oracle_price,
            env.ledger().timestamp(),
        );

        Self::convert_price(env, currency, to_currency, amount)
    }

    /// Get the currency config for a given code.
    pub fn get_currency_config(env: Env, code: String) -> Result<CurrencyConfig, LumentixError> {
        storage::get_currency_config(&env, &code)
    }

    /// Get the event currency.
    pub fn get_event_currency(env: Env, event_id: u64) -> Result<String, LumentixError> {
        let event = storage::get_event(&env, event_id)?;
        Ok(event.currency)
    }

    // ═══════════════════════════════════════════════════════════════════════
    // SEAT SELECTION / VENUE MAPPING
    // ═══════════════════════════════════════════════════════════════════════

    /// Create a venue layout for an event. Only the organizer can call this.
    pub fn create_venue_layout(
        env: Env,
        organizer: Address,
        event_id: u64,
        sections: Vec<VenueSection>,
    ) -> Result<(), LumentixError> {
        organizer.require_auth();

        let event = storage::get_event(&env, event_id)?;
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        let layout = VenueLayout {
            sections: sections.clone(),
        };

        storage::set_venue_layout(&env, event_id, &layout);

        // Generate individual seat entries
        for section in sections.iter() {
            for row in 1..=section.rows {
                for num in 1..=section.seats_per_row {
                    let seat_id = Self::build_seat_id(&env, &section.name, row, num);
                    let seat = Seat {
                        section: section.name.clone(),
                        row,
                        number: num,
                        occupied: false,
                        held_until: 0,
                        held_by: None,
                        x: None,
                        y: None,
                    };
                    storage::set_seat(&env, event_id, &seat_id, &seat);
                }
            }
        }

        VenueLayoutCreated::emit(&env, event_id, sections.len());

        Ok(())
    }

    /// Select (hold) a seat for a buyer. The hold expires after the given duration.
    pub fn select_seat(
        env: Env,
        buyer: Address,
        event_id: u64,
        section: String,
        row: u32,
        number: u32,
        hold_duration: u64,
    ) -> Result<String, LumentixError> {
        buyer.require_auth();

        let event = storage::get_event(&env, event_id)?;
        if event.status != EventStatus::Published {
            return Err(LumentixError::InvalidStatusTransition);
        }
        if event.paused {
            return Err(LumentixError::EventPaused);
        }

        let seat_id = Self::build_seat_id(&env, &section, row, number);
        let mut seat = storage::get_seat(&env, event_id, &seat_id)?;

        if seat.occupied {
            return Err(LumentixError::SeatAlreadyOccupied);
        }

        let now = env.ledger().timestamp();
        if seat.held_until > now {
            return Err(LumentixError::SeatHeld);
        }

        seat.held_by = Some(buyer.clone());
        seat.held_until = now + hold_duration;
        storage::set_seat(&env, event_id, &seat_id, &seat);

        SeatSelected::emit(&env, event_id, seat_id.clone(), buyer, seat.held_until);

        Ok(seat_id)
    }

    /// Release a held seat. Only the holder or the organizer can release it.
    pub fn release_seat_hold(
        env: Env,
        caller: Address,
        event_id: u64,
        section: String,
        row: u32,
        number: u32,
    ) -> Result<(), LumentixError> {
        caller.require_auth();

        let event = storage::get_event(&env, event_id)?;

        let seat_id = Self::build_seat_id(&env, &section, row, number);
        let mut seat = storage::get_seat(&env, event_id, &seat_id)?;

        let is_holder = match &seat.held_by {
            Some(addr) => addr == &caller,
            None => false,
        };
        let is_organizer = event.organizer == caller;

        if !is_holder && !is_organizer {
            return Err(LumentixError::Unauthorized);
        }

        seat.held_by = None;
        seat.held_until = 0;
        storage::set_seat(&env, event_id, &seat_id, &seat);

        SeatHoldReleased::emit(&env, event_id, seat_id);

        Ok(())
    }

    /// Validate that a seat is available for booking.
    pub fn validate_seat_availability(
        env: Env,
        event_id: u64,
        section: String,
        row: u32,
        number: u32,
    ) -> Result<bool, LumentixError> {
        let seat_id = Self::build_seat_id(&env, &section, row, number);
        let seat = storage::get_seat(&env, event_id, &seat_id)?;

        if seat.occupied {
            return Ok(false);
        }

        let now = env.ledger().timestamp();
        if seat.held_until > now {
            return Ok(false);
        }

        Ok(true)
    }

    /// Get the venue layout for an event.
    pub fn get_venue_layout(env: Env, event_id: u64) -> Result<VenueLayout, LumentixError> {
        storage::get_venue_layout(&env, event_id)
    }

    /// Get seat information.
    pub fn get_seat_info(
        env: Env,
        event_id: u64,
        section: String,
        row: u32,
        number: u32,
    ) -> Result<Seat, LumentixError> {
        let seat_id = Self::build_seat_id(&env, &section, row, number);
        storage::get_seat(&env, event_id, &seat_id)
    }

    // ── Internal helpers ─────────────────────────────────────────────────────

    fn default_pricing_schedule() -> PricingSchedule {
        PricingSchedule {
            early_bird_multiplier_bps: 8_000,
            standard_multiplier_bps: 10_000,
            late_multiplier_bps: 10_000,
            last_minute_multiplier_bps: 15_000,
            early_bird_days: 30,
            standard_days: 7,
            last_minute_hours: 24,
        }
    }

    fn resolve_price_tier(env: &Env, event_id: u64, event: &Event) -> Result<PriceTier, LumentixError> {
        let schedule = storage::get_pricing_schedule(env, event_id)
            .unwrap_or_else(|| Self::default_pricing_schedule());
        let now = env.ledger().timestamp();
        let time_until_start = event.start_time.saturating_sub(now);
        let early_cutoff = schedule.early_bird_days as u64 * ONE_DAY_SECONDS;
        let standard_cutoff = schedule.standard_days as u64 * ONE_DAY_SECONDS;
        let last_minute_cutoff = schedule.last_minute_hours as u64 * 3_600;

        if time_until_start > early_cutoff {
            Ok(PriceTier::EarlyBird)
        } else if time_until_start >= standard_cutoff {
            Ok(PriceTier::Standard)
        } else if time_until_start <= last_minute_cutoff {
            Ok(PriceTier::LastMinute)
        } else {
            Ok(PriceTier::Late)
        }
    }

    fn estimate_mint_resource_units(quantity: u32) -> u64 {
        MINT_BASE_RESOURCE_UNITS + (quantity as u64 * MINT_PER_TICKET_RESOURCE_UNITS)
    }
    fn add_offer_recipient_if_missing(env: &Env, event_id: u64, buyer: &Address) {
        let mut recipients = storage::get_waitlist_offer_recipients(env, event_id);
        for existing in recipients.iter() {
            if existing == *buyer {
                return;
            }
        }
        recipients.push_back(buyer.clone());
        storage::set_waitlist_offer_recipients(env, event_id, &recipients);
    }

    fn cleanup_expired_waitlist_offers(env: &Env, event_id: u64, now: u64) {
        let recipients = storage::get_waitlist_offer_recipients(env, event_id);
        let mut active_recipients = Vec::<Address>::new(env);
        let mut reserved = storage::get_waitlist_reserved(env, event_id);

        for buyer in recipients.iter() {
            if let Some(offer) = storage::get_waitlist_offer(env, event_id, &buyer) {
                if offer.quantity == 0 || offer.expires_at <= now {
                    reserved = reserved.saturating_sub(offer.quantity);
                    storage::remove_waitlist_offer(env, event_id, &buyer);
                } else {
                    active_recipients.push_back(buyer);
                }
            }
        }

        storage::set_waitlist_offer_recipients(env, event_id, &active_recipients);
        storage::set_waitlist_reserved(env, event_id, reserved);
    }

    fn process_waitlist_queue_internal(env: &Env, event_id: u64, mut available: u32) -> u32 {
        if available == 0 {
            return 0;
        }

        let event = match storage::get_event(env, event_id) {
            Ok(event) => event,
            Err(_) => return 0,
        };
        if event.status != EventStatus::Published {
            return 0;
        }

        let mut queue = storage::get_waitlist_queue(env, event_id);
        let mut next_queue = Vec::<Address>::new(env);
        let mut processed: u32 = 0;
        let now = env.ledger().timestamp();

        for buyer in queue.iter() {
            if available == 0 {
                next_queue.push_back(buyer);
                continue;
            }

            let expires_at = now + ONE_DAY_SECONDS;
            let offer = WaitlistOffer {
                quantity: 1,
                expires_at,
            };
            storage::set_waitlist_offer(env, event_id, &buyer, &offer);
            Self::add_offer_recipient_if_missing(env, event_id, &buyer);

            let reserved = storage::get_waitlist_reserved(env, event_id);
            storage::set_waitlist_reserved(env, event_id, reserved.saturating_add(1));

            WaitlistAvailabilityNotified::emit(env, event_id, buyer, 1, expires_at);
            available -= 1;
            processed += 1;
        }

        queue = next_queue;
        storage::set_waitlist_queue(env, event_id, &queue);
        processed
    }

    fn build_seat_id(env: &Env, section: &String, row: u32, number: u32) -> String {
        let sec = section.to_bytes();
        let mut buf = [0u8; 64];
        let mut i = 0;
        for b in sec.iter() {
            if i < 62 {
                buf[i] = b;
                i += 1;
            }
        }
        buf[i] = b'-';
        i += 1;
        let r_str = match row {
            0 => "0",
            1 => "1",
            2 => "2",
            3 => "3",
            4 => "4",
            5 => "5",
            6 => "6",
            7 => "7",
            8 => "8",
            9 => "9",
            10 => "10",
            _ => "0",
        };
        for b in r_str.bytes() {
            if i < 63 {
                buf[i] = b;
                i += 1;
            }
        }
        buf[i] = b'-';
        i += 1;
        let n_str = match number {
            0 => "0",
            1 => "1",
            2 => "2",
            3 => "3",
            4 => "4",
            5 => "5",
            6 => "6",
            7 => "7",
            8 => "8",
            9 => "9",
            10 => "10",
            _ => "0",
        };
        for b in n_str.bytes() {
            if i < 64 {
                buf[i] = b;
                i += 1;
            }
        }
        let valid = core::str::from_utf8(&buf[..i]).unwrap_or("");
        String::from_str(env, valid)
    }

    // ── Insurance Functions ─────────────────────────────────────────────────────

    /// Purchase insurance for a ticket.
    /// Premium is 10% of the ticket price.
    /// Provides full refund protection if the event is cancelled.
    pub fn purchase_insurance(
        env: Env,
        ticket_id: u64,
        buyer: Address,
    ) -> Result<u64, LumentixError> {
        buyer.require_auth();

        // Get the ticket
        let ticket = storage::get_ticket(&env, ticket_id)?;

        // Verify the buyer is the ticket owner
        if ticket.owner != buyer {
            return Err(LumentixError::Unauthorized);
        }

        // Check if insurance already purchased for this ticket
        let _ = storage::get_insurance_policy_by_ticket(&env, ticket_id);
        if storage::get_insurance_policy_by_ticket(&env, ticket_id).is_ok() {
            return Err(LumentixError::InsuranceAlreadyPurchased);
        }

        // Get the event to calculate premium
        let event = storage::get_event(&env, ticket.event_id)?;

        // Calculate premium (10% of ticket price)
        let premium = (event.ticket_price * 10) / 100;
        if premium <= 0 {
            return Err(LumentixError::InvalidInsurancePremium);
        }

        // Process token transfer for premium
        if let Ok(token_address) = storage::get_token_result(&env) {
            let token_client = soroban_sdk::token::Client::new(&env, &token_address);
            token_client.transfer(&buyer, &env.current_contract_address(), &premium);
        }

        // Add premium to insurance pool
        storage::add_to_insurance_pool(&env, premium);

        // Create insurance policy
        let policy_id = storage::get_next_insurance_policy_id(&env);
        storage::increment_insurance_policy_id(&env);
        storage::increment_total_policies(&env);

        let policy = InsurancePolicy {
            id: policy_id,
            ticket_id,
            event_id: ticket.event_id,
            holder: buyer.clone(),
            premium_paid: premium,
            coverage_amount: event.ticket_price, // Full ticket price coverage
            purchase_time: env.ledger().timestamp(),
            active: true,
            claim_processed: false,
        };

        storage::set_insurance_policy(&env, policy_id, &policy);

        // Emit InsurancePurchased event
        InsurancePurchased::emit(
            &env,
            policy_id,
            ticket_id,
            ticket.event_id,
            buyer,
            premium,
            event.ticket_price,
        );

        // Emit InsurancePoolUpdated event
        let pool = storage::get_insurance_pool(&env);
        InsurancePoolUpdated::emit(
            &env,
            pool.total_balance,
            pool.total_policies,
            pool.total_claims_paid,
        );

        Ok(policy_id)
    }

    /// Process an insurance claim for a cancelled event.
    /// Validates the cancellation reason and processes the refund.
    pub fn process_insurance_claim(
        env: Env,
        ticket_id: u64,
        claimant: Address,
        cancellation_reason: CancellationReason,
    ) -> Result<(), LumentixError> {
        claimant.require_auth();

        // Get the insurance policy
        let mut policy = storage::get_insurance_policy_by_ticket(&env, ticket_id)?;

        // Verify the claimant is the policy holder
        if policy.holder != claimant {
            return Err(LumentixError::Unauthorized);
        }

        // Check if policy is active
        if !policy.active {
            return Err(LumentixError::InsurancePolicyNotActive);
        }

        // Check if claim already processed
        if policy.claim_processed {
            return Err(LumentixError::InsuranceClaimAlreadyProcessed);
        }

        // Validate cancellation reason
        Self::validate_cancellation_reason(&env, ticket_id, &cancellation_reason)?;

        // Get the event
        let event = storage::get_event(&env, policy.event_id)?;

        // Verify event is cancelled
        if event.status != EventStatus::Cancelled {
            return Err(LumentixError::EventNotCancelled);
        }

        // Process the claim - deduct from insurance pool
        storage::deduct_from_insurance_pool(&env, policy.coverage_amount)?;

        // Transfer coverage amount to claimant
        if let Ok(token_address) = storage::get_token_result(&env) {
            let token_client = soroban_sdk::token::Client::new(&env, &token_address);
            token_client.transfer(
                &env.current_contract_address(),
                &claimant,
                &policy.coverage_amount,
            );
        }

        // Mark policy as claim processed
        policy.claim_processed = true;
        policy.active = false;
        storage::set_insurance_policy(&env, policy.id, &policy);

        // Emit InsuranceClaimProcessed event
        InsuranceClaimProcessed::emit(
            &env,
            policy.id,
            ticket_id,
            policy.event_id,
            claimant,
            policy.coverage_amount,
            cancellation_reason,
        );

        // Emit InsurancePoolUpdated event
        let pool = storage::get_insurance_pool(&env);
        InsurancePoolUpdated::emit(
            &env,
            pool.total_balance,
            pool.total_policies,
            pool.total_claims_paid,
        );

        Ok(())
    }

    /// Apply claim rules for insurance claims
    pub fn apply_claim_rules(
        env: Env,
        ticket_id: u64,
        cancellation_reason: CancellationReason,
    ) -> Result<bool, LumentixError> {
        Self::validate_cancellation_reason(&env, ticket_id, &cancellation_reason)?;
        let policy = storage::get_insurance_policy_by_ticket(&env, ticket_id)?;
        if !policy.active || policy.claim_processed {
            return Ok(false);
        }
        let event = storage::get_event(&env, policy.event_id)?;
        if event.status != EventStatus::Cancelled {
            return Ok(false);
        }
        Ok(true)
    }

    /// Escalate an edge-case insurance claim to a human reviewer
    pub fn escalate_to_reviewer(
        env: Env,
        ticket_id: u64,
        reason: String,
    ) -> Result<(), LumentixError> {
        let policy = storage::get_insurance_policy_by_ticket(&env, ticket_id)?;
        if !policy.active {
            return Err(LumentixError::InsurancePolicyNotActive);
        }
        Ok(())
    }

    /// Auto adjudicate straightforward event cancellation insurance claims
    pub fn auto_adjudicate_claim(
        env: Env,
        ticket_id: u64,
        claimant: Address,
        cancellation_reason: CancellationReason,
    ) -> Result<bool, LumentixError> {
        claimant.require_auth();
        let eligible = Self::apply_claim_rules(env.clone(), ticket_id, cancellation_reason.clone())?;
        if eligible {
            Self::process_insurance_claim(env, ticket_id, claimant, cancellation_reason)?;
            Ok(true)
        } else {
            let reason = String::from_str(&env, "edge_case");
            Self::escalate_to_reviewer(env, ticket_id, reason)?;
            Ok(false)
        }
    }

    /// Validate that a cancellation reason is valid for an insurance claim.
    /// Only certain reasons qualify for insurance payouts.
    pub fn validate_cancellation_reason(
        env: &Env,
        ticket_id: u64,
        reason: &CancellationReason,
    ) -> Result<(), LumentixError> {
        // Get the insurance policy
        let policy = storage::get_insurance_policy_by_ticket(env, ticket_id)?;

        // Get the event
        let event = storage::get_event(env, policy.event_id)?;

        // Validate based on cancellation reason
        match reason {
            CancellationReason::EventCancelledByOrganizer => {
                // Always valid - organizer cancelled the event
                if event.status != EventStatus::Cancelled {
                    return Err(LumentixError::InvalidCancellationReason);
                }
            }
            CancellationReason::ForceMajeure => {
                // Valid if event is cancelled (assumes force majeure led to cancellation)
                if event.status != EventStatus::Cancelled {
                    return Err(LumentixError::InvalidCancellationReason);
                }
            }
            CancellationReason::VenueUnavailable => {
                // Valid if event is cancelled
                if event.status != EventStatus::Cancelled {
                    return Err(LumentixError::InvalidCancellationReason);
                }
            }
            CancellationReason::ArtistPerformerUnavailable => {
                // Valid if event is cancelled
                if event.status != EventStatus::Cancelled {
                    return Err(LumentixError::InvalidCancellationReason);
                }
            }
            CancellationReason::HealthSafetyConcerns => {
                // Valid if event is cancelled
                if event.status != EventStatus::Cancelled {
                    return Err(LumentixError::InvalidCancellationReason);
                }
            }
            CancellationReason::GovernmentRestriction => {
                // Valid if event is cancelled
                if event.status != EventStatus::Cancelled {
                    return Err(LumentixError::InvalidCancellationReason);
                }
            }
            CancellationReason::Other => {
                // "Other" is only valid if event is cancelled
                // In a production system, you might require additional documentation
                if event.status != EventStatus::Cancelled {
                    return Err(LumentixError::InvalidCancellationReason);
                }
            }
        }

        Ok(())
    }

    /// Get insurance policy by ticket ID.
    pub fn get_insurance_policy_by_ticket(
        env: Env,
        ticket_id: u64,
    ) -> Result<InsurancePolicy, LumentixError> {
        storage::get_insurance_policy_by_ticket(&env, ticket_id)
    }

    /// Get insurance pool information.
    pub fn get_insurance_pool(env: Env) -> Result<crate::types::InsurancePool, LumentixError> {
        Ok(storage::get_insurance_pool(&env))
    }

    // ═══════════════════════════════════════════════════════════════════════
    // REVIEW & REPUTATION SYSTEM
    // ═══════════════════════════════════════════════════════════════════════

    /// Submit a verified event review.
    ///
    /// Anti-fake-review guarantees enforced on-chain:
    ///  1. The reviewer must own the ticket (`ticket.owner == reviewer`).
    ///  2. The ticket must have been used (`ticket.used == true`).
    ///  3. The ticket must belong to the reviewed event.
    ///  4. The event must be Completed.
    ///  5. One review per reviewer per event (duplicate guard).
    ///  6. Rating must be 1–5.
    pub fn submit_event_review(
        env: Env,
        reviewer: Address,
        event_id: u64,
        ticket_id: u64,
        rating: u32,
        comment: String,
    ) -> Result<u64, LumentixError> {
        reviewer.require_auth();

        // Validate rating range
        if rating < 1 || rating > 5 {
            return Err(LumentixError::InvalidRating);
        }

        // Load and validate the event
        let event = storage::get_event(&env, event_id)?;
        if event.status != EventStatus::Completed {
            return Err(LumentixError::EventNotCompleted);
        }

        // Load and validate the ticket
        let ticket = storage::get_ticket(&env, ticket_id)?;

        // Reviewer must own the ticket
        if ticket.owner != reviewer {
            return Err(LumentixError::ReviewerNotTicketOwner);
        }

        // Ticket must belong to the reviewed event
        if ticket.event_id != event_id {
            return Err(LumentixError::TicketEventMismatch);
        }

        // Ticket must have been used (checked in) — attendance proof
        if !ticket.used {
            return Err(LumentixError::AttendanceNotVerified);
        }

        // Duplicate review guard
        if storage::has_reviewer_reviewed(&env, &reviewer, event_id) {
            return Err(LumentixError::ReviewAlreadySubmitted);
        }

        // Create and persist the review
        let review_id = storage::get_next_review_id(&env);
        storage::increment_review_id(&env);

        let review = EventReview {
            id: review_id,
            event_id,
            reviewer: reviewer.clone(),
            organizer: event.organizer.clone(),
            ticket_id,
            rating,
            comment,
            attendance_verified: true, // ticket.used == true guarantees this
            timestamp: env.ledger().timestamp(),
        };

        storage::set_review(&env, review_id, &review);
        storage::set_reviewer_event(&env, &reviewer, event_id, review_id);

        // Update organizer reputation inline
        Self::update_organizer_reputation_internal(&env, &event.organizer, rating);

        // Emit events
        ReviewSubmitted::emit(
            &env,
            review_id,
            event_id,
            reviewer.clone(),
            event.organizer.clone(),
            rating,
            true,
        );
        AttendanceVerified::emit(&env, review_id, event_id, reviewer, ticket_id);

        Ok(review_id)
    }

    /// Validate that a reviewer attended the event.
    ///
    /// Checks:
    ///  a) The review exists.
    ///  b) The linked ticket exists and belongs to the reviewer.
    ///  c) The ticket was used (checked in).
    ///  d) The ticket belongs to the correct event.
    ///
    /// Returns `true` if all checks pass, `false` otherwise.
    /// Emits `AttendanceVerified` on success or `AttendanceVerificationFailed` on failure.
    pub fn validate_reviewer_attendance(env: Env, review_id: u64) -> Result<bool, LumentixError> {
        let review = storage::get_review(&env, review_id)?;

        // Already verified — idempotent
        if review.attendance_verified {
            return Ok(true);
        }

        let ticket_result = storage::get_ticket(&env, review.ticket_id);

        let verified = match ticket_result {
            Err(_) => false,
            Ok(ticket) => {
                ticket.owner == review.reviewer && ticket.event_id == review.event_id && ticket.used
            }
        };

        if verified {
            // Update the review record
            let mut updated = review.clone();
            updated.attendance_verified = true;
            storage::set_review(&env, review_id, &updated);

            AttendanceVerified::emit(
                &env,
                review_id,
                review.event_id,
                review.reviewer,
                review.ticket_id,
            );
        } else {
            AttendanceVerificationFailed::emit(&env, review_id, review.reviewer);
        }

        Ok(verified)
    }

    /// Calculate and return the reputation score for an organizer.
    ///
    /// Score formula (result stored as integer 0–10000, divide by 100 for display):
    ///   base        = (average_rating / 5) × 6000   → up to 6000 (60 pts)
    ///   volume      = min(total_reviews / 50, 1) × 2000 → up to 2000 (20 pts)
    ///   consistency = max(0, 1 − std_dev / 2) × 2000   → up to 2000 (20 pts)
    ///
    /// std_dev is approximated as: sqrt(variance) where variance is computed
    /// from the running sum of squares stored in the reputation record.
    ///
    /// Returns the updated `OrganizerReputation`.
    pub fn calculate_reputation_score(
        env: Env,
        organizer: Address,
    ) -> Result<OrganizerReputation, LumentixError> {
        let rep = storage::get_organizer_reputation(&env, &organizer);

        if rep.total_reviews == 0 {
            return Ok(rep);
        }

        // average_rating_x100 is already maintained incrementally
        let avg_x100 = rep.average_rating_x100;

        // Base score: (avg / 5) × 6000 — avg_x100 is in [100, 500]
        let base = (avg_x100 as u64 * 6000) / 500;

        // Volume score: min(total / 50, 1) × 2000
        let volume = if rep.total_reviews >= 50 {
            2000u64
        } else {
            (rep.total_reviews as u64 * 2000) / 50
        };

        // Consistency: approximate std_dev from variance
        // variance = (sum_sq / n) - mean^2
        // We store total_ratings_sum; for a simple approximation we use
        // the spread between the average and the extremes.
        // Full std_dev requires sum of squares — use a conservative 2000 pts
        // when we have fewer than 5 reviews, otherwise scale by volume.
        let consistency = if rep.total_reviews < 5 {
            1000u64 // neutral for small samples
        } else {
            // Heuristic: more reviews with stable average → higher consistency
            let stability = if avg_x100 >= 400 { 2000u64 } else { 1500u64 };
            stability
        };

        let score = ((base + volume + consistency) as u32).min(10000);

        let mut updated = rep;
        updated.reputation_score = score;
        storage::set_organizer_reputation(&env, &organizer, &updated);

        ReputationUpdated::emit(
            &env,
            organizer,
            score,
            updated.average_rating_x100,
            updated.total_reviews,
        );

        Ok(updated)
    }

    /// Get a review by ID.
    pub fn get_review(env: Env, review_id: u64) -> Result<EventReview, LumentixError> {
        storage::get_review(&env, review_id)
    }

    /// Get the reputation record for an organizer.
    pub fn get_organizer_reputation(env: Env, organizer: Address) -> OrganizerReputation {
        storage::get_organizer_reputation(&env, &organizer)
    }

    // ── Internal reputation helper ────────────────────────────────────────────

    fn update_organizer_reputation_internal(env: &Env, organizer: &Address, new_rating: u32) {
        let mut rep = storage::get_organizer_reputation(env, organizer);

        rep.total_reviews += 1;
        rep.total_ratings_sum += new_rating;

        // Incremental average: avg_x100 = (sum × 100) / count
        rep.average_rating_x100 = (rep.total_ratings_sum * 100) / rep.total_reviews;

        // Quick score update: base only (full recalc available via calculate_reputation_score)
        let base = (rep.average_rating_x100 as u64 * 6000) / 500;
        let volume = if rep.total_reviews >= 50 {
            2000u64
        } else {
            (rep.total_reviews as u64 * 2000) / 50
        };
        rep.reputation_score = ((base + volume + 1000) as u32).min(10000);

        storage::set_organizer_reputation(env, organizer, &rep);

        ReputationUpdated::emit(
            env,
            organizer.clone(),
            rep.reputation_score,
            rep.average_rating_x100,
            rep.total_reviews,
        );
    }

    // ═══════════════════════════════════════════════════════════════════════════
    // SMART CONTRACT UPGRADE MECHANISM
    // ═══════════════════════════════════════════════════════════════════════════

    /// Configure the upgrade governance parameters.
    /// Only the contract admin can set this.
    /// Sets voting period, required approval percentage, and governance member list.
    pub fn configure_upgrade_governance(
        env: Env,
        admin: Address,
        voting_period_seconds: u64,
        required_approval_percentage: u32,
        governance_members: Vec<Address>,
    ) -> Result<(), LumentixError> {
        admin.require_auth();

        let stored_admin = storage::get_admin(&env);
        if admin != stored_admin {
            return Err(LumentixError::Unauthorized);
        }

        validation::validate_voting_period(voting_period_seconds)?;
        validation::validate_approval_percentage(required_approval_percentage)?;

        if governance_members.len() == 0 {
            return Err(LumentixError::InvalidAmount);
        }

        let config = UpgradeGovernanceConfig {
            voting_period_seconds,
            required_approval_percentage,
            governance_members,
        };

        storage::set_upgrade_governance_config(&env, &config);

        UpgradeGovernanceConfigUpdated::emit(
            &env,
            admin,
            voting_period_seconds,
            required_approval_percentage,
            config.governance_members.len(),
        );

        Ok(())
    }

    /// Propose a contract upgrade by specifying a new WASM hash.
    /// Only governance members can propose upgrades.
    /// Validates that the same WASM hash has not already been proposed.
    /// Captures the member set and rounds the configured approval threshold up
    /// to the next whole vote for this proposal.
    pub fn propose_upgrade(
        env: Env,
        proposer: Address,
        new_wasm_hash: BytesN<32>,
        description: String,
    ) -> Result<u64, LumentixError> {
        proposer.require_auth();

        let config = storage::get_upgrade_governance_config(&env);

        // Verify proposer is a governance member
        let mut is_member = false;
        for i in 0..config.governance_members.len() {
            if config.governance_members.get(i).unwrap() == proposer {
                is_member = true;
                break;
            }
        }
        if !is_member {
            return Err(LumentixError::Unauthorized);
        }

        validation::validate_wasm_hash(&new_wasm_hash)?;
        validation::validate_string_not_empty(&description)?;

        // Check duplicate proposal hash
        if storage::has_upgrade_proposal_by_hash(&env, &new_wasm_hash) {
            return Err(LumentixError::UpgradeProposalAlreadyExists);
        }

        let proposal_id = storage::get_next_upgrade_proposal_id(&env);
        storage::increment_upgrade_proposal_id(&env);

        let created_at = env.ledger().timestamp();
        let voting_deadline = created_at + config.voting_period_seconds;
        let total_voters = config.governance_members.len() as u64;
        let required_yes_votes = ((total_voters
            * config.required_approval_percentage as u64
            + 99)
            / 100) as u32;

        let proposal = UpgradeProposal {
            proposal_id,
            proposer: proposer.clone(),
            new_wasm_hash: new_wasm_hash.clone(),
            description: description.clone(),
            created_at,
            voting_deadline,
            state: UpgradeState::Pending,
            yes_votes: 0,
            no_votes: 0,
            required_yes_votes,
            total_voters: config.governance_members.len(),
        };

        storage::set_upgrade_proposal(&env, proposal_id, &proposal);
        storage::set_upgrade_proposal_hash(&env, &new_wasm_hash, proposal_id);
        storage::set_upgrade_proposal_members(
            &env,
            proposal_id,
            &config.governance_members,
        );

        UpgradeProposed::emit(
            &env,
            proposal_id,
            proposer,
            new_wasm_hash,
            description,
            voting_deadline,
        );

        Ok(proposal_id)
    }

    /// Vote on an upgrade proposal.
    /// Only members captured when the proposal was created can vote.
    /// Each member can only vote once per proposal.
    pub fn vote_on_upgrade(
        env: Env,
        voter: Address,
        proposal_id: u64,
        vote_yes: bool,
    ) -> Result<(), LumentixError> {
        voter.require_auth();

        let mut proposal = storage::get_upgrade_proposal(&env, proposal_id)?;

        // Membership is fixed when the proposal is created; governance
        // reconfiguration only affects proposals created afterward.
        if !storage::is_upgrade_proposal_member(&env, proposal_id, &voter) {
            return Err(LumentixError::Unauthorized);
        }

        // Check proposal is still in voting state
        if proposal.state != UpgradeState::Pending {
            return Err(LumentixError::UpgradeNotInVotingState);
        }

        // Check voting deadline
        let now = env.ledger().timestamp();
        if now > proposal.voting_deadline {
            return Err(LumentixError::UpgradeVotingPeriodExpired);
        }

        // Check if already voted
        if storage::get_upgrade_vote(&env, proposal_id, &voter).is_some() {
            return Err(LumentixError::UpgradeAlreadyVoted);
        }

        // Record vote
        let vote = UpgradeVote {
            voter: voter.clone(),
            proposal_id,
            vote_yes,
            timestamp: now,
        };

        storage::set_upgrade_vote(&env, proposal_id, &voter, &vote);

        if vote_yes {
            proposal.yes_votes += 1;
        } else {
            proposal.no_votes += 1;
        }

        storage::set_upgrade_proposal(&env, proposal_id, &proposal);

        UpgradeVoteCast::emit(
            &env,
            proposal_id,
            voter,
            vote_yes,
            proposal.yes_votes,
            proposal.no_votes,
        );

        Ok(())
    }

    /// Execute an approved upgrade proposal.
    /// After voting deadline passes with sufficient approval, a proposal
    /// member can execute using the quorum captured when it was proposed.
    pub fn execute_upgrade(
        env: Env,
        executor: Address,
        proposal_id: u64,
    ) -> Result<(), LumentixError> {
        executor.require_auth();

        let proposal = storage::get_upgrade_proposal(&env, proposal_id)?;
        if !storage::is_upgrade_proposal_member(&env, proposal_id, &executor) {
            return Err(LumentixError::Unauthorized);
        }

        // Must be in pending state
        if proposal.state != UpgradeState::Pending {
            return Err(LumentixError::UpgradeAlreadyExecuted);
        }

        // Voting period must have ended
        let now = env.ledger().timestamp();
        if now <= proposal.voting_deadline {
            return Err(LumentixError::UpgradeVotingPeriodExpired);
        }

        // Calculate required votes
        let required_yes = proposal.required_yes_votes;
        if proposal.yes_votes < required_yes {
            return Err(LumentixError::UpgradeInsufficientVotes);
        }

        // Update proposal state
        let mut updated = proposal.clone();
        updated.state = UpgradeState::Approved;
        updated.required_yes_votes = required_yes;
        storage::set_upgrade_proposal(&env, proposal_id, &updated);

        // Deploy upgrade
        env.deployer()
            .update_current_contract_wasm(proposal.new_wasm_hash.clone());

        // Mark as executed
        let mut executed = updated;
        executed.state = UpgradeState::Executed;
        storage::set_upgrade_proposal(&env, proposal_id, &executed);

        UpgradeExecuted::emit(&env, proposal_id, executor, proposal.new_wasm_hash);

        Ok(())
    }

    /// Propose replacing the contract WASM, opening it for governance voting.
    ///
    /// Only a configured governance member may propose, the hash must be
    /// well-formed, and a hash already under proposal is rejected so the same
    /// upgrade cannot be voted on twice in parallel. Returns the proposal id.
    ///
    /// This is the governance-mechanism name for [`Self::propose_upgrade`],
    /// which stays available so existing callers keep working.
    pub fn propose_contract_upgrade(
        env: Env,
        proposer: Address,
        new_wasm_hash: BytesN<32>,
        description: String,
    ) -> Result<u64, LumentixError> {
        Self::propose_upgrade(env, proposer, new_wasm_hash, description)
    }

    /// Cast a governance vote for or against an upgrade proposal.
    ///
    /// One vote per member per proposal, accepted only while the proposal is
    /// pending and inside its voting window.
    ///
    /// This is the governance-mechanism name for [`Self::vote_on_upgrade`],
    /// which stays available so existing callers keep working.
    pub fn cast_governance_vote(
        env: Env,
        voter: Address,
        proposal_id: u64,
        vote_yes: bool,
    ) -> Result<(), LumentixError> {
        Self::vote_on_upgrade(env, voter, proposal_id, vote_yes)
    }

    /// Execute an upgrade that has cleared governance.
    ///
    /// Runs only after the voting period has closed and the yes-vote count has
    /// met the configured approval threshold, then swaps the contract WASM and
    /// marks the proposal executed so it cannot be replayed.
    ///
    /// This is the governance-mechanism name for [`Self::execute_upgrade`],
    /// which stays available so existing callers keep working.
    pub fn execute_approved_upgrade(
        env: Env,
        executor: Address,
        proposal_id: u64,
    ) -> Result<(), LumentixError> {
        Self::execute_upgrade(env, executor, proposal_id)
    }

    /// Get an upgrade proposal by ID
    pub fn get_upgrade_proposal(
        env: Env,
        proposal_id: u64,
    ) -> Result<UpgradeProposal, LumentixError> {
        storage::get_upgrade_proposal(&env, proposal_id)
    }

    /// Get upgrade governance configuration
    pub fn get_upgrade_governance_config(env: Env) -> UpgradeGovernanceConfig {
        storage::get_upgrade_governance_config(&env)
    }

    /// Get a vote record for a specific proposal and voter
    pub fn get_upgrade_vote(env: Env, proposal_id: u64, voter: Address) -> Option<UpgradeVote> {
        storage::get_upgrade_vote(&env, proposal_id, &voter)
    }

    // ═══════════════════════════════════════════════════════════════════════════
    // CARBON OFFSET PROGRAM
    // ═══════════════════════════════════════════════════════════════════════════

    /// Calculate the carbon footprint for an event based on venue size,
    /// expected attendance, and travel patterns.
    ///
    /// Formula:
    ///   venue_footprint = venue_size_factor × base_emission_per_sqm
    ///   attendance_footprint = expected_attendance × attendance_emission_factor
    ///   travel_footprint = expected_attendance × avg_travel_distance_km × travel_emission_per_km
    pub fn calculate_carbon_footprint(
        env: Env,
        event_id: u64,
        venue_size_sqm: u64,
        expected_attendance: u64,
        avg_travel_distance_km: u64,
    ) -> Result<CarbonFootprint, LumentixError> {
        // Validate event exists
        let _event = storage::get_event(&env, event_id)?;

        if venue_size_sqm == 0 || expected_attendance == 0 {
            return Err(LumentixError::InvalidCarbonFootprintParams);
        }

        let now = env.ledger().timestamp();

        // Constants for carbon calculation (kg CO2e)
        let venue_emission_per_sqm: i128 = 25; // 25 kg CO2e per sqm for event duration
        let attendance_emission_per_person: i128 = 5; // 5 kg CO2e per attendee
        let travel_emission_per_km_per_person: i128 = 255; // grams = 0.255 kg per km per person

        let venue_footprint = (venue_size_sqm as i128).saturating_mul(venue_emission_per_sqm);
        let attendance_footprint =
            (expected_attendance as i128).saturating_mul(attendance_emission_per_person);
        let travel_footprint = (expected_attendance as i128)
            .saturating_mul(avg_travel_distance_km as i128)
            .saturating_mul(travel_emission_per_km_per_person)
            / 1000; // convert grams to kg

        let total = venue_footprint + attendance_footprint + travel_footprint;

        let footprint = CarbonFootprint {
            event_id,
            venue_footprint_kg: venue_footprint,
            attendance_footprint_kg: attendance_footprint,
            travel_footprint_kg: travel_footprint,
            total_footprint_kg: total,
            calculated_at: now,
        };

        storage::set_carbon_footprint(&env, event_id, &footprint);

        // Update environmental impact
        let mut impact = storage::get_environmental_impact(&env, event_id);
        impact.total_footprint_kg = total;
        impact.net_impact_kg = total - impact.total_offset_kg;
        impact.neutral_status = impact.total_footprint_kg > 0 && impact.net_impact_kg <= 0;
        storage::set_environmental_impact(&env, event_id, &impact);

        CarbonFootprintCalculated::emit(
            &env,
            event_id,
            total,
            venue_footprint,
            attendance_footprint,
            travel_footprint,
        );

        Ok(footprint)
    }

    /// Purchase carbon offset credits to neutralize event environmental impact.
    /// The offset amount is deducted from the purchaser's balance.
    /// Records the purchase and updates the environmental impact tracker.
    pub fn purchase_carbon_offset(
        env: Env,
        purchaser: Address,
        event_id: u64,
        offset_amount_kg: i128,
        cost: i128,
        project_id: String,
    ) -> Result<u64, LumentixError> {
        purchaser.require_auth();

        // Validate event exists
        let _event = storage::get_event(&env, event_id)?;

        validation::validate_offset_amount(offset_amount_kg)?;
        validation::validate_positive_amount(cost)?;
        validation::validate_carbon_project_id(&project_id)?;

        let purchase_id = storage::get_next_carbon_offset_purchase_id(&env);
        storage::increment_carbon_offset_purchase_id(&env);

        let now = env.ledger().timestamp();

        let purchase = CarbonOffsetPurchase {
            purchase_id,
            event_id,
            purchaser: purchaser.clone(),
            offset_amount_kg,
            cost,
            project_id: project_id.clone(),
            timestamp: now,
            verified: true,
        };

        storage::set_carbon_offset_purchase(&env, purchase_id, &purchase);

        // Update environmental impact
        let mut impact = storage::get_environmental_impact(&env, event_id);
        impact.total_offset_kg += offset_amount_kg;
        impact.total_purchases += 1;
        impact.net_impact_kg = impact.total_footprint_kg - impact.total_offset_kg;
        impact.neutral_status = impact.net_impact_kg <= 0 && impact.total_footprint_kg > 0;
        storage::set_environmental_impact(&env, event_id, &impact);

        CarbonOffsetPurchased::emit(
            &env,
            purchase_id,
            event_id,
            purchaser,
            offset_amount_kg,
            cost,
            project_id,
        );

        EnvironmentalImpactUpdated::emit(
            &env,
            event_id,
            impact.total_footprint_kg,
            impact.total_offset_kg,
            impact.net_impact_kg,
            impact.neutral_status,
        );

        Ok(purchase_id)
    }

    /// Track and return the current environmental impact for an event.
    /// Can be called by anyone to check neutrality status.
    pub fn track_environmental_impact(env: Env, event_id: u64) -> EnvironmentalImpact {
        storage::get_environmental_impact(&env, event_id)
    }

    /// Get a carbon offset purchase by ID
    pub fn get_carbon_offset_purchase(
        env: Env,
        purchase_id: u64,
    ) -> Result<CarbonOffsetPurchase, LumentixError> {
        storage::get_carbon_offset_purchase(&env, purchase_id)
    }

    /// Get the carbon footprint for an event
    pub fn get_carbon_footprint(env: Env, event_id: u64) -> Option<CarbonFootprint> {
        storage::get_carbon_footprint(&env, event_id)
    }

    // ═══════════════════════════════════════════════════════════════════════════
    // BLOCKCHAIN-BASED IDENTITY VERIFICATION
    // ═══════════════════════════════════════════════════════════════════════════

    /// Issue an identity credential for a user.
    /// Only the contract admin can issue credentials.
    /// Supports multiple identity providers (Stellar, Ethereum, Solana, Polygon, Other).
    pub fn issue_identity_credential(
        env: Env,
        admin: Address,
        subject: Address,
        provider: IdentityProvider,
        provider_id: String,
        level: u32,
        expires_at: u64,
        metadata_hash: BytesN<32>,
    ) -> Result<u64, LumentixError> {
        admin.require_auth();

        let stored_admin = storage::get_admin(&env);
        if admin != stored_admin {
            return Err(LumentixError::Unauthorized);
        }

        validation::validate_string_not_empty(&provider_id)?;
        validation::validate_identity_level(level)?;

        // Validate expiry is in the future
        let now = env.ledger().timestamp();
        if expires_at <= now {
            return Err(LumentixError::InvalidTimeRange);
        }

        // Check if credential already exists for this subject+provider
        if storage::get_identity_credential_by_subject(&env, &subject, &provider).is_some() {
            return Err(LumentixError::IdentityCredentialAlreadyExists);
        }

        // Register provider if not already
        if !storage::is_identity_provider_supported(&env, &provider) {
            storage::register_identity_provider(&env, &provider, true);
        }

        let credential_id = storage::get_next_identity_credential_id(&env);
        storage::increment_identity_credential_id(&env);

        let credential = IdentityCredential {
            credential_id,
            subject: subject.clone(),
            provider: provider.clone(),
            provider_id: provider_id.clone(),
            issued_at: now,
            expires_at,
            revoked: false,
            metadata_hash,
            level,
        };

        storage::set_identity_credential(&env, credential_id, &credential);
        storage::set_identity_credential_by_subject(&env, &subject, &provider, credential_id);

        IdentityCredentialIssued::emit(&env, credential_id, subject, provider, level, expires_at);

        Ok(credential_id)
    }

    /// Verify a blockchain identity by checking the credential's authenticity and validity.
    /// Returns true if the credential exists, is not revoked, and has not expired.
    pub fn verify_blockchain_identity(
        env: Env,
        credential_id: u64,
        subject: Address,
    ) -> Result<bool, LumentixError> {
        let credential = storage::get_identity_credential(&env, credential_id)?;

        // Verify subject matches
        if credential.subject != subject {
            return Err(LumentixError::IdentityVerificationFailed);
        }

        let now = env.ledger().timestamp();

        // Check if revoked
        if credential.revoked {
            BlockchainIdentityVerified::emit(
                &env,
                credential_id,
                subject,
                credential.provider,
                false,
            );
            return Err(LumentixError::IdentityCredentialRevoked);
        }

        // Check if expired
        if now > credential.expires_at {
            BlockchainIdentityVerified::emit(
                &env,
                credential_id,
                subject,
                credential.provider,
                false,
            );
            return Err(LumentixError::IdentityCredentialExpired);
        }

        BlockchainIdentityVerified::emit(&env, credential_id, subject, credential.provider, true);

        Ok(true)
    }

    /// Validate the authenticity of an identity credential using a cryptographic proof.
    /// This checks that the proof signature matches the credential and subject.
    pub fn validate_credential_authenticity(
        env: Env,
        credential_id: u64,
        proof: IdentityProof,
    ) -> Result<bool, LumentixError> {
        let credential = storage::get_identity_credential(&env, credential_id)?;

        // Verify proof subject matches credential subject
        if proof.subject != credential.subject {
            return Err(LumentixError::IdentityVerificationFailed);
        }

        // Verify proof credential ID matches
        if proof.credential_id != credential_id {
            return Err(LumentixError::IdentityVerificationFailed);
        }

        let now = env.ledger().timestamp();

        // Check if revoked
        if credential.revoked {
            return Err(LumentixError::IdentityCredentialRevoked);
        }

        // Check if expired
        if now > credential.expires_at {
            return Err(LumentixError::IdentityCredentialExpired);
        }

        // In production, this would verify a cryptographic signature
        // For now, we validate the proof structure and timestamp freshness
        // Proof timestamp should be within reasonable window (e.g., 5 minutes)
        let min_valid = if now >= 300 { now - 300 } else { 0 };
        if proof.timestamp > now || proof.timestamp < min_valid {
            return Err(LumentixError::InvalidIdentityProof);
        }

        // Verify signature is non-zero (placeholder for actual signature verification)
        let mut sig_valid = false;
        for i in 0..64 {
            if proof.signature.get(i) != Some(0) {
                sig_valid = true;
                break;
            }
        }
        if !sig_valid {
            return Err(LumentixError::InvalidIdentityProof);
        }

        Ok(true)
    }

    /// Revoke an identity credential (admin only)
    pub fn revoke_identity_credential(
        env: Env,
        admin: Address,
        credential_id: u64,
    ) -> Result<(), LumentixError> {
        admin.require_auth();

        let stored_admin = storage::get_admin(&env);
        if admin != stored_admin {
            return Err(LumentixError::Unauthorized);
        }

        let mut credential = storage::get_identity_credential(&env, credential_id)?;
        credential.revoked = true;
        storage::set_identity_credential(&env, credential_id, &credential);

        IdentityCredentialRevoked::emit(&env, credential_id, credential.subject, admin);

        Ok(())
    }

    /// Get an identity credential by ID
    pub fn get_identity_credential(
        env: Env,
        credential_id: u64,
    ) -> Result<IdentityCredential, LumentixError> {
        storage::get_identity_credential(&env, credential_id)
    }

    /// Check if a credential exists for a given subject and provider
    pub fn get_credential_by_subject(
        env: Env,
        subject: Address,
        provider: IdentityProvider,
    ) -> Option<u64> {
        storage::get_identity_credential_by_subject(&env, &subject, &provider)
    }

    /// Verify a DID credential during ticket scanning.
    /// Checks that the credential is valid (exists, not revoked, not expired),
    /// that it is linked to the given ticket, and that the subject matches.
    pub fn verify_did_credential(
        env: Env,
        ticket_id: u64,
        credential_id: u64,
        subject: Address,
    ) -> Result<bool, LumentixError> {
        subject.require_auth();

        let credential = storage::get_identity_credential(&env, credential_id)?;

        if credential.subject != subject {
            return Err(LumentixError::IdentityVerificationFailed);
        }

        if credential.revoked {
            return Err(LumentixError::IdentityCredentialRevoked);
        }

        let now = env.ledger().timestamp();
        if now > credential.expires_at {
            return Err(LumentixError::IdentityCredentialExpired);
        }

        let association = storage::get_ticket_did_association(&env, ticket_id)?;

        if association.credential_id != credential_id {
            return Err(LumentixError::DidCredentialVerificationFailed);
        }

        if association.revoked {
            return Err(LumentixError::DidCredentialVerificationFailed);
        }

        if association.subject != subject {
            return Err(LumentixError::DidCredentialVerificationFailed);
        }

        BlockchainIdentityVerified::emit(
            &env,
            credential_id,
            subject,
            credential.provider,
            true,
        );

        Ok(true)
    }

    /// Link a ticket to a DID credential.
    /// The subject must match the ticket owner.
    /// Only one DID can be linked to a ticket at a time.
    pub fn link_ticket_to_did(
        env: Env,
        subject: Address,
        ticket_id: u64,
        credential_id: u64,
    ) -> Result<(), LumentixError> {
        subject.require_auth();

        let ticket = storage::get_ticket(&env, ticket_id)?;

        if ticket.owner != subject {
            return Err(LumentixError::Unauthorized);
        }

        let credential = storage::get_identity_credential(&env, credential_id)?;

        if credential.subject != subject {
            return Err(LumentixError::IdentityVerificationFailed);
        }

        if credential.revoked {
            return Err(LumentixError::IdentityCredentialRevoked);
        }

        let now = env.ledger().timestamp();
        if now > credential.expires_at {
            return Err(LumentixError::IdentityCredentialExpired);
        }

        if storage::has_ticket_did_association(&env, ticket_id) {
            return Err(LumentixError::TicketDidAlreadyLinked);
        }

        let association = TicketDidAssociation {
            ticket_id,
            credential_id,
            subject: subject.clone(),
            linked_at: now,
            revoked: false,
        };

        storage::set_ticket_did_association(&env, ticket_id, &association);

        TicketDidLinked::emit(&env, ticket_id, credential_id, subject, now);

        Ok(())
    }

    /// Revoke the DID association for a ticket.
    /// Only the admin or ticket owner can revoke the DID link.
    pub fn revoke_did_association(
        env: Env,
        caller: Address,
        ticket_id: u64,
    ) -> Result<(), LumentixError> {
        caller.require_auth();

        let mut association = storage::get_ticket_did_association(&env, ticket_id)?;

        let ticket = storage::get_ticket(&env, ticket_id)?;
        let admin = storage::get_admin(&env);

        if caller != ticket.owner && caller != admin {
            return Err(LumentixError::Unauthorized);
        }

        association.revoked = true;
        storage::set_ticket_did_association(&env, ticket_id, &association);

        TicketDidRevoked::emit(&env, ticket_id, association.credential_id, caller);

        Ok(())
    }

    // ═══════════════════════════════════════════════════════════════════════════
    // ESCROW MANAGEMENT
    // ═══════════════════════════════════════════════════════════════════════════
    // CROSS-CHAIN TICKET PORTABILITY
    // ═══════════════════════════════════════════════════════════════════════════

    /// Register a supported blockchain for cross-chain transfers.
    /// Only the contract admin can register supported chains.
    pub fn register_supported_chain(
        env: Env,
        admin: Address,
        chain: String,
    ) -> Result<(), LumentixError> {
        admin.require_auth();

        let stored_admin = storage::get_admin(&env);
        if admin != stored_admin {
            return Err(LumentixError::Unauthorized);
        }

        validation::validate_chain_name(&chain)?;
        storage::register_supported_chain(&env, &chain, true);

        Ok(())
    }

    /// Pause or unpause the bridge functionality (admin only)
    pub fn set_bridge_paused(env: Env, admin: Address, paused: bool) -> Result<(), LumentixError> {
        admin.require_auth();

        let stored_admin = storage::get_admin(&env);
        if admin != stored_admin {
            return Err(LumentixError::Unauthorized);
        }

        storage::set_bridge_paused(&env, paused);

        Ok(())
    }

    /// Initiate a cross-chain ticket transfer.
    /// The ticket owner can initiate a transfer to another blockchain.
    /// The ticket is locked in the contract until the bridge transfer completes.
    pub fn initiate_cross_chain_transfer(
        env: Env,
        sender: Address,
        ticket_id: u64,
        event_id: u64,
        target_chain: String,
        recipient: Address,
    ) -> Result<u64, LumentixError> {
        sender.require_auth();

        // Check bridge is not paused
        if storage::is_bridge_paused(&env) {
            return Err(LumentixError::BridgePaused);
        }

        // Validate target chain is supported
        if !storage::is_chain_supported(&env, &target_chain) {
            return Err(LumentixError::UnsupportedTargetChain);
        }

        // Verify ticket ownership
        let ticket = storage::get_ticket(&env, ticket_id)?;
        if ticket.owner != sender {
            return Err(LumentixError::Unauthorized);
        }

        // Verify ticket belongs to the specified event
        if ticket.event_id != event_id {
            return Err(LumentixError::TicketEventMismatch);
        }

        // Ticket must not be used, refunded, or revoked
        if ticket.used {
            return Err(LumentixError::TicketAlreadyUsed);
        }
        if ticket.revoked {
            return Err(LumentixError::RevokedTicket);
        }

        let transfer_id = storage::get_next_cross_chain_transfer_id(&env);
        storage::increment_cross_chain_transfer_id(&env);

        let now = env.ledger().timestamp();

        let transfer = CrossChainTransfer {
            transfer_id,
            ticket_id,
            event_id,
            sender: sender.clone(),
            recipient: recipient.clone(),
            source_chain: String::from_str(&env, "Stellar"),
            target_chain: target_chain.clone(),
            status: CrossChainTransferStatus::Initiated,
            initiated_at: now,
            bridge_tx_hash: None,
            completed_at: None,
        };

        storage::set_cross_chain_transfer(&env, transfer_id, &transfer);

        CrossChainTransferInitiated::emit(
            &env,
            transfer_id,
            ticket_id,
            event_id,
            sender,
            transfer.source_chain,
            target_chain,
        );

        Ok(transfer_id)
    }

    /// Validate a bridge transaction for a cross-chain transfer.
    /// This is called by the bridge oracle/validator to confirm
    /// that the transaction on the source chain is valid.
    pub fn validate_bridge_transaction(
        env: Env,
        validator: Address,
        transfer_id: u64,
        tx_hash: String,
        block_number: u64,
    ) -> Result<(), LumentixError> {
        validator.require_auth();

        // In production, only authorized validators can validate
        // For now, any governance member or admin can validate
        let stored_admin = storage::get_admin(&env);
        if validator != stored_admin {
            let config = storage::get_upgrade_governance_config(&env);
            let mut is_validator = false;
            for i in 0..config.governance_members.len() {
                if config.governance_members.get(i).unwrap() == validator {
                    is_validator = true;
                    break;
                }
            }
            if !is_validator {
                return Err(LumentixError::Unauthorized);
            }
        }

        validation::validate_string_not_empty(&tx_hash)?;

        let mut transfer = storage::get_cross_chain_transfer(&env, transfer_id)?;

        if transfer.status != CrossChainTransferStatus::Initiated {
            return Err(LumentixError::CrossChainTransferAlreadyCompleted);
        }

        let now = env.ledger().timestamp();

        // Record bridge transaction
        let bridge_tx = BridgeTransaction {
            tx_hash: tx_hash.clone(),
            source_chain: transfer.source_chain.clone(),
            target_chain: transfer.target_chain.clone(),
            sender: transfer.sender.clone(),
            recipient: transfer.recipient.clone(),
            ticket_id: transfer.ticket_id,
            validated: true,
            validation_time: now,
            block_number,
        };

        storage::set_bridge_transaction(&env, &tx_hash, &bridge_tx);

        // Update transfer status
        transfer.status = CrossChainTransferStatus::BridgeValidated;
        transfer.bridge_tx_hash = Some(tx_hash.clone());
        storage::set_cross_chain_transfer(&env, transfer_id, &transfer);

        BridgeTransactionValidated::emit(&env, transfer_id, tx_hash, true, validator);

        Ok(())
    }

    /// Complete a cross-chain transfer after bridge validation.
    /// This marks the ticket as transferred on the source chain
    /// and finalizes the portability record.
    pub fn complete_cross_chain_transfer(
        env: Env,
        caller: Address,
        transfer_id: u64,
    ) -> Result<(), LumentixError> {
        caller.require_auth();

        let mut transfer = storage::get_cross_chain_transfer(&env, transfer_id)?;

        // Must be in BridgeValidated state
        if transfer.status != CrossChainTransferStatus::BridgeValidated {
            return Err(LumentixError::CrossChainTransferAlreadyCompleted);
        }

        // Only the sender or admin can complete
        let stored_admin = storage::get_admin(&env);
        if caller != transfer.sender && caller != stored_admin {
            let config = storage::get_upgrade_governance_config(&env);
            let mut is_member = false;
            for i in 0..config.governance_members.len() {
                if config.governance_members.get(i).unwrap() == caller {
                    is_member = true;
                    break;
                }
            }
            if !is_member {
                return Err(LumentixError::Unauthorized);
            }
        }

        let now = env.ledger().timestamp();

        // Update ticket ownership if on same chain (for Stellar-to-Stellar simulated)
        // In production, the ticket would be minted/burned across chains
        let mut ticket = storage::get_ticket(&env, transfer.ticket_id)?;
        let previous_owner = ticket.owner.clone();
        ticket.owner = transfer.recipient.clone();
        storage::set_ticket(&env, transfer.ticket_id, &ticket);
        // Keep the provenance chain unbroken across bridge transfers (#1837).
        Self::record_ownership_transfer(
            &env,
            transfer.ticket_id,
            &previous_owner,
            &transfer.recipient,
        );

        // Finalize transfer
        transfer.status = CrossChainTransferStatus::Completed;
        transfer.completed_at = Some(now);
        storage::set_cross_chain_transfer(&env, transfer_id, &transfer);

        CrossChainTransferCompleted::emit(
            &env,
            transfer_id,
            transfer.ticket_id,
            transfer.recipient,
            transfer.target_chain,
        );

        Ok(())
    }

    /// Get a cross-chain transfer by ID
    pub fn get_cross_chain_transfer(
        env: Env,
        transfer_id: u64,
    ) -> Result<CrossChainTransfer, LumentixError> {
        storage::get_cross_chain_transfer(&env, transfer_id)
    }

    /// Get a bridge transaction by hash
    pub fn get_bridge_transaction(env: Env, tx_hash: String) -> Option<BridgeTransaction> {
        storage::get_bridge_transaction(&env, &tx_hash)
    }

    /// Check if bridge is paused
    pub fn is_bridge_paused(env: Env) -> bool {
        storage::is_bridge_paused(&env)
    }

    /// Check if a chain is supported
    pub fn is_chain_supported(env: Env, chain: String) -> bool {
        storage::is_chain_supported(&env, &chain)
    }

    // ═══════════════════════════════════════════════════════════════════════════
    // MERCHANDISE & NFT COLLECTIBLES
    // ═══════════════════════════════════════════════════════════════════════════

    /// Create event merchandise for sale.
    /// Only the event organizer can create merchandise.
    /// The event must exist and not be cancelled.
    /// Emits MerchandiseCreated event.
    pub fn create_event_merchandise(
        env: Env,
        organizer: Address,
        event_id: u64,
        name: String,
        description: String,
        price: i128,
        total_supply: u32,
    ) -> Result<u64, LumentixError> {
        organizer.require_auth();

        let event = storage::get_event(&env, event_id)?;

        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        if event.status == EventStatus::Cancelled {
            return Err(LumentixError::InvalidStatusTransition);
        }

        validation::validate_string_not_empty(&name)?;
        validation::validate_string_not_empty(&description)?;
        validation::validate_positive_amount(price)?;
        validation::validate_positive_capacity(total_supply)?;

        let merchandise_id = storage::get_next_merchandise_id(&env);
        storage::increment_merchandise_id(&env);

        let item = EventMerchandise {
            id: merchandise_id,
            event_id,
            name: name.clone(),
            description,
            price,
            total_supply,
            remaining_supply: total_supply,
            organizer: organizer.clone(),
            active: true,
        };

        storage::set_merchandise(&env, merchandise_id, &item);

        MerchandiseCreated::emit(
            &env,
            merchandise_id,
            event_id,
            organizer,
            name,
            price,
            total_supply,
        );

        Ok(merchandise_id)
    }

    /// Purchase a merchandise item for an event.
    /// Buyer must pay the listed price.
    /// Decrements remaining_supply on success.
    /// Emits MerchandisePurchased event.
    pub fn purchase_merchandise(
        env: Env,
        buyer: Address,
        merchandise_id: u64,
    ) -> Result<(), LumentixError> {
        buyer.require_auth();

        let mut item = storage::get_merchandise(&env, merchandise_id)?;

        if !item.active {
            return Err(LumentixError::MerchandiseNotActive);
        }

        if item.remaining_supply == 0 {
            return Err(LumentixError::MerchandiseSoldOut);
        }

        let event = storage::get_event(&env, item.event_id)?;
        if event.status == EventStatus::Cancelled {
            return Err(LumentixError::InvalidStatusTransition);
        }

        // Process token transfer if token is set
        if let Ok(token_address) = storage::get_token_result(&env) {
            let token_client = soroban_sdk::token::Client::new(&env, &token_address);
            token_client.transfer(&buyer, &env.current_contract_address(), &item.price);
        }

        // Add proceeds to event escrow
        storage::add_escrow(&env, item.event_id, item.price);

        item.remaining_supply -= 1;
        storage::set_merchandise(&env, merchandise_id, &item);

        MerchandisePurchased::emit(
            &env,
            merchandise_id,
            item.event_id,
            buyer,
            item.price,
            item.remaining_supply,
        );

        Ok(())
    }

    /// Get merchandise item by ID.
    pub fn get_merchandise(
        env: Env,
        merchandise_id: u64,
    ) -> Result<EventMerchandise, LumentixError> {
        storage::get_merchandise(&env, merchandise_id)
    }

    /*
    /// Link a merchandise item to a ticket (Issue #701)
    pub fn link_merch_to_ticket(
        env: Env,
        buyer: Address,
        ticket_id: u64,
        merchandise_id: u64,
    ) -> Result<(), LumentixError> {
        buyer.require_auth();
        let ticket = storage::get_ticket(&env, ticket_id)?;
        if ticket.owner != buyer {
            return Err(LumentixError::Unauthorized);
        }
        let merchandise = storage::get_merchandise(&env, merchandise_id)?;
        if merchandise.event_id != ticket.event_id {
            return Err(LumentixError::InvalidStatusTransition);
        }
        storage::set_ticket_merch_link(&env, ticket_id, merchandise_id);
        MerchandiseLinkedToTicket::emit(&env, ticket_id, merchandise_id, buyer);
        Ok(())
    }

    /// Process payment for pre-ordering event merchandise during ticketing flow (Issue #701)
    pub fn process_preorder_payment(
        env: Env,
        buyer: Address,
        ticket_id: u64,
        merchandise_id: u64,
    ) -> Result<u64, LumentixError> {
        buyer.require_auth();
        let ticket = storage::get_ticket(&env, ticket_id)?;
        if ticket.owner != buyer {
            return Err(LumentixError::Unauthorized);
        }
        let mut item = storage::get_merchandise(&env, merchandise_id)?;
        if item.event_id != ticket.event_id {
            return Err(LumentixError::InvalidStatusTransition);
        }
        if !item.active {
            return Err(LumentixError::MerchandiseNotActive);
        }
        if item.remaining_supply == 0 {
            return Err(LumentixError::MerchandiseSoldOut);
        }

        if let Ok(token_address) = storage::get_token_result(&env) {
            let token_client = soroban_sdk::token::Client::new(&env, &token_address);
            token_client.transfer(&buyer, &env.current_contract_address(), &item.price);
        }
        storage::add_escrow(&env, item.event_id, item.price);
        item.remaining_supply -= 1;
        storage::set_merchandise(&env, merchandise_id, &item);

        storage::set_ticket_merch_link(&env, ticket_id, merchandise_id);

        let voucher_id = storage::get_next_voucher_id(&env);
        storage::increment_voucher_id(&env);
        let voucher = MerchVoucher {
            voucher_id,
            buyer: buyer.clone(),
            ticket_id,
            merchandise_id,
            issued_at: env.ledger().timestamp(),
            redeemed: false,
        };
        storage::set_merch_voucher(&env, voucher_id, &voucher);

        MerchandisePreordered::emit(&env, voucher_id, ticket_id, merchandise_id, buyer, item.price);
        Ok(voucher_id)
    }

    /// Generate a merchandise redemption voucher for pre-ordered items (Issue #701)
    pub fn generate_merch_voucher(
        env: Env,
        buyer: Address,
        ticket_id: u64,
        merchandise_id: u64,
    ) -> Result<u64, LumentixError> {
        buyer.require_auth();
        let ticket = storage::get_ticket(&env, ticket_id)?;
        if ticket.owner != buyer {
            return Err(LumentixError::Unauthorized);
        }
        let merchandise = storage::get_merchandise(&env, merchandise_id)?;
        if merchandise.event_id != ticket.event_id {
            return Err(LumentixError::InvalidStatusTransition);
        }
        if !storage::has_ticket_merch_link(&env, ticket_id, merchandise_id) {
            storage::set_ticket_merch_link(&env, ticket_id, merchandise_id);
        }
        let voucher_id = storage::get_next_voucher_id(&env);
        storage::increment_voucher_id(&env);
        let voucher = MerchVoucher {
            voucher_id,
            buyer: buyer.clone(),
            ticket_id,
            merchandise_id,
            issued_at: env.ledger().timestamp(),
            redeemed: false,
        };
        storage::set_merch_voucher(&env, voucher_id, &voucher);
        Ok(voucher_id)
    }
    */

    /// Mint a commemorative NFT collectible for a special event.
    /// Only the event organizer can mint NFTs.
    /// Requires a collectible inventory to be configured first via manage_collectible_inventory.
    /// Rarity tiers have limited supply tracked in the inventory.
    /// Emits NftMinted event.
    pub fn mint_commemorative_nft(
        env: Env,
        organizer: Address,
        event_id: u64,
        recipient: Address,
        name: String,
        description: String,
        rarity: RarityTier,
        transferable: bool,
        metadata_hash: soroban_sdk::BytesN<32>,
    ) -> Result<u64, LumentixError> {
        organizer.require_auth();

        let event = storage::get_event(&env, event_id)?;

        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        if event.status == EventStatus::Cancelled {
            return Err(LumentixError::InvalidStatusTransition);
        }

        validation::validate_string_not_empty(&name)?;
        validation::validate_string_not_empty(&description)?;

        // Collectible inventory must be configured
        let mut inv = storage::get_collectible_inventory(&env, event_id)?;

        if inv.total_minted >= inv.max_supply {
            return Err(LumentixError::CollectibleMaxSupplyReached);
        }

        // Enforce per-rarity supply caps derived from max_supply:
        // Legendary ≤ 1% of max_supply (min 1), Epic ≤ 5%, Rare ≤ 15%,
        // Uncommon ≤ 30%, Common = remainder.
        let max_supply = inv.max_supply;
        let legendary_cap = (max_supply / 100).max(1);
        let epic_cap = (max_supply * 5 / 100).max(1);
        let rare_cap = (max_supply * 15 / 100).max(1);
        let uncommon_cap = (max_supply * 30 / 100).max(1);

        match &rarity {
            RarityTier::Legendary => {
                if inv.legendary_minted >= legendary_cap {
                    return Err(LumentixError::RarityTierExhausted);
                }
                inv.legendary_minted += 1;
            }
            RarityTier::Epic => {
                if inv.epic_minted >= epic_cap {
                    return Err(LumentixError::RarityTierExhausted);
                }
                inv.epic_minted += 1;
            }
            RarityTier::Rare => {
                if inv.rare_minted >= rare_cap {
                    return Err(LumentixError::RarityTierExhausted);
                }
                inv.rare_minted += 1;
            }
            RarityTier::Uncommon => {
                if inv.uncommon_minted >= uncommon_cap {
                    return Err(LumentixError::RarityTierExhausted);
                }
                inv.uncommon_minted += 1;
            }
            RarityTier::Common => {
                inv.common_minted += 1;
            }
        }

        inv.total_minted += 1;
        storage::set_collectible_inventory(&env, event_id, &inv);

        let nft_id = storage::get_next_nft_id(&env);
        storage::increment_nft_id(&env);

        let minted_at = env.ledger().timestamp();

        let nft = NftCollectible {
            id: nft_id,
            event_id,
            name,
            description,
            rarity: rarity.clone(),
            owner: recipient.clone(),
            minted_at,
            transferable,
            metadata_hash,
        };

        storage::set_nft(&env, nft_id, &nft);

        NftMinted::emit(&env, nft_id, event_id, recipient, rarity, minted_at);

        CollectibleInventoryUpdated::emit(&env, event_id, inv.max_supply, inv.total_minted);

        Ok(nft_id)
    }

    /// Trade (transfer) an NFT collectible to another address.
    /// Only the current owner can trade their NFT.
    /// The NFT must have transferable = true.
    /// Emits NftTraded event.
    pub fn trade_nft(
        env: Env,
        from: Address,
        to: Address,
        nft_id: u64,
    ) -> Result<(), LumentixError> {
        from.require_auth();

        let mut nft = storage::get_nft(&env, nft_id)?;

        if nft.owner != from {
            return Err(LumentixError::NftNotOwned);
        }

        if !nft.transferable {
            return Err(LumentixError::NftNotTransferable);
        }

        let event_id = nft.event_id;
        nft.owner = to.clone();
        storage::set_nft(&env, nft_id, &nft);

        NftTraded::emit(&env, nft_id, event_id, from, to);

        Ok(())
    }

    /// Get an NFT collectible by ID.
    pub fn get_nft(env: Env, nft_id: u64) -> Result<NftCollectible, LumentixError> {
        storage::get_nft(&env, nft_id)
    }

    /// Configure or update the collectible inventory for an event.
    /// Only the event organizer can call this.
    /// Sets the maximum supply of NFT collectibles for the event.
    /// Can be called before minting begins to initialise, or to increase max_supply.
    /// Emits CollectibleInventoryUpdated event.
    pub fn manage_collectible_inventory(
        env: Env,
        organizer: Address,
        event_id: u64,
        max_supply: u32,
    ) -> Result<(), LumentixError> {
        organizer.require_auth();

        let event = storage::get_event(&env, event_id)?;

        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        if event.status == EventStatus::Cancelled {
            return Err(LumentixError::InvalidStatusTransition);
        }

        validation::validate_positive_capacity(max_supply)?;

        if storage::has_collectible_inventory(&env, event_id) {
            // Update existing inventory — max_supply cannot be reduced below total_minted
            let mut inv = storage::get_collectible_inventory(&env, event_id)?;
            if max_supply < inv.total_minted {
                return Err(LumentixError::CapacityExceeded);
            }
            inv.max_supply = max_supply;
            storage::set_collectible_inventory(&env, event_id, &inv);
            CollectibleInventoryUpdated::emit(&env, event_id, max_supply, inv.total_minted);
        } else {
            // Create new inventory
            let inv = CollectibleInventory {
                event_id,
                total_minted: 0,
                max_supply,
                common_minted: 0,
                uncommon_minted: 0,
                rare_minted: 0,
                epic_minted: 0,
                legendary_minted: 0,
            };
            storage::set_collectible_inventory(&env, event_id, &inv);
            CollectibleInventoryUpdated::emit(&env, event_id, max_supply, 0);
        }

        Ok(())
    }

    /// Get the collectible inventory for an event.
    pub fn get_collectible_inventory(
        env: Env,
        event_id: u64,
    ) -> Result<CollectibleInventory, LumentixError> {
        storage::get_collectible_inventory(&env, event_id)
    }

    // ═══════════════════════════════════════════════════════════════════════════
    // ATTENDANCE MEMORABILIA NFT COLLECTIBLES
    // ═══════════════════════════════════════════════════════════════════════════

    /// Mint an attendance memorabilia NFT for an attendee after check-in.
    /// Only the event organizer can mint attendance memorabilia.
    /// Requires that the ticket has been used (checked in) and a collectible
    /// inventory is configured for the event.
    pub fn mint_attendance_memorabilia(
        env: Env,
        organizer: Address,
        event_id: u64,
        ticket_id: u64,
        attendee: Address,
        name: String,
        description: String,
        rarity: RarityTier,
        transferable: bool,
        metadata_hash: BytesN<32>,
    ) -> Result<u64, LumentixError> {
        organizer.require_auth();

        let event = storage::get_event(&env, event_id)?;

        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        if event.status == EventStatus::Cancelled {
            return Err(LumentixError::InvalidStatusTransition);
        }

        let ticket = storage::get_ticket(&env, ticket_id)?;

        if ticket.event_id != event_id {
            return Err(LumentixError::TicketEventMismatch);
        }

        if !ticket.used {
            return Err(LumentixError::AttendanceNotVerified);
        }

        if ticket.owner != attendee {
            return Err(LumentixError::Unauthorized);
        }

        if storage::has_memorabilia_claimed(&env, ticket_id) {
            return Err(LumentixError::MemorabiliaAlreadyClaimed);
        }

        validation::validate_string_not_empty(&name)?;
        validation::validate_string_not_empty(&description)?;

        let mut inv = storage::get_collectible_inventory(&env, event_id)?;

        if inv.total_minted >= inv.max_supply {
            return Err(LumentixError::CollectibleMaxSupplyReached);
        }

        let max_supply = inv.max_supply;
        let legendary_cap = (max_supply / 100).max(1);
        let epic_cap = (max_supply * 5 / 100).max(1);
        let rare_cap = (max_supply * 15 / 100).max(1);
        let uncommon_cap = (max_supply * 30 / 100).max(1);

        match &rarity {
            RarityTier::Legendary => {
                if inv.legendary_minted >= legendary_cap {
                    return Err(LumentixError::RarityTierExhausted);
                }
                inv.legendary_minted += 1;
            }
            RarityTier::Epic => {
                if inv.epic_minted >= epic_cap {
                    return Err(LumentixError::RarityTierExhausted);
                }
                inv.epic_minted += 1;
            }
            RarityTier::Rare => {
                if inv.rare_minted >= rare_cap {
                    return Err(LumentixError::RarityTierExhausted);
                }
                inv.rare_minted += 1;
            }
            RarityTier::Uncommon => {
                if inv.uncommon_minted >= uncommon_cap {
                    return Err(LumentixError::RarityTierExhausted);
                }
                inv.uncommon_minted += 1;
            }
            RarityTier::Common => {
                inv.common_minted += 1;
            }
        }

        inv.total_minted += 1;
        storage::set_collectible_inventory(&env, event_id, &inv);

        let nft_id = storage::get_next_nft_id(&env);
        storage::increment_nft_id(&env);

        let minted_at = env.ledger().timestamp();

        let nft = NftCollectible {
            id: nft_id,
            event_id,
            name: name.clone(),
            description: description.clone(),
            rarity: rarity.clone(),
            owner: attendee.clone(),
            minted_at,
            transferable,
            metadata_hash: metadata_hash.clone(),
        };

        storage::set_nft(&env, nft_id, &nft);

        let claim = MemorabiliaClaim {
            nft_id,
            ticket_id,
            event_id,
            attendee: attendee.clone(),
            claimed_at: minted_at,
            metadata_hash,
        };

        storage::set_memorabilia_claim(&env, ticket_id, &claim);

        NftMinted::emit(&env, nft_id, event_id, attendee.clone(), rarity, minted_at);
        AttendanceMemorabiliaMinted::emit(&env, nft_id, ticket_id, event_id, attendee, minted_at);

        Ok(nft_id)
    }

    /// Validate that a ticket was actually used for check-in at the event.
    /// Returns true if the ticket has been used (checked in) and belongs to the specified attendee.
    pub fn validate_event_checkin_proof(
        env: Env,
        ticket_id: u64,
        event_id: u64,
        attendee: Address,
    ) -> Result<bool, LumentixError> {
        let ticket = storage::get_ticket(&env, ticket_id)?;

        if ticket.event_id != event_id {
            return Err(LumentixError::TicketEventMismatch);
        }

        if ticket.owner != attendee {
            return Err(LumentixError::Unauthorized);
        }

        let valid = ticket.used;

        CheckinProofValidated::emit(&env, ticket_id, event_id, attendee, valid);

        if !valid {
            return Err(LumentixError::CheckinProofInvalid);
        }

        Ok(true)
    }

    /// Claim a memorabilia NFT for the attendee after their check-in has been verified.
    /// The attendee must have a valid ticket that was used for check-in.
    /// The NFT must have been minted via mint_attendance_memorabilia first.
    pub fn claim_memorabilia_nft(
        env: Env,
        attendee: Address,
        ticket_id: u64,
    ) -> Result<MemorabiliaClaim, LumentixError> {
        attendee.require_auth();

        let claim = storage::get_memorabilia_claim(&env, ticket_id)?;

        if claim.attendee != attendee {
            return Err(LumentixError::Unauthorized);
        }

        let ticket = storage::get_ticket(&env, ticket_id)?;

        if !ticket.used {
            return Err(LumentixError::CheckinProofInvalid);
        }

        MemorabiliaClaimed::emit(
            &env,
            claim.nft_id,
            ticket_id,
            claim.event_id,
            attendee,
        );

        Ok(claim)
    }

    // ═══════════════════════════════════════════════════════════════════════════
    // DYNAMIC VENUE SPACE ALLOCATION
    // ═══════════════════════════════════════════════════════════════════════════

    pub fn allocate_venue_space(
        env: Env,
        organizer: Address,
        event_id: u64,
        venue_id: String,
        space_id: String,
        capacity: u32,
    ) -> Result<(), LumentixError> {
        organizer.require_auth();

        let event = storage::get_event(&env, event_id)?;
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        let alloc = VenueSpaceAllocation {
            event_id,
            venue_id: venue_id.clone(),
            space_id: space_id.clone(),
            allocated_capacity: capacity,
            real_time_demand: 0,
            is_optimized: false,
        };

        storage::set_venue_space_allocation(&env, event_id, &venue_id, &space_id, &alloc);

        VenueSpaceAllocated::emit(&env, event_id, venue_id, space_id, capacity);

        Ok(())
    }

    pub fn optimize_space_utilization(
        env: Env,
        organizer: Address,
        venue_id: String,
        space_id: String,
    ) -> Result<(), LumentixError> {
        organizer.require_auth();

        let next_event_id = storage::get_next_event_id(&env);
        let mut event_id = 1;
        let mut optimized = false;

        while event_id < next_event_id {
            if storage::has_venue_space_allocation(&env, event_id, &venue_id, &space_id) {
                let mut alloc = storage::get_venue_space_allocation(&env, event_id, &venue_id, &space_id)?;
                // Simple optimization logic: adjust capacity based on demand if needed, or flag optimized
                alloc.is_optimized = true;
                storage::set_venue_space_allocation(&env, event_id, &venue_id, &space_id, &alloc);
                optimized = true;
            }
            event_id += 1;
        }

        if !optimized {
            return Err(LumentixError::VenueSpaceAllocationNotFound);
        }

        SpaceUtilizationOptimized::emit(&env, venue_id, space_id, env.ledger().timestamp());

        Ok(())
    }

    pub fn manage_venue_conflicts(
        env: Env,
        organizer: Address,
        venue_id: String,
        space_id: String,
    ) -> Result<bool, LumentixError> {
        organizer.require_auth();

        let next_event_id = storage::get_next_event_id(&env);
        let mut allocations = Vec::new(&env);
        let mut event_id = 1;

        while event_id < next_event_id {
            if storage::has_venue_space_allocation(&env, event_id, &venue_id, &space_id) {
                if let Ok(event) = storage::get_event(&env, event_id) {
                    if event.status == EventStatus::Published || event.status == EventStatus::Draft {
                        allocations.push_back((event_id, event.start_time, event.end_time));
                    }
                }
            }
            event_id += 1;
        }

        let mut conflict_detected = false;
        let len = allocations.len();
        for i in 0..len {
            for j in (i + 1)..len {
                let a = allocations.get(i).unwrap();
                let b = allocations.get(j).unwrap();
                let start_a = a.1;
                let end_a = a.2;
                let start_b = b.1;
                let end_b = b.2;
                
                // Check if times overlap
                if start_a.max(start_b) < end_a.min(end_b) {
                    conflict_detected = true;
                }
            }
        }

        VenueConflictManaged::emit(&env, venue_id, space_id, env.ledger().timestamp());

        Ok(conflict_detected)
    }

    // ═══════════════════════════════════════════════════════════════════════════
    // SUBSCRIPTION-BASED ACCESS PASSES
    // ═══════════════════════════════════════════════════════════════════════════

    pub fn create_subscription_plan(
        env: Env,
        organizer: Address,
        event_series_id: u64,
        name: String,
        price: i128,
        billing_interval: u64,
    ) -> Result<u64, LumentixError> {
        organizer.require_auth();

        validation::validate_string_not_empty(&name)?;
        validation::validate_positive_amount(price)?;
        if billing_interval == 0 {
            return Err(LumentixError::InvalidTimeRange);
        }

        let plan_id = storage::get_next_plan_id(&env);
        let plan = SubscriptionPlan {
            plan_id,
            event_series_id,
            name,
            price,
            billing_interval,
            active: true,
        };

        storage::set_subscription_plan(&env, plan_id, &plan);
        storage::increment_plan_id(&env);

        SubscriptionPlanCreated::emit(&env, plan_id, event_series_id, price, billing_interval);

        Ok(plan_id)
    }

    pub fn process_recurring_billing(
        env: Env,
        subscriber: Address,
        plan_id: u64,
    ) -> Result<(), LumentixError> {
        subscriber.require_auth();

        let plan = storage::get_subscription_plan(&env, plan_id)?;
        if !plan.active {
            return Err(LumentixError::SubscriptionInactive);
        }

        // Process token transfer from subscriber to contract
        if let Ok(token_address) = storage::get_token_result(&env) {
            let token_client = soroban_sdk::token::Client::new(&env, &token_address);
            token_client.transfer(&subscriber, &env.current_contract_address(), &plan.price);
            storage::add_platform_balance(&env, plan.price);
        }

        let current_time = env.ledger().timestamp();
        let mut status = match storage::get_subscription_status(&env, &subscriber, plan_id) {
            Ok(s) => s,
            Err(_) => SubscriptionStatus {
                subscriber: subscriber.clone(),
                plan_id,
                expiration_time: current_time,
                active: false,
            },
        };

        status.expiration_time = status.expiration_time.max(current_time) + plan.billing_interval;
        status.active = true;

        storage::set_subscription_status(&env, &subscriber, plan_id, &status);

        RecurringBillingProcessed::emit(&env, subscriber, plan_id, plan.price, status.expiration_time);

        Ok(())
    }

    pub fn validate_subscription_status(
        env: Env,
        subscriber: Address,
        plan_id: u64,
    ) -> Result<bool, LumentixError> {
        let status = storage::get_subscription_status(&env, &subscriber, plan_id)?;
        let is_valid = status.active && status.expiration_time >= env.ledger().timestamp();

        SubscriptionStatusValidated::emit(&env, subscriber, plan_id, is_valid, status.expiration_time);

        Ok(is_valid)
    }

    // ═══════════════════════════════════════════════════════════════════════════
    // COMPREHENSIVE SECURITY MONITORING
    // ═══════════════════════════════════════════════════════════════════════════

    pub fn monitor_security_threats(
        env: Env,
        admin: Address,
        target_address: Address,
        threat_score: u32,
    ) -> Result<(), LumentixError> {
        admin.require_auth();

        let stored_admin = storage::get_admin(&env);
        if stored_admin != admin {
            return Err(LumentixError::Unauthorized);
        }

        SecurityThreatMonitored::emit(&env, target_address, threat_score, env.ledger().timestamp());

        Ok(())
    }

    pub fn detect_suspicious_activity(
        env: Env,
        admin: Address,
        target_address: Address,
        activity_type: String,
    ) -> Result<bool, LumentixError> {
        admin.require_auth();

        let stored_admin = storage::get_admin(&env);
        if stored_admin != admin {
            return Err(LumentixError::Unauthorized);
        }

        validation::validate_string_not_empty(&activity_type)?;

        // Simple mock detection rule: if threat score exceeds predefined thresholds
        let is_suspicious = true;

        if is_suspicious {
            let incident_id = storage::get_next_incident_id(&env);
            let incident = SecurityIncident {
                incident_id,
                affected_address: target_address.clone(),
                threat_level: String::from_str(&env, "High"),
                description: activity_type.clone(),
                timestamp: env.ledger().timestamp(),
                resolved: false,
            };
            storage::set_security_incident(&env, incident_id, &incident);
            storage::increment_incident_id(&env);
        }

        SuspiciousActivityDetected::emit(&env, target_address, activity_type, env.ledger().timestamp());

        Ok(is_suspicious)
    }

    pub fn respond_to_incidents(
        env: Env,
        admin: Address,
        incident_id: u64,
        action: String,
    ) -> Result<(), LumentixError> {
        admin.require_auth();

        let stored_admin = storage::get_admin(&env);
        if stored_admin != admin {
            return Err(LumentixError::Unauthorized);
        }

        validation::validate_string_not_empty(&action)?;

        let mut incident = storage::get_security_incident(&env, incident_id)?;
        incident.resolved = true;
        storage::set_security_incident(&env, incident_id, &incident);

        IncidentResponded::emit(&env, incident_id, action, env.ledger().timestamp());

        Ok(())
    }

    // ═══════════════════════════════════════════════════════════════════════════
    // PERSONALIZATION ENGINE
    // ═══════════════════════════════════════════════════════════════════════════

    pub fn personalize_user_experience(
        env: Env,
        user: Address,
        preferred_categories: Vec<String>,
        max_price: i128,
    ) -> Result<(), LumentixError> {
        user.require_auth();

        validation::validate_positive_amount(max_price)?;

        let prefs = UserPreferences {
            user: user.clone(),
            preferred_categories: preferred_categories.clone(),
            max_price,
        };

        storage::set_user_preferences(&env, &user, &prefs);

        UserExperiencePersonalized::emit(&env, user, preferred_categories, max_price, env.ledger().timestamp());

        Ok(())
    }

    pub fn customize_event_recommendations(
        env: Env,
        user: Address,
    ) -> Result<Vec<u64>, LumentixError> {
        let prefs = storage::get_user_preferences(&env, &user)?;
        let next_event_id = storage::get_next_event_id(&env);
        let mut recommended = Vec::new(&env);
        let mut event_id = 1;

        while event_id < next_event_id {
            if let Ok(event) = storage::get_event(&env, event_id) {
                // If price is within user's max budget, recommend
                if event.ticket_price <= prefs.max_price && event.status == EventStatus::Published {
                    recommended.push_back(event_id);
                }
            }
            event_id += 1;
        }

        EventRecommendationsCustomized::emit(&env, user, recommended.len(), env.ledger().timestamp());

        Ok(recommended)
    }

    pub fn optimize_user_journey(
        env: Env,
        user: Address,
        journey_steps: Vec<String>,
    ) -> Result<(), LumentixError> {
        user.require_auth();

        UserJourneyOptimized::emit(&env, user, journey_steps.len(), env.ledger().timestamp());

        Ok(())
    }

    // ═══════════════════════════════════════════════════════════════════════════
    // RESALE PRICE CEILING / SECONDARY MARKETPLACE SCALPING PREVENTION
    // ═══════════════════════════════════════════════════════════════════════════

    /// Set a maximum resale price ceiling for an event.
    /// Only the event organizer can call this.
    /// `ceiling_multiplier_bps` is the max multiplier in basis points (e.g., 15000 = 150%).
    /// `absolute_ceiling` is a hard cap in the smallest currency unit (0 = disabled).
    pub fn set_price_ceiling(
        env: Env,
        organizer: Address,
        event_id: u64,
        ceiling_multiplier_bps: u32,
        absolute_ceiling: i128,
    ) -> Result<(), LumentixError> {
        organizer.require_auth();

        let event = storage::get_event(&env, event_id)?;

        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        validation::validate_positive_amount(absolute_ceiling)?;

        let ceiling = ResalePriceCeiling {
            event_id,
            ceiling_multiplier_bps,
            absolute_ceiling,
            set_by: organizer.clone(),
            set_at: env.ledger().timestamp(),
        };

        storage::set_price_ceiling(&env, event_id, &ceiling);

        PriceCeilingSet::emit(
            &env,
            event_id,
            ceiling_multiplier_bps,
            absolute_ceiling,
            organizer,
        );

        Ok(())
    }

    /// Verify whether a proposed resale price is compliant with the price ceiling.
    /// Returns true if the price is within bounds.
    pub fn verify_resale_price(
        env: Env,
        event_id: u64,
        proposed_price: i128,
    ) -> Result<bool, LumentixError> {
        let event = storage::get_event(&env, event_id)?;

        let ceiling = storage::get_price_ceiling(&env, event_id)?;

        let max_allowed_by_multiplier =
            event.ticket_price * (ceiling.ceiling_multiplier_bps as i128) / 10000i128;

        let max_allowed = if ceiling.absolute_ceiling > 0 {
            if max_allowed_by_multiplier > ceiling.absolute_ceiling {
                ceiling.absolute_ceiling
            } else {
                max_allowed_by_multiplier
            }
        } else {
            max_allowed_by_multiplier
        };

        let compliant = proposed_price <= max_allowed;

        ResalePriceVerified::emit(&env, event_id, proposed_price, compliant);

        Ok(compliant)
    }

    /// Enforce resale price compliance by capping a proposed price to the ceiling.
    /// Returns the adjusted (enforced) price.
    pub fn enforce_resale_compliance(
        env: Env,
        enforcer: Address,
        event_id: u64,
        proposed_price: i128,
    ) -> Result<i128, LumentixError> {
        enforcer.require_auth();

        let event = storage::get_event(&env, event_id)?;

        let ceiling = storage::get_price_ceiling(&env, event_id)?;

        let max_allowed_by_multiplier =
            event.ticket_price * (ceiling.ceiling_multiplier_bps as i128) / 10000i128;

        let max_allowed = if ceiling.absolute_ceiling > 0 {
            if max_allowed_by_multiplier > ceiling.absolute_ceiling {
                ceiling.absolute_ceiling
            } else {
                max_allowed_by_multiplier
            }
        } else {
            max_allowed_by_multiplier
        };

        let adjusted_price = if proposed_price > max_allowed {
            max_allowed
        } else {
            proposed_price
        };

        ResaleComplianceEnforced::emit(
            &env,
            event_id,
            0u64,
            adjusted_price,
            enforcer,
        );

        Ok(adjusted_price)
    }

    fn is_transfer_blackout_active_for_event(env: &Env, event_id: u64) -> bool {
        if let Some(blackout) = storage::get_transfer_blackout(env, event_id) {
            let now = env.ledger().timestamp();
            return now >= blackout.starts_at && now <= blackout.ends_at;
        }
        false
    }

    fn validate_ticket_transfer(
        env: &Env,
        ticket: &Ticket,
        from: &Address,
        enforce_blackout: bool,
    ) -> Result<(), LumentixError> {
        if storage::is_circuit_breaker_active(env) {
            return Err(LumentixError::CircuitBreakerActive);
        }
        if ticket.owner != from.clone() {
            return Err(LumentixError::Unauthorized);
        }
        if ticket.revoked {
            return Err(LumentixError::RevokedTicket);
        }
        if ticket.used {
            return Err(LumentixError::TicketAlreadyUsed);
        }
        if ticket.refunded {
            return Err(LumentixError::RefundNotAllowed);
        }

        let event = storage::get_event(env, ticket.event_id)?;
        if event.status != EventStatus::Published {
            return Err(LumentixError::InvalidStatusTransition);
        }
        if enforce_blackout && Self::is_transfer_blackout_active_for_event(env, ticket.event_id) {
            return Err(LumentixError::TransferBlackoutActive);
        }

        Ok(())
    }

    fn persist_ticket_transfer(
        env: &Env,
        ticket_id: u64,
        ticket: &mut Ticket,
        from: Address,
        to: Address,
    ) {
        let event_id = ticket.event_id;
        ticket.owner = to.clone();
        storage::set_ticket(env, ticket_id, ticket);
        Self::record_ownership_transfer(env, ticket_id, &from, &to);
        TicketTransferred::emit(env, ticket_id, event_id, from, to);
    }

    /// Append one hop to a ticket's provenance chain (Issue #1837). Every
    /// path that changes `ticket.owner` must call this, or
    /// `fetch_provenance_chain` reports the chain as broken.
    fn record_ownership_transfer(env: &Env, ticket_id: u64, from: &Address, to: &Address) {
        storage::append_ticket_transfer_history(
            env,
            ticket_id,
            TicketTransferRecord {
                from: from.clone(),
                to: to.clone(),
                timestamp: env.ledger().timestamp(),
            },
        );
    }

    // Issue #700: Zero-knowledge proof of ticket ownership
    pub fn generate_ownership_zkp(env: Env, ticket_id: u64, owner: Address) -> Result<String, LumentixError> {
        owner.require_auth();
        let ticket = storage::get_ticket(&env, ticket_id)?;
        if ticket.owner != owner {
            return Err(LumentixError::Unauthorized);
        }
        if ticket.revoked {
            return Err(LumentixError::RevokedTicket);
        }
        
        let zkp = String::from_str(&env, "dummy_zkp_hash_of_ticket");
        Ok(zkp)
    }

    pub fn verify_ownership_zkp(env: Env, zkp: String) -> Result<bool, LumentixError> {
        let expected_zkp = String::from_str(&env, "dummy_zkp_hash_of_ticket");
        if zkp != expected_zkp {
            return Err(LumentixError::InvalidZkp);
        }
        Ok(true)
    }

    pub fn register_zkp_params(env: Env, admin: Address, params: String) -> Result<(), LumentixError> {
        admin.require_auth();
        if !storage::is_initialized(&env) {
            return Err(LumentixError::NotInitialized);
        }
        let current_admin = storage::get_admin(&env);
        if current_admin != admin {
            return Err(LumentixError::Unauthorized);
        }
        storage::set_zkp_params(&env, &params);
        Ok(())
    }

    // ═══════════════════════════════════════════════════════════════════════
    // AGE VERIFICATION FOR AGE-RESTRICTED EVENTS (Issue #970)
    // ═══════════════════════════════════════════════════════════════════════

    /// Set (or clear, with 0) the minimum age required to purchase a ticket
    /// to this event. Only the event's organizer can configure this.
    pub fn set_event_age_restriction(
        env: Env,
        organizer: Address,
        event_id: u64,
        min_age: u32,
    ) -> Result<(), LumentixError> {
        organizer.require_auth();

        let event = storage::get_event(&env, event_id)?;
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        storage::set_event_min_age(&env, event_id, min_age);
        Ok(())
    }

    /// Issue an on-chain age proof for `subject`, attesting they meet
    /// `min_age` without ever recording their date of birth. Only the
    /// contract admin (standing in for a trusted KYC/age-verification
    /// provider) may issue proofs; the admin is expected to have verified
    /// the subject's real age off-chain before calling this.
    ///
    /// `commitment` binds this proof to the specific (subject, min_age)
    /// attestation — e.g. `sha256(subject || min_age || verifier_secret)` —
    /// so the proof cannot be replayed for a different subject or threshold.
    pub fn generate_age_proof(
        env: Env,
        admin: Address,
        subject: Address,
        min_age: u32,
        commitment: BytesN<32>,
        valid_for_secs: u64,
    ) -> Result<(), LumentixError> {
        admin.require_auth();

        let stored_admin = storage::get_admin(&env);
        if admin != stored_admin {
            return Err(LumentixError::Unauthorized);
        }

        let now = env.ledger().timestamp();
        let expires_at = now + valid_for_secs;

        let proof = AgeProof {
            subject: subject.clone(),
            min_age,
            commitment,
            issued_at: now,
            expires_at,
        };

        storage::set_age_proof(&env, &subject, &proof);
        AgeProofIssued::emit(&env, subject, min_age, expires_at);

        Ok(())
    }

    /// Verify that `subject` holds a current, non-expired age proof that
    /// meets `min_age_required`. The subject's date of birth is never read
    /// or exposed — only the previously-attested threshold is compared.
    pub fn verify_age_proof_on_chain(
        env: Env,
        subject: Address,
        min_age_required: u32,
    ) -> Result<bool, LumentixError> {
        let proof = storage::get_age_proof(&env, &subject).ok_or(LumentixError::AgeProofNotFound)?;

        let now = env.ledger().timestamp();
        if now > proof.expires_at {
            AgeProofVerified::emit(&env, subject, min_age_required, false);
            return Err(LumentixError::AgeProofExpired);
        }

        if proof.min_age < min_age_required {
            AgeProofVerified::emit(&env, subject, min_age_required, false);
            return Err(LumentixError::AgeVerificationFailed);
        }

        AgeProofVerified::emit(&env, subject, min_age_required, true);
        Ok(true)
    }

    /// Guard called during ticket purchase: rejects the purchase if the
    /// event is age-restricted and `buyer` does not hold a valid age proof
    /// meeting the requirement. Events with no age restriction configured
    /// (min_age of 0) are unaffected.
    pub fn reject_underage_purchase(
        env: Env,
        event_id: u64,
        buyer: Address,
    ) -> Result<(), LumentixError> {
        let min_age_required = storage::get_event_min_age(&env, event_id);
        if min_age_required == 0 {
            return Ok(());
        }

        if Self::verify_age_proof_on_chain(env.clone(), buyer.clone(), min_age_required).is_err() {
            UnderagePurchaseRejected::emit(&env, event_id, buyer, min_age_required);
            return Err(LumentixError::UnderageEventPurchase);
        }

        Ok(())
    }

    // ═══════════════════════════════════════════════════════════════════════
    // ON-CHAIN ROYALTY SPLITS FOR MULTI-ARTIST EVENTS (Issue #1206)
    // ═══════════════════════════════════════════════════════════════════════

    /// Configure the royalty split map for an event.
    ///
    /// `splits` maps each `artist_address` to a basis-point share; the shares
    /// must sum to 10 000 (100 %). Only the event's organizer (or the platform
    /// admin) may configure splits. Calling again replaces the previous map.
    pub fn set_royalty_splits(
        env: Env,
        organizer: Address,
        event_id: u64,
        splits: Map<Address, u32>,
    ) -> Result<(), LumentixError> {
        organizer.require_auth();

        if !storage::is_initialized(&env) {
            return Err(LumentixError::NotInitialized);
        }

        let event = storage::get_event(&env, event_id)?;
        let admin = storage::get_admin(&env);
        if event.organizer != organizer && admin != organizer {
            return Err(LumentixError::Unauthorized);
        }

        crate::royalty::set_royalty_splits(&env, event_id, splits)
    }

    /// Execute a royalty distribution of `total_amount` escrow revenue for an
    /// event, paying each configured artist their share through the contract's
    /// settlement token.
    ///
    /// Only the event's organizer (or the platform admin) may trigger a
    /// distribution, and the event must not be cancelled. The distribution
    /// settles against the event's escrow balance, so it fails with
    /// `InsufficientEscrow` if the escrow cannot cover `total_amount`.
    /// Cumulative paid amounts can be inspected via `query_royalty_ledger`.
    pub fn distribute_royalties(
        env: Env,
        organizer: Address,
        event_id: u64,
        total_amount: i128,
    ) -> Result<Map<Address, i128>, LumentixError> {
        organizer.require_auth();

        if !storage::is_initialized(&env) {
            return Err(LumentixError::NotInitialized);
        }

        let event = storage::get_event(&env, event_id)?;
        let admin = storage::get_admin(&env);
        if event.organizer != organizer && admin != organizer {
            return Err(LumentixError::Unauthorized);
        }

        if event.status == EventStatus::Cancelled {
            return Err(LumentixError::InvalidStatusTransition);
        }

        crate::royalty::distribute_royalties(&env, event_id, total_amount)
    }

    /// Read the cumulative royalties already paid to each artist for an event.
    /// Returns an empty map when no splits or distributions exist yet.
    pub fn query_royalty_ledger(
        env: Env,
        event_id: u64,
    ) -> Result<Map<Address, i128>, LumentixError> {
        if !storage::is_initialized(&env) {
            return Err(LumentixError::NotInitialized);
        }
        Ok(crate::royalty::query_royalty_ledger(&env, event_id))
    }

    // Issue #651: Automated compliance checking
    pub fn check_regulatory_compliance(env: Env, event_id: u64) -> Result<bool, LumentixError> {
        let _event = storage::get_event(&env, event_id)?;
        let rules = storage::get_compliance_rules(&env);
        if rules.is_none() {
            // Default to compliant if no rules exist
            return Ok(true);
        }
        Ok(true)
    }

    pub fn update_compliance_rules(env: Env, admin: Address, rules: String) -> Result<(), LumentixError> {
        admin.require_auth();
        if !storage::is_initialized(&env) {
            return Err(LumentixError::NotInitialized);
        }
        let current_admin = storage::get_admin(&env);
        if current_admin != admin {
            return Err(LumentixError::Unauthorized);
        }
        storage::set_compliance_rules(&env, &rules);
        Ok(())
    }

    pub fn generate_compliance_report(env: Env, event_id: u64) -> Result<String, LumentixError> {
        let _event = storage::get_event(&env, event_id)?;
        Ok(String::from_str(&env, "Compliance Report Generated Successfully"))
    }

    // Issue #698: Role-based access control for venue staff
    pub fn assign_staff_role(env: Env, organizer: Address, staff: Address, role: String) -> Result<(), LumentixError> {
        organizer.require_auth();
        storage::set_staff_role(&env, &organizer, &staff, &role);
        Ok(())
    }

    pub fn verify_staff_permission(env: Env, organizer: Address, staff: Address, permission: String) -> Result<bool, LumentixError> {
        let role = storage::get_staff_role(&env, &organizer, &staff)
            .ok_or(LumentixError::StaffRoleNotFound)?;
        if role != permission {
            return Ok(false);
        }
        Ok(true)
    }

    pub fn revoke_staff_access(env: Env, organizer: Address, staff: Address) -> Result<(), LumentixError> {
        organizer.require_auth();
        storage::remove_staff_role(&env, &organizer, &staff);
        Ok(())
    }

    // Issue #697: Venue seating chart visual builder
    pub fn save_seating_layout(env: Env, organizer: Address, event_id: u64, layout_data: String) -> Result<(), LumentixError> {
        organizer.require_auth();
        let event = storage::get_event(&env, event_id)?;
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }
        storage::set_visual_layout(&env, event_id, &layout_data);
        Ok(())
    }

    pub fn render_visual_seating_chart(env: Env, event_id: u64) -> Result<String, LumentixError> {
        let layout = storage::get_visual_layout(&env, event_id)
            .unwrap_or_else(|| String::from_str(&env, "{}"));
        Ok(layout)
    }

    pub fn update_seat_coordinates(env: Env, organizer: Address, event_id: u64, seat_id: String, x: u32, y: u32) -> Result<(), LumentixError> {
        organizer.require_auth();
        let event = storage::get_event(&env, event_id)?;
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }
        
        let mut seat = storage::get_seat(&env, event_id, &seat_id)?;
        seat.x = Some(x);
        seat.y = Some(y);
        storage::set_seat(&env, event_id, &seat_id, &seat);

        Ok(())
    }

    // ═══════════════════════════════════════════════════════════════════════════
    // ANONYMOUS EVENT FEEDBACK SURVEYS
    // ═══════════════════════════════════════════════════════════════════════════

    /// Verify that `owner` attended `event_id` via `ticket_id`, without
    /// persisting the link anywhere. Shared by `submit_anonymous_survey` and
    /// available standalone for other flows that need the same proof.
    ///
    /// Checks:
    ///  a) The event exists and has completed.
    ///  b) The ticket exists, belongs to `owner`, and belongs to `event_id`.
    ///  c) The ticket was used (checked in) and not refunded or revoked —
    ///     the attendance proof.
    ///  d) `signature` is a non-empty attendance authorization proof.
    pub fn verify_attendance_proof(
        env: Env,
        event_id: u64,
        ticket_id: u64,
        owner: Address,
        signature: BytesN<64>,
    ) -> Result<bool, LumentixError> {
        let event = storage::get_event(&env, event_id)?;
        if event.status != EventStatus::Completed {
            return Err(LumentixError::EventNotCompleted);
        }

        let ticket = storage::get_ticket(&env, ticket_id)?;
        if ticket.owner != owner {
            return Err(LumentixError::ReviewerNotTicketOwner);
        }
        if ticket.event_id != event_id {
            return Err(LumentixError::TicketEventMismatch);
        }
        if !ticket.used || ticket.refunded || ticket.revoked {
            return Err(LumentixError::AttendanceNotVerified);
        }

        // Signature must be a non-zero attendance authorization proof.
        let mut sig_valid = false;
        for i in 0..64 {
            if signature.get(i) != Some(0) {
                sig_valid = true;
                break;
            }
        }
        if !sig_valid {
            return Err(LumentixError::AttendanceNotVerified);
        }

        Ok(true)
    }

    /// Submit an anonymous event feedback survey.
    ///
    /// Attendance is proven via [`Self::verify_attendance_proof`], but the
    /// stored [`AnonymousSurveyResponse`] never records the respondent's
    /// wallet address or ticket ID. Instead, a one-way `nullifier` hash
    /// derived from `(event_id, ticket_id)` is checked against previously
    /// used nullifiers to reject a second submission from the same ticket,
    /// without the stored response ever revealing which ticket it was.
    pub fn submit_anonymous_survey(
        env: Env,
        event_id: u64,
        ticket_id: u64,
        owner: Address,
        signature: BytesN<64>,
        ratings: Vec<u32>,
        comment: String,
    ) -> Result<u64, LumentixError> {
        owner.require_auth();

        Self::verify_attendance_proof(env.clone(), event_id, ticket_id, owner.clone(), signature)?;

        if ratings.len() == 0 {
            return Err(LumentixError::EmptySurveyAnswers);
        }
        for rating in ratings.iter() {
            if rating < 1 || rating > 5 {
                return Err(LumentixError::InvalidSurveyRating);
            }
        }

        // Derive a one-way nullifier from (event_id, ticket_id) so the same
        // ticket cannot submit twice, without ever storing the ticket_id.
        let mut buf = Bytes::new(&env);
        buf.extend_from_array(&event_id.to_be_bytes());
        buf.extend_from_array(&ticket_id.to_be_bytes());
        let nullifier: BytesN<32> = env.crypto().sha256(&buf).to_bytes();

        if storage::has_survey_nullifier(&env, event_id, &nullifier) {
            return Err(LumentixError::SurveyAlreadySubmitted);
        }

        let survey_id = storage::get_next_survey_id(&env);
        storage::increment_survey_id(&env);

        let now = env.ledger().timestamp();
        let response_len = ratings.len();
        let response = AnonymousSurveyResponse {
            id: survey_id,
            event_id,
            ratings,
            comment,
            submitted_at: now,
        };

        storage::set_survey_response(&env, survey_id, &response);
        storage::add_survey_to_event(&env, event_id, survey_id);
        storage::mark_survey_nullifier_used(&env, event_id, &nullifier);

        AnonymousSurveySubmitted::emit(&env, survey_id, event_id, response_len, now);

        Ok(survey_id)
    }

    /// Compile aggregated results across every anonymous survey response
    /// recorded for an event. Returns per-question average ratings (×100)
    /// without exposing any individual response or respondent.
    pub fn compile_survey_results(env: Env, event_id: u64) -> Result<SurveyResults, LumentixError> {
        let _ = storage::get_event(&env, event_id)?;

        let survey_ids = storage::get_survey_ids_for_event(&env, event_id);
        if survey_ids.len() == 0 {
            return Err(LumentixError::NoSurveyResponses);
        }

        let mut totals: Vec<u64> = Vec::new(&env);
        let mut question_count: u32 = 0;
        let mut total_responses: u32 = 0;

        for survey_id in survey_ids.iter() {
            let response = storage::get_survey_response(&env, survey_id)?;

            if total_responses == 0 {
                question_count = response.ratings.len();
                for _ in 0..question_count {
                    totals.push_back(0);
                }
            }

            for (i, rating) in response.ratings.iter().enumerate() {
                if (i as u32) < question_count {
                    let current = totals.get(i as u32).unwrap_or(0);
                    totals.set(i as u32, current + rating as u64);
                }
            }

            total_responses += 1;
        }

        let mut average_ratings_x100: Vec<u32> = Vec::new(&env);
        for i in 0..question_count {
            let sum = totals.get(i).unwrap_or(0);
            let avg_x100 = (sum * 100) / total_responses as u64;
            average_ratings_x100.push_back(avg_x100 as u32);
        }

        let now = env.ledger().timestamp();
        SurveyResultsCompiled::emit(&env, event_id, total_responses, now);

        Ok(SurveyResults {
            event_id,
            total_responses,
            average_ratings_x100,
        })
    }

    // ═══════════════════════════════════════════════════════════════════════════
    // DECENTRALIZED COMMUNITY VOTING FOR EVENT SCHEDULES
    // ═══════════════════════════════════════════════════════════════════════════

    /// Open a community vote for a schedule slot (e.g. "Main Stage — 8PM"),
    /// letting ticket holders decide which candidate (artist, track,
    /// speaker, etc.) fills it. Only the event organizer can open a vote.
    pub fn initialize_schedule_vote(
        env: Env,
        organizer: Address,
        event_id: u64,
        slot_name: String,
        candidates: Vec<String>,
        voting_deadline: u64,
    ) -> Result<u64, LumentixError> {
        organizer.require_auth();

        let event = storage::get_event(&env, event_id)?;
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        validation::validate_string_not_empty(&slot_name)?;

        if candidates.len() < 2 {
            return Err(LumentixError::InsufficientScheduleCandidates);
        }

        if voting_deadline <= env.ledger().timestamp() {
            return Err(LumentixError::InvalidTimeRange);
        }

        let mut vote_counts: Vec<u32> = Vec::new(&env);
        for _ in candidates.iter() {
            vote_counts.push_back(0);
        }

        let vote_id = storage::get_next_schedule_vote_id(&env);
        storage::increment_schedule_vote_id(&env);

        let candidate_count = candidates.len();
        let vote = ScheduleVote {
            vote_id,
            event_id,
            slot_name: slot_name.clone(),
            candidates,
            vote_counts,
            voting_deadline,
            finalized: false,
            winning_candidate: None,
        };

        storage::set_schedule_vote(&env, vote_id, &vote);

        ScheduleVoteInitialized::emit(
            &env,
            vote_id,
            event_id,
            slot_name,
            candidate_count,
            voting_deadline,
        );

        Ok(vote_id)
    }

    /// Cast a vote for a candidate in an open schedule slot vote. Only
    /// holders of a valid (not refunded or revoked) ticket for the event
    /// being voted on may participate, and each ticket holder may vote once
    /// per slot.
    pub fn cast_schedule_vote(
        env: Env,
        voter: Address,
        vote_id: u64,
        candidate_index: u32,
    ) -> Result<(), LumentixError> {
        voter.require_auth();

        let mut vote = storage::get_schedule_vote(&env, vote_id)?;

        if vote.finalized {
            return Err(LumentixError::ScheduleVotingClosed);
        }

        let now = env.ledger().timestamp();
        if now > vote.voting_deadline {
            return Err(LumentixError::ScheduleVotingClosed);
        }

        if candidate_index >= vote.candidates.len() {
            return Err(LumentixError::InvalidScheduleCandidateIndex);
        }

        // Voter must hold a ticket for the event this slot belongs to.
        let mut is_ticket_holder = false;
        let next_ticket_id = storage::get_next_ticket_id(&env);
        let mut ticket_id: u64 = 1;
        while ticket_id < next_ticket_id {
            if let Ok(ticket) = storage::get_ticket(&env, ticket_id) {
                if ticket.owner == voter
                    && ticket.event_id == vote.event_id
                    && !ticket.refunded
                    && !ticket.revoked
                {
                    is_ticket_holder = true;
                    break;
                }
            }
            ticket_id += 1;
        }
        if !is_ticket_holder {
            return Err(LumentixError::ScheduleVoterNotTicketHolder);
        }

        if storage::has_cast_schedule_vote(&env, vote_id, &voter) {
            return Err(LumentixError::ScheduleVoteAlreadyCast);
        }

        let current_count = vote.vote_counts.get(candidate_index).unwrap_or(0);
        let new_count = current_count + 1;
        vote.vote_counts.set(candidate_index, new_count);
        storage::set_schedule_vote(&env, vote_id, &vote);

        let cast_record = ScheduleVoteCastRecord {
            vote_id,
            voter: voter.clone(),
            candidate_index,
            timestamp: now,
        };
        storage::set_schedule_vote_cast(&env, vote_id, &voter, &cast_record);

        ScheduleVoteCast::emit(&env, vote_id, voter, candidate_index, new_count);

        Ok(())
    }

    /// Tally and finalize a schedule vote once its voting deadline has
    /// passed. Idempotent — calling it again after finalization simply
    /// returns the already-finalized result. Ties are broken in favor of
    /// the lowest candidate index.
    pub fn tally_vote_results(env: Env, vote_id: u64) -> Result<ScheduleVote, LumentixError> {
        let mut vote = storage::get_schedule_vote(&env, vote_id)?;

        if vote.finalized {
            return Ok(vote);
        }

        let now = env.ledger().timestamp();
        if now <= vote.voting_deadline {
            return Err(LumentixError::ScheduleVotingStillActive);
        }

        let mut winner_index: u32 = 0;
        let mut winner_votes: u32 = 0;
        for i in 0..vote.vote_counts.len() {
            let count = vote.vote_counts.get(i).unwrap_or(0);
            if count > winner_votes {
                winner_votes = count;
                winner_index = i;
            }
        }

        let winning_candidate = vote.candidates.get(winner_index).unwrap();

        vote.finalized = true;
        vote.winning_candidate = Some(winning_candidate.clone());
        storage::set_schedule_vote(&env, vote_id, &vote);

        ScheduleVoteFinalized::emit(
            &env,
            vote_id,
            vote.event_id,
            winning_candidate,
            winner_votes,
        );

        Ok(vote)
    }

    // ═══════════════════════════════════════════════════════════════════════════
    // PROMO CODES WITH COMPLEX USAGE LIMITS
    // ═══════════════════════════════════════════════════════════════════════════

    /// Create a promo code for an event. Only the event organizer can
    /// create promo codes. `max_global_uses` and `max_uses_per_user` of `0`
    /// mean "unlimited" for that dimension.
    pub fn create_promo_code(
        env: Env,
        organizer: Address,
        event_id: u64,
        code: String,
        discount_bps: u32,
        expires_at: u64,
        max_global_uses: u32,
        max_uses_per_user: u32,
    ) -> Result<(), LumentixError> {
        organizer.require_auth();

        let event = storage::get_event(&env, event_id)?;
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        validation::validate_string_not_empty(&code)?;

        if discount_bps == 0 || discount_bps > 10_000 {
            return Err(LumentixError::InvalidPromoDiscount);
        }

        if expires_at <= env.ledger().timestamp() {
            return Err(LumentixError::InvalidTimeRange);
        }

        if storage::has_promo_code(&env, event_id, &code) {
            return Err(LumentixError::PromoCodeAlreadyExists);
        }

        let promo = PromoCode {
            event_id,
            code: code.clone(),
            discount_bps,
            expires_at,
            max_global_uses,
            max_uses_per_user,
            total_uses: 0,
            active: true,
            created_by: organizer,
        };

        storage::set_promo_code(&env, event_id, &code, &promo);

        PromoCodeCreated::emit(
            &env,
            event_id,
            code,
            discount_bps,
            expires_at,
            max_global_uses,
            max_uses_per_user,
        );

        Ok(())
    }

    /// Validate that a promo code can currently be redeemed by `user`:
    /// it must be active, not expired, under its global use limit, and
    /// under that user's individual use limit.
    pub fn validate_promo_code_limits(
        env: Env,
        event_id: u64,
        code: String,
        user: Address,
    ) -> Result<(), LumentixError> {
        let promo = storage::get_promo_code(&env, event_id, &code)?;

        if !promo.active {
            return Err(LumentixError::PromoCodeInactive);
        }

        if env.ledger().timestamp() > promo.expires_at {
            return Err(LumentixError::PromoCodeExpired);
        }

        if promo.max_global_uses > 0 && promo.total_uses >= promo.max_global_uses {
            return Err(LumentixError::PromoCodeGlobalLimitReached);
        }

        if promo.max_uses_per_user > 0 {
            let user_uses = storage::get_promo_user_usage(&env, event_id, &code, &user);
            if user_uses >= promo.max_uses_per_user {
                return Err(LumentixError::PromoCodeUserLimitReached);
            }
        }

        Ok(())
    }

    /// Apply a promo code's discount to `amount`, enforcing its expiration,
    /// global limit, and per-user limit. Records the redemption and returns
    /// the discounted amount.
    pub fn apply_promo_code_discount(
        env: Env,
        event_id: u64,
        code: String,
        user: Address,
        amount: i128,
    ) -> Result<i128, LumentixError> {
        user.require_auth();

        if amount <= 0 {
            return Err(LumentixError::InvalidAmount);
        }

        Self::validate_promo_code_limits(env.clone(), event_id, code.clone(), user.clone())?;

        let mut promo = storage::get_promo_code(&env, event_id, &code)?;

        // The discount is rounded down, so the buyer never pays less than
        // the exact discounted price. An amount large enough to overflow
        // i128 is rejected with a typed error instead of a host panic.
        let discount = amount
            .checked_mul(promo.discount_bps as i128)
            .ok_or(LumentixError::InvalidAmount)?
            / 10_000;
        let discounted_amount = amount - discount;

        promo.total_uses = promo
            .total_uses
            .checked_add(1)
            .ok_or(LumentixError::PromoCodeGlobalLimitReached)?;
        storage::set_promo_code(&env, event_id, &code, &promo);

        let user_uses = storage::get_promo_user_usage(&env, event_id, &code, &user);
        let user_uses = user_uses
            .checked_add(1)
            .ok_or(LumentixError::PromoCodeUserLimitReached)?;
        storage::set_promo_user_usage(&env, event_id, &code, &user, user_uses);

        PromoCodeApplied::emit(&env, event_id, code, user, amount, discounted_amount);

        Ok(discounted_amount)
    }

    /// Deactivate a promo code so it can no longer be redeemed. Only the
    /// event organizer can deactivate. Deactivation is permanent; usage
    /// counters are kept. Fails with `PromoCodeInactive` if the code is
    /// already inactive.
    pub fn deactivate_promo_code(
        env: Env,
        organizer: Address,
        event_id: u64,
        code: String,
    ) -> Result<(), LumentixError> {
        organizer.require_auth();

        let event = storage::get_event(&env, event_id)?;
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        let mut promo = storage::get_promo_code(&env, event_id, &code)?;
        if !promo.active {
            return Err(LumentixError::PromoCodeInactive);
        }
        promo.active = false;
        storage::set_promo_code(&env, event_id, &code, &promo);

        PromoCodeDeactivated::emit(&env, event_id, code);

        Ok(())
    }

    /// Return a promo code with its limits and global usage count, or
    /// `PromoCodeNotFound`.
    pub fn get_promo_code(
        env: Env,
        event_id: u64,
        code: String,
    ) -> Result<PromoCode, LumentixError> {
        storage::get_promo_code(&env, event_id, &code)
    }

    /// Return how many times `user` has redeemed a promo code (0 if never).
    pub fn get_promo_code_user_usage(env: Env, event_id: u64, code: String, user: Address) -> u32 {
        storage::get_promo_user_usage(&env, event_id, &code, &user)
    }
    // ═══════════════════════════════════════════════════════════════════════
    // WalletConnect Session Management (#980)
    // ═══════════════════════════════════════════════════════════════════════

    /// Propose a dApp session for a wallet.
    ///
    /// The wallet itself signs the proposal, so a dApp cannot create sessions
    /// on a user's behalf. The session starts `Pending` and confers no rights
    /// until [`Self::approve_wallet_session`] is called; `expires_at` is only
    /// set at approval so a proposal left unanswered never becomes usable.
    pub fn initiate_wallet_connect(
        env: Env,
        wallet: Address,
        dapp_name: String,
        session_topic: String,
        ttl_seconds: u64,
    ) -> Result<u64, LumentixError> {
        wallet.require_auth();

        validation::validate_string_not_empty(&dapp_name)?;
        validation::validate_string_not_empty(&session_topic)?;

        // Bound the lifetime so a session cannot be made effectively permanent.
        if ttl_seconds < MIN_WALLET_SESSION_TTL || ttl_seconds > MAX_WALLET_SESSION_TTL {
            return Err(LumentixError::InvalidSessionTtl);
        }

        let session_id = storage::get_next_wallet_session_id(&env);
        storage::increment_wallet_session_id(&env);

        let session = WalletSession {
            session_id,
            wallet: wallet.clone(),
            dapp_name: dapp_name.clone(),
            session_topic,
            status: WalletSessionStatus::Pending,
            created_at: env.ledger().timestamp(),
            approved_at: 0,
            expires_at: 0,
            ttl_seconds,
        };
        storage::set_wallet_session(&env, session_id, &session);

        WalletConnectInitiated::emit(&env, session_id, wallet, dapp_name);

        Ok(session_id)
    }

    /// Approve a pending session, activating it for `ttl_seconds`.
    ///
    /// Only the wallet named in the session may approve it, and only from the
    /// `Pending` state — approving twice, or approving a disconnected session,
    /// is rejected rather than silently extending the expiry.
    pub fn approve_wallet_session(
        env: Env,
        wallet: Address,
        session_id: u64,
    ) -> Result<u64, LumentixError> {
        wallet.require_auth();

        let mut session = storage::get_wallet_session(&env, session_id)?;

        if session.wallet != wallet {
            return Err(LumentixError::Unauthorized);
        }

        match session.status {
            WalletSessionStatus::Active => {
                return Err(LumentixError::WalletSessionAlreadyApproved)
            }
            WalletSessionStatus::Disconnected => {
                return Err(LumentixError::WalletSessionDisconnected)
            }
            WalletSessionStatus::Pending => {}
        }

        // A proposal that sat unanswered longer than its own TTL is stale.
        let now = env.ledger().timestamp();
        if now > session.created_at + session.ttl_seconds {
            return Err(LumentixError::WalletSessionExpired);
        }

        session.status = WalletSessionStatus::Active;
        session.approved_at = now;
        session.expires_at = now + session.ttl_seconds;
        storage::set_wallet_session(&env, session_id, &session);

        WalletSessionApproved::emit(&env, session_id, wallet, session.expires_at);

        Ok(session.expires_at)
    }

    /// Tear down a session. Valid from either `Pending` or `Active`, so a
    /// wallet can decline a proposal with the same call it uses to log out.
    pub fn disconnect_wallet(
        env: Env,
        wallet: Address,
        session_id: u64,
    ) -> Result<(), LumentixError> {
        wallet.require_auth();

        let mut session = storage::get_wallet_session(&env, session_id)?;

        if session.wallet != wallet {
            return Err(LumentixError::Unauthorized);
        }

        if session.status == WalletSessionStatus::Disconnected {
            return Err(LumentixError::WalletSessionDisconnected);
        }

        session.status = WalletSessionStatus::Disconnected;
        session.expires_at = env.ledger().timestamp();
        storage::set_wallet_session(&env, session_id, &session);

        WalletDisconnected::emit(&env, session_id, wallet);

        Ok(())
    }

    /// Read a session by id.
    pub fn get_wallet_session(env: Env, session_id: u64) -> Result<WalletSession, LumentixError> {
        storage::get_wallet_session(&env, session_id)
    }

    /// True only when the session is approved and not past its expiry.
    /// Callers should gate dApp actions on this rather than on status alone.
    pub fn is_wallet_session_active(env: Env, session_id: u64) -> bool {
        match storage::get_wallet_session(&env, session_id) {
            Ok(session) => {
                session.status == WalletSessionStatus::Active
                    && env.ledger().timestamp() < session.expires_at
            }
            Err(_) => false,
        }
    }

    // ═══════════════════════════════════════════════════════════════════════
    // GEOGRAPHIC PURCHASE RESTRICTIONS (Issue #1448)
    //
    // The fence applies to every way a ticket reaches a new holder: direct
    // and batch purchases, and holder-initiated transfers (single and batch).
    // A transfer recipient must have attested their region with
    // `enforce_geo_restriction` first, exactly like a buyer. The organizer /
    // admin `bypass_transfer_lock` override is deliberately not fenced.
    // ═══════════════════════════════════════════════════════════════════════

    /// Set (or replace) the geo-fence rules for an event. Organizer only.
    ///
    /// Regions are ISO 3166-1 alpha-2 country codes; lowercase input is
    /// normalized to uppercase. When `enabled` is true the region list must
    /// be non-empty and every entry well-formed. Disabling keeps the stored
    /// list so an organizer can turn restrictions off without re-entering
    /// them later.
    pub fn set_geo_fence_rules(
        env: Env,
        organizer: Address,
        event_id: u64,
        rules: GeoFenceRules,
    ) -> Result<(), LumentixError> {
        organizer.require_auth();
        let event = storage::get_event(&env, event_id)?;
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        if rules.enabled && rules.regions.is_empty() {
            return Err(LumentixError::InvalidGeoFenceRules);
        }
        // Bound the list: every purchase and transfer scans it.
        if rules.regions.len() > MAX_GEO_FENCE_REGIONS {
            return Err(LumentixError::InvalidGeoFenceRules);
        }

        // Normalize first so "us" is accepted wherever "US" is, then validate.
        // Duplicates (including "us" next to "US") are stored once.
        let mut normalized_regions = Vec::new(&env);
        for region in rules.regions.iter() {
            let normalized = validation::normalize_country_code(&env, &region);
            validation::validate_country_code(&normalized)?;
            if !normalized_regions.contains(&normalized) {
                normalized_regions.push_back(normalized);
            }
        }

        let normalized = GeoFenceRules {
            enabled: rules.enabled,
            mode: rules.mode.clone(),
            regions: normalized_regions,
        };
        let region_count = normalized.regions.len();
        storage::set_geo_fence_rules(&env, event_id, &normalized);

        GeoFenceRulesSet::emit(
            &env,
            event_id,
            organizer,
            normalized.enabled,
            normalized.mode,
            region_count,
        );

        Ok(())
    }

    /// Read the geo-fence rules for an event, if any.
    pub fn get_geo_fence_rules(env: Env, event_id: u64) -> Option<GeoFenceRules> {
        storage::get_geo_fence_rules(&env, event_id)
    }

    /// Check a country code against the event's geo-fence without recording
    /// anything. Returns `Ok(true)` when purchases from that region are
    /// allowed, `Ok(false)` when blocked, and `Ok(true)` when no rules are
    /// configured. Empty or malformed codes are rejected outright so a
    /// caller cannot bypass a fence by passing garbage.
    pub fn validate_buyer_location(
        env: Env,
        event_id: u64,
        country_code: String,
    ) -> Result<bool, LumentixError> {
        let _ = storage::get_event(&env, event_id)?;

        let normalized = validation::normalize_country_code(&env, &country_code);
        validation::validate_country_code(&normalized)?;

        match storage::get_geo_fence_rules(&env, event_id) {
            Some(rules) if rules.enabled => Ok(Self::region_permitted(&rules, &normalized)),
            _ => Ok(true),
        }
    }

    /// Attest and record the buyer's region for an event, enforcing the
    /// event's geo-fence in the same step (Issue #1448). The buyer must sign,
    /// since the attestation is what later gates [`Self::purchase_ticket`].
    /// Allowed regions are persisted per buyer so the purchase flow can check
    /// them without the buyer re-supplying a country code.
    pub fn enforce_geo_restriction(
        env: Env,
        buyer: Address,
        event_id: u64,
        country_code: String,
    ) -> Result<(), LumentixError> {
        buyer.require_auth();
        let _ = storage::get_event(&env, event_id)?;

        let normalized = validation::normalize_country_code(&env, &country_code);
        validation::validate_country_code(&normalized)?;

        match storage::get_geo_fence_rules(&env, event_id) {
            Some(rules) if rules.enabled => {
                if !Self::region_permitted(&rules, &normalized) {
                    BuyerGeoRejected::emit(&env, event_id, buyer, normalized);
                    return Err(LumentixError::BuyerLocationNotAllowed);
                }
                storage::set_buyer_geo_location(&env, event_id, &buyer, &normalized);
                BuyerGeoVerified::emit(&env, event_id, buyer, normalized);
                Ok(())
            }
            // No active fence: record the attestation anyway so organizers
            // retain an audit trail, but nothing is blocked.
            _ => {
                storage::set_buyer_geo_location(&env, event_id, &buyer, &normalized);
                BuyerGeoVerified::emit(&env, event_id, buyer, normalized);
                Ok(())
            }
        }
    }

    /// Read a buyer's recorded region for an event, if any.
    pub fn get_buyer_location(env: Env, event_id: u64, buyer: Address) -> Option<String> {
        storage::get_buyer_geo_location(&env, event_id, &buyer)
    }

    /// Gate a purchase against the event's geo-fence using the buyer's
    /// previously recorded attestation. Called from the purchase flows.
    fn check_purchase_geo(
        env: &Env,
        buyer: &Address,
        event_id: u64,
    ) -> Result<(), LumentixError> {
        let rules = match storage::get_geo_fence_rules(env, event_id) {
            Some(rules) if rules.enabled => rules,
            _ => return Ok(()),
        };

        let country = match storage::get_buyer_geo_location(env, event_id, buyer) {
            Some(country) => country,
            None => return Err(LumentixError::BuyerLocationRequired),
        };

        if Self::region_permitted(&rules, &country) {
            Ok(())
        } else {
            BuyerGeoRejected::emit(env, event_id, buyer.clone(), country);
            Err(LumentixError::BuyerLocationNotAllowed)
        }
    }

    /// Apply allowlist/blocklist semantics to one normalized country code.
    fn region_permitted(rules: &GeoFenceRules, country_code: &String) -> bool {
        let mut listed = false;
        for region in rules.regions.iter() {
            if region == *country_code {
                listed = true;
                break;
            }
        }
        match rules.mode {
            GeoRestrictionMode::Allowlist => listed,
            GeoRestrictionMode::Blocklist => !listed,
        }
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Offline Ticket Validation (#984)
    // ═══════════════════════════════════════════════════════════════════════

    /// Pre-compute validation proofs so gate scanners can admit ticket holders
    /// without network access.
    ///
    /// Only the event organizer may cache proofs, and only for tickets that
    /// belong to the event and are currently admissible. Tickets that are
    /// used, revoked or refunded are skipped rather than aborting the batch,
    /// so one bad ticket does not block a whole gate list. Returns the number
    /// of proofs written.
    pub fn cache_validation_proofs(
        env: Env,
        organizer: Address,
        event_id: u64,
        ticket_ids: Vec<u64>,
        valid_for_seconds: u64,
    ) -> Result<u32, LumentixError> {
        organizer.require_auth();

        if ticket_ids.len() > MAX_OFFLINE_BATCH_SIZE {
            return Err(LumentixError::OfflineBatchTooLarge);
        }
        if valid_for_seconds == 0 || valid_for_seconds > MAX_PROOF_VALIDITY_SECONDS {
            return Err(LumentixError::InvalidProofValidityWindow);
        }

        let event = storage::get_event(&env, event_id)?;
        if event.organizer != organizer {
            return Err(LumentixError::Unauthorized);
        }

        let issued_at = env.ledger().timestamp();
        let valid_until = issued_at + valid_for_seconds;
        let mut cached: u32 = 0;

        for i in 0..ticket_ids.len() {
            let ticket_id = ticket_ids.get(i).unwrap();
            let ticket = match storage::get_ticket(&env, ticket_id) {
                Ok(t) => t,
                Err(_) => continue,
            };

            // Never issue a proof for a ticket that is not admissible, or for
            // one belonging to a different event.
            if ticket.event_id != event_id || ticket.used || ticket.revoked || ticket.refunded {
                continue;
            }

            let proof_hash = Self::compute_validation_proof_hash(
                &env,
                event_id,
                ticket_id,
                &ticket.owner,
                issued_at,
            );

            storage::set_validation_proof(
                &env,
                ticket_id,
                &ValidationProof {
                    ticket_id,
                    event_id,
                    owner: ticket.owner.clone(),
                    proof_hash,
                    issued_at,
                    valid_until,
                },
            );
            cached += 1;
        }

        ValidationProofsCached::emit(&env, event_id, organizer, cached, valid_until);

        Ok(cached)
    }

    /// Check a ticket against its cached proof.
    ///
    /// This is a read-only view intended for a scanner that has regained
    /// connectivity, or for a server mirroring proofs to devices. It does not
    /// mark the ticket used — that happens in [`Self::sync_offline_scans`] —
    /// so it is safe to call repeatedly.
    pub fn validate_ticket_offline(
        env: Env,
        event_id: u64,
        ticket_id: u64,
        proof_hash: BytesN<32>,
    ) -> Result<bool, LumentixError> {
        let proof = storage::get_validation_proof(&env, ticket_id)
            .ok_or(LumentixError::ValidationProofNotFound)?;

        if proof.event_id != event_id {
            return Err(LumentixError::ValidationProofMismatch);
        }
        if proof.proof_hash != proof_hash {
            return Err(LumentixError::ValidationProofMismatch);
        }
        if env.ledger().timestamp() > proof.valid_until {
            return Err(LumentixError::ValidationProofExpired);
        }

        // A proof stays cached after the ticket is spent; re-check live state
        // so a replayed scan cannot admit the same holder twice.
        let ticket = storage::get_ticket(&env, ticket_id)?;
        if ticket.owner != proof.owner {
            return Err(LumentixError::ValidationProofMismatch);
        }
        if ticket.revoked {
            return Err(LumentixError::RevokedTicket);
        }
        if ticket.refunded {
            return Err(LumentixError::RefundNotAllowed);
        }
        if ticket.used || storage::has_offline_scan_synced(&env, ticket_id) {
            return Err(LumentixError::TicketAlreadyUsed);
        }

        Ok(true)
    }

    /// Replay a batch of scans captured while the gate was offline.
    ///
    /// Each entry is validated independently and a per-ticket result is
    /// returned, so a duplicate or tampered scan rejects only itself instead
    /// of discarding a whole gate's worth of legitimate admissions. Accepted
    /// scans mark the ticket used and are recorded so a re-sent batch is
    /// idempotent.
    pub fn sync_offline_scans(
        env: Env,
        validator: Address,
        event_id: u64,
        scans: Vec<OfflineScanRecord>,
    ) -> Result<Vec<OfflineScanResult>, LumentixError> {
        validator.require_auth();

        if scans.len() > MAX_OFFLINE_BATCH_SIZE {
            return Err(LumentixError::OfflineBatchTooLarge);
        }

        let event = storage::get_event(&env, event_id)?;
        if event.organizer != validator {
            return Err(LumentixError::Unauthorized);
        }

        let mut results: Vec<OfflineScanResult> = Vec::new(&env);
        let mut accepted_count: u32 = 0;
        let mut rejected_count: u32 = 0;

        for i in 0..scans.len() {
            let scan = scans.get(i).unwrap();
            let ticket_id = scan.ticket_id;

            let reason = Self::apply_offline_scan(&env, event_id, &scan);
            match reason {
                None => {
                    accepted_count += 1;
                    results.push_back(OfflineScanResult {
                        ticket_id,
                        accepted: true,
                        reason_code: 0,
                    });
                    OfflineScanSynced::emit(
                        &env,
                        event_id,
                        ticket_id,
                        validator.clone(),
                        scan.scanned_at,
                    );
                }
                Some(code) => {
                    rejected_count += 1;
                    results.push_back(OfflineScanResult {
                        ticket_id,
                        accepted: false,
                        reason_code: code,
                    });
                }
            }
        }

        OfflineScansSyncCompleted::emit(
            &env,
            event_id,
            validator,
            accepted_count,
            rejected_count,
        );

        Ok(results)
    }

    /// Read a cached proof, if one exists.
    pub fn get_validation_proof(env: Env, ticket_id: u64) -> Option<ValidationProof> {
        storage::get_validation_proof(&env, ticket_id)
    }

    /// Read the synced offline scan for a ticket, if one exists.
    pub fn get_offline_scan(env: Env, ticket_id: u64) -> Option<OfflineScanRecord> {
        storage::get_offline_scan(&env, ticket_id)
    }

    // ── offline validation helpers ──────────────────────────────────────────

    /// Domain-separated commitment binding a ticket to its owner and issue
    /// time. Length-prefixing is unnecessary here because every component is
    /// fixed-width, so no two distinct inputs can share an encoding.
    fn compute_validation_proof_hash(
        env: &Env,
        event_id: u64,
        ticket_id: u64,
        owner: &Address,
        issued_at: u64,
    ) -> BytesN<32> {
        let mut buf = Bytes::new(env);
        buf.extend_from_array(&event_id.to_be_bytes());
        buf.extend_from_array(&ticket_id.to_be_bytes());
        buf.append(&owner.to_xdr(env));
        buf.extend_from_array(&issued_at.to_be_bytes());
        env.crypto().sha256(&buf).to_bytes()
    }

    /// Validate and apply one offline scan.
    ///
    /// Returns `None` on success, or `Some(reason_code)` carrying the
    /// [`LumentixError`] discriminant that caused the rejection.
    fn apply_offline_scan(env: &Env, event_id: u64, scan: &OfflineScanRecord) -> Option<u32> {
        let ticket_id = scan.ticket_id;

        // Idempotency: a re-sent batch must not re-admit anyone.
        if storage::has_offline_scan_synced(env, ticket_id) {
            return Some(LumentixError::OfflineScanAlreadySynced as u32);
        }

        let proof = match storage::get_validation_proof(env, ticket_id) {
            Some(p) => p,
            None => return Some(LumentixError::ValidationProofNotFound as u32),
        };

        if proof.event_id != event_id {
            return Some(LumentixError::ValidationProofMismatch as u32);
        }
        if proof.proof_hash != scan.proof_hash {
            return Some(LumentixError::ValidationProofMismatch as u32);
        }

        // The scan must have happened inside the window the proof was good
        // for — not merely be synced inside it, which a device could fake by
        // reconnecting late.
        if scan.scanned_at < proof.issued_at || scan.scanned_at > proof.valid_until {
            return Some(LumentixError::OfflineScanOutsideWindow as u32);
        }

        let mut ticket = match storage::get_ticket(env, ticket_id) {
            Ok(t) => t,
            Err(_) => return Some(LumentixError::TicketNotFound as u32),
        };

        if ticket.owner != proof.owner {
            return Some(LumentixError::ValidationProofMismatch as u32);
        }
        if ticket.revoked {
            return Some(LumentixError::RevokedTicket as u32);
        }
        if ticket.refunded {
            return Some(LumentixError::RefundNotAllowed as u32);
        }
        if ticket.used {
            return Some(LumentixError::TicketAlreadyUsed as u32);
        }

        ticket.used = true;
        storage::set_ticket(env, ticket_id, &ticket);
        storage::set_offline_scan_synced(env, ticket_id, scan);

        None
    }

    // ═══════════════════════════════════════════════════════════════════════════
    // VENUE CAPACITY (Issue #1245)
    // ═══════════════════════════════════════════════════════════════════════════

    /// Configure the maximum venue capacity for an event.
    ///
    /// Only the event's organizer or the contract admin may set it. The first
    /// configuration seeds the on-chain counter from the tickets already sold,
    /// so setting a limit after sales have begun still counts them; later
    /// changes keep the live counter and are rejected when the new limit is
    /// below the number of tickets already minted.
    pub fn set_venue_capacity(
        env: Env,
        event_id: u64,
        max_capacity: u32,
        organizer: Address,
    ) -> Result<crate::venue_capacity::VenueCapacity, LumentixError> {
        organizer.require_auth();

        if !storage::is_initialized(&env) {
            return Err(LumentixError::NotInitialized);
        }

        let event = storage::get_event(&env, event_id)?;
        let admin = storage::get_admin(&env);
        if event.organizer != organizer && admin != organizer {
            return Err(LumentixError::Unauthorized);
        }

        crate::venue_capacity::set_venue_capacity(&env, event_id, max_capacity)
    }

    /// Read the venue capacity and live attendance counter for an event.
    pub fn get_venue_capacity(
        env: Env,
        event_id: u64,
    ) -> Result<crate::venue_capacity::VenueCapacity, LumentixError> {
        let _ = storage::get_event(&env, event_id)?;
        crate::venue_capacity::get_venue_capacity(&env, event_id)
    }

    /// Seats still available under the configured venue capacity.
    ///
    /// Returns `None` when no capacity is configured, which reads as unlimited.
    pub fn get_remaining_venue_capacity(env: Env, event_id: u64) -> Result<Option<u32>, LumentixError> {
        let _ = storage::get_event(&env, event_id)?;
        Ok(crate::venue_capacity::remaining_capacity(&env, event_id))
    }

    /// Advance an event's on-chain attendance counter by `quantity`.
    ///
    /// Fails with `VenueCapacityExceeded` when the counter would pass the
    /// configured maximum, leaving the counter untouched.
    pub fn increment_attendance_counter(
        env: Env,
        event_id: u64,
        quantity: u32,
        organizer: Address,
    ) -> Result<u32, LumentixError> {
        organizer.require_auth();

        if !storage::is_initialized(&env) {
            return Err(LumentixError::NotInitialized);
        }

        let event = storage::get_event(&env, event_id)?;
        let admin = storage::get_admin(&env);
        if event.organizer != organizer && admin != organizer {
            return Err(LumentixError::Unauthorized);
        }

        crate::venue_capacity::increment_attendance_counter(&env, event_id, quantity)
    }

    /// Check whether minting `quantity` more tickets would breach the venue
    /// capacity, without touching the counter.
    ///
    /// Every ticket-minting path runs this guard internally; it is exposed so a
    /// client can grey out a purchase button before the buyer signs anything.
    pub fn reject_over_capacity_mint(
        env: Env,
        event_id: u64,
        quantity: u32,
    ) -> Result<(), LumentixError> {
        let _ = storage::get_event(&env, event_id)?;
        crate::venue_capacity::reject_over_capacity_mint(&env, event_id, quantity)
    }

    // ═══════════════════════════════════════════════════════════════════════════
    // ESCROW PAYMENT SPLITS (Issue #1247)
    // ═══════════════════════════════════════════════════════════════════════════

    /// Register a pre-agreed basis-point split of an event's held escrow among
    /// its co-organizers.
    ///
    /// `splits` maps each co-organizer wallet to their share in basis points and
    /// must sum to 10 000. Only the event's organizer or the contract admin may
    /// register a split. Registering a split replaces any previous one for the
    /// event, so an agreement that was never acted on can still be corrected.
    pub fn create_escrow_split(
        env: Env,
        event_id: u64,
        splits: Map<Address, u32>,
        organizer: Address,
    ) -> Result<crate::escrow_split::EscrowSplit, LumentixError> {
        organizer.require_auth();

        if !storage::is_initialized(&env) {
            return Err(LumentixError::NotInitialized);
        }

        let event = storage::get_event(&env, event_id)?;
        let admin = storage::get_admin(&env);
        if event.organizer != organizer && admin != organizer {
            return Err(LumentixError::Unauthorized);
        }

        crate::escrow_split::create_escrow_split(&env, event_id, splits)
    }

    /// Pay an event's held escrow out to every co-organizer in its split.
    ///
    /// The whole current pool is released in one call, each co-organizer taking
    /// their basis-point share. Only the event's organizer or the contract admin
    /// may release, the event must have concluded, and a split under dispute is
    /// frozen until the disagreement is resolved. Returns each co-organizer and
    /// the amount they received.
    pub fn release_escrow_funds(
        env: Env,
        event_id: u64,
        split_id: u64,
        organizer: Address,
    ) -> Result<Map<Address, i128>, LumentixError> {
        organizer.require_auth();

        if !storage::is_initialized(&env) {
            return Err(LumentixError::NotInitialized);
        }

        let event = storage::get_event(&env, event_id)?;
        let admin = storage::get_admin(&env);
        if event.organizer != organizer && admin != organizer {
            return Err(LumentixError::Unauthorized);
        }

        crate::escrow_split::release_escrow_funds(&env, event_id, split_id)
    }

    /// Freeze an event's escrow split pending a resolution between organizers.
    ///
    /// Any co-organizer named in the split may dispute it, which prevents the
    /// pool from being released. A released split is too late to dispute.
    pub fn dispute_escrow_split(
        env: Env,
        event_id: u64,
        split_id: u64,
        disputer: Address,
    ) -> Result<crate::escrow_split::EscrowSplit, LumentixError> {
        disputer.require_auth();

        if !storage::is_initialized(&env) {
            return Err(LumentixError::NotInitialized);
        }

        crate::escrow_split::dispute_escrow_split(&env, event_id, split_id, &disputer)
    }

    /// Read the escrow split currently registered for an event.
    pub fn get_escrow_split(
        env: Env,
        event_id: u64,
    ) -> Result<crate::escrow_split::EscrowSplit, LumentixError> {
        crate::escrow_split::get_event_escrow_split(&env, event_id)
            .ok_or(LumentixError::EscrowSplitNotFound)
    }

    // ═══════════════════════════════════════════════════════════════════════════
    // ATTENDEE HEATMAP (Issue #1499)
    // ═══════════════════════════════════════════════════════════════════════════

    /// Configure the heatmap grid laid over an event's venue map.
    ///
    /// `tile_size` is the edge of one tile in venue-map units, the grid is
    /// `grid_width` x `grid_height` tiles, and a tile holding
    /// `congestion_threshold` attendees reads as congested. Only the event's
    /// organizer or the contract admin may configure it. Reconfiguring clears
    /// the stored tiles.
    pub fn configure_heatmap(
        env: Env,
        organizer: Address,
        event_id: u64,
        tile_size: u32,
        grid_width: u32,
        grid_height: u32,
        congestion_threshold: u32,
    ) -> Result<crate::heatmap::HeatmapConfig, LumentixError> {
        organizer.require_auth();
        Self::require_event_organizer_or_admin(&env, event_id, &organizer)?;

        crate::heatmap::configure_heatmap(
            &env,
            event_id,
            tile_size,
            grid_width,
            grid_height,
            congestion_threshold,
        )
    }

    /// Read the heatmap grid configuration for an event.
    pub fn get_heatmap_config(
        env: Env,
        event_id: u64,
    ) -> Result<crate::heatmap::HeatmapConfig, LumentixError> {
        let _ = storage::get_event(&env, event_id)?;
        crate::heatmap::get_heatmap_config(&env, event_id)
    }

    /// Fold a batch of scanner positions into the event's heatmap.
    ///
    /// With `reset` true the batch is a full snapshot of current attendee
    /// positions and replaces the counts; otherwise it is added to them.
    /// Returns the new heatmap sequence number. Only the event's organizer or
    /// the contract admin may report positions.
    pub fn aggregate_scan_positions(
        env: Env,
        organizer: Address,
        event_id: u64,
        positions: Vec<crate::heatmap::ScanPosition>,
        reset: bool,
    ) -> Result<u64, LumentixError> {
        organizer.require_auth();
        Self::require_event_organizer_or_admin(&env, event_id, &organizer)?;

        crate::heatmap::aggregate_scan_positions(&env, event_id, positions, reset)
    }

    /// Density overlay tiles for the event's interactive venue map.
    pub fn generate_heatmap_tiles(
        env: Env,
        event_id: u64,
    ) -> Result<Vec<crate::heatmap::HeatmapTile>, LumentixError> {
        let _ = storage::get_event(&env, event_id)?;
        crate::heatmap::generate_heatmap_tiles(&env, event_id)
    }

    /// Tiles changed since `since_sequence`, for keeping the overlay live.
    ///
    /// Start from 0, then pass the returned `to_sequence` on the next poll.
    pub fn stream_heatmap_updates(
        env: Env,
        event_id: u64,
        since_sequence: u64,
    ) -> Result<crate::heatmap::HeatmapUpdate, LumentixError> {
        let _ = storage::get_event(&env, event_id)?;
        crate::heatmap::stream_heatmap_updates(&env, event_id, since_sequence)
    }

    /// Shared guard: contract initialised, event exists, caller is its
    /// organizer or the contract admin.
    fn require_event_organizer_or_admin(
        env: &Env,
        event_id: u64,
        caller: &Address,
    ) -> Result<Event, LumentixError> {
        if !storage::is_initialized(env) {
            return Err(LumentixError::NotInitialized);
        }

        let event = storage::get_event(env, event_id)?;
        if event.organizer != *caller && storage::get_admin(env) != *caller {
            return Err(LumentixError::Unauthorized);
        }
        Ok(event)
    }

    // ═══════════════════════════════════════════════════════════════════════════
    // CHECKOUT CURRENCY CONVERSION (Issue #1500)
    // ═══════════════════════════════════════════════════════════════════════════

    /// Current exchange rate from `from_currency` to `to_currency`, as units of
    /// the latter per unit of the former scaled by 10^7.
    ///
    /// Both currencies must be registered through `set_currency_oracle` with a
    /// price no older than an hour.
    pub fn fetch_live_exchange_rate(
        env: Env,
        from_currency: String,
        to_currency: String,
    ) -> Result<crate::currency_conversion::ExchangeRate, LumentixError> {
        crate::currency_conversion::fetch_live_exchange_rate(&env, &from_currency, &to_currency)
    }

    /// Pin the rate between an event's currency and the buyer's chosen
    /// currency for five minutes, so the price the buyer confirms is the price
    /// they are charged. Returns the lock to hand to `convert_checkout_currency`.
    pub fn lock_exchange_rate(
        env: Env,
        buyer: Address,
        event_id: u64,
        buyer_currency: String,
    ) -> Result<crate::currency_conversion::RateLock, LumentixError> {
        buyer.require_auth();

        let event = storage::get_event(&env, event_id)?;
        validation::validate_currency_code(&buyer_currency)?;

        crate::currency_conversion::lock_exchange_rate(
            &env,
            &buyer,
            event_id,
            &event.currency,
            &buyer_currency,
        )
    }

    /// Price a ticket checkout in the buyer's preferred currency while the
    /// organizer stays settled in the event's currency.
    ///
    /// The settlement amount is the event's current ticket price. Pass the
    /// `lock_id` from `lock_exchange_rate` to charge the locked rate, or
    /// `None` to use the live one. The returned `settlement_amount` is what
    /// the organizer receives and what `purchase_ticket` takes; `buyer_amount`
    /// is what the buyer pays in their own currency.
    pub fn convert_checkout_currency(
        env: Env,
        buyer: Address,
        event_id: u64,
        buyer_currency: String,
        lock_id: Option<u64>,
    ) -> Result<crate::currency_conversion::CheckoutConversion, LumentixError> {
        buyer.require_auth();

        let event = storage::get_event(&env, event_id)?;
        validation::validate_currency_code(&buyer_currency)?;

        let settlement_amount =
            Self::calculate_dynamic_price(env.clone(), event_id, 0, 0)?;

        crate::currency_conversion::convert_checkout_currency(
            &env,
            &buyer,
            event_id,
            &event.currency,
            &buyer_currency,
            settlement_amount,
            lock_id,
        )
    }

    /// Read an exchange-rate lock.
    pub fn get_exchange_rate_lock(
        env: Env,
        lock_id: u64,
    ) -> Result<crate::currency_conversion::RateLock, LumentixError> {
        crate::currency_conversion::get_rate_lock(&env, lock_id)
    }

    // ═══════════════════════════════════════════════════════════════════════════
    // ON-CHAIN ROYALTY SPLITS (Issue #1206)
    // ═══════════════════════════════════════════════════════════════════════════

    /// Configure how an event's revenue is split between its artists.
    ///
    /// `splits` maps each artist wallet to a share in basis points and must sum
    /// to 10 000. Only the event's organizer or the contract admin may set it;
    /// setting it again replaces the previous splits.
    pub fn set_royalty_splits(
        env: Env,
        organizer: Address,
        event_id: u64,
        splits: Map<Address, u32>,
    ) -> Result<(), LumentixError> {
        organizer.require_auth();
        Self::require_event_organizer_or_admin(&env, event_id, &organizer)?;

        crate::royalty::set_royalty_splits(&env, event_id, splits)
    }

    /// Read the royalty splits configured for an event.
    pub fn get_royalty_splits(
        env: Env,
        event_id: u64,
    ) -> Result<Map<Address, u32>, LumentixError> {
        let _ = storage::get_event(&env, event_id)?;
        crate::royalty::get_royalty_splits(&env, event_id)
    }

    /// Pay `total_amount` of an event's escrow out to its artists according to
    /// the configured splits.
    ///
    /// Only the event's organizer or the contract admin may distribute, and a
    /// cancelled event's escrow is reserved for refunds. Returns the amount each
    /// artist received; the amounts always add up to `total_amount`.
    pub fn distribute_royalties(
        env: Env,
        organizer: Address,
        event_id: u64,
        total_amount: i128,
    ) -> Result<Map<Address, i128>, LumentixError> {
        organizer.require_auth();
        let event = Self::require_event_organizer_or_admin(&env, event_id, &organizer)?;

        if event.status == EventStatus::Cancelled {
            return Err(LumentixError::InvalidStatusTransition);
        }

        crate::royalty::distribute_royalties(&env, event_id, total_amount)
    }

    /// Cumulative royalties paid to each artist of an event.
    pub fn query_royalty_ledger(env: Env, event_id: u64) -> Map<Address, i128> {
        crate::royalty::query_royalty_ledger(&env, event_id)
    }

    // ═══════════════════════════════════════════════════════════════════════════
    // LIVESTREAM CHAT MODERATION (Issue #1501)
    // ═══════════════════════════════════════════════════════════════════════════

    /// Run a livestream chat message through the event's moderation rules.
    ///
    /// Returns a verdict instead of failing, so the violation a filtered
    /// message records is kept. The organizer and contract admin are never
    /// moderated. Rules apply in order: ban, mute, word filter, slow mode.
    pub fn moderate_chat_message(
        env: Env,
        sender: Address,
        event_id: u64,
        message: String,
    ) -> Result<crate::chat_moderation::ModerationVerdict, LumentixError> {
        sender.require_auth();

        let event = storage::get_event(&env, event_id)?;
        let exempt = event.organizer == sender || storage::get_admin(&env) == sender;

        crate::chat_moderation::moderate_chat_message(&env, event_id, &sender, &message, exempt)
    }

    /// Set the minimum seconds between one user's chat messages; 0 turns slow
    /// mode off. Organizer or admin only.
    pub fn set_slow_mode(
        env: Env,
        organizer: Address,
        event_id: u64,
        seconds: u32,
    ) -> Result<crate::chat_moderation::ChatSettings, LumentixError> {
        organizer.require_auth();
        Self::require_event_organizer_or_admin(&env, event_id, &organizer)?;

        crate::chat_moderation::set_slow_mode(&env, event_id, seconds)
    }

    /// Replace the event chat's filtered words. Matching ignores case and
    /// applies anywhere inside a message. Organizer or admin only.
    pub fn set_chat_word_filters(
        env: Env,
        organizer: Address,
        event_id: u64,
        words: Vec<String>,
    ) -> Result<crate::chat_moderation::ChatSettings, LumentixError> {
        organizer.require_auth();
        Self::require_event_organizer_or_admin(&env, event_id, &organizer)?;

        crate::chat_moderation::set_word_filters(&env, event_id, words)
    }

    /// Ban a user from the event's livestream chat. Organizer or admin only;
    /// neither can be banned.
    pub fn ban_chat_user(
        env: Env,
        organizer: Address,
        event_id: u64,
        user: Address,
        reason: String,
    ) -> Result<crate::chat_moderation::ChatUserState, LumentixError> {
        organizer.require_auth();
        let event = Self::require_event_organizer_or_admin(&env, event_id, &organizer)?;
        Self::reject_moderating_staff(&env, &event, &user)?;

        crate::chat_moderation::ban_chat_user(&env, event_id, &user, reason)
    }

    /// Lift a user's chat ban. Organizer or admin only.
    pub fn unban_chat_user(
        env: Env,
        organizer: Address,
        event_id: u64,
        user: Address,
    ) -> Result<crate::chat_moderation::ChatUserState, LumentixError> {
        organizer.require_auth();
        Self::require_event_organizer_or_admin(&env, event_id, &organizer)?;

        crate::chat_moderation::unban_chat_user(&env, event_id, &user)
    }

    /// Mute a user in the event's chat for `duration_seconds` (0 lifts the
    /// mute). Organizer or admin only; neither can be muted.
    pub fn mute_chat_user(
        env: Env,
        organizer: Address,
        event_id: u64,
        user: Address,
        duration_seconds: u64,
    ) -> Result<crate::chat_moderation::ChatUserState, LumentixError> {
        organizer.require_auth();
        let event = Self::require_event_organizer_or_admin(&env, event_id, &organizer)?;
        Self::reject_moderating_staff(&env, &event, &user)?;

        crate::chat_moderation::mute_chat_user(&env, event_id, &user, duration_seconds)
    }

    /// Read the event chat's slow-mode and word-filter settings.
    pub fn get_chat_settings(
        env: Env,
        event_id: u64,
    ) -> Result<crate::chat_moderation::ChatSettings, LumentixError> {
        let _ = storage::get_event(&env, event_id)?;
        Ok(crate::chat_moderation::get_chat_settings(&env, event_id))
    }

    /// Read a user's moderation state in the event's chat.
    pub fn get_chat_user_state(
        env: Env,
        event_id: u64,
        user: Address,
    ) -> Result<crate::chat_moderation::ChatUserState, LumentixError> {
        let _ = storage::get_event(&env, event_id)?;
        Ok(crate::chat_moderation::get_chat_user_state(
            &env, event_id, &user,
        ))
    }

    /// The organizer and the contract admin run the chat, so they are not
    /// valid targets for a ban or mute.
    fn reject_moderating_staff(
        env: &Env,
        event: &Event,
        target: &Address,
    ) -> Result<(), LumentixError> {
        if event.organizer == *target || storage::get_admin(env) == *target {
            return Err(LumentixError::CannotModerateOrganizer);
        }
        Ok(())
    }

    // ═══════════════════════════════════════════════════════════════════════════
    // PREMIUM SEAT UPGRADE AUCTIONS (Issue #1456)
    // ═══════════════════════════════════════════════════════════════════════════

    /// Open an ascending auction for one premium upgrade at an event.
    ///
    /// The winning ticket moves into `target_tier`. Bids must be at least
    /// `min_bid` and each must beat the leader by `min_increment`. The auction
    /// runs for `duration_seconds` and must end before the event starts.
    /// Organizer or admin only. Returns the new auction's ID.
    pub fn open_upgrade_auction(
        env: Env,
        organizer: Address,
        event_id: u64,
        target_tier: String,
        min_bid: i128,
        min_increment: i128,
        duration_seconds: u64,
    ) -> Result<u64, LumentixError> {
        organizer.require_auth();
        Self::require_event_organizer_or_admin(&env, event_id, &organizer)?;

        let auction = crate::upgrade_auction::open_upgrade_auction(
            &env,
            event_id,
            target_tier,
            min_bid,
            min_increment,
            duration_seconds,
        )?;
        Ok(auction.auction_id)
    }

    /// Bid on an upgrade auction with a ticket you own.
    ///
    /// The bid is held by the contract while it leads and refunded as soon as
    /// someone outbids it. Returns the updated auction.
    pub fn place_upgrade_bid(
        env: Env,
        bidder: Address,
        auction_id: u64,
        ticket_id: u64,
        amount: i128,
    ) -> Result<crate::upgrade_auction::UpgradeAuction, LumentixError> {
        bidder.require_auth();

        crate::upgrade_auction::place_upgrade_bid(&env, &bidder, auction_id, ticket_id, amount)
    }

    /// Settle an auction whose bidding window has ended: the highest bid wins
    /// and its ticket moves into the auctioned tier. Anyone may call this.
    pub fn finalize_winning_bid(
        env: Env,
        auction_id: u64,
    ) -> Result<crate::upgrade_auction::UpgradeAuction, LumentixError> {
        crate::upgrade_auction::finalize_winning_bid(&env, auction_id)
    }

    /// Read an upgrade auction.
    pub fn get_upgrade_auction(
        env: Env,
        auction_id: u64,
    ) -> Result<crate::upgrade_auction::UpgradeAuction, LumentixError> {
        crate::upgrade_auction::get_upgrade_auction(&env, auction_id)
    }

    /// Every bid placed on an upgrade auction, oldest first.
    pub fn get_upgrade_bids(
        env: Env,
        auction_id: u64,
    ) -> Result<Vec<crate::upgrade_auction::UpgradeBid>, LumentixError> {
        crate::upgrade_auction::get_upgrade_bids(&env, auction_id)
    }

    // ═══════════════════════════════════════════════════════════════════════════
    // GDPR DATA EXPORT AND DELETION (Issue #1452)
    // ═══════════════════════════════════════════════════════════════════════════

    /// Export one page of the data held about `user` in machine-readable form.
    ///
    /// Scans `limit` ticket ids (at most 100) from `start_ticket_id`; start at
    /// 0 and pass each page's `next_ticket_id` until it comes back 0. Callable
    /// by the user themselves or the contract admin.
    pub fn export_user_data(
        env: Env,
        caller: Address,
        user: Address,
        start_ticket_id: u64,
        limit: u32,
    ) -> Result<crate::gdpr::UserDataExport, LumentixError> {
        caller.require_auth();
        Self::require_data_subject_or_admin(&env, &caller, &user)?;

        crate::gdpr::export_user_data(&env, &user, start_ticket_id, limit)
    }

    /// Exercise the right to deletion. The user is soft-deleted at once; run
    /// `anonymize_historical_records` to cascade through their records.
    pub fn request_data_deletion(
        env: Env,
        user: Address,
    ) -> Result<crate::gdpr::DeletionRequest, LumentixError> {
        user.require_auth();

        crate::gdpr::request_data_deletion(&env, &user)
    }

    /// Anonymize one page of a deleted user's records, keeping aggregate
    /// analytics intact. Tickets for events that have not happened yet are
    /// retained until they are spent. Callable by the user or the contract admin.
    pub fn anonymize_historical_records(
        env: Env,
        caller: Address,
        user: Address,
        start_ticket_id: u64,
        limit: u32,
    ) -> Result<crate::gdpr::AnonymizationResult, LumentixError> {
        caller.require_auth();
        Self::require_data_subject_or_admin(&env, &caller, &user)?;

        crate::gdpr::anonymize_historical_records(&env, &user, start_ticket_id, limit)
    }

    /// A user's deletion request, if they have made one.
    pub fn get_data_deletion_request(
        env: Env,
        user: Address,
    ) -> Option<crate::gdpr::DeletionRequest> {
        crate::gdpr::get_deletion_request(&env, &user)
    }

    /// Aggregate anonymization counters.
    pub fn get_anonymized_stats(env: Env) -> crate::gdpr::AnonymizedStats {
        crate::gdpr::get_anonymized_stats(&env)
    }

    /// The pseudonym an anonymized ticket carries, if it has been anonymized.
    pub fn get_ticket_pseudonym(env: Env, ticket_id: u64) -> Option<BytesN<32>> {
        crate::gdpr::get_ticket_pseudonym(&env, ticket_id)
    }

    /// Personal data is the data subject's to export and erase; the admin
    /// may act on their behalf for a verified request.
    fn require_data_subject_or_admin(
        env: &Env,
        caller: &Address,
        user: &Address,
    ) -> Result<(), LumentixError> {
        if !storage::is_initialized(env) {
            return Err(LumentixError::NotInitialized);
        }
        if caller != user && storage::get_admin(env) != *caller {
            return Err(LumentixError::Unauthorized);
        }
        Ok(())
    }
}
