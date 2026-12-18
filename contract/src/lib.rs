#![no_std]

use soroban_sdk::{
    contract, contractimpl, contracttype, symbol_short, Address, Env, String, Symbol, Vec,
};

#[contracttype]
#[derive(Clone)]
pub struct Tier {
    pub price: i128,
    pub max_sponsors: u32,
    pub sponsor_count: u32,
}


#[contract]
pub struct SponsorsContract;

#[contractimpl]
impl SponsorsContract {
    pub fn register_sponsor_tier(
        env: Env,
        event_id: String,
        tier_id: String,
        price: i128,
        max_sponsors: u32,
    ) {
        let key = (symbol_short!("tier"), event_id.clone(), tier_id.clone());
        let tier = Tier {
            price,
            max_sponsors,
            sponsor_count: 0,
        };
        env.storage().persistent().set(&key, &tier);

        
        #[allow(deprecated)]
        env.events().publish(
            (symbol_short!("sponstier"),),
            (event_id, tier_id, price, max_sponsors),
        );
    }

    pub fn contribute(env: Env, event_id: String, tier_id: String, sponsor: Address, amount: i128) {
        let key = (symbol_short!("tier"), event_id.clone(), tier_id.clone());
        let mut tier: Tier = env
            .storage()
            .persistent()
            .get::<(Symbol, String, String), Tier>(&key)
            .expect("tier not found");

        if tier.sponsor_count >= tier.max_sponsors {
            panic!("tier is full");
        }

        if amount != tier.price {
            panic!("incorrect amount");
        }

        let ckey = (symbol_short!("contrib"), event_id.clone(), tier_id.clone());
        let mut list: Vec<Address> = env
            .storage()
            .persistent()
            .get::<(Symbol, String, String), Vec<Address>>(&ckey)
            .unwrap_or_else(|| Vec::new(&env));

        list.push_back(sponsor.clone());
        env.storage().persistent().set(&ckey, &list);

        tier.sponsor_count = tier.sponsor_count.saturating_add(1);
        env.storage().persistent().set(&key, &tier);

        #[allow(deprecated)]
        env.events().publish(
            (Symbol::new(&env, "SponsorContributed"),),
            (event_id, tier_id, sponsor, amount, tier.sponsor_count),
        );
    }

    pub fn get_tier_contributions(
        env: Env,
        event_id: String,
        tier_id: String,
    ) -> (u32, Vec<Address>) {
        let key = (symbol_short!("contrib"), event_id.clone(), tier_id.clone());
        let list: Vec<Address> = env
            .storage()
            .persistent()
            .get::<(Symbol, String, String), Vec<Address>>(&key)
            .unwrap_or_else(|| Vec::new(&env));

        let count = list.len();
        (count, list)
    }
}

#[cfg(test)]
mod sponsor_tests {
    use super::*;
    use soroban_sdk::{testutils::Address as _, testutils::Events, xdr, Env};

    #[test]
    fn test_simple_register() {
        let env = Env::default();
        env.mock_all_auths();

        let event = String::from_str(&env, "event1");
        let tier = String::from_str(&env, "tierA");

        let contract_id = env.register(SponsorsContract, ());
        let client = SponsorsContractClient::new(&env, &contract_id);

        client.register_sponsor_tier(&event, &tier, &100_i128, &2u32);
    }

    #[test]
    fn register_and_contribute_flow() {
        let env = Env::default();
        env.mock_all_auths();

        let event = String::from_str(&env, "event1");
        let tier = String::from_str(&env, "tierA");

        let contract_id = env.register(SponsorsContract, ());
        let client = SponsorsContractClient::new(&env, &contract_id);

        client.register_sponsor_tier(&event, &tier, &100_i128, &2u32);

        let sponsor1 = Address::generate(&env);
        client.contribute(&event, &tier, &sponsor1, &100_i128);

        let (count, list) = client.get_tier_contributions(&event, &tier);
        assert_eq!(count, 1u32);
        assert_eq!(list.len(), 1u32);

        let sponsor2 = Address::generate(&env);
        client.contribute(&event, &tier, &sponsor2, &100_i128);

        let (count2, list2) = client.get_tier_contributions(&event, &tier);
        assert_eq!(count2, 2u32);
        assert_eq!(list2.len(), 2u32);
    }

    #[test]
    fn contribute_emits_sponsor_contributed_event() {
        let env = Env::default();
        env.mock_all_auths();

        let event = String::from_str(&env, "event1");
        let tier = String::from_str(&env, "tierA");

        let contract_id = env.register(SponsorsContract, ());
        let client = SponsorsContractClient::new(&env, &contract_id);

        client.register_sponsor_tier(&event, &tier, &100_i128, &2u32);

        let sponsor = Address::generate(&env);
        client.contribute(&event, &tier, &sponsor, &100_i128);

        let events = env.events().all();
        assert_eq!(events.events().len(), 1);

        let xdr_event = events.events().get(0).unwrap();
        #[allow(irrefutable_let_patterns)]
        if let xdr::ContractEventBody::V0(body) = &xdr_event.body {
            assert_eq!(body.topics.len(), 1);
            if let xdr::ScVal::Symbol(topic_sym) = &body.topics[0] {
                assert_eq!(topic_sym.as_slice(), b"SponsorContributed");
            } else {
                panic!("Expected Symbol topic");
            }

            if let xdr::ScVal::Vec(Some(data_vec)) = &body.data {
                assert_eq!(data_vec.len(), 5);
            } else {
                panic!("Expected Vec data");
            }
        } else {
            panic!("Expected V0 event body");
        }
    }

    #[test]
    #[should_panic(expected = "tier is full")]
    fn contribute_beyond_capacity_panics() {
        let env = Env::default();
        env.mock_all_auths();

        let event = String::from_str(&env, "e2");
        let tier = String::from_str(&env, "tX");

        let contract_id = env.register(SponsorsContract, ());
        let client = SponsorsContractClient::new(&env, &contract_id);

        client.register_sponsor_tier(&event, &tier, &50_i128, &1u32);

        let s1 = Address::generate(&env);
        client.contribute(&event, &tier, &s1, &50_i128);

        let s2 = Address::generate(&env);
        client.contribute(&event, &tier, &s2, &50_i128);
    }

    #[test]
    #[should_panic(expected = "incorrect amount")]
    fn incorrect_amount_panics() {
        let env = Env::default();
        env.mock_all_auths();

        let event = String::from_str(&env, "e3");
        let tier = String::from_str(&env, "tY");

        let contract_id = env.register(SponsorsContract, ());
        let client = SponsorsContractClient::new(&env, &contract_id);

        client.register_sponsor_tier(&event, &tier, &123_i128, &2u32);

        let s = Address::generate(&env);
        client.contribute(&event, &tier, &s, &1_i128);
    }
}

pub mod contract;
pub mod error;
pub mod escrow_split;
pub mod events;
pub mod lumentix_contract;
pub mod models;
pub mod royalty;
pub mod storage;
pub mod types;
pub mod validation;
pub mod venue_capacity;
pub mod achievement_badge;
pub mod replay_protection;
pub mod heatmap;
pub mod currency_conversion;
pub mod chat_moderation;
pub mod upgrade_auction;
pub mod gdpr;

#[cfg(test)]
pub mod test;

#[cfg(test)]
pub mod tests;

#[cfg(test)]
pub mod get_protocol_fee_test;

#[cfg(test)]
pub mod withdraw_platform_fees_test;

#[cfg(test)]
pub mod vip_accessibility_currency_seat_tests;

#[cfg(test)]
mod upgrade_carbon_identity_crosschain_tests;

#[cfg(test)]
mod merchandise_nft_tests;

#[cfg(test)]
mod certification_analytics_tests;

#[cfg(test)]
mod biometric_pass_package_tests;

#[cfg(test)]
mod wallet_connect_tests;

#[cfg(test)]
mod governance_upgrade_tests;

#[cfg(test)]
mod dynamic_pricing_tests;

#[cfg(test)]
mod geo_fence_tests;
#[cfg(test)]
mod circuit_breaker_emergency_tests;

#[cfg(test)]
mod heatmap_tests;

#[cfg(test)]
mod currency_conversion_tests;

#[cfg(test)]
mod chat_moderation_tests;

#[cfg(test)]
mod upgrade_auction_tests;

#[cfg(test)]
mod gdpr_tests;

#[cfg(test)]
mod provenance_tests;

#[cfg(test)]
mod age_verification_tests;

#[cfg(test)]
mod referral_offline_tests;

#[cfg(test)]
mod promo_code_tests;

#[cfg(test)]
mod batch_transfer_tests;

pub use contract::TicketContract;
pub use error::LumentixError;
pub use events::{
    AnonymousSurveySubmitted, SurveyResultsCompiled,
    ScheduleVoteCast, ScheduleVoteFinalized, ScheduleVoteInitialized,
    PromoCodeApplied, PromoCodeCreated, PromoCodeDeactivated,
    AttendanceMemorabiliaMinted, AttendanceVerificationFailed, AttendanceVerified,
    BlockchainIdentityVerified,
    BridgeTransactionValidated, CarbonFootprintCalculated, CarbonOffsetPurchased,
    CheckInEvent, CheckinProofValidated, CollectibleInventoryUpdated,
    CrossChainTransferCompleted,
    CrossChainTransferInitiated, EnvironmentalImpactUpdated, EventCancelled, EventMetadataUpdated,
    EventSalesPaused, EventSalesResumed, IdentityCredentialIssued, IdentityCredentialRevoked,
    InsuranceClaimProcessed, InsurancePoolUpdated, InsurancePurchased, MemorabiliaClaimed,
    MerchandiseCreated, MerchandiseLinkedToTicket, MerchandisePreordered,
    MerchandisePurchased, NftMinted, NftTraded, PriceCeilingSet, ReputationUpdated,
    ResaleComplianceEnforced, ResalePriceVerified, ReviewSubmitted,
    SeatUpgradeBidPlaced, SeatUpgradeBidRefunded, SeatUpgradeBidResolved,
    TicketDidLinked, TicketDidRevoked, TransferEvent,
    UpgradeExecuted, UpgradeGovernanceConfigUpdated, UpgradeProposed, UpgradeVoteCast,
    VenueSpaceAllocated, SpaceUtilizationOptimized, VenueConflictManaged,
    SubscriptionPlanCreated, RecurringBillingProcessed, SubscriptionStatusValidated,
    SecurityThreatMonitored, SuspiciousActivityDetected, IncidentResponded,
    UserExperiencePersonalized, EventRecommendationsCustomized, UserJourneyOptimized,
    WaitlistOfferExpired, WaitlistSpotReleased,
    EventCertificateIssued, CertificationStandardUpdated,
    BiometricCredentialRegistered, BiometricAuthenticated, BiometricPrivacyUpdated,
    PassPackageCreated, PassAllowanceDeducted,
    AgeProofIssued, AgeProofVerified, UnderagePurchaseRejected,
    AchievementBadgeMinted, AchievementBadgeRevoked,
    VenueCapacitySet, AttendanceCounterIncremented, OverCapacityMintRejected,
    EscrowSplitCreated, EscrowSplitReleased, EscrowSplitDisputed,
    DynamicPricingCurveSet, PricingDecisionLogged,
    GeoFenceRulesSet, BuyerGeoVerified, BuyerGeoRejected,
    ReplayAttemptRejected, IdempotencyKeyRegistered,
    HeatmapConfigured, ScanPositionsAggregated, HeatmapCongestionDetected,
    ExchangeRateLocked, CheckoutCurrencyConverted,
    RoyaltySplitsSet, RoyaltiesDistributed,
    ChatMessageModerated, ChatSlowModeSet, ChatWordFiltersUpdated, ChatUserBanned,
    ChatUserUnbanned, ChatUserMuted,
    UpgradeAuctionOpened, UpgradeBidPlaced, UpgradeAuctionFinalized,
    UserDataExported, DataDeletionRequested, HistoricalRecordsAnonymized,
};
pub use lumentix_contract::LumentixContract;
pub use models::{DataKey, EscrowConfig, EventAuth, Ticket as TicketModel, ValidatorKey};
pub use types::{
    AnonymousSurveyResponse, SurveyResults,
    ScheduleVote, ScheduleVoteCastRecord,
    PromoCode,
    BridgeTransaction, CancellationReason, CarbonFootprint, CarbonOffsetPurchase,
    CollectibleInventory, CrossChainTransfer, CrossChainTransferStatus, EnvironmentalImpact,
    Event, EventMerchandise, EventReview, EventStatus, IdentityCredential, IdentityProof,
    IdentityProvider, InsurancePolicy, InsurancePool, MemorabiliaClaim, MerchVoucher, NftCollectible,
    OrganizerReputation,
    RarityTier, ResalePriceCeiling, SeatUpgradeBid, Ticket as LumentixTicket, TicketDidAssociation,
    UpgradeGovernanceConfig, UpgradeProposal, UpgradeState,
    UpgradeVote, VenueSpaceAllocation, SubscriptionPlan, SubscriptionStatus, SecurityIncident,
    UserPreferences, CertificationStandard, EventCertificate,
    BiometricType, BiometricPrivacyAction, BiometricCredential, PassPackage,
    AgeProof,
    ValidationProof, OfflineScanRecord, OfflineScanResult,
    ServiceHealthStatus, SystemHealthStatus, MetricDatapoint, TelemetryStatus,
    TokenGateConfig, TokenGateEligibility,
    DynamicPricingCurve, PricingDecision, GeoFenceRules, GeoRestrictionMode,
};
pub use chat_moderation::{ChatSettings, ChatUserState, ModerationVerdict};
pub use gdpr::{AnonymizationResult, AnonymizedStats, DeletionRequest, DeletionStatus, UserDataExport};
pub use upgrade_auction::{UpgradeAuction, UpgradeAuctionStatus, UpgradeBid};
pub use currency_conversion::{CheckoutConversion, ExchangeRate, RateLock};
pub use heatmap::{HeatmapConfig, HeatmapTile, HeatmapUpdate, ScanPosition};
pub use replay_protection::{
    generate_transaction_nonce, validate_idempotency_key, reject_replay_attempt,
    ReplayProtectionConfig, TransactionNonce, IdempotencyKeyRecord,
};
