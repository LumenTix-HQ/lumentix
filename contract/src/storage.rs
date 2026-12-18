use crate::error::LumentixError;
use crate::types::{
    AccessibilityBooking, AccessibilityInventory, AnonymousSurveyResponse, AgeProof, BridgeTransaction,
    CarbonFootprint,
    CarbonOffsetPurchase, CollectibleInventory, CrossChainLock, CrossChainTransfer, CurrencyConfig,
    EnvironmentalImpact, Event, EventMerchandise, EventReview, IdentityCredential,
    IdentityProvider, InsurancePolicy, InsurancePool, MemorabiliaClaim, MerchVoucher, NftCollectible,
    OrganizerReputation, PromoCode, ResalePriceCeiling, ScheduleVote, ScheduleVoteCastRecord, Seat, SeatUpgradeBid,
    Ticket, TicketDidAssociation, TicketTransferRecord, TransferBlackout, ReferralLinkRecord,
    UpgradeGovernanceConfig, UpgradeProposal, UpgradeVote,
    VenueLayout, VipTier, WaitlistOffer, PricingSchedule, MintGasUsage, StreamDeliveryConfig,
    StreamPerformanceMetrics, INSTANCE_LIFETIME, PERSISTENT_LIFETIME,
    VenueSpaceAllocation, SubscriptionPlan, SubscriptionStatus, SecurityIncident, UserPreferences,
    CertificationStandard, EventCertificate, BiometricCredential, PassPackage,
    WalletSession, ValidationProof, OfflineScanRecord,
    DynamicPricingCurve, PricingDecision, GeoFenceRules,
};
use soroban_sdk::{contracttype, Address, BytesN, Env, String, Vec};

// Storage keys
const INITIALIZED: &str = "INIT";
const ADMIN: &str = "ADMIN";
const TOKEN: &str = "TOKEN";
const EVENT_ID_COUNTER: &str = "EVENT_CTR";
const TICKET_ID_COUNTER: &str = "TICKET_CTR";
const EVENT_PREFIX: &str = "EVENT_";
const TICKET_PREFIX: &str = "TICKET_";
const ESCROW_PREFIX: &str = "ESCROW_";
const PLATFORM_FEE_BPS: &str = "PLATFORM_FEE_BPS";
const PLATFORM_BALANCE: &str = "PLATFORM_BAL";
const TRANSFER_HISTORY_PREFIX: &str = "TXHIST_";
const TRANSFER_BLACKOUT_PREFIX: &str = "TXBLK_";
const REFERRAL_LINK_PREFIX: &str = "REFLINK_";
const REFERRAL_CODE_PREFIX: &str = "REFCODE_";
const REFERRAL_PURCHASE_PREFIX: &str = "REFBUY_";
const VIP_TIER_PREFIX: &str = "VIP_";
const ACCESSIBILITY_INV_PREFIX: &str = "ACCINV_";
const ACCESSIBILITY_BOOKING_PREFIX: &str = "ACCBOOK_";
const VENUE_LAYOUT_PREFIX: &str = "VENUE_";
const SEAT_PREFIX: &str = "SEAT_";
const CURRENCY_CONFIG_PREFIX: &str = "CURCFG_";
const ACC_BOOKING_COUNTER: &str = "ACC_CTR";
const WAITLIST_QUEUE_PREFIX: &str = "WQUEUE_";
const WAITLIST_OFFER_PREFIX: &str = "WOFFER_";
const WAITLIST_OFFER_RECIPIENTS_PREFIX: &str = "WOFRECS_";
const WAITLIST_RESERVED_PREFIX: &str = "WRESV_";
const PRICING_SCHEDULE_PREFIX: &str = "PRSCHED_";
const MINT_GAS_PREFIX: &str = "MINTGAS_";
const STREAM_DELIVERY_PREFIX: &str = "STRMDEL_";
const STREAM_PERF_PREFIX: &str = "STRMPERF_";
const INSURANCE_POLICY_PREFIX: &str = "INSPOL_";
const INSURANCE_POLICY_ID_COUNTER: &str = "INSPOL_CTR";
const INSURANCE_POOL: &str = "INSPOOL";
const REVIEW_PREFIX: &str = "REVIEW_";
const REVIEW_ID_COUNTER: &str = "REVIEW_CTR";
const REVIEWER_EVENT_PREFIX: &str = "REVEVT_";
const ORGANIZER_REPUTATION_PREFIX: &str = "ORGREP_";
const VENUE_ALLOC_PREFIX: &str = "VENAL_";
const SUB_PLAN_PREFIX: &str = "SUBPL_";
const SUB_STATUS_PREFIX: &str = "SUBST_";
const PLAN_ID_COUNTER: &str = "PLAN_CTR";
const INCIDENT_PREFIX: &str = "INC_";
const INCIDENT_COUNTER: &str = "INC_CTR";
const USER_PREFS_PREFIX: &str = "UPREF_";
const ZKP_PARAMS: &str = "ZKP_PARAMS";
const COMPLIANCE_RULES: &str = "COMP_RULES";
const STAFF_ROLE_PREFIX: &str = "STAFF_";
const VISUAL_LAYOUT_PREFIX: &str = "VISLAY_";
const CERTIFICATE_PREFIX: &str = "CERT_";
const CERTIFICATE_ID_COUNTER: &str = "CERT_CTR";
const EVENT_CERTIFICATE_PREFIX: &str = "EVCERT_";
const CERT_STANDARD_PREFIX: &str = "CERTSTD_";
const BIOMETRIC_CONSENT_PREFIX: &str = "BIOCONS_";
const BIOMETRIC_CRED_PREFIX: &str = "BIOCRED_";
const EVENT_BIOMETRIC_REQUIRED_PREFIX: &str = "BIOREQ_";
const PASS_PACKAGE_PREFIX: &str = "PPKG_";
const PASS_PACKAGE_ID_COUNTER: &str = "PPKG_CTR";
const PASS_REDEMPTION_PREFIX: &str = "PPKGRED_";
const SURVEY_ID_COUNTER: &str = "SURVEY_CTR";
const SURVEY_PREFIX: &str = "SURVEY_";
const SURVEY_EVENT_INDEX_PREFIX: &str = "SUREVT_";
const SURVEY_NULLIFIER_PREFIX: &str = "SURNULL_";
const SCHEDULE_VOTE_ID_COUNTER: &str = "SCHVOTE_CTR";
const SCHEDULE_VOTE_PREFIX: &str = "SCHVOTE_";
const SCHEDULE_VOTE_CAST_PREFIX: &str = "SCHCAST_";
const PROMO_CODE_PREFIX: &str = "PROMO_";
const PROMO_USER_USAGE_PREFIX: &str = "PROMOUSR_";
const AGE_PROOF_PREFIX: &str = "AGEPF_";
const EVENT_MIN_AGE_PREFIX: &str = "MINAGE_";
const TELEMETRY_STATUS: &str = "TELEMETRY_STATUS";
const METRIC_DATAPOINT_PREFIX: &str = "METRIC_";
const METRIC_LATEST_PREFIX: &str = "METRCLT_";
const TOKEN_GATE_PREFIX: &str = "TGATE_";

/// Check if contract is initialized
pub fn is_initialized(env: &Env) -> bool {
    let has = env.storage().instance().has(&INITIALIZED);
    if has {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
    }
    has
}

/// Mark contract as initialized
pub fn set_initialized(env: &Env) {
    env.storage().instance().set(&INITIALIZED, &true);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

/// Set admin address
pub fn set_admin(env: &Env, admin: &Address) {
    env.storage().instance().set(&ADMIN, admin);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

/// Get admin address
pub fn get_admin(env: &Env) -> Address {
    let admin: Address = env.storage().instance().get(&ADMIN).unwrap();
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
    admin
}

/// Set token address
pub fn set_token(env: &Env, token: &Address) {
    env.storage().instance().set(&TOKEN, token);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

/// Get token address as a Result
pub fn get_token_result(env: &Env) -> Result<Address, LumentixError> {
    env.storage()
        .instance()
        .get(&TOKEN)
        .ok_or(LumentixError::NotInitialized)
}

/// Get token address (panics if not set)
pub fn get_token(env: &Env) -> Address {
    let token: Address = get_token_result(env).unwrap();
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
    token
}

/// Get next event ID
pub fn get_next_event_id(env: &Env) -> u64 {
    let id = env.storage().instance().get(&EVENT_ID_COUNTER).unwrap_or(1);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
    id
}

/// Increment event ID counter
pub fn increment_event_id(env: &Env) {
    let next_id = get_next_event_id(env) + 1;
    env.storage().instance().set(&EVENT_ID_COUNTER, &next_id);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

/// Get next ticket ID
pub fn get_next_ticket_id(env: &Env) -> u64 {
    let id = env
        .storage()
        .instance()
        .get(&TICKET_ID_COUNTER)
        .unwrap_or(1);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
    id
}

/// Increment ticket ID counter
pub fn increment_ticket_id(env: &Env) {
    let next_id = get_next_ticket_id(env) + 1;
    env.storage().instance().set(&TICKET_ID_COUNTER, &next_id);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

/// Set event data
pub fn set_event(env: &Env, event_id: u64, event: &Event) {
    let key = (EVENT_PREFIX, event_id);
    env.storage().persistent().set(&key, event);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Get event data
pub fn get_event(env: &Env, event_id: u64) -> Result<Event, LumentixError> {
    let key = (EVENT_PREFIX, event_id);
    let event = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(LumentixError::EventNotFound)?;
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(event)
}

// ═══════════════════════════════════════════════════════════════════════════
// Event Certification (Issue #654)
// ═══════════════════════════════════════════════════════════════════════════

/// Maps a certification standard to a small, stable discriminant used as a
/// storage-key component (avoids relying on enum variants being usable
/// directly as map/tuple keys).
fn certification_standard_discriminant(standard: &CertificationStandard) -> u32 {
    match standard {
        CertificationStandard::AuthenticityVerified => 0,
        CertificationStandard::QualityAssured => 1,
        CertificationStandard::SafetyCompliant => 2,
    }
}

/// Get next certificate ID
pub fn get_next_certificate_id(env: &Env) -> u64 {
    let id = env
        .storage()
        .instance()
        .get(&CERTIFICATE_ID_COUNTER)
        .unwrap_or(1);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
    id
}

/// Increment certificate ID counter
pub fn increment_certificate_id(env: &Env) {
    let next_id = get_next_certificate_id(env) + 1;
    env.storage()
        .instance()
        .set(&CERTIFICATE_ID_COUNTER, &next_id);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

/// Set certificate data
pub fn set_certificate(env: &Env, certificate_id: u64, certificate: &EventCertificate) {
    let key = (CERTIFICATE_PREFIX, certificate_id);
    env.storage().persistent().set(&key, certificate);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Get certificate data
pub fn get_certificate(env: &Env, certificate_id: u64) -> Result<EventCertificate, LumentixError> {
    let key = (CERTIFICATE_PREFIX, certificate_id);
    let certificate = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(LumentixError::CertificateNotFound)?;
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(certificate)
}

/// Record the currently-active certificate ID for an event (most recently issued).
pub fn set_event_active_certificate(env: &Env, event_id: u64, certificate_id: u64) {
    let key = (EVENT_CERTIFICATE_PREFIX, event_id);
    env.storage().persistent().set(&key, &certificate_id);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Get the currently-active certificate ID for an event, if any.
pub fn get_event_active_certificate(env: &Env, event_id: u64) -> Option<u64> {
    let key = (EVENT_CERTIFICATE_PREFIX, event_id);
    let result = env.storage().persistent().get(&key);
    if result.is_some() {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    result
}

/// Enable/disable a certification standard platform-wide.
pub fn set_certification_standard_enabled(
    env: &Env,
    standard: &CertificationStandard,
    enabled: bool,
) {
    let key = (
        CERT_STANDARD_PREFIX,
        certification_standard_discriminant(standard),
    );
    env.storage().persistent().set(&key, &enabled);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Whether a certification standard is currently enabled platform-wide.
pub fn is_certification_standard_enabled(env: &Env, standard: &CertificationStandard) -> bool {
    let key = (
        CERT_STANDARD_PREFIX,
        certification_standard_discriminant(standard),
    );
    env.storage().persistent().get(&key).unwrap_or(false)
}

// ═══════════════════════════════════════════════════════════════════════════
// Biometric Authentication (Issue #649)
// ═══════════════════════════════════════════════════════════════════════════

/// Record whether `user` has granted biometric enrollment consent.
pub fn set_biometric_consent(env: &Env, user: &Address, consent_given: bool) {
    let key = (BIOMETRIC_CONSENT_PREFIX, user.clone());
    env.storage().persistent().set(&key, &consent_given);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Whether `user` currently has biometric consent granted.
pub fn has_biometric_consent(env: &Env, user: &Address) -> bool {
    let key = (BIOMETRIC_CONSENT_PREFIX, user.clone());
    env.storage().persistent().get(&key).unwrap_or(false)
}

/// Store a biometric credential, keyed by (user, event_id).
pub fn set_biometric_credential(env: &Env, credential: &BiometricCredential) {
    let key = (
        BIOMETRIC_CRED_PREFIX,
        credential.user.clone(),
        credential.event_id,
    );
    env.storage().persistent().set(&key, credential);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Fetch the biometric credential registered for `user` on `event_id`.
pub fn get_biometric_credential(
    env: &Env,
    user: &Address,
    event_id: u64,
) -> Result<BiometricCredential, LumentixError> {
    let key = (BIOMETRIC_CRED_PREFIX, user.clone(), event_id);
    let credential = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(LumentixError::BiometricCredentialNotFound)?;
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(credential)
}

/// Whether a biometric credential is registered for `user` on `event_id`.
pub fn has_biometric_credential(env: &Env, user: &Address, event_id: u64) -> bool {
    let key = (BIOMETRIC_CRED_PREFIX, user.clone(), event_id);
    env.storage().persistent().has(&key)
}

/// Permanently remove the stored biometric credential for `user` on `event_id`.
pub fn remove_biometric_credential(env: &Env, user: &Address, event_id: u64) {
    let key = (BIOMETRIC_CRED_PREFIX, user.clone(), event_id);
    env.storage().persistent().remove(&key);
}

/// Organizer-configured flag: whether `event_id` requires biometric verification.
pub fn set_event_biometric_required(env: &Env, event_id: u64, required: bool) {
    let key = (EVENT_BIOMETRIC_REQUIRED_PREFIX, event_id);
    env.storage().persistent().set(&key, &required);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Whether `event_id` currently requires biometric verification for entry.
pub fn is_event_biometric_required(env: &Env, event_id: u64) -> bool {
    let key = (EVENT_BIOMETRIC_REQUIRED_PREFIX, event_id);
    env.storage().persistent().get(&key).unwrap_or(false)
}

// ═══════════════════════════════════════════════════════════════════════════
// Age Verification (Issue #970)
// ═══════════════════════════════════════════════════════════════════════════

/// Persist a fresh age proof for `subject`.
pub fn set_age_proof(env: &Env, subject: &Address, proof: &AgeProof) {
    let key = (AGE_PROOF_PREFIX, subject.clone());
    env.storage().persistent().set(&key, proof);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Read the current age proof for `subject`, if any.
pub fn get_age_proof(env: &Env, subject: &Address) -> Option<AgeProof> {
    let key = (AGE_PROOF_PREFIX, subject.clone());
    let proof: Option<AgeProof> = env.storage().persistent().get(&key);
    if proof.is_some() {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    proof
}

/// Set (or clear, with 0) the minimum age required to purchase a ticket to `event_id`.
pub fn set_event_min_age(env: &Env, event_id: u64, min_age: u32) {
    let key = (EVENT_MIN_AGE_PREFIX, event_id);
    env.storage().persistent().set(&key, &min_age);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Minimum age required to purchase a ticket to `event_id`. Returns 0 when no
/// age restriction is configured.
pub fn get_event_min_age(env: &Env, event_id: u64) -> u32 {
    let key = (EVENT_MIN_AGE_PREFIX, event_id);
    env.storage().persistent().get(&key).unwrap_or(0)
}

// ═══════════════════════════════════════════════════════════════════════════
// Cross-Event Pass Packages (Issue #906)
// ═══════════════════════════════════════════════════════════════════════════

/// Get the next pass package ID (auto-incrementing, starts at 1).
pub fn get_next_pass_package_id(env: &Env) -> u64 {
    let id = env
        .storage()
        .instance()
        .get(&PASS_PACKAGE_ID_COUNTER)
        .unwrap_or(1);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
    id
}

/// Increment the pass package ID counter.
pub fn increment_pass_package_id(env: &Env) {
    let next_id = get_next_pass_package_id(env) + 1;
    env.storage()
        .instance()
        .set(&PASS_PACKAGE_ID_COUNTER, &next_id);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

/// Store/update a pass package.
pub fn set_pass_package(env: &Env, package_id: u64, package: &PassPackage) {
    let key = (PASS_PACKAGE_PREFIX, package_id);
    env.storage().persistent().set(&key, package);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Fetch a pass package by ID.
pub fn get_pass_package(env: &Env, package_id: u64) -> Result<PassPackage, LumentixError> {
    let key = (PASS_PACKAGE_PREFIX, package_id);
    let package = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(LumentixError::PassPackageNotFound)?;
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(package)
}

/// Check whether a pass package has already been redeemed for an event.
pub fn has_pass_redemption(env: &Env, package_id: u64, event_id: u64) -> bool {
    let key = (PASS_REDEMPTION_PREFIX, package_id, event_id);
    env.storage().persistent().has(&key)
}

/// Record that a pass package has been redeemed for an event.
pub fn mark_pass_redemption(env: &Env, package_id: u64, event_id: u64) {
    let key = (PASS_REDEMPTION_PREFIX, package_id, event_id);
    env.storage().persistent().set(&key, &true);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Set ticket data
pub fn set_ticket(env: &Env, ticket_id: u64, ticket: &Ticket) {
    let key = (TICKET_PREFIX, ticket_id);
    env.storage().persistent().set(&key, ticket);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Get ticket data
pub fn get_ticket(env: &Env, ticket_id: u64) -> Result<Ticket, LumentixError> {
    let key = (TICKET_PREFIX, ticket_id);
    let ticket = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(LumentixError::TicketNotFound)?;
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(ticket)
}

/// Add amount to escrow for an event
pub fn add_escrow(env: &Env, event_id: u64, amount: i128) {
    let key = (ESCROW_PREFIX, event_id);
    let current: i128 = env.storage().persistent().get(&key).unwrap_or(0);
    env.storage().persistent().set(&key, &(current + amount));
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Get escrow balance for an event
pub fn get_escrow(env: &Env, event_id: u64) -> Result<i128, LumentixError> {
    let key = (ESCROW_PREFIX, event_id);
    if env.storage().persistent().has(&key) {
        let bal: i128 = env.storage().persistent().get(&key).unwrap_or(0);
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
        Ok(bal)
    } else {
        Ok(0)
    }
}

/// Deduct amount from escrow
pub fn deduct_escrow(env: &Env, event_id: u64, amount: i128) -> Result<(), LumentixError> {
    let key = (ESCROW_PREFIX, event_id);
    let current: i128 = env.storage().persistent().get(&key).unwrap_or(0);

    if current < amount {
        return Err(LumentixError::InsufficientEscrow);
    }

    env.storage().persistent().set(&key, &(current - amount));
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(())
}

/// Clear escrow for an event
pub fn clear_escrow(env: &Env, event_id: u64) {
    let key = (ESCROW_PREFIX, event_id);
    env.storage().persistent().set(&key, &0i128);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Set platform fee in basis points (e.g., 250 = 2.5%)
pub fn set_platform_fee_bps(env: &Env, fee_bps: u32) {
    env.storage().instance().set(&PLATFORM_FEE_BPS, &fee_bps);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

/// Get platform fee in basis points
pub fn get_platform_fee_bps(env: &Env) -> u32 {
    let fee = env.storage().instance().get(&PLATFORM_FEE_BPS).unwrap_or(0);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
    fee
}

/// Add amount to platform balance
pub fn add_platform_balance(env: &Env, amount: i128) {
    let current: i128 = env.storage().instance().get(&PLATFORM_BALANCE).unwrap_or(0);
    env.storage()
        .instance()
        .set(&PLATFORM_BALANCE, &(current + amount));
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

/// Get platform balance
pub fn get_platform_balance(env: &Env) -> i128 {
    let bal = env.storage().instance().get(&PLATFORM_BALANCE).unwrap_or(0);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
    bal
}

/// Clear platform balance (after withdrawal)
pub fn clear_platform_balance(env: &Env) {
    env.storage().instance().set(&PLATFORM_BALANCE, &0i128);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

/// Append a transfer record to a ticket's transfer history
pub fn append_ticket_transfer_history(env: &Env, ticket_id: u64, record: TicketTransferRecord) {
    let key = (TRANSFER_HISTORY_PREFIX, ticket_id);
    let mut history: Vec<TicketTransferRecord> = env
        .storage()
        .persistent()
        .get(&key)
        .unwrap_or_else(|| Vec::new(env));
    history.push_back(record);
    env.storage().persistent().set(&key, &history);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Get the full transfer history for a ticket
pub fn get_ticket_transfer_history(env: &Env, ticket_id: u64) -> Vec<TicketTransferRecord> {
    let key = (TRANSFER_HISTORY_PREFIX, ticket_id);
    let history: Vec<TicketTransferRecord> = env
        .storage()
        .persistent()
        .get(&key)
        .unwrap_or_else(|| Vec::new(env));
    if env.storage().persistent().has(&key) {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    history
}

/// Replace `user` with `replacement` in a ticket's transfer history, keeping
/// the timestamps and the shape of the chain of custody (Issue #1452).
pub fn replace_address_in_transfer_history(
    env: &Env,
    ticket_id: u64,
    user: &Address,
    replacement: &Address,
) {
    let key = (TRANSFER_HISTORY_PREFIX, ticket_id);
    let history: Vec<TicketTransferRecord> = match env.storage().persistent().get(&key) {
        Some(history) => history,
        None => return,
    };

    let mut rewritten: Vec<TicketTransferRecord> = Vec::new(env);
    for record in history.iter() {
        rewritten.push_back(TicketTransferRecord {
            from: if record.from == *user { replacement.clone() } else { record.from },
            to: if record.to == *user { replacement.clone() } else { record.to },
            timestamp: record.timestamp,
        });
    }
    env.storage().persistent().set(&key, &rewritten);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Store a transfer blackout window for an event.
pub fn set_transfer_blackout(env: &Env, event_id: u64, blackout: &TransferBlackout) {
    let key = (TRANSFER_BLACKOUT_PREFIX, event_id);
    env.storage().persistent().set(&key, blackout);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Return an event transfer blackout window if one has been configured.
pub fn get_transfer_blackout(env: &Env, event_id: u64) -> Option<TransferBlackout> {
    let key = (TRANSFER_BLACKOUT_PREFIX, event_id);
    let blackout = env.storage().persistent().get(&key);
    if blackout.is_some() {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    blackout
}

/// Store referral reward state for a referrer in a specific event.
pub fn set_referral_link_record(
    env: &Env,
    event_id: u64,
    referrer: &Address,
    record: &ReferralLinkRecord,
) {
    let key = (REFERRAL_LINK_PREFIX, event_id, referrer.clone());
    env.storage().persistent().set(&key, record);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Load referral reward state for a referrer in a specific event.
pub fn get_referral_link_record(
    env: &Env,
    event_id: u64,
    referrer: &Address,
) -> Option<ReferralLinkRecord> {
    let key = (REFERRAL_LINK_PREFIX, event_id, referrer.clone());
    let record = env.storage().persistent().get(&key);
    if record.is_some() {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    record
}

/// Claim or look up a referral code owner for an event.
pub fn set_referral_code_owner(env: &Env, event_id: u64, link_code: &String, referrer: &Address) {
    let key = (REFERRAL_CODE_PREFIX, event_id, link_code.clone());
    env.storage().persistent().set(&key, referrer);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Load the owner of a referral code for an event.
pub fn get_referral_code_owner(env: &Env, event_id: u64, link_code: &String) -> Option<Address> {
    let key = (REFERRAL_CODE_PREFIX, event_id, link_code.clone());
    let owner = env.storage().persistent().get(&key);
    if owner.is_some() {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    owner
}

/// Mark a buyer as already processed for referral rewards in an event.
pub fn set_referral_purchase_processed(env: &Env, event_id: u64, buyer: &Address) {
    let key = (REFERRAL_PURCHASE_PREFIX, event_id, buyer.clone());
    env.storage().persistent().set(&key, &true);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Return whether a buyer has already been counted for a referral reward in an event.
pub fn has_referral_purchase_processed(env: &Env, event_id: u64, buyer: &Address) -> bool {
    let key = (REFERRAL_PURCHASE_PREFIX, event_id, buyer.clone());
    let has = env.storage().persistent().has(&key);
    if has {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    has
}

// ═══════════════════════════════════════════════════════════════════════════
// VIP TIER STORAGE
// ═══════════════════════════════════════════════════════════════════════════

pub fn set_vip_tier(env: &Env, event_id: u64, tier_name: &String, tier: &VipTier) {
    let key = (VIP_TIER_PREFIX, event_id, tier_name.clone());
    env.storage().persistent().set(&key, tier);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_vip_tier(
    env: &Env,
    event_id: u64,
    tier_name: &String,
) -> Result<VipTier, LumentixError> {
    let key = (VIP_TIER_PREFIX, event_id, tier_name.clone());
    let tier = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(LumentixError::VipTierNotFound)?;
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(tier)
}

pub fn has_vip_tier(env: &Env, event_id: u64, tier_name: &String) -> bool {
    let key = (VIP_TIER_PREFIX, event_id, tier_name.clone());
    env.storage().persistent().has(&key)
}

// ═══════════════════════════════════════════════════════════════════════════
// ACCESSIBILITY STORAGE
// ═══════════════════════════════════════════════════════════════════════════

pub fn set_accessibility_inventory(env: &Env, event_id: u64, inv: &AccessibilityInventory) {
    let key = (ACCESSIBILITY_INV_PREFIX, event_id);
    env.storage().persistent().set(&key, inv);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_accessibility_inventory(
    env: &Env,
    event_id: u64,
) -> Result<AccessibilityInventory, LumentixError> {
    let key = (ACCESSIBILITY_INV_PREFIX, event_id);
    let inv = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(LumentixError::AccessibilityNotConfigured)?;
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(inv)
}

pub fn get_next_accessibility_booking_id(env: &Env) -> u64 {
    let id = env
        .storage()
        .instance()
        .get(&ACC_BOOKING_COUNTER)
        .unwrap_or(1);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
    id
}

pub fn increment_accessibility_booking_id(env: &Env) {
    let next_id = get_next_accessibility_booking_id(env) + 1;
    env.storage().instance().set(&ACC_BOOKING_COUNTER, &next_id);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

pub fn set_accessibility_booking(env: &Env, booking_id: u64, booking: &AccessibilityBooking) {
    let key = (ACCESSIBILITY_BOOKING_PREFIX, booking_id);
    env.storage().persistent().set(&key, booking);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_accessibility_booking(
    env: &Env,
    booking_id: u64,
) -> Result<AccessibilityBooking, LumentixError> {
    let key = (ACCESSIBILITY_BOOKING_PREFIX, booking_id);
    let booking = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(LumentixError::AccessibilityBookingNotFound)?;
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(booking)
}

// ═══════════════════════════════════════════════════════════════════════════
// VENUE LAYOUT / SEAT STORAGE
// ═══════════════════════════════════════════════════════════════════════════

pub fn set_venue_layout(env: &Env, event_id: u64, layout: &VenueLayout) {
    let key = (VENUE_LAYOUT_PREFIX, event_id);
    env.storage().persistent().set(&key, layout);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_venue_layout(env: &Env, event_id: u64) -> Result<VenueLayout, LumentixError> {
    let key = (VENUE_LAYOUT_PREFIX, event_id);
    let layout = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(LumentixError::VenueLayoutNotFound)?;
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(layout)
}

pub fn set_seat(env: &Env, event_id: u64, seat_id: &String, seat: &Seat) {
    let key = (SEAT_PREFIX, event_id, seat_id.clone());
    env.storage().persistent().set(&key, seat);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_seat(env: &Env, event_id: u64, seat_id: &String) -> Result<Seat, LumentixError> {
    let key = (SEAT_PREFIX, event_id, seat_id.clone());
    let seat = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(LumentixError::SeatNotFound)?;
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(seat)
}

// ═══════════════════════════════════════════════════════════════════════════
// CURRENCY CONFIG STORAGE
// ═══════════════════════════════════════════════════════════════════════════

pub fn set_currency_config(env: &Env, code: &String, config: &CurrencyConfig) {
    let key = (CURRENCY_CONFIG_PREFIX, code.clone());
    env.storage().instance().set(&key, config);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

pub fn get_currency_config(env: &Env, code: &String) -> Result<CurrencyConfig, LumentixError> {
    let key = (CURRENCY_CONFIG_PREFIX, code.clone());
    let config = env
        .storage()
        .instance()
        .get(&key)
        .ok_or(LumentixError::UnsupportedCurrency)?;
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
    Ok(config)
}

pub fn has_currency(env: &Env, code: &String) -> bool {
    let key = (CURRENCY_CONFIG_PREFIX, code.clone());
    env.storage().instance().has(&key)
}

// ═══════════════════════════════════════════════════════════════════════════
// WAITLIST STORAGE
// ═══════════════════════════════════════════════════════════════════════════

pub fn get_waitlist_queue(env: &Env, event_id: u64) -> Vec<Address> {
    let key = (WAITLIST_QUEUE_PREFIX, event_id);
    let queue: Vec<Address> = env
        .storage()
        .persistent()
        .get(&key)
        .unwrap_or_else(|| Vec::new(env));
    if env.storage().persistent().has(&key) {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    queue
}

pub fn set_waitlist_queue(env: &Env, event_id: u64, queue: &Vec<Address>) {
    let key = (WAITLIST_QUEUE_PREFIX, event_id);
    env.storage().persistent().set(&key, queue);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_waitlist_offer(env: &Env, event_id: u64, buyer: &Address) -> Option<WaitlistOffer> {
    let key = (WAITLIST_OFFER_PREFIX, event_id, buyer.clone());
    let offer: Option<WaitlistOffer> = env.storage().persistent().get(&key);
    if offer.is_some() {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    offer
}

pub fn set_waitlist_offer(env: &Env, event_id: u64, buyer: &Address, offer: &WaitlistOffer) {
    let key = (WAITLIST_OFFER_PREFIX, event_id, buyer.clone());
    env.storage().persistent().set(&key, offer);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn remove_waitlist_offer(env: &Env, event_id: u64, buyer: &Address) {
    let key = (WAITLIST_OFFER_PREFIX, event_id, buyer.clone());
    env.storage().persistent().remove(&key);
}

pub fn get_waitlist_offer_recipients(env: &Env, event_id: u64) -> Vec<Address> {
    let key = (WAITLIST_OFFER_RECIPIENTS_PREFIX, event_id);
    let recipients: Vec<Address> = env
        .storage()
        .persistent()
        .get(&key)
        .unwrap_or_else(|| Vec::new(env));
    if env.storage().persistent().has(&key) {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    recipients
}

pub fn set_waitlist_offer_recipients(env: &Env, event_id: u64, recipients: &Vec<Address>) {
    let key = (WAITLIST_OFFER_RECIPIENTS_PREFIX, event_id);
    env.storage().persistent().set(&key, recipients);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_waitlist_reserved(env: &Env, event_id: u64) -> u32 {
    let key = (WAITLIST_RESERVED_PREFIX, event_id);
    let reserved: u32 = env.storage().persistent().get(&key).unwrap_or(0);
    if env.storage().persistent().has(&key) {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    reserved
}

pub fn set_waitlist_reserved(env: &Env, event_id: u64, reserved: u32) {
    let key = (WAITLIST_RESERVED_PREFIX, event_id);
    env.storage().persistent().set(&key, &reserved);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

// ═══════════════════════════════════════════════════════════════════════════
// PRICING SCHEDULE STORAGE
// ═══════════════════════════════════════════════════════════════════════════

pub fn set_pricing_schedule(env: &Env, event_id: u64, schedule: &PricingSchedule) {
    let key = (PRICING_SCHEDULE_PREFIX, event_id);
    env.storage().persistent().set(&key, schedule);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_pricing_schedule(env: &Env, event_id: u64) -> Option<PricingSchedule> {
    let key = (PRICING_SCHEDULE_PREFIX, event_id);
    let schedule: Option<PricingSchedule> = env.storage().persistent().get(&key);
    if schedule.is_some() {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    schedule
}

pub fn has_pricing_schedule(env: &Env, event_id: u64) -> bool {
    let key = (PRICING_SCHEDULE_PREFIX, event_id);
    env.storage().persistent().has(&key)
}

// ═══════════════════════════════════════════════════════════════════════════
// DYNAMIC PRICING CURVE / DEMAND WINDOW / DECISION LOG (Issue #1451)
// ═══════════════════════════════════════════════════════════════════════════

const PRICING_CURVE_PREFIX: &str = "PRCCURVE_";
const PRICING_DECISION_PREFIX: &str = "PRCDEC_";
const DEMAND_WINDOW_PREFIX: &str = "DEMANDW_";

/// Length of the rolling window used to derive real-time demand velocity.
pub const DEMAND_WINDOW_SECONDS: u64 = 3_600;

/// Rolling one-hour sales window backing real-time demand velocity.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DemandWindow {
    pub window_start: u64,
    pub purchases_in_window: u32,
}

/// Persist the organizer's configurable pricing curve for an event.
pub fn set_pricing_curve(env: &Env, event_id: u64, curve: &DynamicPricingCurve) {
    let key = (PRICING_CURVE_PREFIX, event_id);
    env.storage().persistent().set(&key, curve);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Fetch the organizer's configurable pricing curve for an event, if any.
pub fn get_pricing_curve(env: &Env, event_id: u64) -> Option<DynamicPricingCurve> {
    let key = (PRICING_CURVE_PREFIX, event_id);
    let curve: Option<DynamicPricingCurve> = env.storage().persistent().get(&key);
    if curve.is_some() {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    curve
}

/// Persist the most recent pricing decision for an event.
pub fn set_pricing_decision(env: &Env, event_id: u64, decision: &PricingDecision) {
    let key = (PRICING_DECISION_PREFIX, event_id);
    env.storage().persistent().set(&key, decision);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Fetch the most recent pricing decision for an event, if any.
pub fn get_pricing_decision(env: &Env, event_id: u64) -> Option<PricingDecision> {
    let key = (PRICING_DECISION_PREFIX, event_id);
    let decision: Option<PricingDecision> = env.storage().persistent().get(&key);
    if decision.is_some() {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    decision
}

/// Read the current rolling demand window for an event (zeroed when absent).
pub fn get_demand_window(env: &Env, event_id: u64) -> DemandWindow {
    let key = (DEMAND_WINDOW_PREFIX, event_id);
    let window: Option<DemandWindow> = env.storage().persistent().get(&key);
    match window {
        Some(w) => {
            env.storage()
                .persistent()
                .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
            w
        }
        None => DemandWindow {
            window_start: 0,
            purchases_in_window: 0,
        },
    }
}

/// Roll `quantity` new sales into the event's demand window, resetting the
/// window when it has aged past `DEMAND_WINDOW_SECONDS`.
pub fn record_pricing_sale(env: &Env, event_id: u64, quantity: u32, now: u64) {
    let key = (DEMAND_WINDOW_PREFIX, event_id);
    let mut window = get_demand_window(env, event_id);

    if window.purchases_in_window == 0
        || now.saturating_sub(window.window_start) >= DEMAND_WINDOW_SECONDS
    {
        window = DemandWindow {
            window_start: now,
            purchases_in_window: quantity,
        };
    } else {
        window.purchases_in_window = window.purchases_in_window.saturating_add(quantity);
    }

    env.storage().persistent().set(&key, &window);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Sales per hour represented by the current demand window.
pub fn get_demand_velocity_per_hour(env: &Env, event_id: u64) -> u64 {
    let window = get_demand_window(env, event_id);
    if window.purchases_in_window == 0 {
        return 0;
    }

    let now = env.ledger().timestamp();
    let elapsed = now.saturating_sub(window.window_start);
    if elapsed >= DEMAND_WINDOW_SECONDS {
        return 0;
    }
    if elapsed == 0 {
        // Purchases recorded in the same ledger second as the caller: treat
        // the window as full-length so early sales are not over-weighted.
        return (window.purchases_in_window as u64 * 3_600) / DEMAND_WINDOW_SECONDS;
    }
    (window.purchases_in_window as u64 * 3_600) / elapsed
}

// ═══════════════════════════════════════════════════════════════════════════
// GEO-FENCE STORAGE (Issue #1448)
// ═══════════════════════════════════════════════════════════════════════════

const GEO_FENCE_PREFIX: &str = "GEOFENCE_";
const BUYER_GEO_PREFIX: &str = "BUYERGEO_";

/// Persist the geo-fence rules for an event.
pub fn set_geo_fence_rules(env: &Env, event_id: u64, rules: &GeoFenceRules) {
    let key = (GEO_FENCE_PREFIX, event_id);
    env.storage().persistent().set(&key, rules);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Fetch the geo-fence rules for an event, if any.
pub fn get_geo_fence_rules(env: &Env, event_id: u64) -> Option<GeoFenceRules> {
    let key = (GEO_FENCE_PREFIX, event_id);
    let rules: Option<GeoFenceRules> = env.storage().persistent().get(&key);
    if rules.is_some() {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    rules
}

/// Persist a buyer's attested region for an event.
pub fn set_buyer_geo_location(env: &Env, event_id: u64, buyer: &Address, country_code: &String) {
    let key = (BUYER_GEO_PREFIX, event_id, buyer.clone());
    env.storage().persistent().set(&key, country_code);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Fetch a buyer's attested region for an event, if any.
pub fn get_buyer_geo_location(env: &Env, event_id: u64, buyer: &Address) -> Option<String> {
    let key = (BUYER_GEO_PREFIX, event_id, buyer.clone());
    let country: Option<String> = env.storage().persistent().get(&key);
    if country.is_some() {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    country
}

// ═══════════════════════════════════════════════════════════════════════════
// MINT GAS TRACKING STORAGE
// ═══════════════════════════════════════════════════════════════════════════

pub fn get_mint_gas_usage(env: &Env, event_id: u64) -> MintGasUsage {
    let key = (MINT_GAS_PREFIX, event_id);
    let usage: MintGasUsage = env.storage().persistent().get(&key).unwrap_or(MintGasUsage {
        total_mints: 0,
        total_tickets_minted: 0,
        total_resource_units: 0,
        last_batch_quantity: 0,
        last_batch_resource_units: 0,
        last_updated: 0,
    });
    if env.storage().persistent().has(&key) {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    usage
}

pub fn record_mint_gas_usage(env: &Env, event_id: u64, quantity: u32, resource_units: u64) {
    let key = (MINT_GAS_PREFIX, event_id);
    let mut usage = get_mint_gas_usage(env, event_id);
    usage.total_mints = usage.total_mints.saturating_add(1);
    usage.total_tickets_minted = usage.total_tickets_minted.saturating_add(quantity);
    usage.total_resource_units = usage.total_resource_units.saturating_add(resource_units);
    usage.last_batch_quantity = quantity;
    usage.last_batch_resource_units = resource_units;
    usage.last_updated = env.ledger().timestamp();
    env.storage().persistent().set(&key, &usage);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

// ═══════════════════════════════════════════════════════════════════════════
// STREAMING DELIVERY STORAGE
// ═══════════════════════════════════════════════════════════════════════════

pub fn set_stream_delivery_config(env: &Env, event_id: u64, config: &StreamDeliveryConfig) {
    let key = (STREAM_DELIVERY_PREFIX, event_id);
    env.storage().persistent().set(&key, config);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_stream_delivery_config(env: &Env, event_id: u64) -> Option<StreamDeliveryConfig> {
    let key = (STREAM_DELIVERY_PREFIX, event_id);
    let config: Option<StreamDeliveryConfig> = env.storage().persistent().get(&key);
    if config.is_some() {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    config
}

pub fn set_stream_performance_metrics(env: &Env, event_id: u64, metrics: &StreamPerformanceMetrics) {
    let key = (STREAM_PERF_PREFIX, event_id);
    env.storage().persistent().set(&key, metrics);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_stream_performance_metrics(env: &Env, event_id: u64) -> Option<StreamPerformanceMetrics> {
    let key = (STREAM_PERF_PREFIX, event_id);
    let metrics: Option<StreamPerformanceMetrics> = env.storage().persistent().get(&key);
    if metrics.is_some() {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    metrics
}

// ═══════════════════════════════════════════════════════════════════════════
// INSURANCE STORAGE
// ═══════════════════════════════════════════════════════════════════════════

/// Get next insurance policy ID
pub fn get_next_insurance_policy_id(env: &Env) -> u64 {
    let id = env
        .storage()
        .instance()
        .get(&INSURANCE_POLICY_ID_COUNTER)
        .unwrap_or(1);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
    id
}

/// Increment insurance policy ID counter
pub fn increment_insurance_policy_id(env: &Env) {
    let next_id = get_next_insurance_policy_id(env) + 1;
    env.storage()
        .instance()
        .set(&INSURANCE_POLICY_ID_COUNTER, &next_id);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

/// Set insurance policy
pub fn set_insurance_policy(env: &Env, policy_id: u64, policy: &InsurancePolicy) {
    let key = (INSURANCE_POLICY_PREFIX, policy_id);
    env.storage().persistent().set(&key, policy);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Get insurance policy
pub fn get_insurance_policy(env: &Env, policy_id: u64) -> Result<InsurancePolicy, LumentixError> {
    let key = (INSURANCE_POLICY_PREFIX, policy_id);
    let policy = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(LumentixError::InsurancePolicyNotFound)?;
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(policy)
}

/// Get insurance policy by ticket ID
pub fn get_insurance_policy_by_ticket(
    env: &Env,
    ticket_id: u64,
) -> Result<InsurancePolicy, LumentixError> {
    // Note: In a production system, you'd want a more efficient lookup
    // For now, we'll iterate through policies (this is simplified)
    let policy_id = get_next_insurance_policy_id(env);
    for i in 1..policy_id {
        let key = (INSURANCE_POLICY_PREFIX, i);
        if let Some(policy) = env
            .storage()
            .persistent()
            .get::<(&str, u64), InsurancePolicy>(&key)
        {
            if policy.ticket_id == ticket_id {
                env.storage().persistent().extend_ttl(
                    &key,
                    PERSISTENT_LIFETIME,
                    PERSISTENT_LIFETIME,
                );
                return Ok(policy);
            }
        }
    }
    Err(LumentixError::InsurancePolicyNotFound)
}

/// Get insurance pool
pub fn get_insurance_pool(env: &Env) -> InsurancePool {
    let pool: InsurancePool =
        env.storage()
            .instance()
            .get(&INSURANCE_POOL)
            .unwrap_or(InsurancePool {
                total_balance: 0,
                total_policies: 0,
                total_claims_paid: 0,
            });
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
    pool
}

/// Set insurance pool
pub fn set_insurance_pool(env: &Env, pool: &InsurancePool) {
    env.storage().instance().set(&INSURANCE_POOL, pool);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

/// Add to insurance pool balance
pub fn add_to_insurance_pool(env: &Env, amount: i128) {
    let mut pool = get_insurance_pool(env);
    pool.total_balance += amount;
    set_insurance_pool(env, &pool);
}

/// Deduct from insurance pool balance
pub fn deduct_from_insurance_pool(env: &Env, amount: i128) -> Result<(), LumentixError> {
    let mut pool = get_insurance_pool(env);
    if pool.total_balance < amount {
        return Err(LumentixError::InsufficientInsurancePool);
    }
    pool.total_balance -= amount;
    pool.total_claims_paid += amount;
    set_insurance_pool(env, &pool);
    Ok(())
}

/// Increment total policies count in insurance pool
pub fn increment_total_policies(env: &Env) {
    let mut pool = get_insurance_pool(env);
    pool.total_policies += 1;
    set_insurance_pool(env, &pool);
}

// ═══════════════════════════════════════════════════════════════════════════
// REVIEW & REPUTATION STORAGE
// ═══════════════════════════════════════════════════════════════════════════

/// Get next review ID
pub fn get_next_review_id(env: &Env) -> u64 {
    let id = env
        .storage()
        .instance()
        .get(&REVIEW_ID_COUNTER)
        .unwrap_or(1u64);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
    id
}

/// Increment review ID counter
pub fn increment_review_id(env: &Env) {
    let next_id = get_next_review_id(env) + 1;
    env.storage().instance().set(&REVIEW_ID_COUNTER, &next_id);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

/// Persist a review
pub fn set_review(env: &Env, review_id: u64, review: &EventReview) {
    let key = (REVIEW_PREFIX, review_id);
    env.storage().persistent().set(&key, review);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Fetch a review by ID
pub fn get_review(env: &Env, review_id: u64) -> Result<EventReview, LumentixError> {
    let key = (REVIEW_PREFIX, review_id);
    let review = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(LumentixError::ReviewNotFound)?;
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(review)
}

/// Record that a reviewer has already reviewed an event (duplicate guard).
/// Key: (reviewer, event_id) → review_id
pub fn set_reviewer_event(env: &Env, reviewer: &Address, event_id: u64, review_id: u64) {
    let key = (REVIEWER_EVENT_PREFIX, reviewer.clone(), event_id);
    env.storage().persistent().set(&key, &review_id);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Check whether a reviewer has already reviewed an event
pub fn has_reviewer_reviewed(env: &Env, reviewer: &Address, event_id: u64) -> bool {
    let key = (REVIEWER_EVENT_PREFIX, reviewer.clone(), event_id);
    env.storage().persistent().has(&key)
}

/// Persist an organizer's reputation record
pub fn set_organizer_reputation(env: &Env, organizer: &Address, rep: &OrganizerReputation) {
    let key = (ORGANIZER_REPUTATION_PREFIX, organizer.clone());
    env.storage().persistent().set(&key, rep);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Fetch an organizer's reputation record
pub fn get_organizer_reputation(env: &Env, organizer: &Address) -> OrganizerReputation {
    let key = (ORGANIZER_REPUTATION_PREFIX, organizer.clone());
    let rep: OrganizerReputation =
        env.storage()
            .persistent()
            .get(&key)
            .unwrap_or(OrganizerReputation {
                organizer: organizer.clone(),
                reputation_score: 0,
                average_rating_x100: 0,
                total_reviews: 0,
                total_ratings_sum: 0,
            });
    if env.storage().persistent().has(&key) {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    rep
}

// ═══════════════════════════════════════════════════════════════════════════
// UPGRADE MECHANISM STORAGE
// ═══════════════════════════════════════════════════════════════════════════

const UPGRADE_PROPOSAL_COUNTER: &str = "UPGRADE_CTR";
const UPGRADE_PROPOSAL_PREFIX: &str = "UPROP_";
const UPGRADE_VOTE_PREFIX: &str = "UVOTE_";
const UPGRADE_GOVERNANCE_CONFIG: &str = "UPGRADE_GOV";
const UPGRADE_PROPOSAL_HASH_PREFIX: &str = "UPROPHASH_";

pub fn get_next_upgrade_proposal_id(env: &Env) -> u64 {
    let id = env
        .storage()
        .instance()
        .get(&UPGRADE_PROPOSAL_COUNTER)
        .unwrap_or(1);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
    id
}

pub fn increment_upgrade_proposal_id(env: &Env) {
    let next_id = get_next_upgrade_proposal_id(env) + 1;
    env.storage()
        .instance()
        .set(&UPGRADE_PROPOSAL_COUNTER, &next_id);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

pub fn set_upgrade_proposal(env: &Env, proposal_id: u64, proposal: &UpgradeProposal) {
    let key = (UPGRADE_PROPOSAL_PREFIX, proposal_id);
    env.storage().persistent().set(&key, proposal);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_upgrade_proposal(env: &Env, proposal_id: u64) -> Result<UpgradeProposal, LumentixError> {
    let key = (UPGRADE_PROPOSAL_PREFIX, proposal_id);
    let proposal = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(LumentixError::UpgradeProposalNotFound)?;
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(proposal)
}

pub fn has_upgrade_proposal_by_hash(env: &Env, wasm_hash: &BytesN<32>) -> bool {
    let key = (UPGRADE_PROPOSAL_HASH_PREFIX, wasm_hash.clone());
    env.storage().persistent().has(&key)
}

pub fn set_upgrade_proposal_hash(env: &Env, wasm_hash: &BytesN<32>, proposal_id: u64) {
    let key = (UPGRADE_PROPOSAL_HASH_PREFIX, wasm_hash.clone());
    env.storage().persistent().set(&key, &proposal_id);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn set_upgrade_proposal_members(env: &Env, proposal_id: u64, members: &Vec<Address>) {
    let key = ("UPROP_MEMBERS", proposal_id);
    env.storage().persistent().set(&key, members);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn is_upgrade_proposal_member(env: &Env, proposal_id: u64, member: &Address) -> bool {
    let key = ("UPROP_MEMBERS", proposal_id);
    if !env.storage().persistent().has(&key) {
        return false;
    }
    let members: Vec<Address> = env
        .storage()
        .persistent()
        .get(&key)
        .unwrap();
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);

    for i in 0..members.len() {
        if members.get(i).unwrap() == member.clone() {
            return true;
        }
    }
    false
}

pub fn set_upgrade_governance_config(env: &Env, config: &UpgradeGovernanceConfig) {
    env.storage()
        .instance()
        .set(&UPGRADE_GOVERNANCE_CONFIG, config);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

pub fn get_upgrade_governance_config(env: &Env) -> UpgradeGovernanceConfig {
    let config: UpgradeGovernanceConfig = env
        .storage()
        .instance()
        .get(&UPGRADE_GOVERNANCE_CONFIG)
        .unwrap_or(UpgradeGovernanceConfig {
            voting_period_seconds: 604800, // 7 days
            required_approval_percentage: 60,
            governance_members: Vec::new(env),
        });
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
    config
}

pub fn set_upgrade_vote(env: &Env, proposal_id: u64, voter: &Address, vote: &UpgradeVote) {
    let key = (UPGRADE_VOTE_PREFIX, proposal_id, voter.clone());
    env.storage().persistent().set(&key, vote);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_upgrade_vote(env: &Env, proposal_id: u64, voter: &Address) -> Option<UpgradeVote> {
    let key = (UPGRADE_VOTE_PREFIX, proposal_id, voter.clone());
    let vote: Option<UpgradeVote> = env.storage().persistent().get(&key);
    if vote.is_some() {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    vote
}

// ═══════════════════════════════════════════════════════════════════════════
// CARBON OFFSET STORAGE
// ═══════════════════════════════════════════════════════════════════════════

const CARBON_FOOTPRINT_PREFIX: &str = "CFOOT_";
const CARBON_OFFSET_PURCHASE_PREFIX: &str = "COFFSET_";
const CARBON_OFFSET_PURCHASE_COUNTER: &str = "COFFSET_CTR";
const ENVIRONMENTAL_IMPACT_PREFIX: &str = "ENVIMP_";

pub fn get_next_carbon_offset_purchase_id(env: &Env) -> u64 {
    let id = env
        .storage()
        .instance()
        .get(&CARBON_OFFSET_PURCHASE_COUNTER)
        .unwrap_or(1);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
    id
}

pub fn increment_carbon_offset_purchase_id(env: &Env) {
    let next_id = get_next_carbon_offset_purchase_id(env) + 1;
    env.storage()
        .instance()
        .set(&CARBON_OFFSET_PURCHASE_COUNTER, &next_id);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

pub fn set_carbon_footprint(env: &Env, event_id: u64, footprint: &CarbonFootprint) {
    let key = (CARBON_FOOTPRINT_PREFIX, event_id);
    env.storage().persistent().set(&key, footprint);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_carbon_footprint(env: &Env, event_id: u64) -> Option<CarbonFootprint> {
    let key = (CARBON_FOOTPRINT_PREFIX, event_id);
    let footprint: Option<CarbonFootprint> = env.storage().persistent().get(&key);
    if footprint.is_some() {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    footprint
}

pub fn set_carbon_offset_purchase(env: &Env, purchase_id: u64, purchase: &CarbonOffsetPurchase) {
    let key = (CARBON_OFFSET_PURCHASE_PREFIX, purchase_id);
    env.storage().persistent().set(&key, purchase);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_carbon_offset_purchase(
    env: &Env,
    purchase_id: u64,
) -> Result<CarbonOffsetPurchase, LumentixError> {
    let key = (CARBON_OFFSET_PURCHASE_PREFIX, purchase_id);
    let purchase = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(LumentixError::CarbonOffsetNotFound)?;
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(purchase)
}

pub fn set_environmental_impact(env: &Env, event_id: u64, impact: &EnvironmentalImpact) {
    let key = (ENVIRONMENTAL_IMPACT_PREFIX, event_id);
    env.storage().persistent().set(&key, impact);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_environmental_impact(env: &Env, event_id: u64) -> EnvironmentalImpact {
    let key = (ENVIRONMENTAL_IMPACT_PREFIX, event_id);
    let impact: EnvironmentalImpact =
        env.storage()
            .persistent()
            .get(&key)
            .unwrap_or(EnvironmentalImpact {
                event_id,
                total_footprint_kg: 0,
                total_offset_kg: 0,
                net_impact_kg: 0,
                total_purchases: 0,
                neutral_status: false,
            });
    if env.storage().persistent().has(&key) {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    impact
}

// ═══════════════════════════════════════════════════════════════════════════
// IDENTITY VERIFICATION STORAGE
// ═══════════════════════════════════════════════════════════════════════════

const IDENTITY_CREDENTIAL_PREFIX: &str = "IDCRED_";
const IDENTITY_CREDENTIAL_COUNTER: &str = "IDCRED_CTR";
const IDENTITY_CREDENTIAL_BY_SUBJECT_PREFIX: &str = "IDSUB_";
const IDENTITY_PROVIDER_PREFIX: &str = "IDPROV_";

pub fn get_next_identity_credential_id(env: &Env) -> u64 {
    let id = env
        .storage()
        .instance()
        .get(&IDENTITY_CREDENTIAL_COUNTER)
        .unwrap_or(1);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
    id
}

pub fn increment_identity_credential_id(env: &Env) {
    let next_id = get_next_identity_credential_id(env) + 1;
    env.storage()
        .instance()
        .set(&IDENTITY_CREDENTIAL_COUNTER, &next_id);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

pub fn set_identity_credential(env: &Env, credential_id: u64, credential: &IdentityCredential) {
    let key = (IDENTITY_CREDENTIAL_PREFIX, credential_id);
    env.storage().persistent().set(&key, credential);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_identity_credential(
    env: &Env,
    credential_id: u64,
) -> Result<IdentityCredential, LumentixError> {
    let key = (IDENTITY_CREDENTIAL_PREFIX, credential_id);
    let credential = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(LumentixError::IdentityCredentialNotFound)?;
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(credential)
}

pub fn set_identity_credential_by_subject(
    env: &Env,
    subject: &Address,
    provider: &IdentityProvider,
    credential_id: u64,
) {
    let key = (
        IDENTITY_CREDENTIAL_BY_SUBJECT_PREFIX,
        subject.clone(),
        provider.clone(),
    );
    env.storage().persistent().set(&key, &credential_id);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_identity_credential_by_subject(
    env: &Env,
    subject: &Address,
    provider: &IdentityProvider,
) -> Option<u64> {
    let key = (
        IDENTITY_CREDENTIAL_BY_SUBJECT_PREFIX,
        subject.clone(),
        provider.clone(),
    );
    let id: Option<u64> = env.storage().persistent().get(&key);
    if id.is_some() {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    id
}

pub fn register_identity_provider(env: &Env, provider: &IdentityProvider, supported: bool) {
    let key = (IDENTITY_PROVIDER_PREFIX, provider.clone());
    env.storage().instance().set(&key, &supported);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

pub fn is_identity_provider_supported(env: &Env, provider: &IdentityProvider) -> bool {
    let key = (IDENTITY_PROVIDER_PREFIX, provider.clone());
    env.storage().instance().get(&key).unwrap_or(false)
}

// ═══════════════════════════════════════════════════════════════════════════
// CROSS-CHAIN TICKET PORTABILITY STORAGE
// ═══════════════════════════════════════════════════════════════════════════

const CROSS_CHAIN_TRANSFER_PREFIX: &str = "CCTRANS_";
const CROSS_CHAIN_TRANSFER_COUNTER: &str = "CCTRANS_CTR";
const BRIDGE_TRANSACTION_PREFIX: &str = "BRIDGETX_";
const BRIDGE_PAUSED_KEY: &str = "BRIDGE_PAUSED";
const SUPPORTED_CHAIN_PREFIX: &str = "SUPCHAIN_";

pub fn get_next_cross_chain_transfer_id(env: &Env) -> u64 {
    let id = env
        .storage()
        .instance()
        .get(&CROSS_CHAIN_TRANSFER_COUNTER)
        .unwrap_or(1);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
    id
}

pub fn increment_cross_chain_transfer_id(env: &Env) {
    let next_id = get_next_cross_chain_transfer_id(env) + 1;
    env.storage()
        .instance()
        .set(&CROSS_CHAIN_TRANSFER_COUNTER, &next_id);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

pub fn set_cross_chain_transfer(env: &Env, transfer_id: u64, transfer: &CrossChainTransfer) {
    let key = (CROSS_CHAIN_TRANSFER_PREFIX, transfer_id);
    env.storage().persistent().set(&key, transfer);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_cross_chain_transfer(
    env: &Env,
    transfer_id: u64,
) -> Result<CrossChainTransfer, LumentixError> {
    let key = (CROSS_CHAIN_TRANSFER_PREFIX, transfer_id);
    let transfer = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(LumentixError::CrossChainTransferNotFound)?;
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(transfer)
}

pub fn set_bridge_transaction(env: &Env, tx_hash: &String, tx: &BridgeTransaction) {
    let key = (BRIDGE_TRANSACTION_PREFIX, tx_hash.clone());
    env.storage().persistent().set(&key, tx);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_bridge_transaction(env: &Env, tx_hash: &String) -> Option<BridgeTransaction> {
    let key = (BRIDGE_TRANSACTION_PREFIX, tx_hash.clone());
    let tx: Option<BridgeTransaction> = env.storage().persistent().get(&key);
    if tx.is_some() {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    tx
}

pub fn set_bridge_paused(env: &Env, paused: bool) {
    env.storage().instance().set(&BRIDGE_PAUSED_KEY, &paused);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

pub fn is_bridge_paused(env: &Env) -> bool {
    env.storage()
        .instance()
        .get(&BRIDGE_PAUSED_KEY)
        .unwrap_or(false)
}

pub fn register_supported_chain(env: &Env, chain: &String, supported: bool) {
    let key = (SUPPORTED_CHAIN_PREFIX, chain.clone());
    env.storage().instance().set(&key, &supported);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

pub fn is_chain_supported(env: &Env, chain: &String) -> bool {
    let key = (SUPPORTED_CHAIN_PREFIX, chain.clone());
    env.storage().instance().get(&key).unwrap_or(false)
}

// ═══════════════════════════════════════════════════════════════════════════
// MERCHANDISE & NFT COLLECTIBLE STORAGE
// ═══════════════════════════════════════════════════════════════════════════

const MERCHANDISE_PREFIX: &str = "MERCH_";
const MERCHANDISE_COUNTER: &str = "MERCH_CTR";
const NFT_PREFIX: &str = "NFT_";
const NFT_COUNTER: &str = "NFT_CTR";
const COLLECTIBLE_INVENTORY_PREFIX: &str = "COLINV_";

/// Get next merchandise ID
pub fn get_next_merchandise_id(env: &Env) -> u64 {
    let id = env
        .storage()
        .instance()
        .get(&MERCHANDISE_COUNTER)
        .unwrap_or(1);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
    id
}

/// Increment merchandise ID counter
pub fn increment_merchandise_id(env: &Env) {
    let next_id = get_next_merchandise_id(env) + 1;
    env.storage()
        .instance()
        .set(&MERCHANDISE_COUNTER, &next_id);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

/// Set merchandise item
pub fn set_merchandise(env: &Env, merchandise_id: u64, item: &EventMerchandise) {
    let key = (MERCHANDISE_PREFIX, merchandise_id);
    env.storage().persistent().set(&key, item);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Get merchandise item
pub fn get_merchandise(
    env: &Env,
    merchandise_id: u64,
) -> Result<EventMerchandise, LumentixError> {
    let key = (MERCHANDISE_PREFIX, merchandise_id);
    let item = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(LumentixError::MerchandiseNotFound)?;
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(item)
}

/// Get next NFT ID
pub fn get_next_nft_id(env: &Env) -> u64 {
    let id = env
        .storage()
        .instance()
        .get(&NFT_COUNTER)
        .unwrap_or(1);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
    id
}

/// Increment NFT ID counter
pub fn increment_nft_id(env: &Env) {
    let next_id = get_next_nft_id(env) + 1;
    env.storage().instance().set(&NFT_COUNTER, &next_id);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

/// Set NFT collectible
pub fn set_nft(env: &Env, nft_id: u64, nft: &NftCollectible) {
    let key = (NFT_PREFIX, nft_id);
    env.storage().persistent().set(&key, nft);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Get NFT collectible
pub fn get_nft(env: &Env, nft_id: u64) -> Result<NftCollectible, LumentixError> {
    let key = (NFT_PREFIX, nft_id);
    let nft = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(LumentixError::NftNotFound)?;
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(nft)
}

/// Set collectible inventory for an event
pub fn set_collectible_inventory(env: &Env, event_id: u64, inv: &CollectibleInventory) {
    let key = (COLLECTIBLE_INVENTORY_PREFIX, event_id);
    env.storage().persistent().set(&key, inv);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Get collectible inventory for an event
pub fn get_collectible_inventory(
    env: &Env,
    event_id: u64,
) -> Result<CollectibleInventory, LumentixError> {
    let key = (COLLECTIBLE_INVENTORY_PREFIX, event_id);
    let inv = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(LumentixError::CollectibleInventoryNotFound)?;
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(inv)
}

/// Check if collectible inventory exists for an event
pub fn has_collectible_inventory(env: &Env, event_id: u64) -> bool {
    let key = (COLLECTIBLE_INVENTORY_PREFIX, event_id);
    env.storage().persistent().has(&key)
}

// ═══════════════════════════════════════════════════════════════════════════
// Dynamic Venue Space Allocation Storage Helpers
// ═══════════════════════════════════════════════════════════════════════════

pub fn set_venue_space_allocation(env: &Env, event_id: u64, venue_id: &String, space_id: &String, alloc: &VenueSpaceAllocation) {
    let key = (VENUE_ALLOC_PREFIX, event_id, venue_id.clone(), space_id.clone());
    env.storage().persistent().set(&key, alloc);
    env.storage().persistent().extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_venue_space_allocation(env: &Env, event_id: u64, venue_id: &String, space_id: &String) -> Result<VenueSpaceAllocation, LumentixError> {
    let key = (VENUE_ALLOC_PREFIX, event_id, venue_id.clone(), space_id.clone());
    let alloc = env.storage().persistent().get(&key).ok_or(LumentixError::VenueSpaceAllocationNotFound)?;
    env.storage().persistent().extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(alloc)
}

pub fn has_venue_space_allocation(env: &Env, event_id: u64, venue_id: &String, space_id: &String) -> bool {
    let key = (VENUE_ALLOC_PREFIX, event_id, venue_id.clone(), space_id.clone());
    env.storage().persistent().has(&key)
}

// ═══════════════════════════════════════════════════════════════════════════
// Subscription-Based Access Passes Storage Helpers
// ═══════════════════════════════════════════════════════════════════════════

pub fn get_next_plan_id(env: &Env) -> u64 {
    let id = env.storage().instance().get(&PLAN_ID_COUNTER).unwrap_or(1);
    env.storage().instance().extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
    id
}

pub fn increment_plan_id(env: &Env) {
    let next_id = get_next_plan_id(env) + 1;
    env.storage().instance().set(&PLAN_ID_COUNTER, &next_id);
    env.storage().instance().extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

pub fn set_subscription_plan(env: &Env, plan_id: u64, plan: &SubscriptionPlan) {
    let key = (SUB_PLAN_PREFIX, plan_id);
    env.storage().persistent().set(&key, plan);
    env.storage().persistent().extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_subscription_plan(env: &Env, plan_id: u64) -> Result<SubscriptionPlan, LumentixError> {
    let key = (SUB_PLAN_PREFIX, plan_id);
    let plan = env.storage().persistent().get(&key).ok_or(LumentixError::SubscriptionPlanNotFound)?;
    env.storage().persistent().extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(plan)
}

pub fn set_subscription_status(env: &Env, subscriber: &Address, plan_id: u64, status: &SubscriptionStatus) {
    let key = (SUB_STATUS_PREFIX, subscriber.clone(), plan_id);
    env.storage().persistent().set(&key, status);
    env.storage().persistent().extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_subscription_status(env: &Env, subscriber: &Address, plan_id: u64) -> Result<SubscriptionStatus, LumentixError> {
    let key = (SUB_STATUS_PREFIX, subscriber.clone(), plan_id);
    let status = env.storage().persistent().get(&key).ok_or(LumentixError::SubscriptionInactive)?;
    env.storage().persistent().extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(status)
}

// ═══════════════════════════════════════════════════════════════════════════
// Comprehensive Security Monitoring Storage Helpers
// ═══════════════════════════════════════════════════════════════════════════

pub fn get_next_incident_id(env: &Env) -> u64 {
    let id = env.storage().instance().get(&INCIDENT_COUNTER).unwrap_or(1);
    env.storage().instance().extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
    id
}

pub fn increment_incident_id(env: &Env) {
    let next_id = get_next_incident_id(env) + 1;
    env.storage().instance().set(&INCIDENT_COUNTER, &next_id);
    env.storage().instance().extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

pub fn set_security_incident(env: &Env, incident_id: u64, incident: &SecurityIncident) {
    let key = (INCIDENT_PREFIX, incident_id);
    env.storage().persistent().set(&key, incident);
    env.storage().persistent().extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_security_incident(env: &Env, incident_id: u64) -> Result<SecurityIncident, LumentixError> {
    let key = (INCIDENT_PREFIX, incident_id);
    let incident = env.storage().persistent().get(&key).ok_or(LumentixError::SecurityIncidentNotFound)?;
    env.storage().persistent().extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(incident)
}

// ═══════════════════════════════════════════════════════════════════════════
// Personalization Engine Storage Helpers
// ═══════════════════════════════════════════════════════════════════════════

pub fn set_user_preferences(env: &Env, user: &Address, prefs: &UserPreferences) {
    let key = (USER_PREFS_PREFIX, user.clone());
    env.storage().persistent().set(&key, prefs);
    env.storage().persistent().extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_user_preferences(env: &Env, user: &Address) -> Result<UserPreferences, LumentixError> {
    let key = (USER_PREFS_PREFIX, user.clone());
    let prefs = env.storage().persistent().get(&key).ok_or(LumentixError::Unauthorized)?;
    env.storage().persistent().extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(prefs)
}

// ═══════════════════════════════════════════════════════════════════════════
// DID / TICKET LINKING STORAGE
// ═══════════════════════════════════════════════════════════════════════════

const TICKET_DID_PREFIX: &str = "TICKDID_";

pub fn set_ticket_did_association(env: &Env, ticket_id: u64, association: &TicketDidAssociation) {
    let key = (TICKET_DID_PREFIX, ticket_id);
    env.storage().persistent().set(&key, association);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_ticket_did_association(
    env: &Env,
    ticket_id: u64,
) -> Result<TicketDidAssociation, LumentixError> {
    let key = (TICKET_DID_PREFIX, ticket_id);
    let association = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(LumentixError::TicketDidLinkNotFound)?;
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(association)
}

pub fn has_ticket_did_association(env: &Env, ticket_id: u64) -> bool {
    let key = (TICKET_DID_PREFIX, ticket_id);
    env.storage().persistent().has(&key)
}

// ═══════════════════════════════════════════════════════════════════════════
// RESALE PRICE CEILING STORAGE
// ═══════════════════════════════════════════════════════════════════════════

const PRICE_CEILING_PREFIX: &str = "PRICECEIL_";

pub fn set_price_ceiling(env: &Env, event_id: u64, ceiling: &ResalePriceCeiling) {
    let key = (PRICE_CEILING_PREFIX, event_id);
    env.storage().persistent().set(&key, ceiling);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_price_ceiling(env: &Env, event_id: u64) -> Result<ResalePriceCeiling, LumentixError> {
    let key = (PRICE_CEILING_PREFIX, event_id);
    let ceiling = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(LumentixError::PriceCeilingNotFound)?;
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(ceiling)
}

pub fn has_price_ceiling(env: &Env, event_id: u64) -> bool {
    let key = (PRICE_CEILING_PREFIX, event_id);
    env.storage().persistent().has(&key)
}

// ═══════════════════════════════════════════════════════════════════════════
// MEMORABILIA CLAIM STORAGE
// ═══════════════════════════════════════════════════════════════════════════

const MEMORABILIA_CLAIM_PREFIX: &str = "MEMCLAIM_";

pub fn set_memorabilia_claim(env: &Env, ticket_id: u64, claim: &MemorabiliaClaim) {
    let key = (MEMORABILIA_CLAIM_PREFIX, ticket_id);
    env.storage().persistent().set(&key, claim);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_memorabilia_claim(
    env: &Env,
    ticket_id: u64,
) -> Result<MemorabiliaClaim, LumentixError> {
    let key = (MEMORABILIA_CLAIM_PREFIX, ticket_id);
    let claim = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(LumentixError::MemorabiliaClaimNotFound)?;
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(claim)
}

pub fn has_memorabilia_claimed(env: &Env, ticket_id: u64) -> bool {
    let key = (MEMORABILIA_CLAIM_PREFIX, ticket_id);
    env.storage().persistent().has(&key)
}

// ── ZKP Storage ────────────────────────────────────────────────────────────

pub fn set_zkp_params(env: &Env, params: &String) {
    env.storage().instance().set(&ZKP_PARAMS, params);
}

pub fn get_zkp_params(env: &Env) -> Option<String> {
    env.storage().instance().get(&ZKP_PARAMS)
}

// ── Compliance Storage ─────────────────────────────────────────────────────

pub fn set_compliance_rules(env: &Env, rules: &String) {
    env.storage().instance().set(&COMPLIANCE_RULES, rules);
}

pub fn get_compliance_rules(env: &Env) -> Option<String> {
    env.storage().instance().get(&COMPLIANCE_RULES)
}

// ── Staff Role Storage ─────────────────────────────────────────────────────

pub fn set_staff_role(env: &Env, organizer: &Address, staff: &Address, role: &String) {
    let key = (STAFF_ROLE_PREFIX, organizer.clone(), staff.clone());
    env.storage().persistent().set(&key, role);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_staff_role(env: &Env, organizer: &Address, staff: &Address) -> Option<String> {
    let key = (STAFF_ROLE_PREFIX, organizer.clone(), staff.clone());
    let role = env.storage().persistent().get(&key);
    if role.is_some() {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    role
}

pub fn remove_staff_role(env: &Env, organizer: &Address, staff: &Address) {
    let key = (STAFF_ROLE_PREFIX, organizer.clone(), staff.clone());
    env.storage().persistent().remove(&key);
}

// ── Visual Layout Storage ──────────────────────────────────────────────────

pub fn set_visual_layout(env: &Env, event_id: u64, layout_data: &String) {
    let key = (VISUAL_LAYOUT_PREFIX, event_id);
    env.storage().persistent().set(&key, layout_data);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_visual_layout(env: &Env, event_id: u64) -> Option<String> {
    let key = (VISUAL_LAYOUT_PREFIX, event_id);
    let layout = env.storage().persistent().get(&key);
    if layout.is_some() {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    layout
}

// ═══════════════════════════════════════════════════════════════════════════
// ANONYMOUS SURVEY STORAGE
// ═══════════════════════════════════════════════════════════════════════════

/// Get the next survey response ID
pub fn get_next_survey_id(env: &Env) -> u64 {
    let id = env
        .storage()
        .instance()
        .get(&SURVEY_ID_COUNTER)
        .unwrap_or(1u64);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
    id
}

/// Increment the survey response ID counter
pub fn increment_survey_id(env: &Env) {
    let next_id = get_next_survey_id(env) + 1;
    env.storage().instance().set(&SURVEY_ID_COUNTER, &next_id);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

/// Persist an anonymous survey response
pub fn set_survey_response(env: &Env, survey_id: u64, response: &AnonymousSurveyResponse) {
    let key = (SURVEY_PREFIX, survey_id);
    env.storage().persistent().set(&key, response);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Fetch an anonymous survey response by ID
pub fn get_survey_response(
    env: &Env,
    survey_id: u64,
) -> Result<AnonymousSurveyResponse, LumentixError> {
    let key = (SURVEY_PREFIX, survey_id);
    let response = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(LumentixError::NoSurveyResponses)?;
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(response)
}

/// Append a survey response ID to the index of responses recorded for an event
pub fn add_survey_to_event(env: &Env, event_id: u64, survey_id: u64) {
    let key = (SURVEY_EVENT_INDEX_PREFIX, event_id);
    let mut ids: Vec<u64> = env
        .storage()
        .persistent()
        .get(&key)
        .unwrap_or_else(|| Vec::new(env));
    ids.push_back(survey_id);
    env.storage().persistent().set(&key, &ids);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Get all survey response IDs recorded for an event
pub fn get_survey_ids_for_event(env: &Env, event_id: u64) -> Vec<u64> {
    let key = (SURVEY_EVENT_INDEX_PREFIX, event_id);
    let ids: Vec<u64> = env
        .storage()
        .persistent()
        .get(&key)
        .unwrap_or_else(|| Vec::new(env));
    if env.storage().persistent().has(&key) {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    ids
}

/// Check whether a survey nullifier has already been used (duplicate-submission guard)
pub fn has_survey_nullifier(env: &Env, event_id: u64, nullifier: &BytesN<32>) -> bool {
    let key = (SURVEY_NULLIFIER_PREFIX, event_id, nullifier.clone());
    env.storage().persistent().has(&key)
}

/// Mark a survey nullifier as used
pub fn mark_survey_nullifier_used(env: &Env, event_id: u64, nullifier: &BytesN<32>) {
    let key = (SURVEY_NULLIFIER_PREFIX, event_id, nullifier.clone());
    env.storage().persistent().set(&key, &true);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

// ═══════════════════════════════════════════════════════════════════════════
// SCHEDULE VOTE STORAGE
// ═══════════════════════════════════════════════════════════════════════════

/// Get the next schedule vote ID
pub fn get_next_schedule_vote_id(env: &Env) -> u64 {
    let id = env
        .storage()
        .instance()
        .get(&SCHEDULE_VOTE_ID_COUNTER)
        .unwrap_or(1u64);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
    id
}

/// Increment the schedule vote ID counter
pub fn increment_schedule_vote_id(env: &Env) {
    let next_id = get_next_schedule_vote_id(env) + 1;
    env.storage()
        .instance()
        .set(&SCHEDULE_VOTE_ID_COUNTER, &next_id);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

/// Persist a schedule vote
pub fn set_schedule_vote(env: &Env, vote_id: u64, vote: &ScheduleVote) {
    let key = (SCHEDULE_VOTE_PREFIX, vote_id);
    env.storage().persistent().set(&key, vote);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Fetch a schedule vote by ID
pub fn get_schedule_vote(env: &Env, vote_id: u64) -> Result<ScheduleVote, LumentixError> {
    let key = (SCHEDULE_VOTE_PREFIX, vote_id);
    let vote = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(LumentixError::ScheduleVoteNotFound)?;
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(vote)
}

/// Persist a voter's cast record for a schedule vote (duplicate-vote guard)
pub fn set_schedule_vote_cast(
    env: &Env,
    vote_id: u64,
    voter: &Address,
    record: &ScheduleVoteCastRecord,
) {
    let key = (SCHEDULE_VOTE_CAST_PREFIX, vote_id, voter.clone());
    env.storage().persistent().set(&key, record);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Check whether a voter has already cast a vote for this schedule vote
pub fn has_cast_schedule_vote(env: &Env, vote_id: u64, voter: &Address) -> bool {
    let key = (SCHEDULE_VOTE_CAST_PREFIX, vote_id, voter.clone());
    env.storage().persistent().has(&key)
}

// ═══════════════════════════════════════════════════════════════════════════
// PROMO CODE STORAGE
// ═══════════════════════════════════════════════════════════════════════════

/// Persist a promo code, scoped to a single event
pub fn set_promo_code(env: &Env, event_id: u64, code: &String, promo: &PromoCode) {
    let key = (PROMO_CODE_PREFIX, event_id, code.clone());
    env.storage().persistent().set(&key, promo);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Fetch a promo code by event and code name
pub fn get_promo_code(env: &Env, event_id: u64, code: &String) -> Result<PromoCode, LumentixError> {
    let key = (PROMO_CODE_PREFIX, event_id, code.clone());
    let promo = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(LumentixError::PromoCodeNotFound)?;
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    Ok(promo)
}

/// Check whether a promo code already exists for an event
pub fn has_promo_code(env: &Env, event_id: u64, code: &String) -> bool {
    let key = (PROMO_CODE_PREFIX, event_id, code.clone());
    env.storage().persistent().has(&key)
}

/// Get how many times a specific user has redeemed a promo code
pub fn get_promo_user_usage(env: &Env, event_id: u64, code: &String, user: &Address) -> u32 {
    let key = (PROMO_USER_USAGE_PREFIX, event_id, code.clone(), user.clone());
    let usage = env.storage().persistent().get(&key).unwrap_or(0u32);
    if env.storage().persistent().has(&key) {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    usage
}

/// Persist a user's redemption count for a promo code
pub fn set_promo_user_usage(env: &Env, event_id: u64, code: &String, user: &Address, usage: u32) {
    let key = (PROMO_USER_USAGE_PREFIX, event_id, code.clone(), user.clone());
    env.storage().persistent().set(&key, &usage);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}


// ═══════════════════════════════════════════════════════════════════════════
// WalletConnect session storage
// ═══════════════════════════════════════════════════════════════════════════

const WALLET_SESSION_PREFIX: &str = "WSESS_";
const WALLET_SESSION_COUNTER: &str = "WSESSCTR";

/// Next session id to hand out. Ids are monotonic and never reused.
pub fn get_next_wallet_session_id(env: &Env) -> u64 {
    let id: u64 = env
        .storage()
        .instance()
        .get(&WALLET_SESSION_COUNTER)
        .unwrap_or(1);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
    id
}

pub fn increment_wallet_session_id(env: &Env) {
    let next = get_next_wallet_session_id(env) + 1;
    env.storage().instance().set(&WALLET_SESSION_COUNTER, &next);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

pub fn set_wallet_session(env: &Env, session_id: u64, session: &WalletSession) {
    let key = (WALLET_SESSION_PREFIX, session_id);
    env.storage().persistent().set(&key, session);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_wallet_session(env: &Env, session_id: u64) -> Result<WalletSession, LumentixError> {
    let key = (WALLET_SESSION_PREFIX, session_id);
    let session: Option<WalletSession> = env.storage().persistent().get(&key);
    match session {
        Some(s) => {
            env.storage()
                .persistent()
                .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
            Ok(s)
        }
        None => Err(LumentixError::WalletSessionNotFound),
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Offline validation storage
// ═══════════════════════════════════════════════════════════════════════════

const VALIDATION_PROOF_PREFIX: &str = "VPROOF_";
const OFFLINE_SCAN_PREFIX: &str = "OFFSCAN_";

pub fn set_validation_proof(env: &Env, ticket_id: u64, proof: &ValidationProof) {
    let key = (VALIDATION_PROOF_PREFIX, ticket_id);
    env.storage().persistent().set(&key, proof);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_validation_proof(env: &Env, ticket_id: u64) -> Option<ValidationProof> {
    let key = (VALIDATION_PROOF_PREFIX, ticket_id);
    let proof: Option<ValidationProof> = env.storage().persistent().get(&key);
    if proof.is_some() {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    proof
}

/// Mark an offline scan as synced so a replayed batch cannot double-apply it.
pub fn set_offline_scan_synced(env: &Env, ticket_id: u64, record: &OfflineScanRecord) {
    let key = (OFFLINE_SCAN_PREFIX, ticket_id);
    env.storage().persistent().set(&key, record);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

pub fn get_offline_scan(env: &Env, ticket_id: u64) -> Option<OfflineScanRecord> {
    let key = (OFFLINE_SCAN_PREFIX, ticket_id);
    let record: Option<OfflineScanRecord> = env.storage().persistent().get(&key);
    if record.is_some() {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    record
}

pub fn has_offline_scan_synced(env: &Env, ticket_id: u64) -> bool {
    let key = (OFFLINE_SCAN_PREFIX, ticket_id);
    env.storage().persistent().has(&key)
}

// ═══════════════════════════════════════════════════════════════════════════
// Transaction replay protection (Issue #1007)
// ═══════════════════════════════════════════════════════════════════════════

const TX_NONCE_PREFIX: &str = "TXNONCE_";
const IDEMPOTENCY_KEY_PREFIX: &str = "IDEMKEY_";
const TX_NONCE_SYMBOL: &str = "tx_nonce";
const IDEM_KEY_SYMBOL: &str = "idem_key";

/// Returns the next nonce that would be issued to `account`, without
/// consuming it. Useful for a client to preview the value it should embed
/// in an idempotency key before submitting a transaction.
pub fn get_transaction_nonce(env: &Env, account: &Address) -> u64 {
    let key = (TX_NONCE_PREFIX, account.clone());
    env.storage().persistent().get(&key).unwrap_or(0)
}

/// Atomically returns the next nonce for `account` and advances its counter,
/// so two calls in the same invocation never receive the same value.
pub fn consume_transaction_nonce(env: &Env, account: &Address) -> u64 {
    let key = (TX_NONCE_PREFIX, account.clone());
    let next: u64 = env.storage().persistent().get(&key).unwrap_or(0);
    env.storage().persistent().set(&key, &(next + 1));
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    next
}

/// Whether `key` has already been consumed by a prior `consume_idempotency_key`
/// call, i.e. whether accepting this call again would be a replay.
pub fn is_idempotency_key_used(env: &Env, account: &Address, key: &BytesN<32>) -> bool {
    let storage_key = (IDEMPOTENCY_KEY_PREFIX, account.clone(), key.clone());
    // Preserve replay records created before account scoping was introduced.
    env.storage().persistent().has(&storage_key)
        || env.storage().persistent().has(&(IDEMPOTENCY_KEY_PREFIX, key.clone()))
}

/// Marks `key` as used so a later call with the same key can be rejected as
/// a replay. Callers should check `is_idempotency_key_used` first.
pub fn consume_idempotency_key(env: &Env, account: &Address, key: &BytesN<32>) {
    let storage_key = (IDEMPOTENCY_KEY_PREFIX, account.clone(), key.clone());
    env.storage().persistent().set(&storage_key, &true);
    env.storage()
        .persistent()
        .extend_ttl(&storage_key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

// ═══════════════════════════════════════════════════════════════════════════
// Replay protection: per-account nonce & idempotency key (Issue #1473)
// ═══════════════════════════════════════════════════════════════════════════

/// Read the current nonce for `account` (0 when the account has never
/// submitted a nonce-protected transaction).
pub fn get_account_nonce(env: &Env, account: &Address) -> u64 {
    let key = (TX_NONCE_SYMBOL, account.clone());
    let nonce: u64 = env.storage().persistent().get(&key).unwrap_or(0);
    if env.storage().persistent().has(&key) {
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    nonce
}

/// Persist the next nonce for `account`.
pub fn set_account_nonce(env: &Env, account: &Address, nonce: u64) {
    let key = (TX_NONCE_SYMBOL, account.clone());
    env.storage().persistent().set(&key, &nonce);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Whether an idempotency key has already been consumed.
pub fn has_idempotency_key(env: &Env, key: &String) -> bool {
    let storage_key = (IDEM_KEY_SYMBOL, key.clone());
    let has = env.storage().persistent().has(&storage_key);
    if has {
        env.storage()
            .persistent()
            .extend_ttl(&storage_key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    has
}

/// Mark an idempotency key as consumed so a later replay is rejected.
pub fn consume_idempotency_key_str(env: &Env, key: &String) {
    let storage_key = (IDEM_KEY_SYMBOL, key.clone());
    env.storage().persistent().set(&storage_key, &true);
    env.storage()
        .persistent()
        .extend_ttl(&storage_key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

// ═══════════════════════════════════════════════════════════════════════════
// Real-Time Health & Telemetry (Issue #1192)
// ═══════════════════════════════════════════════════════════════════════════

use crate::types::{MetricDatapoint, TelemetryStatus};

/// Persist the latest telemetry status snapshot.
pub fn set_telemetry_status(env: &Env, status: &TelemetryStatus) {
    env.storage().instance().set(&TELEMETRY_STATUS, status);
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME, INSTANCE_LIFETIME);
}

/// Fetch the latest telemetry status snapshot, if any.
pub fn get_telemetry_status(env: &Env) -> Option<TelemetryStatus> {
    env.storage().instance().get(&TELEMETRY_STATUS)
}

/// Record a metric datapoint (append-only log) and refresh the per-metric
/// latest pointer. Soroban persistent storage offers no key enumeration, so
/// the pointer is what makes `get_latest_metric` a single lookup.
pub fn record_metric_datapoint(env: &Env, datapoint: &MetricDatapoint) {
    let key = (METRIC_DATAPOINT_PREFIX, datapoint.metric_name.clone(), datapoint.recorded_at);
    env.storage().persistent().set(&key, datapoint);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);

    let latest_key = (METRIC_LATEST_PREFIX, datapoint.metric_name.clone());
    env.storage().persistent().set(&latest_key, datapoint);
    env.storage()
        .persistent()
        .extend_ttl(&latest_key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Fetch the most recent metric datapoint for a given metric name.
pub fn get_latest_metric(env: &Env, metric_name: &String) -> Option<MetricDatapoint> {
    let latest_key = (METRIC_LATEST_PREFIX, metric_name.clone());
    let latest: Option<MetricDatapoint> = env.storage().persistent().get(&latest_key);
    if latest.is_some() {
        env.storage()
            .persistent()
            .extend_ttl(&latest_key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
    }
    latest
}

// ═══════════════════════════════════════════════════════════════════════════
// Token-Gated Merchandise (Issue #1193)
// ═══════════════════════════════════════════════════════════════════════════

use crate::types::TokenGateConfig;

/// Persist a token-gate configuration for a merchandise item.
pub fn set_token_gate_config(env: &Env, config: &TokenGateConfig) {
    let key = (TOKEN_GATE_PREFIX, config.merchandise_id);
    env.storage().persistent().set(&key, config);
    env.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_LIFETIME, PERSISTENT_LIFETIME);
}

/// Fetch the token-gate configuration for a merchandise item, if any.
pub fn get_token_gate_config(env: &Env, merchandise_id: u64) -> Option<TokenGateConfig> {
    let key = (TOKEN_GATE_PREFIX, merchandise_id);
    env.storage().persistent().get(&key)
}

/// Remove the token-gate configuration for a merchandise item.
pub fn remove_token_gate_config(env: &Env, merchandise_id: u64) {
    let key = (TOKEN_GATE_PREFIX, merchandise_id);
    env.storage().persistent().remove(&key);
}

// ═══════════════════════════════════════════════════════════════════════════
// Smart Contract Circuit Breaker Storage (Issue #1460)
// ═══════════════════════════════════════════════════════════════════════════

const CIRCUIT_BREAKER_KEY: &str = "CIRCUIT_BREAKER_STATE";
const CIRCUIT_BREAKER_THRESHOLD_KEY: &str = "CB_THRESHOLD_KEY";

pub fn set_circuit_breaker_state(env: &Env, state: &crate::types::CircuitBreakerState) {
    env.storage().instance().set(&CIRCUIT_BREAKER_KEY, state);
}

pub fn get_circuit_breaker_state(env: &Env) -> Option<crate::types::CircuitBreakerState> {
    env.storage().instance().get(&CIRCUIT_BREAKER_KEY)
}

pub fn is_circuit_breaker_active(env: &Env) -> bool {
    get_circuit_breaker_state(env).map(|s| s.is_active).unwrap_or(false)
}

pub fn set_anomaly_threshold_config(env: &Env, config: &crate::types::AnomalyThresholdConfig) {
    env.storage().instance().set(&CIRCUIT_BREAKER_THRESHOLD_KEY, config);
}

pub fn get_anomaly_threshold_config(env: &Env) -> crate::types::AnomalyThresholdConfig {
    env.storage().instance().get(&CIRCUIT_BREAKER_THRESHOLD_KEY).unwrap_or(crate::types::AnomalyThresholdConfig {
        max_failed_transfers_window: 10,
        max_velocity_per_window: 100,
        window_seconds: 300,
    })
}
