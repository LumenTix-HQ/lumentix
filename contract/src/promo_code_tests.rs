#![allow(warnings)]
//! Tests for promo codes with complex usage limits (#1812):
//! `create_promo_code`, `validate_promo_code_limits`,
//! `apply_promo_code_discount`, `deactivate_promo_code` and the read views.

extern crate std;

use crate::error::LumentixError;
use crate::lumentix_contract::{LumentixContract, LumentixContractClient};
use crate::types::EventStatus;
use soroban_sdk::{
    testutils::{Address as _, Events, Ledger},
    xdr, Address, Env, String,
};

const NOW: u64 = 1_000;
const EXPIRES: u64 = NOW + 5_000;

struct Ctx<'a> {
    env: Env,
    client: LumentixContractClient<'a>,
    organizer: Address,
    event_id: u64,
}

fn setup<'a>() -> Ctx<'a> {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|li| li.timestamp = NOW);
    let contract_id = env.register(LumentixContract, ());
    let client = LumentixContractClient::new(&env, &contract_id);
    client.initialize(&Address::generate(&env));
    let organizer = Address::generate(&env);
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Promo Night"),
        &String::from_str(&env, "Desc"),
        &String::from_str(&env, "Venue"),
        &(NOW + 10_000),
        &(NOW + 20_000),
        &100i128,
        &50u32,
    );
    client.update_event_status(&event_id, &EventStatus::Published, &organizer);
    Ctx {
        env,
        client,
        organizer,
        event_id,
    }
}

fn code(env: &Env, s: &str) -> String {
    String::from_str(env, s)
}

impl<'a> Ctx<'a> {
    fn create(&self, name: &str, bps: u32, global: u32, per_user: u32) {
        self.client.create_promo_code(
            &self.organizer,
            &self.event_id,
            &code(&self.env, name),
            &bps,
            &EXPIRES,
            &global,
            &per_user,
        );
    }

    fn apply(&self, name: &str, user: &Address, amount: i128) -> i128 {
        self.client
            .apply_promo_code_discount(&self.event_id, &code(&self.env, name), user, &amount)
    }

    fn try_apply(&self, name: &str, user: &Address, amount: i128) -> Result<i128, LumentixError> {
        match self.client.try_apply_promo_code_discount(
            &self.event_id,
            &code(&self.env, name),
            user,
            &amount,
        ) {
            Ok(Ok(v)) => Ok(v),
            Err(Ok(e)) => Err(e),
            other => panic!("unexpected result: {:?}", other),
        }
    }

    fn total_uses(&self, name: &str) -> u32 {
        self.client
            .get_promo_code(&self.event_id, &code(&self.env, name))
            .total_uses
    }

    fn user_uses(&self, name: &str, user: &Address) -> u32 {
        self.client
            .get_promo_code_user_usage(&self.event_id, &code(&self.env, name), user)
    }

    fn set_time(&self, t: u64) {
        self.env.ledger().with_mut(|li| li.timestamp = t);
    }
}

fn last_event_topic_and_len(env: &Env) -> (std::vec::Vec<u8>, usize) {
    let events = env.events().all();
    let e = events
        .events()
        .last()
        .expect("an event was emitted")
        .clone();
    match &e.body {
        xdr::ContractEventBody::V0(body) => {
            let topic = match &body.topics[0] {
                xdr::ScVal::Symbol(s) => s.as_slice().to_vec(),
                _ => panic!("expected symbol topic"),
            };
            let len = match &body.data {
                xdr::ScVal::Vec(Some(v)) => v.len(),
                _ => panic!("expected vec data"),
            };
            (topic, len)
        }
    }
}

// ── create_promo_code ───────────────────────────────────────────────────────

#[test]
fn create_stores_code_with_limits() {
    let c = setup();
    c.create("SAVE10", 1_000, 100, 2);

    let promo = c
        .client
        .get_promo_code(&c.event_id, &code(&c.env, "SAVE10"));
    assert_eq!(promo.event_id, c.event_id);
    assert_eq!(promo.discount_bps, 1_000);
    assert_eq!(promo.expires_at, EXPIRES);
    assert_eq!(promo.max_global_uses, 100);
    assert_eq!(promo.max_uses_per_user, 2);
    assert_eq!(promo.total_uses, 0);
    assert!(promo.active);
    assert_eq!(promo.created_by, c.organizer);
}

#[test]
fn create_emits_promo_created_event() {
    let c = setup();
    c.create("SAVE10", 1_000, 100, 2);
    let (topic, len) = last_event_topic_and_len(&c.env);
    assert_eq!(topic.as_slice(), b"promocrea");
    // (event_id, code, discount_bps, expires_at, max_global_uses, max_uses_per_user)
    assert_eq!(len, 6);
}

#[test]
fn create_requires_organizer_auth() {
    let c = setup();
    c.create("SAVE10", 1_000, 0, 0);
    let auths = c.env.auths();
    assert_eq!(auths.len(), 1);
    assert_eq!(auths[0].0, c.organizer);
}

#[test]
fn create_by_non_organizer_is_unauthorized() {
    let c = setup();
    let stranger = Address::generate(&c.env);
    let r = c.client.try_create_promo_code(
        &stranger,
        &c.event_id,
        &code(&c.env, "HACK"),
        &5_000,
        &EXPIRES,
        &0,
        &0,
    );
    assert_eq!(r, Err(Ok(LumentixError::Unauthorized)));
    assert_eq!(
        c.client
            .try_get_promo_code(&c.event_id, &code(&c.env, "HACK")),
        Err(Ok(LumentixError::PromoCodeNotFound))
    );
}

#[test]
fn create_for_unknown_event_fails() {
    let c = setup();
    let r = c.client.try_create_promo_code(
        &c.organizer,
        &999,
        &code(&c.env, "X"),
        &1_000,
        &EXPIRES,
        &0,
        &0,
    );
    assert_eq!(r, Err(Ok(LumentixError::EventNotFound)));
}

#[test]
fn create_rejects_invalid_discount() {
    let c = setup();
    for bps in [0u32, 10_001, u32::MAX] {
        let r = c.client.try_create_promo_code(
            &c.organizer,
            &c.event_id,
            &code(&c.env, "BAD"),
            &bps,
            &EXPIRES,
            &0,
            &0,
        );
        assert_eq!(r, Err(Ok(LumentixError::InvalidPromoDiscount)), "bps {bps}");
    }
}

#[test]
fn create_accepts_full_discount_boundaries() {
    let c = setup();
    c.create("MIN", 1, 0, 0);
    c.create("FREE", 10_000, 0, 0);
    let user = Address::generate(&c.env);
    assert_eq!(c.apply("FREE", &user, 500), 0);
}

#[test]
fn create_rejects_empty_code() {
    let c = setup();
    let r = c.client.try_create_promo_code(
        &c.organizer,
        &c.event_id,
        &code(&c.env, ""),
        &1_000,
        &EXPIRES,
        &0,
        &0,
    );
    assert_eq!(r, Err(Ok(LumentixError::EmptyString)));
}

#[test]
fn create_rejects_expiry_now_or_in_past() {
    let c = setup();
    for expires_at in [NOW, NOW - 1, 0] {
        let r = c.client.try_create_promo_code(
            &c.organizer,
            &c.event_id,
            &code(&c.env, "OLD"),
            &1_000,
            &expires_at,
            &0,
            &0,
        );
        assert_eq!(r, Err(Ok(LumentixError::InvalidTimeRange)));
    }
}

#[test]
fn create_rejects_duplicate_code_for_same_event() {
    let c = setup();
    c.create("SAVE10", 1_000, 0, 0);
    let r = c.client.try_create_promo_code(
        &c.organizer,
        &c.event_id,
        &code(&c.env, "SAVE10"),
        &2_000,
        &EXPIRES,
        &0,
        &0,
    );
    assert_eq!(r, Err(Ok(LumentixError::PromoCodeAlreadyExists)));
    // Original code is untouched.
    let promo = c
        .client
        .get_promo_code(&c.event_id, &code(&c.env, "SAVE10"));
    assert_eq!(promo.discount_bps, 1_000);
}

#[test]
fn same_code_on_different_events_is_independent() {
    let c = setup();
    let other_event = c.client.create_event(
        &c.organizer,
        &code(&c.env, "Other"),
        &code(&c.env, "Desc"),
        &code(&c.env, "Venue"),
        &(NOW + 10_000),
        &(NOW + 20_000),
        &100i128,
        &50u32,
    );
    c.create("SAVE", 1_000, 1, 0);
    c.client.create_promo_code(
        &c.organizer,
        &other_event,
        &code(&c.env, "SAVE"),
        &5_000,
        &EXPIRES,
        &1,
        &0,
    );

    let user = Address::generate(&c.env);
    assert_eq!(c.apply("SAVE", &user, 1_000), 900);
    // Exhausting the code on one event does not touch the other.
    assert_eq!(
        c.client
            .apply_promo_code_discount(&other_event, &code(&c.env, "SAVE"), &user, &1_000),
        500
    );
}

// ── validate_promo_code_limits ──────────────────────────────────────────────

#[test]
fn validate_unknown_code_is_not_found() {
    let c = setup();
    let user = Address::generate(&c.env);
    assert_eq!(
        c.client
            .try_validate_promo_code_limits(&c.event_id, &code(&c.env, "NOPE"), &user),
        Err(Ok(LumentixError::PromoCodeNotFound))
    );
    assert_eq!(
        c.try_apply("NOPE", &user, 100),
        Err(LumentixError::PromoCodeNotFound)
    );
}

#[test]
fn validate_is_read_only() {
    let c = setup();
    c.create("ONCE", 1_000, 1, 1);
    let user = Address::generate(&c.env);
    for _ in 0..3 {
        c.client
            .validate_promo_code_limits(&c.event_id, &code(&c.env, "ONCE"), &user);
    }
    assert_eq!(c.total_uses("ONCE"), 0);
    assert_eq!(c.user_uses("ONCE", &user), 0);
    // Still redeemable exactly once.
    assert_eq!(c.apply("ONCE", &user, 100), 90);
}

#[test]
fn validate_needs_no_auth() {
    let c = setup();
    c.create("SAVE", 1_000, 0, 0);
    let user = Address::generate(&c.env);
    c.client
        .validate_promo_code_limits(&c.event_id, &code(&c.env, "SAVE"), &user);
    assert_eq!(c.env.auths().len(), 0);
}

// ── expiry ──────────────────────────────────────────────────────────────────

#[test]
fn code_is_valid_exactly_at_expiry_and_expired_after() {
    let c = setup();
    c.create("LATE", 1_000, 0, 0);
    let user = Address::generate(&c.env);

    c.set_time(EXPIRES);
    assert_eq!(c.apply("LATE", &user, 100), 90);

    c.set_time(EXPIRES + 1);
    assert_eq!(
        c.try_apply("LATE", &user, 100),
        Err(LumentixError::PromoCodeExpired)
    );
    assert_eq!(
        c.client
            .try_validate_promo_code_limits(&c.event_id, &code(&c.env, "LATE"), &user),
        Err(Ok(LumentixError::PromoCodeExpired))
    );
    assert_eq!(c.total_uses("LATE"), 1);
}

// ── global limit ────────────────────────────────────────────────────────────

#[test]
fn global_limit_is_shared_across_users() {
    let c = setup();
    c.create("FIRST3", 1_000, 3, 0);
    let users: std::vec::Vec<Address> = (0..4).map(|_| Address::generate(&c.env)).collect();

    for u in &users[..3] {
        assert_eq!(c.apply("FIRST3", u, 100), 90);
    }
    assert_eq!(c.total_uses("FIRST3"), 3);
    assert_eq!(
        c.try_apply("FIRST3", &users[3], 100),
        Err(LumentixError::PromoCodeGlobalLimitReached)
    );
    // Failed redemption records nothing.
    assert_eq!(c.total_uses("FIRST3"), 3);
    assert_eq!(c.user_uses("FIRST3", &users[3]), 0);
}

// ── per-user limit ──────────────────────────────────────────────────────────

#[test]
fn per_user_limit_blocks_only_that_user() {
    let c = setup();
    c.create("TWICE", 2_000, 0, 2);
    let alice = Address::generate(&c.env);
    let bob = Address::generate(&c.env);

    assert_eq!(c.apply("TWICE", &alice, 100), 80);
    assert_eq!(c.apply("TWICE", &alice, 100), 80);
    assert_eq!(
        c.try_apply("TWICE", &alice, 100),
        Err(LumentixError::PromoCodeUserLimitReached)
    );
    assert_eq!(c.user_uses("TWICE", &alice), 2);

    // Bob is unaffected by Alice's usage.
    assert_eq!(c.apply("TWICE", &bob, 100), 80);
    assert_eq!(c.user_uses("TWICE", &bob), 1);
    assert_eq!(c.total_uses("TWICE"), 3);
}

#[test]
fn global_limit_is_checked_before_per_user_limit() {
    let c = setup();
    c.create("ONE", 1_000, 1, 1);
    let alice = Address::generate(&c.env);
    c.apply("ONE", &alice, 100);
    // Both limits are hit; the global one is reported.
    assert_eq!(
        c.try_apply("ONE", &alice, 100),
        Err(LumentixError::PromoCodeGlobalLimitReached)
    );
}

#[test]
fn zero_limits_mean_unlimited() {
    let c = setup();
    c.create("OPEN", 500, 0, 0);
    let alice = Address::generate(&c.env);
    let bob = Address::generate(&c.env);
    for _ in 0..25 {
        assert_eq!(c.apply("OPEN", &alice, 1_000), 950);
    }
    assert_eq!(c.apply("OPEN", &bob, 1_000), 950);
    assert_eq!(c.user_uses("OPEN", &alice), 25);
    assert_eq!(c.total_uses("OPEN"), 26);
}

#[test]
fn zero_global_with_per_user_limit() {
    let c = setup();
    c.create("PERUSER", 500, 0, 1);
    for _ in 0..5 {
        let u = Address::generate(&c.env);
        assert_eq!(c.apply("PERUSER", &u, 1_000), 950);
        assert_eq!(
            c.try_apply("PERUSER", &u, 1_000),
            Err(LumentixError::PromoCodeUserLimitReached)
        );
    }
    assert_eq!(c.total_uses("PERUSER"), 5);
}

// ── deactivation ────────────────────────────────────────────────────────────

#[test]
fn deactivated_code_cannot_be_redeemed() {
    let c = setup();
    c.create("STOP", 1_000, 0, 0);
    let user = Address::generate(&c.env);
    c.apply("STOP", &user, 100);

    c.client
        .deactivate_promo_code(&c.organizer, &c.event_id, &code(&c.env, "STOP"));
    let (topic, _) = last_event_topic_and_len(&c.env);
    assert_eq!(topic.as_slice(), b"promodeac");

    assert_eq!(
        c.try_apply("STOP", &user, 100),
        Err(LumentixError::PromoCodeInactive)
    );
    let promo = c.client.get_promo_code(&c.event_id, &code(&c.env, "STOP"));
    assert!(!promo.active);
    assert_eq!(promo.total_uses, 1);

    assert_eq!(
        c.client
            .try_deactivate_promo_code(&c.organizer, &c.event_id, &code(&c.env, "STOP")),
        Err(Ok(LumentixError::PromoCodeInactive))
    );
}

#[test]
fn only_organizer_can_deactivate() {
    let c = setup();
    c.create("KEEP", 1_000, 0, 0);
    let stranger = Address::generate(&c.env);
    assert_eq!(
        c.client
            .try_deactivate_promo_code(&stranger, &c.event_id, &code(&c.env, "KEEP")),
        Err(Ok(LumentixError::Unauthorized))
    );
    assert!(
        c.client
            .get_promo_code(&c.event_id, &code(&c.env, "KEEP"))
            .active
    );
}

#[test]
fn deactivate_unknown_code_is_not_found() {
    let c = setup();
    assert_eq!(
        c.client
            .try_deactivate_promo_code(&c.organizer, &c.event_id, &code(&c.env, "NOPE")),
        Err(Ok(LumentixError::PromoCodeNotFound))
    );
}

// ── apply_promo_code_discount ───────────────────────────────────────────────

#[test]
fn discount_rounds_in_favour_of_the_organizer() {
    let c = setup();
    c.create("Q", 1_250, 0, 0);
    c.create("TINY", 1, 0, 0);
    let user = Address::generate(&c.env);
    // 999 * 12.5% = 124.875 -> discount 124, pay 875.
    assert_eq!(c.apply("Q", &user, 999), 875);
    // 1 bps of 99 rounds to zero discount.
    assert_eq!(c.apply("TINY", &user, 99), 99);
    assert_eq!(c.apply("TINY", &user, 10_000), 9_999);
}

#[test]
fn apply_rejects_non_positive_amount_without_recording_use() {
    let c = setup();
    c.create("SAVE", 1_000, 1, 1);
    let user = Address::generate(&c.env);
    assert_eq!(
        c.try_apply("SAVE", &user, 0),
        Err(LumentixError::InvalidAmount)
    );
    assert_eq!(
        c.try_apply("SAVE", &user, -100),
        Err(LumentixError::InvalidAmount)
    );
    assert_eq!(c.total_uses("SAVE"), 0);
    assert_eq!(c.user_uses("SAVE", &user), 0);
}

#[test]
fn apply_with_overflowing_amount_returns_typed_error() {
    let c = setup();
    c.create("BIG", 5_000, 0, 0);
    let user = Address::generate(&c.env);
    assert_eq!(
        c.try_apply("BIG", &user, i128::MAX),
        Err(LumentixError::InvalidAmount)
    );
    assert_eq!(c.total_uses("BIG"), 0);
    // Largest amount that does not overflow still works.
    let max_ok = i128::MAX / 5_000;
    assert_eq!(c.apply("BIG", &user, max_ok), max_ok - max_ok / 2);
}

#[test]
fn apply_requires_user_auth() {
    let c = setup();
    c.create("SAVE", 1_000, 0, 1);
    let user = Address::generate(&c.env);
    c.apply("SAVE", &user, 100);
    let auths = c.env.auths();
    assert_eq!(auths.len(), 1);
    assert_eq!(auths[0].0, user);
}

#[test]
fn apply_without_user_signature_fails_and_burns_nothing() {
    let c = setup();
    c.create("SAVE", 1_000, 0, 1);
    let victim = Address::generate(&c.env);

    // Nobody has signed for `victim`, so a third party cannot burn their
    // single allowed redemption.
    c.env.set_auths(&[]);
    assert!(c
        .client
        .try_apply_promo_code_discount(&c.event_id, &code(&c.env, "SAVE"), &victim, &100)
        .is_err());

    c.env.mock_all_auths();
    assert_eq!(c.user_uses("SAVE", &victim), 0);
    assert_eq!(c.apply("SAVE", &victim, 100), 90);
}

#[test]
fn apply_emits_promo_applied_event() {
    let c = setup();
    c.create("SAVE", 1_000, 0, 0);
    let user = Address::generate(&c.env);
    c.apply("SAVE", &user, 100);
    let (topic, len) = last_event_topic_and_len(&c.env);
    assert_eq!(topic.as_slice(), b"promoappl");
    // (event_id, code, user, original_amount, discounted_amount)
    assert_eq!(len, 5);
}

#[test]
fn user_usage_view_defaults_to_zero() {
    let c = setup();
    c.create("SAVE", 1_000, 0, 0);
    let user = Address::generate(&c.env);
    assert_eq!(c.user_uses("SAVE", &user), 0);
    assert_eq!(c.user_uses("UNKNOWN", &user), 0);
}
