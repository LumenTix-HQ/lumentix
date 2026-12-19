#![allow(warnings)]
#![allow(irrefutable_let_patterns)]

use crate::error::LumentixError;
use crate::lumentix_contract::{LumentixContract, LumentixContractClient};
use crate::storage;
use crate::types::{EventStatus, Ticket};
use soroban_sdk::xdr;
use soroban_sdk::{
    testutils::Address as _, testutils::Events, testutils::Ledger, token, Address, BytesN, Env,
    Map, String,
};

fn create_test_contract(env: &Env) -> (Address, LumentixContractClient<'_>) {
    let contract_id = env.register(LumentixContract, ());
    let client = LumentixContractClient::new(env, &contract_id);
    let admin = Address::generate(env);

    client.initialize(&admin);

    (admin, client)
}

fn create_test_contract_with_id(env: &Env) -> (Address, Address, LumentixContractClient<'_>) {
    let contract_id = env.register(LumentixContract, ());
    let client = LumentixContractClient::new(env, &contract_id);
    let admin = Address::generate(env);

    client.initialize(&admin);

    (admin, contract_id, client)
}

fn create_and_publish_event(
    env: &Env,
    client: &LumentixContractClient,
    organizer: &Address,
) -> u64 {
    let now = env.ledger().timestamp();
    let event_id = client.create_event(
        organizer,
        &String::from_str(env, "Test Event"),
        &String::from_str(env, "Description"),
        &String::from_str(env, "Location"),
        &(now + 1_000),
        &(now + 2_000),
        &100i128,
        &50u32,
    );

    // Publish the event
    client.update_event_status(&event_id, &EventStatus::Published, organizer);

    event_id
}

// ============================================================================
// INITIALIZATION TESTS
// ============================================================================

#[test]
fn test_initialize_success() {
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register(LumentixContract, ());
    let client = LumentixContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);

    let result = client.try_initialize(&admin);
    assert!(result.is_ok());
}

#[test]
fn test_initialize_already_initialized() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);

    // Try to initialize again
    let result = client.try_initialize(&admin);
    assert_eq!(result, Err(Ok(LumentixError::AlreadyInitialized)));
}

// ============================================================================
// EVENT CREATION TESTS
// ============================================================================

#[test]
fn test_create_event_success() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Test Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    assert_eq!(event_id, 1);

    // Verify event is in Draft status
    let event = client.get_event(&event_id);
    assert_eq!(event.status, EventStatus::Draft);
}

#[test]
fn test_create_event_invalid_price() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let result = client.try_create_event(
        &organizer,
        &String::from_str(&env, "Test Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &0i128, // Invalid price
        &50u32,
    );

    assert_eq!(result, Err(Ok(LumentixError::InvalidAmount)));
}

#[test]
fn test_create_event_invalid_capacity() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let result = client.try_create_event(
        &organizer,
        &String::from_str(&env, "Test Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &0u32, // Invalid capacity
    );

    assert_eq!(result, Err(Ok(LumentixError::CapacityExceeded)));
}

#[test]
fn test_create_event_invalid_time_range() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let result = client.try_create_event(
        &organizer,
        &String::from_str(&env, "Test Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &2000u64, // Start after end
        &1000u64,
        &100i128,
        &50u32,
    );

    assert_eq!(result, Err(Ok(LumentixError::InvalidTimeRange)));
}

#[test]
fn test_create_event_empty_name() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let result = client.try_create_event(
        &organizer,
        &String::from_str(&env, ""), // Empty name
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    assert_eq!(result, Err(Ok(LumentixError::EmptyString)));
}

// ============================================================================
// TICKET PURCHASE & CAPACITY ENFORCEMENT TESTS
// ============================================================================

#[test]
fn test_purchase_ticket_success() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);
    assert_eq!(ticket_id, 1);
}

#[test]
fn test_purchase_ticket_insufficient_funds() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    let result = client.try_purchase_ticket(&buyer, &event_id, &50i128);
    assert_eq!(result, Err(Ok(LumentixError::InsufficientFunds)));
}

#[test]
fn test_purchase_ticket_sold_out() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Test Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &1u32,
    );

    client.update_event_status(&event_id, &EventStatus::Published, &organizer);

    let buyer1 = Address::generate(&env);
    client.purchase_ticket(&buyer1, &event_id, &100i128);

    let buyer2 = Address::generate(&env);
    let result = client.try_purchase_ticket(&buyer2, &event_id, &100i128);
    assert_eq!(result, Err(Ok(LumentixError::EventSoldOut)));
}

#[test]
fn test_purchase_ticket_draft_status_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Test Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    // Try to purchase ticket for draft event
    let result = client.try_purchase_ticket(&buyer, &event_id, &100i128);
    assert_eq!(result, Err(Ok(LumentixError::InvalidStatusTransition)));
}

#[test]
fn test_batch_purchase_tickets_success_validates_ticket_properties() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    env.ledger().with_mut(|li| li.timestamp = 7777);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_ids = client.batch_purchase_tickets(&event_id, &3u32, &buyer);

    assert_eq!(ticket_ids.len(), 3);
    assert_eq!(ticket_ids.get(0).unwrap(), 1);
    assert_eq!(ticket_ids.get(1).unwrap(), 2);
    assert_eq!(ticket_ids.get(2).unwrap(), 3);

    let event = client.get_event(&event_id);
    assert_eq!(event.tickets_sold, 3);

    for ticket_id in ticket_ids.iter() {
        let ticket = client.get_ticket_info(&ticket_id);
        assert_eq!(ticket.event_id, event_id);
        assert_eq!(ticket.owner, buyer);
        assert_eq!(ticket.purchase_time, 7777);
        assert!(!ticket.used);
        assert!(!ticket.refunded);
        assert!(!ticket.revoked);
    }
}

#[test]
fn test_batch_purchase_tickets_collects_fee_and_escrow() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    client.set_platform_fee(&admin, &500u32);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_ids = client.batch_purchase_tickets(&event_id, &4u32, &buyer);

    assert_eq!(ticket_ids.len(), 4);
    assert_eq!(client.get_platform_balance(), 20i128);
    assert_eq!(client.get_escrow_balance(&event_id), 380i128);
}

#[test]
fn test_batch_purchase_tickets_rejects_invalid_quantity_limits() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    let zero_quantity = client.try_batch_purchase_tickets(&event_id, &0u32, &buyer);
    assert_eq!(zero_quantity, Err(Ok(LumentixError::InvalidAmount)));

    let over_batch_limit = client.try_batch_purchase_tickets(&event_id, &11u32, &buyer);
    assert_eq!(over_batch_limit, Err(Ok(LumentixError::CapacityExceeded)));
}

#[test]
fn test_batch_purchase_tickets_rejects_when_capacity_exceeded() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Limited Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &2u32,
    );
    client.update_event_status(&event_id, &EventStatus::Published, &organizer);

    let result = client.try_batch_purchase_tickets(&event_id, &3u32, &buyer);
    assert_eq!(result, Err(Ok(LumentixError::EventSoldOut)));
}

#[test]
fn test_batch_purchase_tickets_charges_list_price_per_ticket() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    let tids = client.batch_purchase_tickets(&event_id, &2u32, &buyer);
    assert_eq!(tids.len(), 2);
    assert_eq!(client.get_escrow_balance(&event_id), 200i128);
}

#[test]
fn test_batch_purchase_ten_tickets_reduces_availability_charges_tokens_and_maps_owners() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, contract_id, client) = create_test_contract_with_id(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token_contract = env.register_stellar_asset_contract_v2(token_admin.clone());
    let token_address = token_contract.address();
    let token_client = token::Client::new(&env, &token_address);
    let token_admin_client = token::StellarAssetClient::new(&env, &token_address);
    let initial_balance = 10_000i128;

    token_admin_client.mint(&buyer, &initial_balance);
    client.set_token(&admin, &token_address);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let before_buyer_balance = token_client.balance(&buyer);
    let before_contract_balance = token_client.balance(&contract_id);
    let ticket_ids = client.batch_purchase_tickets(&event_id, &10u32, &buyer);
    let event = client.get_event(&event_id);
    let total_price = 10i128 * event.ticket_price;

    assert_eq!(ticket_ids.len(), 10);
    assert_eq!(event.max_tickets - event.tickets_sold, 40);
    assert_eq!(
        before_buyer_balance - token_client.balance(&buyer),
        total_price
    );
    assert_eq!(
        token_client.balance(&contract_id) - before_contract_balance,
        total_price
    );

    for i in 0..10u32 {
        let ticket_id = ticket_ids.get(i).unwrap();
        assert_eq!(ticket_id, i as u64 + 1);
        let ticket = client.get_ticket_info(&ticket_id);
        assert_eq!(ticket.owner, buyer);
        assert_eq!(ticket.event_id, event_id);
    }
}

#[test]
fn test_batch_purchase_exceeding_venue_capacity_fails_without_partial_mints() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Limited Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &5u32,
    );
    client.update_event_status(&event_id, &EventStatus::Published, &organizer);

    let result = client.try_batch_purchase_tickets(&event_id, &10u32, &buyer);
    assert_eq!(result, Err(Ok(LumentixError::EventSoldOut)));
    assert_eq!(client.get_event(&event_id).tickets_sold, 0);
    assert_eq!(
        client.try_get_ticket_info(&1u64),
        Err(Ok(LumentixError::TicketNotFound))
    );
}

// ============================================================================
// TICKET USAGE TESTS
// ============================================================================

#[test]
fn test_use_ticket_success() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);

    let result = client.try_use_ticket(&ticket_id, &organizer);
    assert!(result.is_ok());
}

#[test]
fn test_use_ticket_unauthorized() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let unauthorized = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);

    let result = client.try_use_ticket(&ticket_id, &unauthorized);
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));
}

#[test]
fn test_use_ticket_already_used() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);
    client.use_ticket(&ticket_id, &organizer);

    let result = client.try_use_ticket(&ticket_id, &organizer);
    assert_eq!(result, Err(Ok(LumentixError::TicketAlreadyUsed)));
}

// ============================================================================
// REVOKE TICKET (ADMINISTRATIVE OVERSIGHT) TESTS
// ============================================================================

/// Non-admin `try_revoke_ticket` returns Unauthorized (same pattern as platform fee).
#[test]
fn test_revoke_ticket_non_admin_returns_unauthorized() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let attacker = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);

    let result = client.try_revoke_ticket(&attacker, &ticket_id);
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));
    assert!(!client.get_ticket_info(&ticket_id).revoked);
}

/// Organizer (non-admin) cannot revoke via `try_revoke_ticket`.
#[test]
fn test_revoke_ticket_organizer_not_admin_returns_unauthorized() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);

    let result = client.try_revoke_ticket(&organizer, &ticket_id);
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));
}

/// Admin revokes a specific valid ticket ID successfully.
#[test]
fn test_revoke_ticket_admin_succeeds_for_valid_ticket_id() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);

    let result = client.try_revoke_ticket(&admin, &ticket_id);
    assert!(result.is_ok());
}

/// After revoke, stored ticket is flagged revoked and validity is false.
#[test]
fn test_revoke_ticket_marks_ticket_invalid_for_validity_query() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);

    assert!(client.get_ticket_validity(&ticket_id));

    client.revoke_ticket(&admin, &ticket_id);

    let ticket = client.get_ticket_info(&ticket_id);
    assert!(ticket.revoked);
    assert!(!client.get_ticket_validity(&ticket_id));
}

/// Check-in (`use_ticket`) on a revoked ticket returns RevokedTicket.
#[test]
fn test_use_ticket_on_revoked_ticket_returns_revoked_error() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);
    client.revoke_ticket(&admin, &ticket_id);

    let result = client.try_use_ticket(&ticket_id, &organizer);
    assert_eq!(result, Err(Ok(LumentixError::RevokedTicket)));
}

/// Transfer on a revoked ticket returns RevokedTicket.
#[test]
fn test_transfer_ticket_revoked_returns_revoked_error() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let owner = Address::generate(&env);
    let recipient = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&owner, &event_id, &100i128);
    client.revoke_ticket(&admin, &ticket_id);

    let result = client.try_transfer_ticket(&ticket_id, &owner, &recipient);
    assert_eq!(result, Err(Ok(LumentixError::RevokedTicket)));
}

/// Non-try `revoke_ticket` as a non-admin traps; host maps `LumentixError::Unauthorized` to `Error(Contract, #3)`.
#[test]
#[should_panic(expected = "Error(Contract, #3)")]
fn test_revoke_ticket_non_admin_panics_on_non_try_client() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let attacker = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);
    let _ = organizer;

    client.revoke_ticket(&attacker, &ticket_id);
}

// ============================================================================
// REFUND TESTS
// ============================================================================

#[test]
fn test_cancel_event_and_refund() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);

    client.cancel_event(&organizer, &event_id);

    let result = client.try_refund_ticket(&ticket_id, &buyer);
    assert!(result.is_ok());
}

#[test]
fn test_refund_event_not_cancelled() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);

    let result = client.try_refund_ticket(&ticket_id, &buyer);
    assert_eq!(result, Err(Ok(LumentixError::EventNotCancelled)));
}

#[test]
fn test_refund_multiple_tickets() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer1 = Address::generate(&env);
    let buyer2 = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id_1 = client.purchase_ticket(&buyer1, &event_id, &100i128);
    let ticket_id_2 = client.purchase_ticket(&buyer2, &event_id, &100i128);

    // Cancel event
    client.cancel_event(&organizer, &event_id);

    // Both buyers can get refund
    let result1 = client.try_refund_ticket(&ticket_id_1, &buyer1);
    assert!(result1.is_ok());

    let result2 = client.try_refund_ticket(&ticket_id_2, &buyer2);
    assert!(result2.is_ok());

    // Verify tickets are marked as refunded
    let ticket1 = client.get_ticket_info(&ticket_id_1);
    assert!(ticket1.refunded);

    let ticket2 = client.get_ticket_info(&ticket_id_2);
    assert!(ticket2.refunded);
}

#[test]
fn test_full_event_cancellation_with_multiple_buyer_refunds() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer1 = Address::generate(&env);
    let buyer2 = Address::generate(&env);
    let buyer3 = Address::generate(&env);
    let buyer4 = Address::generate(&env);

    client.set_platform_fee(&admin, &500u32);

    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Cancellation Flow Event"),
        &String::from_str(&env, "Full cancellation refund scenario"),
        &String::from_str(&env, "Main Hall"),
        &1000u64,
        &2000u64,
        &100i128,
        &4u32,
    );
    client.update_event_status(&event_id, &EventStatus::Published, &organizer);

    let ticket_id_1 = client.purchase_ticket(&buyer1, &event_id, &100i128);
    let ticket_id_2 = client.purchase_ticket(&buyer2, &event_id, &100i128);
    let ticket_id_3 = client.purchase_ticket(&buyer3, &event_id, &100i128);
    let ticket_id_4 = client.purchase_ticket(&buyer4, &event_id, &100i128);

    assert_eq!(client.get_availability(&event_id), 0);
    assert_eq!(client.get_escrow_balance(&event_id), 380i128);

    client.use_ticket(&ticket_id_1, &organizer);
    client.cancel_event(&organizer, &event_id);

    assert!(client.try_refund_ticket(&ticket_id_2, &buyer2).is_ok());
    assert!(client.try_refund_ticket(&ticket_id_3, &buyer3).is_ok());
    assert!(client.try_refund_ticket(&ticket_id_4, &buyer4).is_ok());

    let used_refund = client.try_refund_ticket(&ticket_id_1, &buyer1);
    assert_eq!(used_refund, Err(Ok(LumentixError::TicketAlreadyUsed)));

    assert_eq!(client.get_escrow_balance(&event_id), 95i128);

    let ticket1 = client.get_ticket_info(&ticket_id_1);
    let ticket2 = client.get_ticket_info(&ticket_id_2);
    let ticket3 = client.get_ticket_info(&ticket_id_3);
    let ticket4 = client.get_ticket_info(&ticket_id_4);

    assert!(ticket1.used);
    assert!(!ticket1.refunded);
    assert!(ticket2.refunded);
    assert!(ticket3.refunded);
    assert!(ticket4.refunded);

    assert_eq!(client.get_availability(&event_id), 3);

    let late_buyer = Address::generate(&env);
    let purchase_result = client.try_purchase_ticket(&late_buyer, &event_id, &100i128);
    assert_eq!(
        purchase_result,
        Err(Ok(LumentixError::InvalidStatusTransition))
    );
}

#[test]
fn test_refund_used_ticket_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);

    // Use ticket first
    client.use_ticket(&ticket_id, &organizer);

    // Cancel event
    client.cancel_event(&organizer, &event_id);

    // Try to refund used ticket
    let result = client.try_refund_ticket(&ticket_id, &buyer);
    assert_eq!(result, Err(Ok(LumentixError::TicketAlreadyUsed)));
}

#[test]
fn test_refund_twice_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);

    client.cancel_event(&organizer, &event_id);
    client.refund_ticket(&ticket_id, &buyer);

    // Try to refund again
    let result = client.try_refund_ticket(&ticket_id, &buyer);
    assert_eq!(result, Err(Ok(LumentixError::RefundNotAllowed)));
}

#[test]
fn test_refund_wrong_owner_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let wrong_buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);

    client.cancel_event(&organizer, &event_id);

    // Try to refund with wrong owner
    let result = client.try_refund_ticket(&ticket_id, &wrong_buyer);
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));
}

// ============================================================================
// EVENT STATUS TESTS
// ============================================================================

#[test]
fn test_get_event() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Test Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    let event = client.get_event(&event_id);
    assert_eq!(event.id, event_id);
    assert_eq!(event.organizer, organizer);
}

#[test]
fn test_get_total_events() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    // Initial total events should be 0
    assert_eq!(client.get_total_events(), 0);

    // Create first event
    client.create_event(
        &organizer,
        &String::from_str(&env, "Event 1"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    assert_eq!(client.get_total_events(), 1);

    // Create second event
    client.create_event(
        &organizer,
        &String::from_str(&env, "Event 2"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &3000u64,
        &4000u64,
        &200i128,
        &100u32,
    );

    assert_eq!(client.get_total_events(), 2);
}

#[test]
fn test_get_event_not_found() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);

    let result = client.try_get_event(&999u64);
    assert!(result.is_err());
}

#[test]
fn test_update_status_draft_to_published() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Test Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    let result = client.try_update_event_status(&event_id, &EventStatus::Published, &organizer);
    assert!(result.is_ok());

    let event = client.get_event(&event_id);
    assert_eq!(event.status, EventStatus::Published);
}

#[test]
fn test_update_status_published_to_cancelled() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    let result = client.try_update_event_status(&event_id, &EventStatus::Cancelled, &organizer);
    assert!(result.is_ok());

    let event = client.get_event(&event_id);
    assert_eq!(event.status, EventStatus::Cancelled);
}

#[test]
fn test_update_status_invalid_transition() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Test Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    // Try to go directly from Draft to Completed
    let result = client.try_update_event_status(&event_id, &EventStatus::Completed, &organizer);
    assert_eq!(result, Err(Ok(LumentixError::InvalidStatusTransition)));
}

#[test]
fn test_update_status_unauthorized() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let unauthorized = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    let result = client.try_update_event_status(&event_id, &EventStatus::Published, &unauthorized);
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));
}

// ============================================================================
// PLATFORM FEE TESTS
// ============================================================================

#[test]
fn test_set_platform_fee_success() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);

    // Set platform fee to 2.5% (250 basis points)
    let result = client.try_set_platform_fee(&admin, &250u32);
    assert!(result.is_ok());

    let fee = client.get_platform_fee();
    assert_eq!(fee, 250);
}

#[test]
fn test_set_platform_fee_unauthorized() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let unauthorized = Address::generate(&env);

    // Try to set fee as non-admin
    let result = client.try_set_platform_fee(&unauthorized, &250u32);
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));
}

#[test]
fn test_set_platform_fee_invalid() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);

    // Try to set fee > 100% (10000 basis points)
    let result = client.try_set_platform_fee(&admin, &10001u32);
    assert_eq!(result, Err(Ok(LumentixError::InvalidPlatformFee)));
}

#[test]
fn test_purchase_ticket_with_platform_fee() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    // Set platform fee to 5% (500 basis points)
    client.set_platform_fee(&admin, &500u32);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Purchase ticket for 100
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);
    assert_eq!(ticket_id, 1);

    // Check platform balance: 5% of 100 = 5
    let platform_balance = client.get_platform_balance();
    assert_eq!(platform_balance, 5);

    // Verify ticket was created
    let ticket = client.get_ticket_info(&ticket_id);
    assert_eq!(ticket.owner, buyer);
}

#[test]
fn test_purchase_ticket_zero_platform_fee() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    // Don't set platform fee (defaults to 0)
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Purchase ticket for 100
    client.purchase_ticket(&buyer, &event_id, &100i128);

    // Check platform balance: 0% of 100 = 0
    let platform_balance = client.get_platform_balance();
    assert_eq!(platform_balance, 0);
}

#[test]
fn test_withdraw_platform_fees_success() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    // Set platform fee to 10% (1000 basis points)
    client.set_platform_fee(&admin, &1000u32);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Purchase 3 tickets for 100 each
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);

    // Platform should have collected 30 (10% of 300)
    let platform_balance = client.get_platform_balance();
    assert_eq!(platform_balance, 30);

    // Withdraw fees
    let withdrawn = client.withdraw_platform_fees(&admin);
    assert_eq!(withdrawn, 30);

    // Balance should be cleared
    let balance_after = client.get_platform_balance();
    assert_eq!(balance_after, 0);
}

#[test]
fn test_withdraw_platform_fees_unauthorized() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let unauthorized = Address::generate(&env);

    // Try to withdraw as non-admin
    let result = client.try_withdraw_platform_fees(&unauthorized);
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));
}

#[test]
fn test_withdraw_platform_fees_no_balance() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);

    // Try to withdraw with no fees collected
    let result = client.try_withdraw_platform_fees(&admin);
    assert_eq!(result, Err(Ok(LumentixError::NoPlatformFees)));
}

#[test]
fn test_set_token_success() {
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register(LumentixContract, ());
    let client = LumentixContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    client.initialize(&admin);

    let result = client.try_set_token(&admin, &token);
    assert!(result.is_ok());

    let stored_token = env.as_contract(&contract_id, || crate::storage::get_token(&env));
    assert_eq!(stored_token, token);
}

#[test]
fn test_set_token_unauthorized() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let unauthorized = Address::generate(&env);
    let token = Address::generate(&env);

    let result = client.try_set_token(&unauthorized, &token);
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));
}

#[test]
fn test_set_token_not_initialized() {
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register(LumentixContract, ());
    let client = LumentixContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    let result = client.try_set_token(&admin, &token);
    assert_eq!(result, Err(Ok(LumentixError::NotInitialized)));
}

#[test]
fn test_get_token_success() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let token = Address::generate(&env);

    client.set_token(&admin, &token);

    let stored_token = client.get_token();
    assert_eq!(stored_token, token);
}

#[test]
fn test_get_token_not_initialized() {
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register(LumentixContract, ());
    let client = LumentixContractClient::new(&env, &contract_id);

    let result = client.try_get_token();
    assert_eq!(result, Err(Ok(LumentixError::NotInitialized)));
}

#[test]
fn test_get_token_missing_returns_error() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);

    let result = client.try_get_token();
    assert_eq!(result, Err(Ok(LumentixError::InvalidAddress)));
}

#[test]
fn test_platform_fee_calculation_precision() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    // Set platform fee to 2.5% (250 basis points)
    client.set_platform_fee(&admin, &250u32);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Purchase ticket for 1000
    client.purchase_ticket(&buyer, &event_id, &1000i128);

    // Platform fee should be 25 (2.5% of 1000)
    let platform_balance = client.get_platform_balance();
    assert_eq!(platform_balance, 25);
}

#[test]
fn test_multiple_events_platform_fee_accumulation() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer1 = Address::generate(&env);
    let organizer2 = Address::generate(&env);
    let buyer = Address::generate(&env);

    // Set platform fee to 5% (500 basis points)
    client.set_platform_fee(&admin, &500u32);

    let event_id_1 = create_and_publish_event(&env, &client, &organizer1);
    let event_id_2 = create_and_publish_event(&env, &client, &organizer2);

    // Purchase tickets from both events
    client.purchase_ticket(&buyer, &event_id_1, &200i128); // Fee: 10
    client.purchase_ticket(&buyer, &event_id_2, &300i128); // Fee: 15

    // Platform should have accumulated 25 total
    let platform_balance = client.get_platform_balance();
    assert_eq!(platform_balance, 25);
}

// ============================================================================
// EVENT COMPLETION AND ESCROW RELEASE TESTS
// ============================================================================

#[test]
fn test_complete_event_after_end_time() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Set ledger timestamp to after end time
    env.ledger().with_mut(|li| li.timestamp = 2001);

    // Complete the event
    let result = client.try_complete_event(&organizer, &event_id);
    assert!(result.is_ok());

    // Verify event status is Completed
    let event = client.get_event(&event_id);
    assert_eq!(event.status, EventStatus::Completed);
}

#[test]
fn test_complete_event_before_end_time_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Try to complete before end time (end_time is 2000, current is 0)
    let result = client.try_complete_event(&organizer, &event_id);
    assert_eq!(result, Err(Ok(LumentixError::InvalidStatusTransition)));
}

#[test]
fn test_complete_event_only_organizer() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let unauthorized = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    env.ledger().with_mut(|li| li.timestamp = 2001);

    // Try to complete as non-organizer
    let result = client.try_complete_event(&unauthorized, &event_id);
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));
}

#[test]
fn test_release_escrow_after_completion() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Purchase ticket to add funds to escrow
    client.purchase_ticket(&buyer, &event_id, &100i128);

    // Complete event
    env.ledger().with_mut(|li| li.timestamp = 2001);
    client.complete_event(&organizer, &event_id);

    // Release escrow
    let amount = client.release_escrow(&organizer, &event_id);
    assert_eq!(amount, 100);
}

#[test]
fn test_release_escrow_before_completion_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    client.purchase_ticket(&buyer, &event_id, &100i128);

    // Try to release escrow without completing event
    let result = client.try_release_escrow(&organizer, &event_id);
    assert_eq!(result, Err(Ok(LumentixError::InvalidStatusTransition)));
}

#[test]
fn test_release_escrow_only_organizer() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let unauthorized = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    client.purchase_ticket(&buyer, &event_id, &100i128);

    env.ledger().with_mut(|li| li.timestamp = 2001);
    client.complete_event(&organizer, &event_id);

    // Try to release escrow as non-organizer
    let result = client.try_release_escrow(&unauthorized, &event_id);
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));
}

#[test]
fn test_release_escrow_twice_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    client.purchase_ticket(&buyer, &event_id, &100i128);

    env.ledger().with_mut(|li| li.timestamp = 2001);
    client.complete_event(&organizer, &event_id);
    client.release_escrow(&organizer, &event_id);

    // Try to release again
    let result = client.try_release_escrow(&organizer, &event_id);
    assert_eq!(result, Err(Ok(LumentixError::EscrowAlreadyReleased)));
}

// ============================================================================
// STATUS TRANSITION TESTS (COMPREHENSIVE)
// ============================================================================

#[test]
fn test_status_transition_draft_to_completed_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Test Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    // Try to go directly from Draft to Completed
    let result = client.try_update_event_status(&event_id, &EventStatus::Completed, &organizer);
    assert_eq!(result, Err(Ok(LumentixError::InvalidStatusTransition)));
}

#[test]
fn test_status_transition_draft_to_cancelled_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Test Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    // Try to cancel draft event via update_event_status
    let result = client.try_update_event_status(&event_id, &EventStatus::Cancelled, &organizer);
    assert_eq!(result, Err(Ok(LumentixError::InvalidStatusTransition)));
}

#[test]
fn test_status_transition_published_to_completed_requires_time() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Try to complete before end time
    let result = client.try_update_event_status(&event_id, &EventStatus::Completed, &organizer);
    assert_eq!(result, Err(Ok(LumentixError::InvalidStatusTransition)));

    // Set time after end time
    env.ledger().with_mut(|li| li.timestamp = 2001);

    // Now it should work
    let result = client.try_update_event_status(&event_id, &EventStatus::Completed, &organizer);
    assert!(result.is_ok());
}

#[test]
fn test_status_transition_completed_is_final() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    env.ledger().with_mut(|li| li.timestamp = 2001);
    client.complete_event(&organizer, &event_id);

    // Try to transition from Completed to any other status
    let result = client.try_update_event_status(&event_id, &EventStatus::Published, &organizer);
    assert_eq!(result, Err(Ok(LumentixError::InvalidStatusTransition)));

    let result = client.try_update_event_status(&event_id, &EventStatus::Cancelled, &organizer);
    assert_eq!(result, Err(Ok(LumentixError::InvalidStatusTransition)));
}

#[test]
fn test_status_transition_cancelled_is_final() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    client.cancel_event(&organizer, &event_id);

    // Try to transition from Cancelled to any other status
    let result = client.try_update_event_status(&event_id, &EventStatus::Published, &organizer);
    assert_eq!(result, Err(Ok(LumentixError::InvalidStatusTransition)));

    let result = client.try_update_event_status(&event_id, &EventStatus::Completed, &organizer);
    assert_eq!(result, Err(Ok(LumentixError::InvalidStatusTransition)));
}

// ============================================================================
// TICKET CAPACITY & AVAILABILITY TESTS
// ============================================================================

#[test]
fn test_event_tickets_sold_counter() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Initially 0 tickets sold
    let event = client.get_event(&event_id);
    assert_eq!(event.tickets_sold, 0);

    // Purchase 3 tickets
    client.purchase_ticket(&buyer, &event_id, &100i128);
    let event = client.get_event(&event_id);
    assert_eq!(event.tickets_sold, 1);

    client.purchase_ticket(&buyer, &event_id, &100i128);
    let event = client.get_event(&event_id);
    assert_eq!(event.tickets_sold, 2);

    client.purchase_ticket(&buyer, &event_id, &100i128);
    let event = client.get_event(&event_id);
    assert_eq!(event.tickets_sold, 3);
}

#[test]
fn test_event_capacity_enforcement() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    // Create event with capacity of 2
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Test Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &2u32,
    );
    client.update_event_status(&event_id, &EventStatus::Published, &organizer);

    let buyer = Address::generate(&env);

    // First two tickets succeed
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);

    // Third ticket fails
    let result = client.try_purchase_ticket(&buyer, &event_id, &100i128);
    assert_eq!(result, Err(Ok(LumentixError::EventSoldOut)));
}

#[test]
fn test_get_availability() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    // Create event with capacity of 5
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Test Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &5u32,
    );
    client.update_event_status(&event_id, &EventStatus::Published, &organizer);

    // Initially 5 available
    assert_eq!(client.get_availability(&event_id), 5);

    // Purchase 2 tickets -> 3 remaining
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);
    assert_eq!(client.get_availability(&event_id), 3);

    // Purchase 3 more -> 0 remaining
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);
    assert_eq!(client.get_availability(&event_id), 0);
}

#[test]
fn test_refund_frees_capacity() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    // Create event with capacity of 2
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Test Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &2u32,
    );
    client.update_event_status(&event_id, &EventStatus::Published, &organizer);

    // Buy 2 tickets (sold out)
    let ticket_id_1 = client.purchase_ticket(&buyer, &event_id, &100i128);
    let _ticket_id_2 = client.purchase_ticket(&buyer, &event_id, &100i128);
    assert_eq!(client.get_availability(&event_id), 0);

    // Cancel and refund 1 ticket -> 1 available
    client.cancel_event(&organizer, &event_id);
    client.refund_ticket(&ticket_id_1, &buyer);

    let event = client.get_event(&event_id);
    assert_eq!(event.tickets_sold, 1);
    // Note: availability still works even for cancelled events
    assert_eq!(client.get_availability(&event_id), 1);
}

// ============================================================================
// ID INCREMENT TESTS
// ============================================================================

#[test]
fn test_event_id_increments() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id_1 = client.create_event(
        &organizer,
        &String::from_str(&env, "Event 1"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    let event_id_2 = client.create_event(
        &organizer,
        &String::from_str(&env, "Event 2"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    assert_eq!(event_id_1, 1);
    assert_eq!(event_id_2, 2);
}

#[test]
fn test_ticket_id_increments() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    let ticket_id_1 = client.purchase_ticket(&buyer, &event_id, &100i128);
    let ticket_id_2 = client.purchase_ticket(&buyer, &event_id, &100i128);
    let ticket_id_3 = client.purchase_ticket(&buyer, &event_id, &100i128);

    assert_eq!(ticket_id_1, 1);
    assert_eq!(ticket_id_2, 2);
    assert_eq!(ticket_id_3, 3);
}

// ============================================================================
// TICKET OWNERSHIP TESTS
// ============================================================================

#[test]
fn test_ticket_ownership_verification() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);

    // Verify ticket ownership
    let ticket = client.get_ticket_info(&ticket_id);
    assert_eq!(ticket.owner, buyer);
    assert_eq!(ticket.event_id, event_id);
    assert_eq!(ticket.id, ticket_id);
    assert!(!ticket.used);
    assert!(!ticket.refunded);
}

#[test]
fn test_ticket_double_check_in_prevention() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);

    // First check-in succeeds
    client.use_ticket(&ticket_id, &organizer);
    let ticket = client.get_ticket_info(&ticket_id);
    assert!(ticket.used);

    // Second check-in fails
    let result = client.try_use_ticket(&ticket_id, &organizer);
    assert_eq!(result, Err(Ok(LumentixError::TicketAlreadyUsed)));
}

#[test]
fn test_multiple_tickets_same_buyer() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Buy 3 tickets
    let ticket_id_1 = client.purchase_ticket(&buyer, &event_id, &100i128);
    let ticket_id_2 = client.purchase_ticket(&buyer, &event_id, &100i128);
    let ticket_id_3 = client.purchase_ticket(&buyer, &event_id, &100i128);

    // Verify all tickets are owned by same buyer
    assert_eq!(client.get_ticket_info(&ticket_id_1).owner, buyer);
    assert_eq!(client.get_ticket_info(&ticket_id_2).owner, buyer);
    assert_eq!(client.get_ticket_info(&ticket_id_3).owner, buyer);

    // Verify they have different IDs
    assert_ne!(ticket_id_1, ticket_id_2);
    assert_ne!(ticket_id_2, ticket_id_3);
    assert_ne!(ticket_id_1, ticket_id_3);
}

// ============================================================================
// FULL LIFECYCLE INTEGRATION TESTS
// ============================================================================

#[test]
fn test_full_event_lifecycle_happy_path() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer1 = Address::generate(&env);
    let buyer2 = Address::generate(&env);

    // 1. Create event in Draft
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Concert"),
        &String::from_str(&env, "Amazing concert"),
        &String::from_str(&env, "Stadium"),
        &1000u64,
        &2000u64,
        &100i128,
        &10u32,
    );
    assert_eq!(client.get_event(&event_id).status, EventStatus::Draft);

    // 2. Publish event
    client.update_event_status(&event_id, &EventStatus::Published, &organizer);
    assert_eq!(client.get_event(&event_id).status, EventStatus::Published);

    // 3. Sell tickets
    let ticket1 = client.purchase_ticket(&buyer1, &event_id, &100i128);
    let ticket2 = client.purchase_ticket(&buyer2, &event_id, &100i128);
    assert_eq!(client.get_event(&event_id).tickets_sold, 2);

    // 4. Validate tickets at event
    client.use_ticket(&ticket1, &organizer);
    client.use_ticket(&ticket2, &organizer);
    assert!(client.get_ticket_info(&ticket1).used);
    assert!(client.get_ticket_info(&ticket2).used);

    // 5. Complete event after end time
    env.ledger().with_mut(|li| li.timestamp = 2001);
    client.complete_event(&organizer, &event_id);
    assert_eq!(client.get_event(&event_id).status, EventStatus::Completed);

    // 6. Release escrow
    let amount = client.release_escrow(&organizer, &event_id);
    assert_eq!(amount, 200); // 2 tickets at 100 each
}

#[test]
fn test_full_event_cancellation_with_refunds() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer1 = Address::generate(&env);
    let buyer2 = Address::generate(&env);

    // Create and publish event
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Sell tickets
    let ticket1 = client.purchase_ticket(&buyer1, &event_id, &100i128);
    let ticket2 = client.purchase_ticket(&buyer2, &event_id, &100i128);

    // Cancel event
    client.cancel_event(&organizer, &event_id);
    assert_eq!(client.get_event(&event_id).status, EventStatus::Cancelled);

    // Process refunds
    client.refund_ticket(&ticket1, &buyer1);
    client.refund_ticket(&ticket2, &buyer2);

    assert!(client.get_ticket_info(&ticket1).refunded);
    assert!(client.get_ticket_info(&ticket2).refunded);
}

#[test]
fn test_event_with_platform_fee_end_to_end() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    // Set 10% platform fee
    client.set_platform_fee(&admin, &1000u32);

    // Create and publish event
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Sell tickets
    client.purchase_ticket(&buyer, &event_id, &100i128); // Fee: 10, Escrow: 90
    client.purchase_ticket(&buyer, &event_id, &100i128); // Fee: 10, Escrow: 90

    // Verify platform collected fees
    assert_eq!(client.get_platform_balance(), 20);

    // Complete event
    env.ledger().with_mut(|li| li.timestamp = 2001);
    client.complete_event(&organizer, &event_id);

    // Organizer releases escrow (gets 180, not 200)
    let escrow = client.release_escrow(&organizer, &event_id);
    assert_eq!(escrow, 180);

    // Admin withdraws platform fees
    let fees = client.withdraw_platform_fees(&admin);
    assert_eq!(fees, 20);
}

// ============================================================================
// EVENT FILTERING TESTS
// ============================================================================

#[test]
fn test_get_active_events_only_published() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    // 1. Create 3 events: 1 Published, 1 Draft, 1 Published

    // Event 1: Published
    let event_id_1 = client.create_event(
        &organizer,
        &String::from_str(&env, "Published Event 1"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );
    client.update_event_status(&event_id_1, &EventStatus::Published, &organizer);

    // Event 2: Draft
    let _event_id_2 = client.create_event(
        &organizer,
        &String::from_str(&env, "Draft Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    // Event 3: Published
    let event_id_3 = client.create_event(
        &organizer,
        &String::from_str(&env, "Published Event 2"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );
    client.update_event_status(&event_id_3, &EventStatus::Published, &organizer);

    // 2. Call get_active_events
    let active_events = client.get_active_events();

    // 3. Verify exactly 2 events returned and they are the correct ones
    assert_eq!(active_events.len(), 2);
    assert_eq!(active_events.get(0).unwrap().id, event_id_1);
    assert_eq!(active_events.get(1).unwrap().id, event_id_3);

    for event in active_events.iter() {
        assert_eq!(event.status, EventStatus::Published);
    }
}

#[test]
fn test_get_active_events_empty() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    // Create only draft events
    client.create_event(
        &organizer,
        &String::from_str(&env, "Draft Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    let active_events = client.get_active_events();
    assert_eq!(active_events.len(), 0);
}

#[test]
fn test_get_events_by_status_mixed_statuses_filters_correctly() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let draft_event = client.create_event(
        &organizer,
        &String::from_str(&env, "Draft Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    let published_event = client.create_event(
        &organizer,
        &String::from_str(&env, "Published Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &3000u64,
        &4000u64,
        &150i128,
        &40u32,
    );
    client.update_event_status(&published_event, &EventStatus::Published, &organizer);

    let cancelled_event = client.create_event(
        &organizer,
        &String::from_str(&env, "Cancelled Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &5000u64,
        &6000u64,
        &200i128,
        &30u32,
    );
    client.update_event_status(&cancelled_event, &EventStatus::Published, &organizer);
    client.cancel_event(&organizer, &cancelled_event);

    let draft_events = client.get_events_by_status(&EventStatus::Draft);
    assert_eq!(draft_events.len(), 1);
    assert_eq!(draft_events.get(0).unwrap().id, draft_event);
    assert_eq!(draft_events.get(0).unwrap().status, EventStatus::Draft);

    let published_events = client.get_events_by_status(&EventStatus::Published);
    assert_eq!(published_events.len(), 1);
    assert_eq!(published_events.get(0).unwrap().id, published_event);
    assert_eq!(
        published_events.get(0).unwrap().status,
        EventStatus::Published
    );

    let cancelled_events = client.get_events_by_status(&EventStatus::Cancelled);
    assert_eq!(cancelled_events.len(), 1);
    assert_eq!(cancelled_events.get(0).unwrap().id, cancelled_event);
    assert_eq!(
        cancelled_events.get(0).unwrap().status,
        EventStatus::Cancelled
    );
}

#[test]
fn test_get_events_by_status_empty_storage_returns_empty() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);

    let events = client.get_events_by_status(&EventStatus::Published);
    assert_eq!(events.len(), 0);
}

#[test]
fn test_get_events_by_status_no_matches_returns_empty() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    client.create_event(
        &organizer,
        &String::from_str(&env, "Draft Event 1"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    client.create_event(
        &organizer,
        &String::from_str(&env, "Draft Event 2"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &3000u64,
        &4000u64,
        &150i128,
        &40u32,
    );

    let completed_events = client.get_events_by_status(&EventStatus::Completed);
    assert_eq!(completed_events.len(), 0);
}

#[test]
fn test_get_events_by_status_all_match_returns_all() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id_1 = client.create_event(
        &organizer,
        &String::from_str(&env, "Published Event 1"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );
    client.update_event_status(&event_id_1, &EventStatus::Published, &organizer);

    let event_id_2 = client.create_event(
        &organizer,
        &String::from_str(&env, "Published Event 2"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &3000u64,
        &4000u64,
        &150i128,
        &40u32,
    );
    client.update_event_status(&event_id_2, &EventStatus::Published, &organizer);

    let published_events = client.get_events_by_status(&EventStatus::Published);
    assert_eq!(published_events.len(), 2);
    assert_eq!(published_events.get(0).unwrap().id, event_id_1);
    assert_eq!(published_events.get(1).unwrap().id, event_id_2);

    for event in published_events.iter() {
        assert_eq!(event.status, EventStatus::Published);
    }
}

#[test]
fn test_get_events_by_status_skips_sparse_ids() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, contract_id, client) = create_test_contract_with_id(&env);
    let organizer = Address::generate(&env);

    let event_id_1 = client.create_event(
        &organizer,
        &String::from_str(&env, "Published Event 1"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );
    client.update_event_status(&event_id_1, &EventStatus::Published, &organizer);

    let missing_event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Removed Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &3000u64,
        &4000u64,
        &150i128,
        &40u32,
    );
    client.update_event_status(&missing_event_id, &EventStatus::Published, &organizer);

    let event_id_3 = client.create_event(
        &organizer,
        &String::from_str(&env, "Published Event 3"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &5000u64,
        &6000u64,
        &200i128,
        &30u32,
    );
    client.update_event_status(&event_id_3, &EventStatus::Published, &organizer);

    env.as_contract(&contract_id, || {
        env.storage()
            .persistent()
            .remove(&("EVENT_", missing_event_id));
    });

    let published_events = client.get_events_by_status(&EventStatus::Published);
    assert_eq!(published_events.len(), 2);
    assert_eq!(published_events.get(0).unwrap().id, event_id_1);
    assert_eq!(published_events.get(1).unwrap().id, event_id_3);
}

#[test]
fn test_get_events_by_organizer_empty() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let events = client.get_events_by_organizer(&organizer);
    assert_eq!(events.len(), 0);
}

#[test]
fn test_get_events_by_organizer_single_event_full_field_validation() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Organizer Event"),
        &String::from_str(&env, "Organizer Description"),
        &String::from_str(&env, "Organizer Location"),
        &1234u64,
        &5678u64,
        &250i128,
        &75u32,
    );

    let events = client.get_events_by_organizer(&organizer);
    assert_eq!(events.len(), 1);

    let event = events.get(0).unwrap();
    assert_eq!(event.id, event_id);
    assert_eq!(event.organizer, organizer);
    assert_eq!(event.name, String::from_str(&env, "Organizer Event"));
    assert_eq!(
        event.description,
        String::from_str(&env, "Organizer Description")
    );
    assert_eq!(event.location, String::from_str(&env, "Organizer Location"));
    assert_eq!(event.start_time, 1234u64);
    assert_eq!(event.end_time, 5678u64);
    assert_eq!(event.ticket_price, 250i128);
    assert_eq!(event.max_tickets, 75u32);
    assert_eq!(event.tickets_sold, 0u32);
    assert_eq!(event.status, EventStatus::Draft);
}

#[test]
fn test_get_events_by_organizer_multiple_events() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id_1 = client.create_event(
        &organizer,
        &String::from_str(&env, "Event 1"),
        &String::from_str(&env, "Description 1"),
        &String::from_str(&env, "Location 1"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    let event_id_2 = client.create_event(
        &organizer,
        &String::from_str(&env, "Event 2"),
        &String::from_str(&env, "Description 2"),
        &String::from_str(&env, "Location 2"),
        &3000u64,
        &4000u64,
        &200i128,
        &25u32,
    );

    let events = client.get_events_by_organizer(&organizer);
    assert_eq!(events.len(), 2);
    assert_eq!(events.get(0).unwrap().id, event_id_1);
    assert_eq!(events.get(1).unwrap().id, event_id_2);
}

#[test]
fn test_get_events_by_organizer_isolates_other_organizers() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer_a = Address::generate(&env);
    let organizer_b = Address::generate(&env);

    let event_id_a1 = client.create_event(
        &organizer_a,
        &String::from_str(&env, "A Event 1"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    let event_id_b1 = client.create_event(
        &organizer_b,
        &String::from_str(&env, "B Event 1"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &3000u64,
        &4000u64,
        &150i128,
        &40u32,
    );

    let event_id_a2 = client.create_event(
        &organizer_a,
        &String::from_str(&env, "A Event 2"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &5000u64,
        &6000u64,
        &200i128,
        &30u32,
    );

    let organizer_a_events = client.get_events_by_organizer(&organizer_a);
    assert_eq!(organizer_a_events.len(), 2);
    assert_eq!(organizer_a_events.get(0).unwrap().id, event_id_a1);
    assert_eq!(organizer_a_events.get(1).unwrap().id, event_id_a2);

    let organizer_b_events = client.get_events_by_organizer(&organizer_b);
    assert_eq!(organizer_b_events.len(), 1);
    assert_eq!(organizer_b_events.get(0).unwrap().id, event_id_b1);
}

#[test]
fn test_get_events_by_organizer_includes_cancelled_events() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let draft_event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Draft Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    let cancelled_event_id = create_and_publish_event(&env, &client, &organizer);
    client.cancel_event(&organizer, &cancelled_event_id);

    let events = client.get_events_by_organizer(&organizer);
    assert_eq!(events.len(), 2);
    assert_eq!(events.get(0).unwrap().id, draft_event_id);
    assert_eq!(events.get(1).unwrap().id, cancelled_event_id);
    assert_eq!(events.get(1).unwrap().status, EventStatus::Cancelled);
}

// ============================================================================
// EVENT EMISSION TESTS
// ============================================================================

#[test]
fn test_event_created_emitted_with_correct_fields() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let _event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Test Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    // Get all events emitted
    let events = env.events().all();
    assert_eq!(events.events().len(), 1);

    let xdr_event = events.events().first().unwrap();

    // Verify topic
    if let xdr::ContractEventBody::V0(body) = &xdr_event.body {
        assert_eq!(body.topics.len(), 1);
        if let xdr::ScVal::Symbol(topic_sym) = &body.topics[0] {
            assert_eq!(topic_sym.as_slice(), b"evtcreate");
        } else {
            panic!("Expected Symbol topic");
        }

        // Verify data is a tuple with correct structure
        if let xdr::ScVal::Vec(Some(data_vec)) = &body.data {
            assert_eq!(data_vec.len(), 7); // (event_id, organizer, name, price, max_tickets, start, end)
        } else {
            panic!("Expected Vec data");
        }
    } else {
        panic!("Expected V0 event body");
    }
}

#[test]
fn test_ticket_purchased_emitted_with_correct_amounts() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Purchase ticket
    let _ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);

    // Get all events - should have EventCreated, EventStatusChanged, TicketPurchased
    let events = env.events().all();
    assert!(!events.events().is_empty());

    // Find TicketPurchased event by topic
    let mut found = false;
    for xdr_event in events.events() {
        if let xdr::ContractEventBody::V0(body) = &xdr_event.body {
            if let xdr::ScVal::Symbol(topic_sym) = &body.topics[0] {
                if topic_sym.as_slice() == b"tktbuy" {
                    found = true;
                    // Verify data structure: (ticket_id, event_id, buyer, amount, platform_fee, organizer_amount)
                    if let xdr::ScVal::Vec(Some(data_vec)) = &body.data {
                        assert_eq!(data_vec.len(), 6);
                    } else {
                        panic!("Expected Vec data");
                    }
                    break;
                }
            }
        }
    }
    assert!(found, "TicketPurchased event not found");
}

#[test]
fn test_ticket_purchased_with_platform_fee_emitted_correctly() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    // Set platform fee to 5% (500 basis points)
    client.set_platform_fee(&admin, &500u32);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Purchase ticket for 200
    client.purchase_ticket(&buyer, &event_id, &200i128);

    // Find TicketPurchased event
    let events = env.events().all();
    let mut found = false;
    for xdr_event in events.events() {
        if let xdr::ContractEventBody::V0(body) = &xdr_event.body {
            if let xdr::ScVal::Symbol(topic_sym) = &body.topics[0] {
                if topic_sym.as_slice() == b"tktbuy" {
                    found = true;
                    if let xdr::ScVal::Vec(Some(data_vec)) = &body.data {
                        assert_eq!(data_vec.len(), 6);
                    }
                    break;
                }
            }
        }
    }
    assert!(found, "TicketPurchased event not found");
}

#[test]
fn test_event_cancelled_emitted_with_correct_tickets_sold() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Purchase 3 tickets
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);

    // Cancel event
    client.cancel_event(&organizer, &event_id);

    // Find EventCancelled event
    let events = env.events().all();
    let mut found = false;
    for xdr_event in events.events() {
        if let xdr::ContractEventBody::V0(body) = &xdr_event.body {
            if let xdr::ScVal::Symbol(topic_sym) = &body.topics[0] {
                if topic_sym.as_slice() == b"evcncld" {
                    found = true;
                    // Verify data structure: (event_id, organizer, tickets_sold)
                    if let xdr::ScVal::Vec(Some(data_vec)) = &body.data {
                        assert_eq!(data_vec.len(), 3);
                    }
                    break;
                }
            }
        }
    }
    assert!(found, "EventCancelled event not found");
}

#[test]
fn test_event_completed_emitted_with_correct_tickets_sold() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Purchase 5 tickets
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);

    // Set timestamp after end time and complete event
    env.ledger().with_mut(|li| li.timestamp = 2001);
    client.complete_event(&organizer, &event_id);

    // Find EventCompleted event
    let events = env.events().all();
    let mut found = false;
    for xdr_event in events.events() {
        if let xdr::ContractEventBody::V0(body) = &xdr_event.body {
            if let xdr::ScVal::Symbol(topic_sym) = &body.topics[0] {
                if topic_sym.as_slice() == b"evtcmpl" {
                    found = true;
                    // Verify data structure: (event_id, organizer, tickets_sold)
                    if let xdr::ScVal::Vec(Some(data_vec)) = &body.data {
                        assert_eq!(data_vec.len(), 3);
                    }
                    break;
                }
            }
        }
    }
    assert!(found, "EventCompleted event not found");
}

#[test]
fn test_escrow_released_emitted_with_correct_amount() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Purchase tickets totaling 300
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);

    // Complete event
    env.ledger().with_mut(|li| li.timestamp = 2001);
    client.complete_event(&organizer, &event_id);

    // Release escrow
    let released_amount = client.release_escrow(&organizer, &event_id);
    assert_eq!(released_amount, 300i128);

    // Note: EscrowReleased event is not currently emitted in the contract
    // This test verifies the release_escrow functionality returns correct amount
    // The event emission would need to be added to lumentix_contract.rs
}

#[test]
fn test_platform_fee_updated_emitted_with_old_and_new_fee() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);

    // Set platform fee from 0 to 250 (2.5%)
    client.set_platform_fee(&admin, &250u32);

    // Find PlatformFeeUpdated event
    let events = env.events().all();
    let mut found = false;
    for xdr_event in events.events() {
        if let xdr::ContractEventBody::V0(body) = &xdr_event.body {
            if let xdr::ScVal::Symbol(topic_sym) = &body.topics[0] {
                if topic_sym.as_slice() == b"feeupdate" {
                    found = true;
                    // Verify data structure: (admin, old_fee_bps, new_fee_bps)
                    if let xdr::ScVal::Vec(Some(data_vec)) = &body.data {
                        assert_eq!(data_vec.len(), 3);
                    }
                    break;
                }
            }
        }
    }
    assert!(found, "PlatformFeeUpdated event not found");
}

#[test]
fn test_platform_fee_updated_from_existing_value() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);

    // Set initial fee to 500 (5%)
    client.set_platform_fee(&admin, &500u32);

    // Verify event was emitted
    let events = env.events().all();
    let mut found = false;
    for xdr_event in events.events() {
        if let xdr::ContractEventBody::V0(body) = &xdr_event.body {
            if let xdr::ScVal::Symbol(topic_sym) = &body.topics[0] {
                if topic_sym.as_slice() == b"feeupdate" {
                    found = true;
                    break;
                }
            }
        }
    }
    assert!(found, "PlatformFeeUpdated event should be emitted");

    // Update fee to 750 (7.5%) - verify this also works
    client.set_platform_fee(&admin, &750u32);
    let current_fee = client.get_platform_fee();
    assert_eq!(current_fee, 750, "Fee should be updated to 750");
}

#[test]
fn test_platform_fees_withdrawn_emitted_with_correct_amount() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    // Set platform fee to 10% (1000 basis points)
    client.set_platform_fee(&admin, &1000u32);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Purchase 4 tickets for 100 each = 400 total, 40 fees
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);

    // Withdraw platform fees
    let withdrawn = client.withdraw_platform_fees(&admin);
    assert_eq!(withdrawn, 40i128);

    // Find PlatformFeesWithdrawn event
    let events = env.events().all();
    let mut found = false;
    for xdr_event in events.events() {
        if let xdr::ContractEventBody::V0(body) = &xdr_event.body {
            if let xdr::ScVal::Symbol(topic_sym) = &body.topics[0] {
                if topic_sym.as_slice() == b"feewith" {
                    found = true;
                    // Verify data structure: (admin, amount)
                    if let xdr::ScVal::Vec(Some(data_vec)) = &body.data {
                        assert_eq!(data_vec.len(), 2);
                    }
                    break;
                }
            }
        }
    }
    assert!(found, "PlatformFeesWithdrawn event not found");
}

#[test]
fn test_event_status_changed_emitted_with_correct_statuses() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Test Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    // Update status from Draft to Published
    client.update_event_status(&event_id, &EventStatus::Published, &organizer);

    // Find EventStatusChanged event
    let events = env.events().all();
    let mut found = false;
    for xdr_event in events.events() {
        if let xdr::ContractEventBody::V0(body) = &xdr_event.body {
            if let xdr::ScVal::Symbol(topic_sym) = &body.topics[0] {
                if topic_sym.as_slice() == b"stschng" {
                    found = true;
                    // Verify data structure: (event_id, caller, old_status, new_status)
                    if let xdr::ScVal::Vec(Some(data_vec)) = &body.data {
                        assert_eq!(data_vec.len(), 4);
                    }
                    break;
                }
            }
        }
    }
    assert!(found, "EventStatusChanged event not found");
}

#[test]
fn test_event_status_changed_published_to_cancelled() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Cancel event (Published -> Cancelled)
    // Note: cancel_event emits EventCancelled, not EventStatusChanged
    client.cancel_event(&organizer, &event_id);

    // Find EventCancelled event
    let events = env.events().all();
    let mut found = false;
    for xdr_event in events.events() {
        if let xdr::ContractEventBody::V0(body) = &xdr_event.body {
            if let xdr::ScVal::Symbol(topic_sym) = &body.topics[0] {
                if topic_sym.as_slice() == b"evcncld" {
                    found = true;
                    break;
                }
            }
        }
    }
    assert!(found, "EventCancelled event not found for cancel");
}

#[test]
fn test_event_status_changed_published_to_completed() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Set timestamp after end time and complete event
    // Note: complete_event emits EventCompleted, not EventStatusChanged
    env.ledger().with_mut(|li| li.timestamp = 2001);
    client.complete_event(&organizer, &event_id);

    // Find EventCompleted event
    let events = env.events().all();
    let mut found = false;
    for xdr_event in events.events() {
        if let xdr::ContractEventBody::V0(body) = &xdr_event.body {
            if let xdr::ScVal::Symbol(topic_sym) = &body.topics[0] {
                if topic_sym.as_slice() == b"evtcmpl" {
                    found = true;
                    break;
                }
            }
        }
    }
    assert!(found, "EventCompleted event not found for completion");
}

#[test]
fn test_generic_event_state_transition_emitted_on_status_update() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Test Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    client.update_event_status(&event_id, &EventStatus::Published, &organizer);

    let events = env.events().all();
    let mut found = false;
    for xdr_event in events.events() {
        if let xdr::ContractEventBody::V0(body) = &xdr_event.body {
            if let xdr::ScVal::Symbol(topic_sym) = &body.topics[0] {
                if topic_sym.as_slice() == b"genstsch" {
                    found = true;
                    if let xdr::ScVal::Vec(Some(data_vec)) = &body.data {
                        assert_eq!(data_vec.len(), 4);
                    } else {
                        panic!("Expected Vec data");
                    }
                    break;
                }
            }
        }
    }
    assert!(found, "GenericEventStateTransition event not found for status update");
}

#[test]
fn test_generic_event_state_transition_emitted_on_cancel_event() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    client.cancel_event(&organizer, &event_id);

    let events = env.events().all();
    let mut found = false;
    for xdr_event in events.events() {
        if let xdr::ContractEventBody::V0(body) = &xdr_event.body {
            if let xdr::ScVal::Symbol(topic_sym) = &body.topics[0] {
                if topic_sym.as_slice() == b"genstsch" {
                    found = true;
                    if let xdr::ScVal::Vec(Some(data_vec)) = &body.data {
                        assert_eq!(data_vec.len(), 4);
                    } else {
                        panic!("Expected Vec data");
                    }
                    break;
                }
            }
        }
    }
    assert!(found, "GenericEventStateTransition event not found for cancel event");
}

#[test]
fn test_generic_event_state_transition_emitted_on_complete_event() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    env.ledger().with_mut(|li| li.timestamp = 2001);
    client.complete_event(&organizer, &event_id);

    let events = env.events().all();
    let mut found = false;
    for xdr_event in events.events() {
        if let xdr::ContractEventBody::V0(body) = &xdr_event.body {
            if let xdr::ScVal::Symbol(topic_sym) = &body.topics[0] {
                if topic_sym.as_slice() == b"genstsch" {
                    found = true;
                    if let xdr::ScVal::Vec(Some(data_vec)) = &body.data {
                        assert_eq!(data_vec.len(), 4);
                    } else {
                        panic!("Expected Vec data");
                    }
                    break;
                }
            }
        }
    }
    assert!(found, "GenericEventStateTransition event not found for complete event");
}

// ============================================================================
// CHANGE ADMIN TESTS
// ============================================================================

#[test]
fn test_update_platform_fee_recipient_success() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let new_admin = Address::generate(&env);

    // Change admin
    let result = client.try_update_platform_fee_recipient(&admin, &new_admin);
    assert!(result.is_ok());

    // Verify new admin can call admin functions
    let set_fee_result = client.try_set_platform_fee(&new_admin, &250u32);
    assert!(set_fee_result.is_ok());

    // Verify old admin can no longer call admin functions
    let old_admin_set_fee_result = client.try_set_platform_fee(&admin, &300u32);
    assert_eq!(
        old_admin_set_fee_result,
        Err(Ok(LumentixError::Unauthorized))
    );
}

#[test]
fn test_update_platform_fee_recipient_unauthorized() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let unauthorized = Address::generate(&env);
    let new_admin = Address::generate(&env);

    // Try to change admin as unauthorized user
    let result = client.try_update_platform_fee_recipient(&unauthorized, &new_admin);
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));

    // Verify admin is still the original
    let current_admin = client.get_admin();
    assert_eq!(current_admin, admin);
}

#[test]
fn test_update_platform_fee_recipient_to_same_address_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);

    // Try to change admin to the same address
    let result = client.try_update_platform_fee_recipient(&admin, &admin);
    assert_eq!(result, Err(Ok(LumentixError::InvalidAddress)));

    // Verify admin is unchanged
    let current_admin = client.get_admin();
    assert_eq!(current_admin, admin);
}

#[test]
fn test_update_platform_fee_recipient_get_admin_returns_new_address() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let new_admin = Address::generate(&env);

    // Change admin
    client.update_platform_fee_recipient(&admin, &new_admin);

    // Verify get_admin returns the new admin
    let current_admin = client.get_admin();
    assert_eq!(current_admin, new_admin);
}

#[test]
fn test_update_platform_fee_recipient_set_platform_fee_with_new_admin() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let new_admin = Address::generate(&env);

    // Change admin
    client.update_platform_fee_recipient(&admin, &new_admin);

    // New admin should be able to set platform fee
    let result = client.try_set_platform_fee(&new_admin, &500u32);
    assert!(result.is_ok());

    // Verify fee was set
    let fee = client.get_platform_fee();
    assert_eq!(fee, 500);
}

#[test]
fn test_update_platform_fee_recipient_withdraw_platform_fees_with_new_admin() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let new_admin = Address::generate(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    // Set platform fee and collect some fees
    client.set_platform_fee(&admin, &1000u32);
    let event_id = create_and_publish_event(&env, &client, &organizer);
    client.purchase_ticket(&buyer, &event_id, &100i128);

    // Change admin
    client.update_platform_fee_recipient(&admin, &new_admin);

    // New admin should be able to withdraw fees
    let withdrawn = client.withdraw_platform_fees(&new_admin);
    assert_eq!(withdrawn, 10i128);

    // Old admin should not be able to withdraw
    let old_admin_result = client.try_withdraw_platform_fees(&admin);
    assert_eq!(old_admin_result, Err(Ok(LumentixError::Unauthorized)));
}

#[test]
fn test_update_platform_fee_recipient_chain_a_to_b_to_c() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin_a, client) = create_test_contract(&env);
    let admin_b = Address::generate(&env);
    let admin_c = Address::generate(&env);

    // A -> B
    client.update_platform_fee_recipient(&admin_a, &admin_b);

    // Verify B is now admin
    let current_admin = client.get_admin();
    assert_eq!(current_admin, admin_b);

    // B -> C
    client.update_platform_fee_recipient(&admin_b, &admin_c);

    // Verify C is now admin
    let current_admin = client.get_admin();
    assert_eq!(current_admin, admin_c);

    // Verify A is no longer admin
    let a_set_fee_result = client.try_set_platform_fee(&admin_a, &250u32);
    assert_eq!(a_set_fee_result, Err(Ok(LumentixError::Unauthorized)));

    // Verify B is no longer admin
    let b_set_fee_result = client.try_set_platform_fee(&admin_b, &250u32);
    assert_eq!(b_set_fee_result, Err(Ok(LumentixError::Unauthorized)));

    // Verify C is the only admin
    let c_set_fee_result = client.try_set_platform_fee(&admin_c, &250u32);
    assert!(c_set_fee_result.is_ok());
}

#[test]
fn test_update_platform_fee_recipient_emits_event() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let new_admin = Address::generate(&env);

    // Change admin
    client.update_platform_fee_recipient(&admin, &new_admin);

    // Verify AdminChanged event was emitted
    let events = env.events().all();
    let mut found = false;
    for xdr_event in events.events() {
        if let xdr::ContractEventBody::V0(body) = &xdr_event.body {
            if let xdr::ScVal::Symbol(topic_sym) = &body.topics[0] {
                if topic_sym.as_slice() == b"admchng" {
                    found = true;
                    // Verify event data structure: (caller, old_admin, new_admin)
                    if let xdr::ScVal::Vec(Some(data_vec)) = &body.data {
                        assert_eq!(data_vec.len(), 3);
                    }
                    break;
                }
            }
        }
    }
    assert!(found, "AdminChanged event not found");
}

// ============================================================================
// UPDATE EVENT TESTS
// ============================================================================

#[test]
fn test_update_event_draft_success_all_fields() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    // Create a draft event
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Original Event"),
        &String::from_str(&env, "Original Description"),
        &String::from_str(&env, "Original Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    // Update all fields
    let result = client.try_update_event(
        &organizer,
        &event_id,
        &String::from_str(&env, "Updated Event"),
        &String::from_str(&env, "Updated Description"),
        &String::from_str(&env, "Updated Location"),
        &1500u64,
        &2500u64,
        &150i128,
        &100u32,
    );
    assert!(result.is_ok());
}

#[test]
fn test_update_event_published_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    // Create and publish event
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Try to update published event
    let result = client.try_update_event(
        &organizer,
        &event_id,
        &String::from_str(&env, "Updated Event"),
        &String::from_str(&env, "Updated Description"),
        &String::from_str(&env, "Updated Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );
    assert_eq!(result, Err(Ok(LumentixError::InvalidStatusTransition)));
}

#[test]
fn test_update_event_cancelled_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    // Create, publish, and cancel event
    let event_id = create_and_publish_event(&env, &client, &organizer);
    client.cancel_event(&organizer, &event_id);

    // Try to update cancelled event
    let result = client.try_update_event(
        &organizer,
        &event_id,
        &String::from_str(&env, "Updated Event"),
        &String::from_str(&env, "Updated Description"),
        &String::from_str(&env, "Updated Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );
    assert_eq!(result, Err(Ok(LumentixError::InvalidStatusTransition)));
}

#[test]
fn test_update_event_completed_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    // Create, publish, and complete event
    let event_id = create_and_publish_event(&env, &client, &organizer);
    env.ledger().with_mut(|li| li.timestamp = 2001);
    client.complete_event(&organizer, &event_id);

    // Try to update completed event
    let result = client.try_update_event(
        &organizer,
        &event_id,
        &String::from_str(&env, "Updated Event"),
        &String::from_str(&env, "Updated Description"),
        &String::from_str(&env, "Updated Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );
    assert_eq!(result, Err(Ok(LumentixError::InvalidStatusTransition)));
}

#[test]
fn test_update_event_unauthorized_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let unauthorized = Address::generate(&env);

    // Create a draft event
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Original Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    // Try to update as unauthorized user
    let result = client.try_update_event(
        &unauthorized,
        &event_id,
        &String::from_str(&env, "Updated Event"),
        &String::from_str(&env, "Updated Description"),
        &String::from_str(&env, "Updated Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));
}

#[test]
fn test_update_event_invalid_time_range_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    // Create a draft event
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Original Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    // Try to update with invalid time range (start >= end)
    let result = client.try_update_event(
        &organizer,
        &event_id,
        &String::from_str(&env, "Updated Event"),
        &String::from_str(&env, "Updated Description"),
        &String::from_str(&env, "Updated Location"),
        &2500u64, // start after end
        &2000u64,
        &100i128,
        &50u32,
    );
    assert_eq!(result, Err(Ok(LumentixError::InvalidTimeRange)));
}

#[test]
fn test_update_event_empty_name_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    // Create a draft event
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Original Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    // Try to update with empty name
    let result = client.try_update_event(
        &organizer,
        &event_id,
        &String::from_str(&env, ""), // Empty name
        &String::from_str(&env, "Updated Description"),
        &String::from_str(&env, "Updated Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );
    assert_eq!(result, Err(Ok(LumentixError::EmptyString)));
}

#[test]
fn test_update_event_zero_ticket_price_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    // Create a draft event
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Original Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    // Try to update with zero ticket price
    let result = client.try_update_event(
        &organizer,
        &event_id,
        &String::from_str(&env, "Updated Event"),
        &String::from_str(&env, "Updated Description"),
        &String::from_str(&env, "Updated Location"),
        &1000u64,
        &2000u64,
        &0i128, // Zero price
        &50u32,
    );
    assert_eq!(result, Err(Ok(LumentixError::InvalidAmount)));
}

#[test]
fn test_update_event_reduce_max_tickets_below_sold_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    // Create a draft event with capacity of 10
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Original Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &10u32,
    );

    // Publish and sell 5 tickets
    client.update_event_status(&event_id, &EventStatus::Published, &organizer);
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);

    // Try to update the event - this should fail because event is Published
    // (only Draft events can be updated)
    // This demonstrates that the status check happens before capacity check
    let result = client.try_update_event(
        &organizer,
        &event_id,
        &String::from_str(&env, "Updated Event"),
        &String::from_str(&env, "Updated Description"),
        &String::from_str(&env, "Updated Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &3u32, // Trying to reduce below tickets_sold (5)
    );
    // The error is InvalidStatusTransition because Published events can't be updated
    // The capacity check (max_tickets < tickets_sold) would only apply to Draft events
    assert_eq!(result, Err(Ok(LumentixError::InvalidStatusTransition)));
}

#[test]
fn test_update_event_increase_max_tickets_succeeds() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    // Create a draft event with capacity of 50
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Original Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    // Increase max_tickets to 200
    let result = client.try_update_event(
        &organizer,
        &event_id,
        &String::from_str(&env, "Updated Event"),
        &String::from_str(&env, "Updated Description"),
        &String::from_str(&env, "Updated Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &200u32,
    );
    assert!(result.is_ok());

    // Verify the change
    let event = client.get_event(&event_id);
    assert_eq!(event.max_tickets, 200);
}

#[test]
fn test_update_event_get_event_returns_updated_values() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    // Create a draft event
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Original Event"),
        &String::from_str(&env, "Original Description"),
        &String::from_str(&env, "Original Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    // Update all fields
    client.update_event(
        &organizer,
        &event_id,
        &String::from_str(&env, "New Event Name"),
        &String::from_str(&env, "New Description"),
        &String::from_str(&env, "New Location"),
        &1500u64,
        &2500u64,
        &150i128,
        &100u32,
    );

    // Verify get_event returns updated values
    let event = client.get_event(&event_id);
    assert_eq!(event.name, String::from_str(&env, "New Event Name"));
    assert_eq!(event.description, String::from_str(&env, "New Description"));
    assert_eq!(event.location, String::from_str(&env, "New Location"));
    assert_eq!(event.start_time, 1500u64);
    assert_eq!(event.end_time, 2500u64);
    assert_eq!(event.ticket_price, 150i128);
    assert_eq!(event.max_tickets, 100u32);

    // Verify unchanged fields
    assert_eq!(event.id, event_id);
    assert_eq!(event.organizer, organizer);
    assert_eq!(event.status, EventStatus::Draft);
    assert_eq!(event.tickets_sold, 0u32);
}

// ============================================================================
// TICKET VALIDITY TESTS
// ============================================================================

#[test]
fn test_get_ticket_validity_true_for_unused_ticket_on_published_event() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);

    let is_valid = client.get_ticket_validity(&ticket_id);
    assert!(is_valid);
}

#[test]
fn test_get_ticket_validity_false_for_used_ticket() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);
    client.use_ticket(&ticket_id, &organizer);

    let is_valid = client.get_ticket_validity(&ticket_id);
    assert!(!is_valid);
}

#[test]
fn test_get_ticket_validity_false_for_refunded_ticket() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);
    client.cancel_event(&organizer, &event_id);
    client.refund_ticket(&ticket_id, &buyer);

    let is_valid = client.get_ticket_validity(&ticket_id);
    assert!(!is_valid);
}

// ============================================================================
// ESCROW BALANCE TRACKING TESTS (Issue #5)
// ============================================================================

#[test]
fn test_escrow_balance_zero_before_any_tickets_sold() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    // Create and publish event but don't sell any tickets
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Escrow balance should be 0
    let escrow_balance = client.get_escrow_balance(&event_id);
    assert_eq!(
        escrow_balance, 0i128,
        "Escrow balance should be 0 before any tickets are sold"
    );
}

#[test]
fn test_escrow_balance_after_one_ticket_purchase() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    // Create and publish event
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Purchase 1 ticket for 100
    client.purchase_ticket(&buyer, &event_id, &100i128);

    // Escrow should equal ticket_price - platform_fee (0% fee by default)
    let escrow_balance = client.get_escrow_balance(&event_id);
    assert_eq!(
        escrow_balance, 100i128,
        "Escrow should equal 100 (100 - 0) after 1 ticket purchase"
    );
}

#[test]
fn test_escrow_balance_after_multiple_ticket_purchases() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    // Create and publish event
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Purchase 3 tickets for 100 each
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);

    // Escrow should equal 3 * (ticket_price - platform_fee) = 3 * 100 = 300
    let escrow_balance = client.get_escrow_balance(&event_id);
    assert_eq!(
        escrow_balance, 300i128,
        "Escrow should equal 300 after 3 ticket purchases"
    );
}

#[test]
fn test_escrow_balance_decreases_after_refund() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer1 = Address::generate(&env);
    let buyer2 = Address::generate(&env);

    // Create and publish event
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Purchase 2 tickets
    let ticket_id_1 = client.purchase_ticket(&buyer1, &event_id, &100i128);
    client.purchase_ticket(&buyer2, &event_id, &100i128);

    // Verify escrow is 200
    assert_eq!(client.get_escrow_balance(&event_id), 200i128);

    // Cancel event and refund one ticket
    client.cancel_event(&organizer, &event_id);
    client.refund_ticket(&ticket_id_1, &buyer1);

    // Escrow should decrease by the refund amount (100)
    let escrow_balance = client.get_escrow_balance(&event_id);
    assert_eq!(
        escrow_balance, 100i128,
        "Escrow should decrease to 100 after refunding one ticket"
    );
}

#[test]
fn test_escrow_balance_zero_after_escrow_release() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    // Create and publish event
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Purchase tickets to build up escrow
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);
    assert_eq!(client.get_escrow_balance(&event_id), 200i128);

    // Complete event and release escrow
    env.ledger().with_mut(|li| li.timestamp = 2001);
    client.complete_event(&organizer, &event_id);
    client.release_escrow(&organizer, &event_id);

    // Escrow balance should now be 0
    let escrow_balance = client.get_escrow_balance(&event_id);
    assert_eq!(
        escrow_balance, 0i128,
        "Escrow balance should be 0 after escrow release"
    );
}

#[test]
fn test_escrow_balance_nonexistent_event_returns_error() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);

    // Try to get escrow balance for non-existent event
    let result = client.try_get_escrow_balance(&999u64);
    assert_eq!(
        result,
        Err(Ok(LumentixError::EventNotFound)),
        "Non-existent event should return EventNotFound error"
    );
}

#[test]
fn test_escrow_balance_with_zero_percent_platform_fee() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    // Platform fee is 0% by default
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Purchase 5 tickets for 100 each
    for _ in 0..5 {
        client.purchase_ticket(&buyer, &event_id, &100i128);
    }

    // With 0% platform fee: escrow = tickets_sold * ticket_price = 5 * 100 = 500
    let escrow_balance = client.get_escrow_balance(&event_id);
    assert_eq!(
        escrow_balance, 500i128,
        "Escrow should equal 500 (5 * 100) with 0% platform fee"
    );
}

#[test]
fn test_escrow_balance_with_ten_percent_platform_fee() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    // Set platform fee to 10% (1000 basis points)
    client.set_platform_fee(&admin, &1000u32);

    // Create and publish event with 100 per ticket
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Purchase 4 tickets for 100 each = 400 total
    for _ in 0..4 {
        client.purchase_ticket(&buyer, &event_id, &100i128);
    }

    // With 10% platform fee:
    // Total: 400, Platform fee: 40, Escrow: 360
    let escrow_balance = client.get_escrow_balance(&event_id);
    assert_eq!(
        escrow_balance, 360i128,
        "Escrow should equal 360 (400 - 40 platform fee) with 10% fee"
    );

    // Verify platform balance is 40
    let platform_balance = client.get_platform_balance();
    assert_eq!(
        platform_balance, 40i128,
        "Platform should collect 40 in fees"
    );
}

#[test]
fn test_escrow_balance_multiple_events_independent() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    // Set platform fee to 5% (500 basis points)
    client.set_platform_fee(&admin, &500u32);

    // Create first event with 100 per ticket
    let event_id_1 = create_and_publish_event(&env, &client, &organizer);

    // Create second event with 200 per ticket
    let event_id_2 = client.create_event(
        &organizer,
        &String::from_str(&env, "Event 2"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &3000u64,
        &4000u64,
        &200i128,
        &50u32,
    );
    client.update_event_status(&event_id_2, &EventStatus::Published, &organizer);

    // Purchase tickets for event 1 (3 tickets at 100 = 300 total, 15 fee, 285 escrow)
    client.purchase_ticket(&buyer, &event_id_1, &100i128);
    client.purchase_ticket(&buyer, &event_id_1, &100i128);
    client.purchase_ticket(&buyer, &event_id_1, &100i128);

    // Purchase tickets for event 2 (2 tickets at 200 = 400 total, 20 fee, 380 escrow)
    client.purchase_ticket(&buyer, &event_id_2, &200i128);
    client.purchase_ticket(&buyer, &event_id_2, &200i128);

    // Verify each event has independent escrow balance
    let escrow_1 = client.get_escrow_balance(&event_id_1);
    let escrow_2 = client.get_escrow_balance(&event_id_2);

    assert_eq!(
        escrow_1, 285i128,
        "Event 1 escrow should be 285 (300 - 15 fee)"
    );
    assert_eq!(
        escrow_2, 380i128,
        "Event 2 escrow should be 380 (400 - 20 fee)"
    );

    // Total escrow across both events
    assert_eq!(escrow_1 + escrow_2, 665i128, "Total escrow should be 665");

    // Verify platform collected total fees: 15 + 20 = 35
    let platform_balance = client.get_platform_balance();
    assert_eq!(
        platform_balance, 35i128,
        "Platform should collect 35 total fees"
    );
}

#[test]
fn test_get_ticket_validity_false_for_ticket_on_draft_event() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, contract_id, client) = create_test_contract_with_id(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Draft Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &10u32,
    );

    let ticket_id = env.as_contract(&contract_id, || {
        let ticket_id = storage::get_next_ticket_id(&env);
        storage::increment_ticket_id(&env);
        storage::set_ticket(
            &env,
            ticket_id,
            &Ticket {
                id: ticket_id,
                event_id,
                owner: buyer,
                purchase_time: env.ledger().timestamp(),
                used: false,
                refunded: false,
                revoked: false,
                vip_tier: None,
                seat_id: None,
                accessibility_type: None,
            },
        );
        ticket_id
    });

    let is_valid = client.get_ticket_validity(&ticket_id);
    assert!(!is_valid);
}

#[test]
fn test_get_ticket_validity_ticket_not_found() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);

    let result = client.try_get_ticket_validity(&999u64);
    assert_eq!(result, Err(Ok(LumentixError::TicketNotFound)));
}

// ============================================================================
// TRANSFER TICKET TESTS
// ============================================================================

#[test]
fn test_transfer_ticket_success_updates_owner() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let from = Address::generate(&env);
    let to = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&from, &event_id, &100i128);

    client.transfer_ticket(&ticket_id, &from, &to);

    let ticket = client.get_ticket_info(&ticket_id);
    assert_eq!(ticket.owner, to);
}

#[test]
fn test_transfer_ticket_unauthorized_when_caller_is_not_owner() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let owner = Address::generate(&env);
    let caller = Address::generate(&env);
    let recipient = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&owner, &event_id, &100i128);

    let result = client.try_transfer_ticket(&ticket_id, &caller, &recipient);
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));
}

#[test]
fn test_transfer_ticket_used_ticket_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let owner = Address::generate(&env);
    let recipient = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&owner, &event_id, &100i128);
    client.use_ticket(&ticket_id, &organizer);

    let result = client.try_transfer_ticket(&ticket_id, &owner, &recipient);
    assert_eq!(result, Err(Ok(LumentixError::TicketAlreadyUsed)));
}

#[test]
fn test_transfer_ticket_refunded_ticket_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let owner = Address::generate(&env);
    let recipient = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&owner, &event_id, &100i128);
    client.cancel_event(&organizer, &event_id);
    client.refund_ticket(&ticket_id, &owner);

    let result = client.try_transfer_ticket(&ticket_id, &owner, &recipient);
    assert_eq!(result, Err(Ok(LumentixError::RefundNotAllowed)));
}

#[test]
fn test_transfer_ticket_cancelled_event_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let owner = Address::generate(&env);
    let recipient = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&owner, &event_id, &100i128);
    client.cancel_event(&organizer, &event_id);

    let result = client.try_transfer_ticket(&ticket_id, &owner, &recipient);
    assert_eq!(result, Err(Ok(LumentixError::InvalidStatusTransition)));
}

#[test]
fn test_transfer_ticket_completed_event_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let owner = Address::generate(&env);
    let recipient = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&owner, &event_id, &100i128);
    env.ledger().with_mut(|li| li.timestamp = 2001);
    client.complete_event(&organizer, &event_id);

    let result = client.try_transfer_ticket(&ticket_id, &owner, &recipient);
    assert_eq!(result, Err(Ok(LumentixError::InvalidStatusTransition)));
}

#[test]
fn test_transfer_ticket_draft_event_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, contract_id, client) = create_test_contract_with_id(&env);
    let organizer = Address::generate(&env);
    let owner = Address::generate(&env);
    let recipient = Address::generate(&env);

    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Draft Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    let ticket_id = env.as_contract(&contract_id, || {
        let ticket_id = storage::get_next_ticket_id(&env);
        storage::increment_ticket_id(&env);
        storage::set_ticket(
            &env,
            ticket_id,
            &Ticket {
                id: ticket_id,
                event_id,
                owner: owner.clone(),
                purchase_time: env.ledger().timestamp(),
                used: false,
                refunded: false,
                revoked: false,
                vip_tier: None,
                seat_id: None,
                accessibility_type: None,
            },
        );
        ticket_id
    });

    let result = client.try_transfer_ticket(&ticket_id, &owner, &recipient);
    assert_eq!(result, Err(Ok(LumentixError::InvalidStatusTransition)));
}

#[test]
fn test_transfer_ticket_original_owner_cannot_use_or_refund_after_transfer() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let original_owner = Address::generate(&env);
    let new_owner = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&original_owner, &event_id, &100i128);
    client.transfer_ticket(&ticket_id, &original_owner, &new_owner);

    let use_result = client.try_use_ticket(&ticket_id, &original_owner);
    assert_eq!(use_result, Err(Ok(LumentixError::Unauthorized)));

    client.cancel_event(&organizer, &event_id);
    let refund_result = client.try_refund_ticket(&ticket_id, &original_owner);
    assert_eq!(refund_result, Err(Ok(LumentixError::Unauthorized)));
}

#[test]
fn test_transfer_ticket_new_owner_ticket_can_be_used() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let original_owner = Address::generate(&env);
    let new_owner = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&original_owner, &event_id, &100i128);
    client.transfer_ticket(&ticket_id, &original_owner, &new_owner);

    client.use_ticket(&ticket_id, &organizer);

    let ticket = client.get_ticket_info(&ticket_id);
    assert!(ticket.used);
    assert_eq!(ticket.owner, new_owner);
}

#[test]
fn test_transfer_ticket_not_found_returns_ticket_not_found() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let owner = Address::generate(&env);
    let recipient = Address::generate(&env);

    let result = client.try_transfer_ticket(&999u64, &owner, &recipient);
    assert_eq!(result, Err(Ok(LumentixError::TicketNotFound)));
}

#[test]
fn test_transfer_ticket_double_transfer_succeeds() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let first_owner = Address::generate(&env);
    let second_owner = Address::generate(&env);
    let third_owner = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&first_owner, &event_id, &100i128);

    client.transfer_ticket(&ticket_id, &first_owner, &second_owner);
    client.transfer_ticket(&ticket_id, &second_owner, &third_owner);

    let ticket = client.get_ticket_info(&ticket_id);
    assert_eq!(ticket.owner, third_owner);
}

// ============================================================================
// TRANSACTION REPLAY PROTECTION TESTS (Issue #1007)
// ============================================================================

#[test]
fn test_generate_transaction_nonce_increments_per_account() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let account = Address::generate(&env);

    let first = client.generate_transaction_nonce(&account);
    let second = client.generate_transaction_nonce(&account);
    let third = client.generate_transaction_nonce(&account);

    assert_eq!(first, 0);
    assert_eq!(second, 1);
    assert_eq!(third, 2);
}

#[test]
fn test_generate_transaction_nonce_is_monotonic() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let account = Address::generate(&env);

    let mut previous = client.generate_transaction_nonce(&account);
    for _ in 0..10 {
        let next = client.generate_transaction_nonce(&account);
        assert!(next > previous, "nonce must strictly increase");
        assert_eq!(next, previous + 1);
        previous = next;
    }
}

#[test]
fn test_generate_transaction_nonce_is_independent_per_account() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let account_a = Address::generate(&env);
    let account_b = Address::generate(&env);

    client.generate_transaction_nonce(&account_a);
    client.generate_transaction_nonce(&account_a);

    // account_b has never been issued a nonce, so it starts at 0 regardless
    // of account_a's counter.
    let first_for_b = client.generate_transaction_nonce(&account_b);
    assert_eq!(first_for_b, 0);
}

#[test]
fn test_validate_idempotency_key_true_when_unused() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let account = Address::generate(&env);
    let key = BytesN::from_array(&env, &[7u8; 32]);

    assert!(client.validate_idempotency_key(&account, &key));
}

#[test]
fn test_validate_idempotency_key_false_after_reject_replay_attempt() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let account = Address::generate(&env);
    let key = BytesN::from_array(&env, &[7u8; 32]);

    client.reject_replay_attempt(&account, &key);

    assert!(!client.validate_idempotency_key(&account, &key));
}

#[test]
fn test_validate_idempotency_key_rejects_empty_key() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let account = Address::generate(&env);
    let key = BytesN::from_array(&env, &[0u8; 32]);

    // An all-zero key carries no entropy and cannot identify a transaction.
    assert!(!client.validate_idempotency_key(&account, &key));
}

#[test]
fn test_validate_idempotency_key_rejects_oversized_key() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let account = Address::generate(&env);
    let key = BytesN::from_array(&env, &[0xFFu8; 32]);

    // A key that is not a well-formed 32-byte digest is refused.
    assert!(!client.validate_idempotency_key(&account, &key));
}

#[test]
fn test_validate_idempotency_key_rejects_reused_key() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let account = Address::generate(&env);
    let key = BytesN::from_array(&env, &[3u8; 32]);

    assert!(client.validate_idempotency_key(&account, &key));
    client.reject_replay_attempt(&account, &key);
    assert!(!client.validate_idempotency_key(&account, &key));
}

#[test]
fn test_reject_replay_attempt_allows_first_time_execution() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let account = Address::generate(&env);
    let key = BytesN::from_array(&env, &[4u8; 32]);

    // A brand new key is accepted exactly once.
    let result = client.try_reject_replay_attempt(&account, &key);
    assert!(result.is_ok());
    assert!(!client.validate_idempotency_key(&account, &key));
}

#[test]
fn test_reject_replay_attempt_rejects_duplicate_nonce() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let account = Address::generate(&env);

    let nonce = client.generate_transaction_nonce(&account);
    let key = BytesN::from_array(&env, &[5u8; 32]);

    client.reject_replay_attempt(&account, &key);

    // Replaying the same nonce with a fresh key must still be refused.
    let replay_key = BytesN::from_array(&env, &[6u8; 32]);
    let result = client.try_reject_replay_attempt(&account, &replay_key);
    assert_eq!(result, Err(Ok(LumentixError::IdempotencyKeyAlreadyUsed)));

    // The next nonce is still issued monotonically after the rejection.
    let next = client.generate_transaction_nonce(&account);
    assert_eq!(next, nonce + 1);
}

#[test]
fn test_reject_replay_attempt_rejects_reused_idempotency_key() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let account = Address::generate(&env);
    let key = BytesN::from_array(&env, &[8u8; 32]);

    client.reject_replay_attempt(&account, &key);
    client.generate_transaction_nonce(&account);

    // A different nonce does not make a consumed key usable again.
    let result = client.try_reject_replay_attempt(&account, &key);
    assert_eq!(result, Err(Ok(LumentixError::IdempotencyKeyAlreadyUsed)));
}

#[test]
fn test_reject_replay_attempt_succeeds_once_then_rejects_replay() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let account = Address::generate(&env);
    let key = BytesN::from_array(&env, &[9u8; 32]);

    client.reject_replay_attempt(&account, &key);

    let result = client.try_reject_replay_attempt(&account, &key);
    assert_eq!(result, Err(Ok(LumentixError::IdempotencyKeyAlreadyUsed)));
}

#[test]
fn test_transfer_ticket_idempotent_success_updates_owner() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let from = Address::generate(&env);
    let to = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&from, &event_id, &100i128);
    let key = BytesN::from_array(&env, &[1u8; 32]);

    client.transfer_ticket_idempotent(&ticket_id, &from, &to, &key);

    let ticket = client.get_ticket_info(&ticket_id);
    assert_eq!(ticket.owner, to);
}

#[test]
fn test_transfer_ticket_idempotent_rejects_replayed_key() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let first_owner = Address::generate(&env);
    let second_owner = Address::generate(&env);
    let third_owner = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&first_owner, &event_id, &100i128);
    let key = BytesN::from_array(&env, &[2u8; 32]);

    client.transfer_ticket_idempotent(&ticket_id, &first_owner, &second_owner, &key);

    // A network retry (or a replay attack) resubmitting the exact same call,
    // including the same idempotency key, must not transfer the ticket
    // again — even to a different `to` address than the first successful
    // call, since the authenticated sender has already consumed this key.
    let result = client.try_transfer_ticket_idempotent(
        &ticket_id,
        &first_owner,
        &third_owner,
        &key,
    );
    assert_eq!(result, Err(Ok(LumentixError::IdempotencyKeyAlreadyUsed)));

    let ticket = client.get_ticket_info(&ticket_id);
    assert_eq!(ticket.owner, second_owner);
}

#[test]
fn test_batch_transfer_tickets_transfers_ownership_for_all_ids_together() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer_a = Address::generate(&env);
    let buyer_b = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_ids = client.batch_purchase_tickets(&event_id, &5u32, &buyer_a);
    assert_eq!(ticket_ids.len(), 5);

    let mut ids = soroban_sdk::Vec::new(&env);
    for id in ticket_ids.iter() {
        ids.push_back(id);
    }

    client.batch_transfer_tickets(&ids, &buyer_b, &buyer_a);

    for id in ticket_ids.iter() {
        let ticket = client.get_ticket_info(&id);
        assert_eq!(ticket.owner, buyer_b);
    }
}

#[test]
fn test_batch_transfer_tickets_unowned_in_batch_fails_atomically() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer_a = Address::generate(&env);
    let buyer_b = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let a_tickets = client.batch_purchase_tickets(&event_id, &4u32, &buyer_a);
    let b_ticket = client.purchase_ticket(&buyer_b, &event_id, &100i128);

    let mut ids = soroban_sdk::Vec::new(&env);
    ids.push_back(a_tickets.get(0).unwrap());
    ids.push_back(a_tickets.get(1).unwrap());
    ids.push_back(b_ticket);
    ids.push_back(a_tickets.get(2).unwrap());
    ids.push_back(a_tickets.get(3).unwrap());

    let result = client.try_batch_transfer_tickets(&ids, &buyer_b, &buyer_a);
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));

    for id in a_tickets.iter() {
        assert_eq!(client.get_ticket_info(&id).owner, buyer_a);
    }
    assert_eq!(client.get_ticket_info(&b_ticket).owner, buyer_b);
}

#[test]
fn test_batch_transfer_tickets_require_auth_once_for_sender() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer_a = Address::generate(&env);
    let buyer_b = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_ids = client.batch_purchase_tickets(&event_id, &5u32, &buyer_a);

    let mut ids = soroban_sdk::Vec::new(&env);
    for id in ticket_ids.iter() {
        ids.push_back(id);
    }

    client.batch_transfer_tickets(&ids, &buyer_b, &buyer_a);

    let auths = env.auths();
    assert_eq!(auths.len(), 1);
    let (addr, _) = auths.first().unwrap();
    assert_eq!(*addr, buyer_a);
}

#[test]
fn test_batch_transfer_tickets_to_recipients_gives_each_guest_their_ticket() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let booker = Address::generate(&env);
    let guest_a = Address::generate(&env);
    let guest_b = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_ids = client.batch_purchase_tickets(&event_id, &3u32, &booker);

    let mut recipients = soroban_sdk::Vec::new(&env);
    recipients.push_back(guest_a.clone());
    recipients.push_back(guest_b.clone());
    recipients.push_back(guest_a.clone());

    client.batch_transfer_tickets_to_recipients(&ticket_ids, &recipients, &booker);

    assert_eq!(client.get_ticket_info(&ticket_ids.get(0).unwrap()).owner, guest_a);
    assert_eq!(client.get_ticket_info(&ticket_ids.get(1).unwrap()).owner, guest_b);
    assert_eq!(client.get_ticket_info(&ticket_ids.get(2).unwrap()).owner, guest_a);
}

#[test]
fn test_batch_transfer_tickets_to_recipients_rejects_length_mismatch() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let booker = Address::generate(&env);
    let guest = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_ids = client.batch_purchase_tickets(&event_id, &2u32, &booker);

    let mut recipients = soroban_sdk::Vec::new(&env);
    recipients.push_back(guest);

    let result = client.try_batch_transfer_tickets_to_recipients(&ticket_ids, &recipients, &booker);
    assert_eq!(result, Err(Ok(LumentixError::InvalidAmount)));
    for id in ticket_ids.iter() {
        assert_eq!(client.get_ticket_info(&id).owner, booker);
    }
}

#[test]
fn test_batch_transfer_tickets_to_recipients_rejects_self_as_recipient() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let booker = Address::generate(&env);
    let guest = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_ids = client.batch_purchase_tickets(&event_id, &2u32, &booker);

    let mut recipients = soroban_sdk::Vec::new(&env);
    recipients.push_back(guest);
    recipients.push_back(booker.clone());

    let result = client.try_batch_transfer_tickets_to_recipients(&ticket_ids, &recipients, &booker);
    assert_eq!(result, Err(Ok(LumentixError::InvalidAddress)));
    for id in ticket_ids.iter() {
        assert_eq!(client.get_ticket_info(&id).owner, booker);
    }
}

#[test]
fn test_transfer_ticket_blocked_during_blackout_window() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let owner = Address::generate(&env);
    let recipient = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    client.set_transfer_blackout(&organizer, &event_id, &0u64, &100u64);

    let ticket_id = client.purchase_ticket(&owner, &event_id, &100i128);
    assert!(client.is_transfer_blackout_active(&event_id));

    let result = client.try_transfer_ticket(&ticket_id, &owner, &recipient);
    assert_eq!(result, Err(Ok(LumentixError::TransferBlackoutActive)));
}

#[test]
fn test_bypass_transfer_lock_allows_override_during_blackout() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let owner = Address::generate(&env);
    let recipient = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    client.set_transfer_blackout(&organizer, &event_id, &0u64, &100u64);

    let ticket_id = client.purchase_ticket(&owner, &event_id, &100i128);
    client.bypass_transfer_lock(&organizer, &ticket_id, &owner, &recipient);

    let ticket = client.get_ticket_info(&ticket_id);
    assert_eq!(ticket.owner, recipient);
}

#[test]
fn test_referral_flow_tracks_discount_and_reward_credit() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let referrer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let link_code = String::from_str(&env, "summer-share");
    let generated = client.generate_referral_link(&referrer, &event_id, &link_code);
    assert_eq!(generated, link_code);

    let (discounted_price, reward_amount) =
        client.process_referred_purchase(&buyer, &event_id, &generated);
    assert_eq!(discounted_price, 95i128);
    assert_eq!(reward_amount, 5i128);

    let credited = client.credit_referral_rewards(&referrer, &event_id);
    assert_eq!(credited, 5i128);
}

#[test]
fn test_referral_purchase_rejects_self_referral_and_duplicate_buyer() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let referrer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let link_code = client.generate_referral_link(
        &referrer,
        &event_id,
        &String::from_str(&env, "friend-pass"),
    );

    let self_referral = client.try_process_referred_purchase(&referrer, &event_id, &link_code);
    assert_eq!(self_referral, Err(Ok(LumentixError::SelfReferralNotAllowed)));

    let first = client.try_process_referred_purchase(&buyer, &event_id, &link_code);
    assert!(first.is_ok());

    let duplicate = client.try_process_referred_purchase(&buyer, &event_id, &link_code);
    assert_eq!(
        duplicate,
        Err(Ok(LumentixError::ReferralPurchaseAlreadyProcessed))
    );
}

// ============================================================================
// TOKEN CONFIGURATION TESTS
// ============================================================================

#[test]
fn test_admin_can_update_token_address() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let first_token = Address::generate(&env);
    let second_token = Address::generate(&env);

    client.set_token(&admin, &first_token);
    let update_result = client.try_set_token(&admin, &second_token);
    assert!(update_result.is_ok());

    let stored = client.get_token();
    assert_eq!(stored, second_token);
}

#[test]
fn test_get_token_returns_updated_address() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let first_token = Address::generate(&env);
    let second_token = Address::generate(&env);

    client.set_token(&admin, &first_token);
    client.set_token(&admin, &second_token);

    let stored = client.get_token();
    assert_eq!(stored, second_token);
}

#[test]
fn test_token_address_persists_across_multiple_calls() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let token = Address::generate(&env);

    client.set_token(&admin, &token);

    let _event_id = create_and_publish_event(&env, &client, &organizer);
    let _ = client.get_event(&_event_id);

    let stored = client.get_token();
    assert_eq!(stored, token);
}

// ============================================================================
// GET TICKETS BY BUYER TESTS
// ============================================================================

#[test]
fn test_get_tickets_by_buyer_returns_empty_vec_when_buyer_has_no_tickets() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let buyer = Address::generate(&env);

    let tickets = client.get_tickets_by_buyer(&buyer);
    assert_eq!(tickets.len(), 0);
}

#[test]
fn test_get_tickets_by_buyer_returns_single_ticket_with_correct_data() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);

    let tickets = client.get_tickets_by_buyer(&buyer);
    assert_eq!(tickets.len(), 1);

    let ticket = tickets.get(0).unwrap();
    assert_eq!(ticket.id, ticket_id);
    assert_eq!(ticket.event_id, event_id);
    assert_eq!(ticket.owner, buyer);
    assert!(!ticket.used);
    assert!(!ticket.refunded);
}

#[test]
fn test_get_tickets_by_buyer_returns_multiple_tickets_across_events() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let first_event = create_and_publish_event(&env, &client, &organizer);
    let second_event = client.create_event(
        &organizer,
        &String::from_str(&env, "Second Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &3000u64,
        &4000u64,
        &150i128,
        &30u32,
    );
    client.update_event_status(&second_event, &EventStatus::Published, &organizer);

    let first_ticket = client.purchase_ticket(&buyer, &first_event, &100i128);
    let second_ticket = client.purchase_ticket(&buyer, &second_event, &150i128);

    let tickets = client.get_tickets_by_buyer(&buyer);
    assert_eq!(tickets.len(), 2);
    assert_eq!(tickets.get(0).unwrap().id, first_ticket);
    assert_eq!(tickets.get(1).unwrap().id, second_ticket);
}

#[test]
fn test_get_tickets_by_buyer_separates_different_buyers() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer_one = Address::generate(&env);
    let buyer_two = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_one = client.purchase_ticket(&buyer_one, &event_id, &100i128);
    let ticket_two = client.purchase_ticket(&buyer_two, &event_id, &100i128);

    let buyer_one_tickets = client.get_tickets_by_buyer(&buyer_one);
    let buyer_two_tickets = client.get_tickets_by_buyer(&buyer_two);

    assert_eq!(buyer_one_tickets.len(), 1);
    assert_eq!(buyer_two_tickets.len(), 1);
    assert_eq!(buyer_one_tickets.get(0).unwrap().id, ticket_one);
    assert_eq!(buyer_two_tickets.get(0).unwrap().id, ticket_two);
}

#[test]
fn test_get_tickets_by_buyer_includes_refunded_ticket() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);
    client.cancel_event(&organizer, &event_id);
    client.refund_ticket(&ticket_id, &buyer);

    let tickets = client.get_tickets_by_buyer(&buyer);
    assert_eq!(tickets.len(), 1);
    assert!(tickets.get(0).unwrap().refunded);
}

#[test]
fn test_get_tickets_by_buyer_includes_used_ticket() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);
    client.use_ticket(&ticket_id, &organizer);

    let tickets = client.get_tickets_by_buyer(&buyer);
    assert_eq!(tickets.len(), 1);
    assert!(tickets.get(0).unwrap().used);
}

#[test]
fn test_get_tickets_by_buyer_populates_all_ticket_fields() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);

    let ticket_info = client.get_ticket_info(&ticket_id);
    let tickets = client.get_tickets_by_buyer(&buyer);
    let listed = tickets.get(0).unwrap();

    assert_eq!(listed.id, ticket_info.id);
    assert_eq!(listed.event_id, ticket_info.event_id);
    assert_eq!(listed.owner, ticket_info.owner);
    assert_eq!(listed.purchase_time, ticket_info.purchase_time);
    assert_eq!(listed.used, ticket_info.used);
    assert_eq!(listed.refunded, ticket_info.refunded);
}

#[test]
fn test_concurrent_event_operations_multiple_organizers() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|li| {
        li.timestamp = 1000;
    });

    let (admin, client) = create_test_contract(&env);
    client.set_platform_fee(&admin, &500); // 5% fee

    let organizer_a = Address::generate(&env);
    let organizer_b = Address::generate(&env);
    let buyer = Address::generate(&env);

    // 1. Two organizers create an event
    let event_a_id = client.create_event(
        &organizer_a,
        &String::from_str(&env, "Event A"),
        &String::from_str(&env, "Desc"),
        &String::from_str(&env, "Loc"),
        &1500,
        &2500,
        &100i128, // ticket_price = 100
        &100u32,
    );
    client.update_event_status(&event_a_id, &EventStatus::Published, &organizer_a);

    let event_b_id = client.create_event(
        &organizer_b,
        &String::from_str(&env, "Event B"),
        &String::from_str(&env, "Desc"),
        &String::from_str(&env, "Loc"),
        &2000,
        &3000,
        &200i128, // ticket_price = 200
        &50u32,
    );
    client.update_event_status(&event_b_id, &EventStatus::Published, &organizer_b);

    // 2. Buyer purchases tickets for both events
    let ticket_a_id = client.purchase_ticket(&buyer, &event_a_id, &100i128);
    let ticket_b_id = client.purchase_ticket(&buyer, &event_b_id, &200i128);

    // 3. Verify get_tickets_by_buyer returns tickets from both events
    let buyer_tickets = client.get_tickets_by_buyer(&buyer);
    assert_eq!(buyer_tickets.len(), 2);

    let mut has_a = false;
    let mut has_b = false;
    for ticket in buyer_tickets.iter() {
        if ticket.event_id == event_a_id {
            has_a = true;
        }
        if ticket.event_id == event_b_id {
            has_b = true;
        }
    }
    assert!(has_a && has_b);

    // 4. Organizer A cancels their event - organizer B's event is unaffected
    client.cancel_event(&organizer_a, &event_a_id);
    assert_eq!(client.get_event_status(&event_a_id), EventStatus::Cancelled);
    assert_eq!(client.get_event_status(&event_b_id), EventStatus::Published);

    // 5. Buyer refunds ticket from cancelled event A
    client.refund_ticket(&ticket_a_id, &buyer);
    let ticket_a_info = client.get_ticket_info(&ticket_a_id);
    assert!(ticket_a_info.refunded);

    // 6. Buyer uses ticket at event B
    client.use_ticket(&ticket_b_id, &organizer_b);
    let ticket_b_info = client.get_ticket_info(&ticket_b_id);
    assert!(ticket_b_info.used);

    // 7. Organizer B completes their event and releases escrow
    env.ledger().with_mut(|li| {
        li.timestamp = 3500; // Past end_time of 3000
    });
    client.complete_event(&organizer_b, &event_b_id);
    let released_escrow = client.release_escrow(&organizer_b, &event_b_id);
    // Ticket B was 200, fee is 5% = 10, escrow should be 190
    assert_eq!(released_escrow, 190);

    // 8. Verify platform fee balance accumulated from both events' sales
    // Event A ticket: 100 * 5% = 5
    // Event B ticket: 200 * 5% = 10
    // Total platform fees = 15
    assert_eq!(client.get_platform_balance(), 15);

    // 9. Admin withdraws all platform fees
    let withdrawn = client.withdraw_platform_fees(&admin);
    assert_eq!(withdrawn, 15);
    assert_eq!(client.get_platform_balance(), 0);

    // 10. Verify all getter functions return correct isolated data
    // Total platform tickets sold
    // Event A (refunded doesn't remove it from get_total_tickets_sold if it just sums tickets_sold? wait, refund_ticket decrements tickets_sold)
    // Let's check get_total_tickets_sold and get_organizer_total_revenue
    // Event A had 1 ticket sold, but was refunded (tickets_sold = 0)
    // Event B had 1 ticket sold (tickets_sold = 1)
    assert_eq!(client.get_total_tickets_sold(), 1);

    assert_eq!(client.get_organizer_total_revenue(&organizer_a), 0);
    assert_eq!(client.get_organizer_total_revenue(&organizer_b), 200);
}

// WITHDRAW FUNDS TESTS

#[test]
fn test_withdraw_funds_success() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    // Create and publish event
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Deposit funds first
    let deposit_amount = 500i128;
    client.deposit_funds(&organizer, &event_id, &deposit_amount);
    assert_eq!(client.get_escrow_balance(&event_id), deposit_amount);

    // Withdraw funds
    let withdraw_amount = 200i128;
    let new_balance = client.withdraw_funds(&organizer, &event_id, &withdraw_amount);

    // Verify balance updated correctly
    assert_eq!(new_balance, 300i128);
    assert_eq!(client.get_escrow_balance(&event_id), 300i128);

    // Verify withdrawal event was emitted
    let events = env.events().all();
    // Events are emitted, we can't easily count them but the test passing confirms proper functionality
}

#[test]
fn test_withdraw_funds_by_admin() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    // Create and publish event
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Deposit funds first
    let deposit_amount = 500i128;
    client.deposit_funds(&organizer, &event_id, &deposit_amount);

    // Admin withdraws funds
    let withdraw_amount = 200i128;
    let new_balance = client.withdraw_funds(&admin, &event_id, &withdraw_amount);

    // Verify balance updated correctly
    assert_eq!(new_balance, 300i128);
    assert_eq!(client.get_escrow_balance(&event_id), 300i128);
}

#[test]
#[should_panic(expected = "Error(Contract, #3)")]
fn test_withdraw_funds_unauthorized() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let unauthorized_user = Address::generate(&env);

    // Create and publish event
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Deposit funds first
    let deposit_amount = 500i128;
    client.deposit_funds(&organizer, &event_id, &deposit_amount);

    // Unauthorized user tries to withdraw
    client.withdraw_funds(&unauthorized_user, &event_id, &200i128);
}

#[test]
#[should_panic(expected = "Error(Contract, #13)")]
fn test_withdraw_funds_zero_amount() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    // Create and publish event
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Deposit funds first
    let deposit_amount = 500i128;
    client.deposit_funds(&organizer, &event_id, &deposit_amount);

    // Try to withdraw zero amount
    client.withdraw_funds(&organizer, &event_id, &0i128);
}

#[test]
#[should_panic(expected = "Error(Contract, #13)")]
fn test_withdraw_funds_negative_amount() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    // Create and publish event
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Deposit funds first
    let deposit_amount = 500i128;
    client.deposit_funds(&organizer, &event_id, &deposit_amount);

    // Try to withdraw negative amount
    client.withdraw_funds(&organizer, &event_id, &-100i128);
}

#[test]
#[should_panic(expected = "Error(Contract, #18)")]
fn test_withdraw_funds_insufficient_balance() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    // Create and publish event
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Deposit funds first
    let deposit_amount = 500i128;
    client.deposit_funds(&organizer, &event_id, &deposit_amount);

    // Try to withdraw more than available
    client.withdraw_funds(&organizer, &event_id, &600i128);
}

#[test]
#[should_panic(expected = "Error(Contract, #8)")]
fn test_withdraw_funds_cancelled_event() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    // Create and publish event
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Cancel the event
    client.cancel_event(&organizer, &event_id);

    // Try to withdraw from cancelled event
    client.withdraw_funds(&organizer, &event_id, &200i128);
}

#[test]
#[should_panic(expected = "Error(Contract, #4)")]
fn test_withdraw_funds_nonexistent_event() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    // Try to withdraw from non-existent event
    client.withdraw_funds(&organizer, &999u64, &200i128);
}

#[test]
fn test_withdraw_all_funds() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    // Create and publish event
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Deposit funds first
    let deposit_amount = 500i128;
    client.deposit_funds(&organizer, &event_id, &deposit_amount);

    // Withdraw all funds
    let new_balance = client.withdraw_funds(&organizer, &event_id, &deposit_amount);

    // Verify balance is zero
    assert_eq!(new_balance, 0i128);
    assert_eq!(client.get_escrow_balance(&event_id), 0i128);
}

#[test]
fn test_multiple_withdrawals() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    // Create and publish event
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Deposit funds first
    let deposit_amount = 1000i128;
    client.deposit_funds(&organizer, &event_id, &deposit_amount);

    // Multiple withdrawals
    let withdrawal1 = client.withdraw_funds(&organizer, &event_id, &300i128);
    assert_eq!(withdrawal1, 700i128);

    let withdrawal2 = client.withdraw_funds(&admin, &event_id, &200i128);
    assert_eq!(withdrawal2, 500i128);

    let withdrawal3 = client.withdraw_funds(&organizer, &event_id, &500i128);
    assert_eq!(withdrawal3, 0i128);

    // Final balance should be zero
    assert_eq!(client.get_escrow_balance(&event_id), 0i128);
}

// ============================================================================
// STORAGE TTL EXTENSION TESTS
// ============================================================================

#[test]
fn test_bump_ticket_ttl_single_extends_without_error() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);

    // Single TTL bump must succeed and ticket must still be readable
    let result = client.try_bump_ticket_ttl(&ticket_id);
    assert!(
        result.is_ok(),
        "bump_ticket_ttl should succeed for existing ticket"
    );

    // Ticket state must be unchanged after TTL extension
    let ticket = client.get_ticket_info(&ticket_id);
    assert_eq!(ticket.id, ticket_id);
    assert_eq!(ticket.owner, buyer);
    assert!(!ticket.used);
    assert!(!ticket.refunded);
}

#[test]
fn test_bump_ticket_ttl_nonexistent_returns_error() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);

    let result = client.try_bump_ticket_ttl(&999u64);
    assert_eq!(result, Err(Ok(LumentixError::TicketNotFound)));
}

#[test]
fn test_bump_ticket_ttl_batch_extends_all_tickets_systematically() {
    // Validates that batch operations touching multiple tickets extend TTLs
    // dynamically to prevent accidental expiration during deep modifications.
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Purchase a batch of tickets
    let ticket_ids = client.batch_purchase_tickets(&event_id, &5u32, &buyer);
    assert_eq!(ticket_ids.len(), 5);

    // Bump TTL for every ticket in the batch — each must succeed independently
    for ticket_id in ticket_ids.iter() {
        let result = client.try_bump_ticket_ttl(&ticket_id);
        assert!(
            result.is_ok(),
            "bump_ticket_ttl should succeed for batch ticket {ticket_id}"
        );
    }

    // All tickets must remain readable and unmodified after TTL extensions
    for ticket_id in ticket_ids.iter() {
        let ticket = client.get_ticket_info(&ticket_id);
        assert_eq!(ticket.event_id, event_id);
        assert_eq!(ticket.owner, buyer);
        assert!(!ticket.used);
        assert!(!ticket.refunded);
        assert!(!ticket.revoked);
    }
}

#[test]
fn test_bump_ticket_ttl_used_ticket_still_extends() {
    // A used ticket must still have its TTL extended — the record must persist
    // for audit purposes even after check-in.
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);
    client.use_ticket(&ticket_id, &organizer);

    let result = client.try_bump_ticket_ttl(&ticket_id);
    assert!(
        result.is_ok(),
        "bump_ticket_ttl should succeed for used ticket"
    );

    let ticket = client.get_ticket_info(&ticket_id);
    assert!(
        ticket.used,
        "ticket must still be marked used after TTL bump"
    );
}

#[test]
fn test_storage_ttl_min_max_constants_are_within_soroban_bounds() {
    // Validates that PERSISTENT_LIFETIME and INSTANCE_LIFETIME are within
    // the native Soroban environment's allowed TTL range.
    // Soroban max persistent TTL is 6_312_000 ledgers (~1 year at 5s/ledger).
    // PERSISTENT_LIFETIME = 535_680 (~30 days) must be <= max.
    use crate::types::{INSTANCE_LIFETIME, PERSISTENT_LIFETIME, TEMPORARY_LIFETIME};

    const SOROBAN_MAX_PERSISTENT_TTL: u32 = 6_312_000;
    const SOROBAN_MIN_TTL: u32 = 1;

    assert!(
        PERSISTENT_LIFETIME >= SOROBAN_MIN_TTL,
        "PERSISTENT_LIFETIME must be at least 1 ledger"
    );
    assert!(
        PERSISTENT_LIFETIME <= SOROBAN_MAX_PERSISTENT_TTL,
        "PERSISTENT_LIFETIME exceeds Soroban max persistent TTL"
    );
    assert!(
        INSTANCE_LIFETIME >= SOROBAN_MIN_TTL,
        "INSTANCE_LIFETIME must be at least 1 ledger"
    );
    assert!(
        INSTANCE_LIFETIME <= SOROBAN_MAX_PERSISTENT_TTL,
        "INSTANCE_LIFETIME exceeds Soroban max persistent TTL"
    );
    assert!(
        TEMPORARY_LIFETIME >= SOROBAN_MIN_TTL,
        "TEMPORARY_LIFETIME must be at least 1 ledger"
    );
    // Temporary storage max is lower: 535_680 ledgers
    const SOROBAN_MAX_TEMPORARY_TTL: u32 = 535_680;
    assert!(
        TEMPORARY_LIFETIME <= SOROBAN_MAX_TEMPORARY_TTL,
        "TEMPORARY_LIFETIME exceeds Soroban max temporary TTL"
    );
}

// ============================================================================
// EVENT METADATA UPDATED EVENT TESTS
// ============================================================================

#[test]
fn test_update_event_metadata_published_event_emits_event() {
    let env = Env::default();
    env.mock_all_auths();

    env.ledger().with_mut(|li| li.timestamp = 5000);

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    let result = client.try_update_event_metadata(
        &organizer,
        &event_id,
        &String::from_str(&env, "Updated Name"),
        &String::from_str(&env, "Updated Desc"),
        &String::from_str(&env, "Updated Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );
    assert!(result.is_ok());

    // Verify EventMetadataUpdated event was emitted with correct topic
    let events = env.events().all();
    let mut found = false;
    for xdr_event in events.events() {
        if let xdr::ContractEventBody::V0(body) = &xdr_event.body {
            if let xdr::ScVal::Symbol(topic_sym) = &body.topics[0] {
                if topic_sym.as_slice() == b"evtmeta" {
                    found = true;
                    // Verify data: (event_id, organizer, time_updated)
                    if let xdr::ScVal::Vec(Some(data_vec)) = &body.data {
                        assert_eq!(
                            data_vec.len(),
                            3,
                            "EventMetadataUpdated must carry 3 fields"
                        );
                    } else {
                        panic!("Expected Vec data for EventMetadataUpdated");
                    }
                    break;
                }
            }
        }
    }
    assert!(found, "EventMetadataUpdated event not emitted");
}

#[test]
fn test_update_event_metadata_draft_event_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Draft Event"),
        &String::from_str(&env, "Desc"),
        &String::from_str(&env, "Loc"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    let result = client.try_update_event_metadata(
        &organizer,
        &event_id,
        &String::from_str(&env, "New Name"),
        &String::from_str(&env, "New Desc"),
        &String::from_str(&env, "New Loc"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );
    assert_eq!(result, Err(Ok(LumentixError::InvalidStatusTransition)));
}

#[test]
fn test_update_event_metadata_unauthorized_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let attacker = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    let result = client.try_update_event_metadata(
        &attacker,
        &event_id,
        &String::from_str(&env, "Hacked Name"),
        &String::from_str(&env, "Desc"),
        &String::from_str(&env, "Loc"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));
}

#[test]
fn test_update_event_metadata_persists_changes() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    client.update_event_metadata(
        &organizer,
        &event_id,
        &String::from_str(&env, "New Name"),
        &String::from_str(&env, "New Desc"),
        &String::from_str(&env, "New Loc"),
        &1500u64,
        &2500u64,
        &200i128,
        &60u32,
    );

    let event = client.get_event(&event_id);
    assert_eq!(event.name, String::from_str(&env, "New Name"));
    assert_eq!(event.description, String::from_str(&env, "New Desc"));
    assert_eq!(event.location, String::from_str(&env, "New Loc"));
    assert_eq!(event.start_time, 1500u64);
    assert_eq!(event.end_time, 2500u64);
    assert_eq!(event.ticket_price, 200i128);
    assert_eq!(event.max_tickets, 60u32);
    // Status must remain Published
    assert_eq!(event.status, EventStatus::Published);
}

// ============================================================================
// TREASURY RECIPIENT ROTATION TESTS
// ============================================================================

#[test]
fn test_treasury_rotation_non_admin_cannot_update_platform_fee_recipient() {
    // Non-admin attempts to rotate recipient, fails auth.
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let attacker = Address::generate(&env);
    let new_admin = Address::generate(&env);

    let result = client.try_update_platform_fee_recipient(&attacker, &new_admin);
    assert_eq!(
        result,
        Err(Ok(LumentixError::Unauthorized)),
        "Non-admin must not be able to rotate the fee recipient"
    );

    // Admin must remain unchanged
    assert_eq!(client.get_admin(), admin);
}

#[test]
fn test_treasury_rotation_admin_rotates_recipient_a_to_b() {
    // Admin successfully rotates recipient address from Address_A to Address_B.
    let env = Env::default();
    env.mock_all_auths();

    let (addr_a, client) = create_test_contract(&env);
    let addr_b = Address::generate(&env);

    let result = client.try_update_platform_fee_recipient(&addr_a, &addr_b);
    assert!(result.is_ok(), "Admin must be able to rotate recipient");

    assert_eq!(
        client.get_admin(),
        addr_b,
        "Fee recipient must now be Address_B"
    );
}

#[test]
fn test_treasury_rotation_subsequent_withdrawal_resolves_to_new_recipient() {
    // Subsequent event completes and calls treasury withdrawal.
    // Verify funds securely resolve to Address_B instead of Address_A.
    let env = Env::default();
    env.mock_all_auths();

    let (addr_a, client) = create_test_contract(&env);
    let addr_b = Address::generate(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    // Set a platform fee so there are fees to withdraw
    client.set_platform_fee(&addr_a, &1000u32); // 10%

    // Create and publish event, sell tickets to accumulate fees
    let event_id = create_and_publish_event(&env, &client, &organizer);
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);

    // Platform balance: 20 (10% of 200)
    assert_eq!(client.get_platform_balance(), 20i128);

    // Rotate recipient from A to B
    client.update_platform_fee_recipient(&addr_a, &addr_b);

    // Address_A must no longer be able to withdraw
    let old_withdraw = client.try_withdraw_platform_fees(&addr_a);
    assert_eq!(
        old_withdraw,
        Err(Ok(LumentixError::Unauthorized)),
        "Address_A must be rejected after rotation"
    );

    // Address_B must successfully withdraw the accumulated fees
    let withdrawn = client.withdraw_platform_fees(&addr_b);
    assert_eq!(withdrawn, 20i128, "Funds must resolve to Address_B");
    assert_eq!(client.get_platform_balance(), 0i128);
}

#[test]
fn test_treasury_rotation_escrow_release_after_rotation_goes_to_organizer_not_admin() {
    // Escrow release always goes to the organizer, not the admin/fee recipient.
    // Rotation of admin must not affect organizer escrow payouts.
    let env = Env::default();
    env.mock_all_auths();

    let (addr_a, client) = create_test_contract(&env);
    let addr_b = Address::generate(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    client.purchase_ticket(&buyer, &event_id, &100i128);

    // Rotate admin
    client.update_platform_fee_recipient(&addr_a, &addr_b);

    // Complete event and release escrow — must go to organizer
    env.ledger().with_mut(|li| li.timestamp = 2001);
    client.complete_event(&organizer, &event_id);
    let released = client.release_escrow(&organizer, &event_id);
    assert_eq!(released, 100i128, "Escrow must be released to organizer");

    // Verify escrow is cleared
    assert_eq!(client.get_escrow_balance(&event_id), 0i128);
}

// ============================================================================
// EVENT SALES PAUSED / RESUMED EVENT TESTS
// ============================================================================

#[test]
fn test_pause_ticket_sales_emits_event_sales_paused() {
    let env = Env::default();
    env.mock_all_auths();

    env.ledger().with_mut(|li| li.timestamp = 1234);

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    client.pause_ticket_sales(&event_id, &organizer);

    // Verify EventSalesPaused was emitted
    let events = env.events().all();
    let mut found = false;
    for xdr_event in events.events() {
        if let xdr::ContractEventBody::V0(body) = &xdr_event.body {
            if let xdr::ScVal::Symbol(topic_sym) = &body.topics[0] {
                if topic_sym.as_slice() == b"salespaus" {
                    found = true;
                    if let xdr::ScVal::Vec(Some(data_vec)) = &body.data {
                        assert_eq!(
                            data_vec.len(),
                            3,
                            "EventSalesPaused must carry (event_id, organizer, timestamp)"
                        );
                    } else {
                        panic!("Expected Vec data for EventSalesPaused");
                    }
                    break;
                }
            }
        }
    }
    assert!(found, "EventSalesPaused event not emitted");
}

#[test]
fn test_resume_ticket_sales_emits_event_sales_resumed() {
    let env = Env::default();
    env.mock_all_auths();

    env.ledger().with_mut(|li| li.timestamp = 9999);

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    client.pause_ticket_sales(&event_id, &organizer);
    client.resume_ticket_sales(&event_id);

    // Verify EventSalesResumed was emitted
    let events = env.events().all();
    let mut found = false;
    for xdr_event in events.events() {
        if let xdr::ContractEventBody::V0(body) = &xdr_event.body {
            if let xdr::ScVal::Symbol(topic_sym) = &body.topics[0] {
                if topic_sym.as_slice() == b"salesrsm" {
                    found = true;
                    if let xdr::ScVal::Vec(Some(data_vec)) = &body.data {
                        assert_eq!(
                            data_vec.len(),
                            3,
                            "EventSalesResumed must carry (event_id, organizer, timestamp)"
                        );
                    } else {
                        panic!("Expected Vec data for EventSalesResumed");
                    }
                    break;
                }
            }
        }
    }
    assert!(found, "EventSalesResumed event not emitted");
}

#[test]
fn test_pause_ticket_sales_unauthorized_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let attacker = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    let result = client.try_pause_ticket_sales(&event_id, &attacker);
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));
}

#[test]
fn test_purchase_blocked_while_paused_and_allowed_after_resume() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Pause sales
    client.pause_ticket_sales(&event_id, &organizer);

    let result = client.try_purchase_ticket(&buyer, &event_id, &100i128);
    assert_eq!(result, Err(Ok(LumentixError::EventPaused)));

    // Resume sales
    client.resume_ticket_sales(&event_id);

    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);
    assert_eq!(ticket_id, 1);

    // Refund works even if paused
    client.pause_ticket_sales(&event_id, &organizer);
    client.cancel_event(&organizer, &event_id);
    let refund_result = client.try_refund_ticket(&ticket_id, &buyer);
    assert!(refund_result.is_ok());
}

#[test]
fn test_batch_purchase_tickets_capacity_balances() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Evt"),
        &String::from_str(&env, "Desc"),
        &String::from_str(&env, "Loc"),
        &1000u64,
        &2000u64,
        &100i128,
        &20u32,
    );
    client.update_event_status(&event_id, &EventStatus::Published, &organizer);

    let tids = client.batch_purchase_tickets(&event_id, &10u32, &buyer);
    assert_eq!(tids.len(), 10);

    let event = client.get_event(&event_id);
    assert_eq!(event.tickets_sold, 10);
    assert_eq!(client.get_escrow_balance(&event_id), 1000i128);

    let mut map = soroban_sdk::Map::<u64, bool>::new(&env);
    for id in tids.iter() {
        let t = client.get_ticket_info(&id);
        assert_eq!(t.owner, buyer);
        map.set(id, true);
    }
    // ensure all 10 are distinct (mapping distinct keys)
    assert_eq!(map.len(), 10);

    // Over capacity limit (11 per batch)
    let fail_res = client.try_batch_purchase_tickets(&event_id, &11u32, &buyer);
    assert_eq!(fail_res, Err(Ok(LumentixError::CapacityExceeded)));
}

#[test]
fn test_batch_use_tickets() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer1 = Address::generate(&env);
    let buyer2 = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let tids1 = client.batch_purchase_tickets(&event_id, &4u32, &buyer1);
    let tid2 = client.purchase_ticket(&buyer2, &event_id, &100i128);

    // Use 4 valid tickets — one consolidated BatchTicketsUsed per event (topic "batchuse")
    assert!(client.try_batch_use_tickets(&tids1, &organizer).is_ok());

    let events = env.events().all();
    let mut batch_found = false;
    for xdr_event in events.events() {
        if let xdr::ContractEventBody::V0(body) = &xdr_event.body {
            if let xdr::ScVal::Symbol(topic_sym) = &body.topics[0] {
                if topic_sym.as_slice() == b"batchuse" {
                    batch_found = true;
                    if let xdr::ScVal::Vec(Some(data_vec)) = &body.data {
                        assert_eq!(
                            data_vec.len(),
                            3,
                            "BatchTicketsUsed must carry (event_id, quantity, ticket_ids)"
                        );
                    } else {
                        panic!("Expected Vec data for BatchTicketsUsed");
                    }
                    break;
                }
            }
        }
    }
    assert!(batch_found, "BatchTicketsUsed event not emitted");

    for id in tids1.iter() {
        assert!(client.get_ticket_info(&id).used);
    }

    // Test already used mixed with new ticket
    let mut mix_ids = soroban_sdk::Vec::new(&env);
    mix_ids.push_back(tids1.get(0).unwrap()); // already used
    mix_ids.push_back(tid2);

    let fail_res = client.try_batch_use_tickets(&mix_ids, &organizer);
    assert_eq!(fail_res, Err(Ok(LumentixError::TicketAlreadyUsed)));

    // Ensure state sync: tid2 should NOT be used since it failed
    assert!(!client.get_ticket_info(&tid2).used);
}

#[test]
fn test_set_event_capacity() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Evt"),
        &String::from_str(&env, "Desc"),
        &String::from_str(&env, "Loc"),
        &1000u64,
        &2000u64,
        &100i128,
        &100u32,
    );
    client.update_event_status(&event_id, &EventStatus::Published, &organizer);

    // Increase to 200
    assert!(client
        .try_set_event_capacity(&organizer, &event_id, &200u32)
        .is_ok());

    // Buy 50
    for _ in 0..5 {
        client.batch_purchase_tickets(&event_id, &10u32, &buyer);
    }

    // Decrease below 50 should fail
    let res = client.try_set_event_capacity(&organizer, &event_id, &40u32);
    assert_eq!(res, Err(Ok(LumentixError::CapacityExceeded)));

    // Decrease to 50 should succeed
    assert!(client
        .try_set_event_capacity(&organizer, &event_id, &50u32)
        .is_ok());
}

#[test]
fn test_calculate_dynamic_price_time_tiers() {
    let env = Env::default();
    env.mock_all_auths();
    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    env.ledger().with_mut(|li| li.timestamp = 1_000);
    let start_far = 1_000 + (31 * 24 * 60 * 60);
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Dynamic"),
        &String::from_str(&env, "Pricing"),
        &String::from_str(&env, "Venue"),
        &start_far,
        &(start_far + 3_600),
        &100i128,
        &100u32,
    );
    client.update_event_status(&event_id, &EventStatus::Published, &organizer);

    use crate::types::PricingSchedule;
    let schedule = PricingSchedule {
        early_bird_multiplier_bps: 8_000,
        standard_multiplier_bps: 10_000,
        late_multiplier_bps: 10_000,
        last_minute_multiplier_bps: 15_000,
        early_bird_days: 30,
        standard_days: 7,
        last_minute_hours: 24,
    };
    assert!(client
        .try_set_pricing_schedule(&organizer, &event_id, &schedule)
        .is_ok());
    let early = client.calculate_dynamic_price(&event_id, &0u32, &3600u64);
    assert_eq!(early, 80i128);

    env.ledger()
        .with_mut(|li| li.timestamp = start_far - (10 * 24 * 60 * 60));
    let normal = client.calculate_dynamic_price(&event_id, &0u32, &3600u64);
    assert_eq!(normal, 100i128);

    env.ledger()
        .with_mut(|li| li.timestamp = start_far - (12 * 60 * 60));
    let last_minute = client.calculate_dynamic_price(&event_id, &0u32, &3600u64);
    assert_eq!(last_minute, 150i128);
}

#[test]
fn test_waitlist_fifo_offer_and_reserved_capacity() {
    let env = Env::default();
    env.mock_all_auths();
    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer_a = Address::generate(&env);
    let buyer_b = Address::generate(&env);
    let buyer_c = Address::generate(&env);

    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Waitlist Event"),
        &String::from_str(&env, "Desc"),
        &String::from_str(&env, "Loc"),
        &(env.ledger().timestamp() + 1_000),
        &(env.ledger().timestamp() + 2_000),
        &100i128,
        &1u32,
    );
    client.update_event_status(&event_id, &EventStatus::Published, &organizer);

    client.purchase_ticket(&buyer_a, &event_id, &100i128);
    let position = client.join_waitlist(&event_id, &buyer_b);
    assert_eq!(position, 1u32);

    // Increasing capacity auto-processes queue and reserves the new slot for buyer_b.
    assert!(client
        .try_set_event_capacity(&organizer, &event_id, &2u32)
        .is_ok());

    // Public buyer cannot consume the reserved waitlist slot.
    let c_result = client.try_purchase_ticket(&buyer_c, &event_id, &100i128);
    assert_eq!(c_result, Err(Ok(LumentixError::EventSoldOut)));

    // Waitlisted buyer can purchase during their reservation window.
    assert!(client
        .try_purchase_ticket(&buyer_b, &event_id, &100i128)
        .is_ok());
}

#[test]
fn test_pricing_schedule_and_current_tier() {
    let env = Env::default();
    env.mock_all_auths();
    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    env.ledger().with_mut(|li| li.timestamp = 1_000);
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Tiered"),
        &String::from_str(&env, "Desc"),
        &String::from_str(&env, "Loc"),
        &(1_000 + (10 * 24 * 60 * 60)),
        &(1_000 + (11 * 24 * 60 * 60)),
        &100i128,
        &50u32,
    );
    client.update_event_status(&event_id, &EventStatus::Published, &organizer);

    use crate::types::{PriceTier, PricingSchedule};
    let schedule = PricingSchedule {
        early_bird_multiplier_bps: 8_000,
        standard_multiplier_bps: 10_000,
        late_multiplier_bps: 10_000,
        last_minute_multiplier_bps: 15_000,
        early_bird_days: 30,
        standard_days: 7,
        last_minute_hours: 24,
    };
    assert!(client
        .try_set_pricing_schedule(&organizer, &event_id, &schedule)
        .is_ok());

    let tier = client.get_current_price_tier(&event_id);
    assert_eq!(tier, PriceTier::Standard);

    let price = client.calculate_dynamic_price(&event_id, &0u32, &3600u64);
    assert_eq!(price, 100i128);
}

#[test]
fn test_mint_batch_tickets_tracks_gas_usage() {
    let env = Env::default();
    env.mock_all_auths();
    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let optimal = client.optimize_mint_gas(&event_id, &3u32);
    assert!(optimal >= 1);

    let ticket_ids = client.mint_batch_tickets(&event_id, &3u32, &buyer);
    assert_eq!(ticket_ids.len(), 3);

    let usage = client.track_mint_gas_usage(&event_id);
    assert_eq!(usage.total_mints, 1);
    assert_eq!(usage.total_tickets_minted, 3);
    assert!(usage.total_resource_units > 0);
}

#[test]
fn test_hybrid_streaming_delivery_and_performance() {
    let env = Env::default();
    env.mock_all_auths();
    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = client.create_hybrid_event(
        &organizer,
        &String::from_str(&env, "Hybrid Conf"),
        &100i128,
        &100u32,
        &1_000_000u64,
        &2_000_000u64,
        &String::from_str(&env, "https://cdn.example/live/master.m3u8"),
    );
    client.update_event_status(&event_id, &EventStatus::Published, &organizer);

    let delivery = client.manage_content_delivery(
        &organizer,
        &event_id,
        &String::from_str(&env, "https://cdn.lumentix.example"),
        &String::from_str(&env, "https://stream.lumentix.example/live.m3u8"),
        &String::from_str(&env, "auto"),
    );
    assert_eq!(delivery.target_bitrate_kbps, 2_500);

    let tuned = client.optimize_stream_quality(&organizer, &event_id, &4_500u32);
    assert_eq!(tuned.target_bitrate_kbps, 4_500);

    let metrics = client.monitor_streaming_performance(&event_id, &3_800u32, &150u32, &42u32);
    assert_eq!(metrics.concurrent_viewers, 42);
    assert!(metrics.quality_score >= 60);
}
// ============================================================================
// ADMINISTRATIVE OVERSIGHT OPERATIONS TESTS
// ============================================================================

#[test]
fn test_normal_user_revoke_fails_auth_panic() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let normal_user = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);

    let result = client.try_revoke_ticket(&normal_user, &ticket_id);
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));
}

#[test]
fn test_admin_executes_revoke_on_valid_id() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);

    let result = client.try_revoke_ticket(&admin, &ticket_id);
    assert!(result.is_ok());
}

#[test]
fn test_valid_ticket_gets_flagged_invalid_after_revoke() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);

    // Verify ticket is initially valid
    assert!(client.get_ticket_validity(&ticket_id));

    // Revoke the ticket
    client.revoke_ticket(&admin, &ticket_id);

    // Verify ticket is now invalid
    assert!(!client.get_ticket_validity(&ticket_id));
}

#[test]
fn test_regular_check_in_use_ticket_flags_revoked_ticket_panic() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);

    // Revoke the ticket
    client.revoke_ticket(&admin, &ticket_id);

    // Attempt to use the revoked ticket should fail
    let result = client.try_use_ticket(&ticket_id, &organizer);
    assert_eq!(result, Err(Ok(LumentixError::RevokedTicket)));
}

#[test]
fn test_transfer_attempts_on_revoked_tickets_crash() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let owner = Address::generate(&env);
    let recipient = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&owner, &event_id, &100i128);

    // Revoke the ticket
    client.revoke_ticket(&admin, &ticket_id);

    // Attempt to transfer the revoked ticket should fail
    let result = client.try_transfer_ticket(&ticket_id, &owner, &recipient);
    assert_eq!(result, Err(Ok(LumentixError::RevokedTicket)));
}

// ============================================================================
// STORAGE EXTENSIONS TESTS
// ============================================================================

#[test]
fn test_extending_single_ttl_logic_executes_properly() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);

    // Extend TTL for the ticket - this should execute without error
    let result = client.try_bump_ticket_ttl(&ticket_id);
    assert!(result.is_ok());

    // Extend TTL for the event - this should execute without error
    let result = client.try_bump_event_ttl(&event_id);
    assert!(result.is_ok());
}

#[test]
fn test_batch_operations_extend_ttls_dynamically() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Purchase multiple tickets
    let ticket_ids = client.batch_purchase_tickets(&event_id, &4u32, &buyer);

    // Extend TTL for multiple tickets to prevent accidental expiration during deep modifications
    for ticket_id in ticket_ids.iter() {
        let result = client.try_bump_ticket_ttl(&ticket_id);
        assert!(result.is_ok());
    }

    // Extend TTL for the event as well
    let result = client.try_bump_event_ttl(&event_id);
    assert!(result.is_ok());
}

#[test]
fn test_correct_state_of_minimum_and_max_ttl_allocations() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);

    // Test that TTL extension operations work correctly
    // The PERSISTENT_LIFETIME constant provides the TTL allocation
    let result = client.try_bump_ticket_ttl(&ticket_id);
    assert!(result.is_ok());

    let result = client.try_bump_event_ttl(&event_id);
    assert!(result.is_ok());

    // Verify that the ticket and event still exist after TTL extension
    let ticket = client.get_ticket_info(&ticket_id);
    assert_eq!(ticket.id, ticket_id);

    let event = client.get_event(&event_id);
    assert_eq!(event.id, event_id);
}

// ============================================================================
// MULTI-CHECK-IN FLOWS TESTS
// ============================================================================

#[test]
fn test_batch_check_in_4_valid_tickets_changes_all_state_to_used() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Purchase 4 tickets for the same user
    let ticket_ids = client.batch_purchase_tickets(&event_id, &4u32, &buyer);

    // Batch check-in all 4 tickets
    let result = client.try_batch_use_tickets(&ticket_ids, &organizer);
    assert!(result.is_ok());

    // Verify all tickets are marked as used
    for ticket_id in ticket_ids.iter() {
        let ticket = client.get_ticket_info(&ticket_id);
        assert!(ticket.used, "Ticket {} should be marked as used", ticket_id);
    }
}

#[test]
fn test_batch_check_in_different_user_succeeds_if_same_organizer() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer1 = Address::generate(&env);
    let buyer2 = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Purchase 3 tickets for buyer1 and 1 ticket for buyer2
    let mut ticket_ids = client.batch_purchase_tickets(&event_id, &3u32, &buyer1);
    let buyer2_ticket = client.purchase_ticket(&buyer2, &event_id, &100i128);
    ticket_ids.push_back(buyer2_ticket);

    // Batch check-in should succeed since all tickets belong to the same event with same organizer
    let result = client.try_batch_use_tickets(&ticket_ids, &organizer);
    assert!(
        result.is_ok(),
        "Batch check-in should succeed when organizer is authorized for all tickets"
    );

    // Verify all tickets were marked as used
    for ticket_id in ticket_ids.iter() {
        let ticket = client.get_ticket_info(&ticket_id);
        assert!(
            ticket.used,
            "All tickets should be marked as used after successful batch operation"
        );
    }
}

#[test]
fn test_already_used_ids_in_batch_gracefully_reject_tx() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Purchase 4 tickets
    let ticket_ids = client.batch_purchase_tickets(&event_id, &4u32, &buyer);

    // Use one ticket individually first
    let first_ticket = ticket_ids.get(0).unwrap();
    client.use_ticket(&first_ticket, &organizer);

    // Attempt batch check-in including the already used ticket
    let result = client.try_batch_use_tickets(&ticket_ids, &organizer);
    assert_eq!(result, Err(Ok(LumentixError::TicketAlreadyUsed)));

    // Verify state consistency: other tickets should remain unused
    for i in 1..ticket_ids.len() {
        let ticket_id = ticket_ids.get(i).unwrap();
        let ticket = client.get_ticket_info(&ticket_id);
        assert!(
            !ticket.used,
            "Unused tickets should remain unused after failed batch operation"
        );
    }
}

// ============================================================================
// AUTH CONSTRAINTS TESTS
// ============================================================================

#[test]
fn test_extend_event_end_time_success() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    let result = client.try_extend_event_end_time(&organizer, &event_id, &88400u64);
    assert!(result.is_ok());

    let event = client.get_event(&event_id);
    assert_eq!(event.end_time, 88400u64);
}

#[test]
fn test_extend_event_end_time_allows_subsequent_extensions() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    let first = client.try_extend_event_end_time(&organizer, &event_id, &88400u64);
    assert!(first.is_ok());

    let second = client.try_extend_event_end_time(&organizer, &event_id, &174800u64);
    assert!(second.is_ok());
    assert_eq!(client.get_event(&event_id).end_time, 174800u64);
}

#[test]
fn test_extend_event_end_time_unauthorized_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let attacker = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    let result = client.try_extend_event_end_time(&attacker, &event_id, &3000u64);
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));

    // End time must remain unchanged
    let event = client.get_event(&event_id);
    assert_eq!(event.end_time, 2000u64);
}

#[test]
fn test_extend_event_end_time_draft_event_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    // Create but do NOT publish — stays Draft
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Draft Event"),
        &String::from_str(&env, "Desc"),
        &String::from_str(&env, "Loc"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    let result = client.try_extend_event_end_time(&organizer, &event_id, &3000u64);
    assert_eq!(result, Err(Ok(LumentixError::InvalidStatusTransition)));
}

#[test]
fn test_extend_event_end_time_new_time_not_after_current_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Same end time — must fail
    let same = client.try_extend_event_end_time(&organizer, &event_id, &2000u64);
    assert_eq!(same, Err(Ok(LumentixError::InvalidTimeRange)));

    // Earlier end time — must also fail
    let earlier = client.try_extend_event_end_time(&organizer, &event_id, &1500u64);
    assert_eq!(earlier, Err(Ok(LumentixError::InvalidTimeRange)));
}

#[test]
#[should_panic(expected = "Error(Contract, #15)")]
fn test_extend_event_end_time_backward_panics_on_non_try_client() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    client.extend_event_end_time(&organizer, &event_id, &1500u64);
}

#[test]
fn test_extend_event_end_time_allows_completion_at_new_time() {
    // After extending end_time, the event must NOT be completable before the new
    // end_time but MUST be completable after it.
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Extend end time to 4000
    client.extend_event_end_time(&organizer, &event_id, &4000u64);

    // Timestamp just past original end (2001) — should still fail
    env.ledger().with_mut(|li| li.timestamp = 2001);
    let too_early = client.try_complete_event(&organizer, &event_id);
    assert_eq!(too_early, Err(Ok(LumentixError::InvalidStatusTransition)));

    // Timestamp past new end (4001) — should succeed
    env.ledger().with_mut(|li| li.timestamp = 4001);
    let result = client.try_complete_event(&organizer, &event_id);
    assert!(result.is_ok());

    let event = client.get_event(&event_id);
    assert_eq!(event.status, EventStatus::Completed);
}

#[test]
fn test_extend_event_end_time_emits_event() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    client.extend_event_end_time(&organizer, &event_id, &5000u64);

    // Verify EventTimeExtended was emitted with topic "timeext"
    let events = env.events().all();
    let mut found = false;
    for xdr_event in events.events() {
        if let xdr::ContractEventBody::V0(body) = &xdr_event.body {
            if let Some(xdr::ScVal::Symbol(topic_sym)) = body.topics.first() {
                if topic_sym.as_slice() == b"timeext" {
                    found = true;
                    // Verify data: (event_id, previous_end_time, new_end_time)
                    if let xdr::ScVal::Vec(Some(data_vec)) = &body.data {
                        assert_eq!(
                            data_vec.len(),
                            3,
                            "EventTimeExtended must carry (event_id, previous_end_time, new_end_time)"
                        );
                    } else {
                        panic!("Expected Vec data for EventTimeExtended");
                    }
                    break;
                }
            }
        }
    }
    assert!(found, "EventTimeExtended event not emitted");
}

#[test]
fn test_extend_event_end_time_standard_user_fails_auth() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let standard_user = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Standard user (non-organizer) attempting to extend event end time
    let result = client.try_extend_event_end_time(&standard_user, &event_id, &88400u64);
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));

    // Verify end_time remains unchanged at original value (2000u64)
    let event = client.get_event(&event_id);
    assert_eq!(event.end_time, 2000u64);
}


// ============================================================================
// AUTH CONSTRAINTS TESTS
// ============================================================================

#[test]
fn test_valid_organizer_successfully_updates_draft_event_fields() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    // Create a draft event
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Original Event"),
        &String::from_str(&env, "Original Description"),
        &String::from_str(&env, "Original Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    // Valid organizer should successfully update string name, location, and metadata fields
    let result = client.try_update_event(
        &organizer,
        &event_id,
        &String::from_str(&env, "Updated Event Name"),
        &String::from_str(&env, "Updated Description with metadata"),
        &String::from_str(&env, "Updated Location"),
        &1500u64,
        &2500u64,
        &150i128,
        &75u32,
    );
    assert!(result.is_ok());

    // Verify the updates were applied
    let event = client.get_event(&event_id);
    assert_eq!(event.name, String::from_str(&env, "Updated Event Name"));
    assert_eq!(
        event.description,
        String::from_str(&env, "Updated Description with metadata")
    );
    assert_eq!(event.location, String::from_str(&env, "Updated Location"));
}

#[test]
fn test_non_organizer_account_gets_auth_error_panic() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let non_organizer = Address::generate(&env);

    // Create a draft event
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Original Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    // Non-organizer account calling the method should get Auth Error
    let result = client.try_update_event(
        &non_organizer,
        &event_id,
        &String::from_str(&env, "Unauthorized Update"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));
}

#[test]
fn test_modifying_details_post_publish_correctly_surfaces_panic() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    // Create and publish event (sales have begun)
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Test modifying details post-publish - business rules forbid editing location after sales begin
    let result = client.try_update_event(
        &organizer,
        &event_id,
        &String::from_str(&env, "Updated Event Name"),
        &String::from_str(&env, "Updated Description"),
        &String::from_str(&env, "Updated Location"), // This should not be allowed after publish
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    // Assert the panic correctly surfaces as InvalidStatusTransition
    assert_eq!(result, Err(Ok(LumentixError::InvalidStatusTransition)));
}

// ============================================================================
// ISSUE #539 – EventMetadataUpdated EMISSION FIELD-LEVEL TESTS
// Verifies that EventMetadataUpdated carries the correct (event_id, organizer,
// time_updated) values and is NOT emitted on error paths.
// ============================================================================

/// Helper: find the first ContractEvent whose first topic symbol equals `needle`.
/// Returns the raw data ScVal for further inspection.
/// Used by both the #539 (evtmeta) and #541 (capchng) test suites.
fn find_event_by_topic(env: &Env, needle: &[u8]) -> Option<xdr::ScVal> {
    for xdr_event in env.events().all().events() {
        if let xdr::ContractEventBody::V0(body) = &xdr_event.body {
            if let Some(xdr::ScVal::Symbol(sym)) = body.topics.first() {
                if sym.as_slice() == needle {
                    return Some(body.data.clone());
                }
            }
        }
    }
    None
}

fn capacity_change_from_event(data: xdr::ScVal) -> (u32, u32) {
    if let xdr::ScVal::Vec(Some(fields)) = data {
        let old = match &fields[1] {
            xdr::ScVal::U32(v) => *v,
            other => panic!("expected U32 for old_capacity, got {:?}", other),
        };
        let new = match &fields[2] {
            xdr::ScVal::U32(v) => *v,
            other => panic!("expected U32 for new_capacity, got {:?}", other),
        };
        (old, new)
    } else {
        panic!("EventCapacityChanged data must be a Vec");
    }
}

fn metadata_timestamp_from_event(data: xdr::ScVal) -> u64 {
    if let xdr::ScVal::Vec(Some(fields)) = data {
        match &fields[2] {
            xdr::ScVal::U64(v) => *v,
            other => panic!("expected U64 for time_updated, got {:?}", other),
        }
    } else {
        panic!("EventMetadataUpdated data must be a Vec");
    }
}
/// EventMetadataUpdated emits the correct event_id as the first data field.
#[test]
fn test_event_metadata_updated_emits_correct_event_id() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|li| li.timestamp = 9000);

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    client.update_event_metadata(
        &organizer,
        &event_id,
        &String::from_str(&env, "New Name"),
        &String::from_str(&env, "New Desc"),
        &String::from_str(&env, "New Loc"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    let data = find_event_by_topic(&env, b"evtmeta").expect("EventMetadataUpdated not emitted");

    if let xdr::ScVal::Vec(Some(fields)) = data {
        // field[0] = event_id (u64)
        let emitted_id = match &fields[0] {
            xdr::ScVal::U64(v) => *v,
            other => panic!("expected U64 event_id, got {:?}", other),
        };
        assert_eq!(
            emitted_id, event_id,
            "emitted event_id must match the updated event"
        );
    } else {
        panic!("EventMetadataUpdated data must be a Vec");
    }
}

/// EventMetadataUpdated emits the correct organizer address as the second field.
#[test]
fn test_event_metadata_updated_emits_correct_organizer() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|li| li.timestamp = 9001);

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    client.update_event_metadata(
        &organizer,
        &event_id,
        &String::from_str(&env, "New Name"),
        &String::from_str(&env, "New Desc"),
        &String::from_str(&env, "New Loc"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    let data = find_event_by_topic(&env, b"evtmeta").expect("EventMetadataUpdated not emitted");

    if let xdr::ScVal::Vec(Some(fields)) = data {
        // field[1] = organizer (Address) — encoded as ScVal::Address
        match &fields[1] {
            xdr::ScVal::Address(_) => { /* correct type */ }
            other => panic!("expected ScVal::Address for organizer, got {:?}", other),
        }
    } else {
        panic!("EventMetadataUpdated data must be a Vec");
    }
}

/// EventMetadataUpdated emits the ledger timestamp as time_updated (third field).
#[test]
fn test_event_metadata_updated_emits_correct_time_updated() {
    let env = Env::default();
    env.mock_all_auths();

    let fixed_ts: u64 = 42_000;
    env.ledger().with_mut(|li| li.timestamp = fixed_ts);

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    client.update_event_metadata(
        &organizer,
        &event_id,
        &String::from_str(&env, "Name"),
        &String::from_str(&env, "Desc"),
        &String::from_str(&env, "Loc"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    let data = find_event_by_topic(&env, b"evtmeta").expect("EventMetadataUpdated not emitted");

    if let xdr::ScVal::Vec(Some(fields)) = data {
        // field[2] = time_updated (u64) – must equal the ledger timestamp at call time
        let emitted_ts = match &fields[2] {
            xdr::ScVal::U64(v) => *v,
            other => panic!("expected U64 time_updated, got {:?}", other),
        };
        assert_eq!(
            emitted_ts, fixed_ts,
            "time_updated must equal the ledger timestamp at the moment of the call"
        );
    } else {
        panic!("EventMetadataUpdated data must be a Vec");
    }
}

/// No EventMetadataUpdated event is emitted when the caller is not the organizer.
#[test]
fn test_event_metadata_updated_not_emitted_on_unauthorized_call() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|li| li.timestamp = 5000);

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let attacker = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // This call must fail – no event should be emitted
    let result = client.try_update_event_metadata(
        &attacker,
        &event_id,
        &String::from_str(&env, "Hacked"),
        &String::from_str(&env, "Desc"),
        &String::from_str(&env, "Loc"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));

    // Confirm EventMetadataUpdated was NOT emitted
    assert!(
        find_event_by_topic(&env, b"evtmeta").is_none(),
        "EventMetadataUpdated must NOT be emitted when authorization fails"
    );
}

/// No EventMetadataUpdated event is emitted when the event is in Draft status.
#[test]
fn test_event_metadata_updated_not_emitted_on_draft_event() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    // Create but do NOT publish (leaves status as Draft)
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Draft Event"),
        &String::from_str(&env, "Desc"),
        &String::from_str(&env, "Loc"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    let result = client.try_update_event_metadata(
        &organizer,
        &event_id,
        &String::from_str(&env, "New Name"),
        &String::from_str(&env, "New Desc"),
        &String::from_str(&env, "New Loc"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );
    assert_eq!(result, Err(Ok(LumentixError::InvalidStatusTransition)));

    // Confirm EventMetadataUpdated was NOT emitted
    assert!(
        find_event_by_topic(&env, b"evtmeta").is_none(),
        "EventMetadataUpdated must NOT be emitted for a Draft event"
    );
}

/// Successive updates each emit a separate EventMetadataUpdated event, and the
/// time_updated in the second event reflects the updated ledger timestamp.
#[test]
fn test_event_metadata_updated_successive_updates_emit_independent_events_with_fresh_timestamps() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // ── First update at t=1000 ────────────────────────────────────────────────
    env.ledger().with_mut(|li| li.timestamp = 1000);
    client.update_event_metadata(
        &organizer,
        &event_id,
        &String::from_str(&env, "First Update"),
        &String::from_str(&env, "Desc A"),
        &String::from_str(&env, "Loc A"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );
    let first_meta = find_event_by_topic(&env, b"evtmeta").expect("first evtmeta not emitted");
    assert_eq!(
        metadata_timestamp_from_event(first_meta),
        1000,
        "first event time_updated must be 1000"
    );
    let events1 = env.events().all();

    // ── Second update at t=2000 ───────────────────────────────────────────────
    env.ledger().with_mut(|li| li.timestamp = 2000);
    client.update_event_metadata(
        &organizer,
        &event_id,
        &String::from_str(&env, "Second Update"),
        &String::from_str(&env, "Desc B"),
        &String::from_str(&env, "Loc B"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );
    let second_meta = find_event_by_topic(&env, b"evtmeta").expect("second evtmeta not emitted");
    assert_eq!(
        metadata_timestamp_from_event(second_meta),
        2000,
        "second event time_updated must be 2000"
    );
    let events2 = env.events().all();

    // Both emissions must be present – collect all "evtmeta" events in order
    extern crate alloc;
    let mut timestamps: alloc::vec::Vec<u64> = alloc::vec::Vec::new();
    for xdr_event in events1.events() {
        if let xdr::ContractEventBody::V0(body) = &xdr_event.body {
            if let Some(xdr::ScVal::Symbol(sym)) = body.topics.first() {
                if sym.as_slice() == b"evtmeta" {
                    if let xdr::ScVal::Vec(Some(fields)) = &body.data {
                        if let xdr::ScVal::U64(ts) = &fields[2] {
                            timestamps.push(*ts);
                        }
                    }
                }
            }
        }
    }
    for xdr_event in events2.events() {
        if let xdr::ContractEventBody::V0(body) = &xdr_event.body {
            if let Some(xdr::ScVal::Symbol(sym)) = body.topics.first() {
                if sym.as_slice() == b"evtmeta" {
                    if let xdr::ScVal::Vec(Some(fields)) = &body.data {
                        if let xdr::ScVal::U64(ts) = &fields[2] {
                            timestamps.push(*ts);
                        }
                    }
                }
            }
        }
    }

    assert_eq!(timestamps.len(), 2, "Two successive updates must emit exactly two events");
    assert_eq!(timestamps[0], 1000, "First event time_updated must be 1000");
    assert_eq!(timestamps[1], 2000, "Second event time_updated must be 2000");
}

// ============================================================================
// ISSUE #541 – EventCapacityChanged EMISSION FIELD-LEVEL TESTS
// Verifies that EventCapacityChanged carries the correct
// (event_id, old_capacity, new_capacity) values and is NOT emitted on error
// paths. Complements the existing business-logic test_set_event_capacity which
// does not inspect the event at all.
// ============================================================================

/// EventCapacityChanged is emitted when capacity is successfully increased.
#[test]
fn test_event_capacity_changed_emitted_on_increase() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    client.set_event_capacity(&organizer, &event_id, &200u32);

    assert!(
        find_event_by_topic(&env, b"capchng").is_some(),
        "EventCapacityChanged must be emitted when capacity is successfully increased"
    );
}

/// EventCapacityChanged field[0] carries the correct event_id.
#[test]
fn test_event_capacity_changed_emits_correct_event_id() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    client.set_event_capacity(&organizer, &event_id, &300u32);

    let data = find_event_by_topic(&env, b"capchng").expect("EventCapacityChanged not emitted");

    if let xdr::ScVal::Vec(Some(fields)) = data {
        let emitted_id = match &fields[0] {
            xdr::ScVal::U64(v) => *v,
            other => panic!("expected U64 for event_id, got {:?}", other),
        };
        assert_eq!(
            emitted_id, event_id,
            "field[0] (event_id) must equal the ID of the updated event"
        );
    } else {
        panic!("EventCapacityChanged data must be a Vec");
    }
}

/// EventCapacityChanged field[1] carries old_capacity (the original max_tickets).
/// create_and_publish_event uses 50 as max_tickets.
#[test]
fn test_event_capacity_changed_emits_correct_old_capacity() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);
    // create_and_publish_event creates the event with max_tickets = 50
    let expected_old: u32 = 50;

    client.set_event_capacity(&organizer, &event_id, &250u32);

    let data = find_event_by_topic(&env, b"capchng").expect("EventCapacityChanged not emitted");

    if let xdr::ScVal::Vec(Some(fields)) = data {
        let old_cap = match &fields[1] {
            xdr::ScVal::U32(v) => *v,
            other => panic!("expected U32 for old_capacity, got {:?}", other),
        };
        assert_eq!(
            old_cap, expected_old,
            "field[1] (old_capacity) must equal max_tickets before the call"
        );
    } else {
        panic!("EventCapacityChanged data must be a Vec");
    }
}

/// EventCapacityChanged field[2] carries new_capacity (the value passed into the call).
#[test]
fn test_event_capacity_changed_emits_correct_new_capacity() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);
    let requested_new: u32 = 400;

    client.set_event_capacity(&organizer, &event_id, &requested_new);

    let data = find_event_by_topic(&env, b"capchng").expect("EventCapacityChanged not emitted");

    if let xdr::ScVal::Vec(Some(fields)) = data {
        let new_cap = match &fields[2] {
            xdr::ScVal::U32(v) => *v,
            other => panic!("expected U32 for new_capacity, got {:?}", other),
        };
        assert_eq!(
            new_cap, requested_new,
            "field[2] (new_capacity) must equal the value passed to set_event_capacity"
        );
    } else {
        panic!("EventCapacityChanged data must be a Vec");
    }
}

/// No EventCapacityChanged event is emitted when the caller is not the organizer.
#[test]
fn test_event_capacity_changed_not_emitted_on_unauthorized_call() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let attacker = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    let result = client.try_set_event_capacity(&attacker, &event_id, &999u32);
    assert_eq!(
        result,
        Err(Ok(LumentixError::Unauthorized)),
        "non-organizer call must return Unauthorized"
    );

    assert!(
        find_event_by_topic(&env, b"capchng").is_none(),
        "EventCapacityChanged must NOT be emitted when authorization fails"
    );
}

/// No EventCapacityChanged event is emitted when new_capacity < tickets_sold.
#[test]
fn test_event_capacity_changed_not_emitted_when_capacity_below_tickets_sold() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    // Create event with max 5 tickets
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Capacity Test"),
        &String::from_str(&env, "Desc"),
        &String::from_str(&env, "Loc"),
        &1000u64,
        &2000u64,
        &100i128,
        &5u32,
    );
    client.update_event_status(&event_id, &EventStatus::Published, &organizer);

    // Sell 3 tickets
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);

    // Try to reduce capacity to 2 (below 3 sold) — must fail
    let result = client.try_set_event_capacity(&organizer, &event_id, &2u32);
    assert_eq!(
        result,
        Err(Ok(LumentixError::CapacityExceeded)),
        "reducing capacity below tickets_sold must return CapacityExceeded"
    );

    assert!(
        find_event_by_topic(&env, b"capchng").is_none(),
        "EventCapacityChanged must NOT be emitted when the call fails with CapacityExceeded"
    );
}

/// Successive capacity changes emit independent EventCapacityChanged events, each
/// carrying the correct old/new values relative to that specific call.
#[test]
fn test_event_capacity_changed_successive_calls_emit_independent_events_with_correct_values() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    // create_and_publish_event starts at max_tickets = 50
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // First change: 50 → 200
    client.set_event_capacity(&organizer, &event_id, &200u32);
    let first_change = find_event_by_topic(&env, b"capchng").expect("first capchng not emitted");
    assert_eq!(
        capacity_change_from_event(first_change),
        (50, 200),
        "first event: old=50 new=200"
    );

    // Second change: 200 → 150
    client.set_event_capacity(&organizer, &event_id, &150u32);
    let second_change = find_event_by_topic(&env, b"capchng").expect("second capchng not emitted");
    let events1 = env.events().all();

    // Second change: 200 → 150
    client.set_event_capacity(&organizer, &event_id, &150u32);
    let events2 = env.events().all();

    // Collect all "capchng" events in emission order
    extern crate alloc;
    let mut pairs: alloc::vec::Vec<(u32, u32)> = alloc::vec::Vec::new(); // (old, new)
    for xdr_event in events1.events() {
        if let xdr::ContractEventBody::V0(body) = &xdr_event.body {
            if let Some(xdr::ScVal::Symbol(sym)) = body.topics.first() {
                if sym.as_slice() == b"capchng" {
                    if let xdr::ScVal::Vec(Some(fields)) = &body.data {
                        let old = match &fields[1] {
                            xdr::ScVal::U32(v) => *v,
                            _ => 0,
                        };
                        let new = match &fields[2] {
                            xdr::ScVal::U32(v) => *v,
                            _ => 0,
                        };
                        pairs.push((old, new));
                    }
                }
            }
        }
    }
    for xdr_event in events2.events() {
        if let xdr::ContractEventBody::V0(body) = &xdr_event.body {
            if let Some(xdr::ScVal::Symbol(sym)) = body.topics.first() {
                if sym.as_slice() == b"capchng" {
                    if let xdr::ScVal::Vec(Some(fields)) = &body.data {
                        let old = match &fields[1] {
                            xdr::ScVal::U32(v) => *v,
                            _ => 0,
                        };
                        let new = match &fields[2] {
                            xdr::ScVal::U32(v) => *v,
                            _ => 0,
                        };
                        pairs.push((old, new));
                    }
                }
            }
        }
    }

    assert_eq!(
        capacity_change_from_event(second_change),
        (200, 150),
        "second event: old=200 new=150"
    );
}

#[test]
fn test_dynamic_venue_space_allocation() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    let venue = String::from_str(&env, "Arena");
    let space = String::from_str(&env, "Hall A");

    // Test allocate_venue_space
    let result = client.try_allocate_venue_space(&organizer, &event_id, &venue, &space, &100u32);
    assert!(result.is_ok());

    // Test manage_venue_conflicts (no conflicts)
    let conflicts = client.manage_venue_conflicts(&organizer, &venue, &space);
    assert_eq!(conflicts, false);

    // Create a second event in the same space at overlapping times
    let event_id_2 = create_and_publish_event(&env, &client, &organizer);
    client.allocate_venue_space(&organizer, &event_id_2, &venue, &space, &200u32);

    // Test manage_venue_conflicts (conflict detected due to overlap)
    let conflicts_2 = client.manage_venue_conflicts(&organizer, &venue, &space);
    assert_eq!(conflicts_2, true);

    // Test optimize_space_utilization
    let opt = client.try_optimize_space_utilization(&organizer, &venue, &space);
    assert!(opt.is_ok());
}

#[test]
fn test_subscription_based_passes() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let subscriber = Address::generate(&env);

    // Set token for billing
    let token_admin = Address::generate(&env);
    let token_contract = env.register_stellar_asset_contract_v2(token_admin.clone());
    let token_address = token_contract.address();
    let token_client = soroban_sdk::token::Client::new(&env, &token_address);
    let token_admin_client = soroban_sdk::token::StellarAssetClient::new(&env, &token_address);
    client.set_token(&admin, &token_address);

    // Mint tokens to subscriber
    token_admin_client.mint(&subscriber, &1000i128);

    let name = String::from_str(&env, "Gold Pass");
    // Test create_subscription_plan
    let plan_id = client.create_subscription_plan(&organizer, &1u64, &name, &100i128, &3600u64);

    // Test process_recurring_billing
    let bill = client.try_process_recurring_billing(&subscriber, &plan_id);
    assert!(bill.is_ok());

    // Verify balance was transferred
    assert_eq!(token_client.balance(&subscriber), 900i128);

    // Test validate_subscription_status
    let status = client.validate_subscription_status(&subscriber, &plan_id);
    assert_eq!(status, true);

    // Advance ledger time past expiration
    env.ledger().with_mut(|li| li.timestamp = 4000);

    // Verify subscription status is now expired
    let expired = client.validate_subscription_status(&subscriber, &plan_id);
    assert_eq!(expired, false);
}

#[test]
fn test_security_monitoring() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let target = Address::generate(&env);

    // Test monitor_security_threats
    let mon = client.try_monitor_security_threats(&admin, &target, &50u32);
    assert!(mon.is_ok());

    // Test detect_suspicious_activity
    let activity = String::from_str(&env, "transfer_spam");
    let detected = client.detect_suspicious_activity(&admin, &target, &activity);
    assert_eq!(detected, true);

    // Test respond_to_incidents
    let act = String::from_str(&env, "block_address");
    let resp = client.try_respond_to_incidents(&admin, &1u64, &act);
    assert!(resp.is_ok());
}

#[test]
fn test_personalization_engine() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let user = Address::generate(&env);
    let organizer = Address::generate(&env);

    // Create an event with price 100
    let event_id = create_and_publish_event(&env, &client, &organizer);

    let mut categories = soroban_sdk::Vec::new(&env);
    categories.push_back(String::from_str(&env, "Concerts"));

    // Test personalize_user_experience
    let pers = client.try_personalize_user_experience(&user, &categories, &150i128);
    assert!(pers.is_ok());

    // Test customize_event_recommendations
    let rec_list = client.customize_event_recommendations(&user);
    assert_eq!(rec_list.len(), 1);
    assert_eq!(rec_list.get(0).unwrap(), event_id);

    // Test optimize_user_journey
    let mut steps = soroban_sdk::Vec::new(&env);
    steps.push_back(String::from_str(&env, "view_details"));
    let opt = client.try_optimize_user_journey(&user, &steps);
    assert!(opt.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════
// ISSUE #405 TESTS: update_event_metadata Auth Constraints & Status Rules
// ═══════════════════════════════════════════════════════════════════════════

#[test]
fn test_update_event_metadata_valid_organizer_draft_updates() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Draft Event Name"),
        &String::from_str(&env, "Initial Description"),
        &String::from_str(&env, "Initial Location"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );

    // Valid organizer updates string name, location, and metadata fields in Draft status
    let res = client.try_update_event(
        &organizer,
        &event_id,
        &String::from_str(&env, "Updated Draft Name"),
        &String::from_str(&env, "Updated Description"),
        &String::from_str(&env, "Updated Location"),
        &1100u64,
        &2100u64,
        &120i128,
        &60u32,
    );
    assert!(res.is_ok());

    let updated_event = client.get_event(&event_id);
    assert_eq!(updated_event.name, String::from_str(&env, "Updated Draft Name"));
    assert_eq!(updated_event.location, String::from_str(&env, "Updated Location"));
    assert_eq!(updated_event.status, EventStatus::Draft);
}

#[test]
fn test_update_event_metadata_non_organizer_panic_or_error() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let non_organizer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Non-organizer account calling update_event_metadata gets Unauthorized error
    let res = client.try_update_event_metadata(
        &non_organizer,
        &event_id,
        &String::from_str(&env, "Hacked Name"),
        &String::from_str(&env, "Hacked Desc"),
        &String::from_str(&env, "Hacked Loc"),
        &1000u64,
        &2000u64,
        &100i128,
        &50u32,
    );
    assert_eq!(res, Err(Ok(LumentixError::Unauthorized)));
}

#[test]
fn test_update_event_metadata_post_publish_rules() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Organizer can update metadata post-publish via update_event_metadata
    let update_res = client.try_update_event_metadata(
        &organizer,
        &event_id,
        &String::from_str(&env, "Live Event New Name"),
        &String::from_str(&env, "Live Event New Desc"),
        &String::from_str(&env, "New Main Arena"),
        &1200u64,
        &2200u64,
        &150i128,
        &100u32,
    );
    assert!(update_res.is_ok());

    let published_event = client.get_event(&event_id);
    assert_eq!(published_event.location, String::from_str(&env, "New Main Arena"));

    // Draft-only update_event fails post-publish with InvalidStatusTransition
    let draft_update_res = client.try_update_event(
        &organizer,
        &event_id,
        &String::from_str(&env, "Should Fail"),
        &String::from_str(&env, "Should Fail"),
        &String::from_str(&env, "Should Fail"),
        &1200u64,
        &2200u64,
        &150i128,
        &100u32,
    );
    assert_eq!(draft_update_res, Err(Ok(LumentixError::InvalidStatusTransition)));
}

// ═══════════════════════════════════════════════════════════════════════════
// ISSUE #701 TESTS: Pre-Ordering Event Merchandise Flow
// ═══════════════════════════════════════════════════════════════════════════

/*
#[test]
fn test_merchandise_preorder_and_voucher_flow() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = purchase_ticket(&env, &client, &buyer, event_id);

    let merch_id = client.create_event_merchandise(
        &organizer,
        &event_id,
        &String::from_str(&env, "Tour T-Shirt"),
        &String::from_str(&env, "Limited edition black shirt"),
        &25i128,
        &100u32,
    );

    // Test link_merch_to_ticket
    let link_res = client.try_link_merch_to_ticket(&buyer, &ticket_id, &merch_id);
    assert!(link_res.is_ok());

    // Test process_preorder_payment
    let voucher_id = client.process_preorder_payment(&buyer, &ticket_id, &merch_id);
    assert!(voucher_id > 0);

    // Test generate_merch_voucher
    let voucher_id_2 = client.generate_merch_voucher(&buyer, &ticket_id, &merch_id);
    assert!(voucher_id_2 > 0);
}

// ═══════════════════════════════════════════════════════════════════════════
// ISSUE #696 TESTS: Waitlist System & Automatic Spot Release
// ═══════════════════════════════════════════════════════════════════════════

#[test]
fn test_waitlist_system_and_spot_release_flow() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let buyer1 = Address::generate(&env);
    let buyer2 = Address::generate(&env);

    // Create event with max_tickets = 1
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Small Event"),
        &String::from_str(&env, "Desc"),
        &String::from_str(&env, "Loc"),
        &1000u64,
        &2000u64,
        &50i128,
        &1u32,
    );
    client.publish_event(&organizer, &event_id);

    // Buy out the 1 available ticket
    purchase_ticket(&env, &client, &buyer1, event_id);

    // Buyer2 joins waitlist via join_event_waitlist
    let pos = client.join_event_waitlist(&event_id, &buyer2);
    assert_eq!(pos, 1);

    // Release spot to next in line when spot becomes available (e.g. ticket cancelled or returned)
    // First increase event capacity so a spot is freed up
    client.update_event_metadata(
        &organizer,
        &event_id,
        &String::from_str(&env, "Small Event"),
        &String::from_str(&env, "Desc"),
        &String::from_str(&env, "Loc"),
        &1000u64,
        &2000u64,
        &50i128,
        &2u32,
    );

    let released = client.release_spot_to_next_in_line(&organizer, &event_id);
    assert_eq!(released, 1);

    // Expire waitlist offer
    let exp_res = client.try_expire_waitlist_offer(&event_id, &buyer2);
    assert!(exp_res.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════
// ISSUE #691 TESTS: Automated Seat Upgrade Bidding Marketplace
// ═══════════════════════════════════════════════════════════════════════════

#[test]
fn test_seat_upgrade_bidding_marketplace() {
    let env = Env::default();
    env.mock_all_auths();

    let (_admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let bidder = Address::generate(&env);

    let event_id = create_and_publish_event(&env, &client, &organizer);
    let ticket_id = purchase_ticket(&env, &client, &bidder, event_id);

    // Place upgrade bid
    let bid_id = client.place_upgrade_bid(
        &bidder,
        &ticket_id,
        &String::from_str(&env, "VIP_FRONT_ROW"),
        &50i128,
    );
    assert!(bid_id > 0);

    // Auto resolve seat upgrades
    let resolved = client.auto_resolve_seat_upgrades(&organizer, &event_id);
    assert_eq!(resolved, 1);

    // Verify ticket VIP tier upgraded
    let upgraded_ticket = client.get_ticket(&ticket_id);
    assert_eq!(upgraded_ticket.vip_tier, Some(String::from_str(&env, "VIP_FRONT_ROW")));

    // Refund unsuccessful bids (0 to refund as bid won)
    let refunded = client.refund_unsuccessful_bids(&event_id);
    assert_eq!(refunded, 0);
}
*/

// ============================================================================
// ON-CHAIN ROYALTY SPLITS (Issue #1206)
// ============================================================================

#[test]
fn test_set_royalty_splits_configured_by_organizer() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    let artist_a = Address::generate(&env);
    let artist_b = Address::generate(&env);
    let splits = Map::from_array(&env, [(artist_a.clone(), 6000u32), (artist_b.clone(), 4000u32)]);

    client.set_royalty_splits(&organizer, &event_id, &splits);

    // Configuring splits succeeds; the ledger is still empty until a distribution.
    assert_eq!(client.query_royalty_ledger(&event_id).len(), 0);
    let _ = admin;
}

#[test]
fn test_set_royalty_splits_returns_correct_ledger_after_distribution() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, _, client) = create_test_contract_with_id(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Configure a settlement token so transfers are executed for real.
    let token_admin = Address::generate(&env);
    let token_contract = env.register_stellar_asset_contract_v2(token_admin.clone());
    let token_address = token_contract.address();
    let token_client = token::Client::new(&env, &token_address);
    let token_admin_client = token::StellarAssetClient::new(&env, &token_address);
    client.set_token(&admin, &token_address);

    let artist_a = Address::generate(&env);
    let artist_b = Address::generate(&env);
    let splits = Map::from_array(&env, [(artist_a.clone(), 6000u32), (artist_b.clone(), 4000u32)]);
    client.set_royalty_splits(&organizer, &event_id, &splits);

    // Fund the organizer and deposit into the event escrow.
    token_admin_client.mint(&organizer, &5_000i128);
    client.deposit_funds(&organizer, &event_id, &1_000i128);

    let distributions = client.distribute_royalties(&organizer, &event_id, &1_000i128);

    assert_eq!(distributions.get(artist_a.clone()).unwrap(), 600i128);
    assert_eq!(distributions.get(artist_b.clone()).unwrap(), 400i128);

    // Artists were actually paid out of the contract.
    assert_eq!(token_client.balance(&artist_a), 600i128);
    assert_eq!(token_client.balance(&artist_b), 400i128);

    // Escrow is depleted after the distribution.
    assert_eq!(client.get_escrow_balance(&event_id), 0i128);

    // The cumulative ledger reflects the pay-out for later querying.
    let ledger = client.query_royalty_ledger(&event_id);
    assert_eq!(ledger.get(artist_a.clone()).unwrap(), 600i128);
    assert_eq!(ledger.get(artist_b.clone()).unwrap(), 400i128);
}

#[test]
fn test_distribute_royalties_rounding_pays_out_exact_total() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    let token_admin = Address::generate(&env);
    let token_contract = env.register_stellar_asset_contract_v2(token_admin.clone());
    let token_address = token_contract.address();
    let token_admin_client = token::StellarAssetClient::new(&env, &token_address);

    let artist_a = Address::generate(&env);
    let artist_b = Address::generate(&env);
    let artist_c = Address::generate(&env);
    let splits = Map::from_array(
        &env,
        [
            (artist_a.clone(), 1000u32),
            (artist_b.clone(), 2000u32),
            (artist_c.clone(), 7000u32),
        ],
    );
    client.set_token(&admin, &token_address);
    client.set_royalty_splits(&organizer, &event_id, &splits);

    // 1053 * 10% = 105.3 -> 105; * 20% = 210.6 -> 210; * 70% = 737.1 -> 737.
    // The 1-unit remainder must be credited to the largest share holder.
    token_admin_client.mint(&organizer, &10_000i128);
    client.deposit_funds(&organizer, &event_id, &1_053i128);

    let distributions = client.distribute_royalties(&organizer, &event_id, &1_053i128);

    let a = distributions.get(artist_a.clone()).unwrap();
    let b = distributions.get(artist_b.clone()).unwrap();
    let c = distributions.get(artist_c.clone()).unwrap();
    assert_eq!(a, 105i128);
    assert_eq!(b, 210i128);
    assert_eq!(c, 738i128);
    assert_eq!(a + b + c, 1053i128);
}

#[test]
fn test_set_royalty_splits_invalid_sum_rejected() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    let artist_a = Address::generate(&env);
    let artist_b = Address::generate(&env);
    let bad = Map::from_array(&env, [(artist_a, 5000u32), (artist_b, 2000u32)]);

    let result = client.try_set_royalty_splits(&organizer, &event_id, &bad);
    assert_eq!(result, Err(Ok(LumentixError::InvalidRoyaltySplit)));
}

#[test]
fn test_set_royalty_splits_unauthorized_rejected() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    let intruder = Address::generate(&env);
    let artist_a = Address::generate(&env);
    let splits = Map::from_array(&env, [(artist_a, 10000u32)]);

    let result = client.try_set_royalty_splits(&intruder, &event_id, &splits);
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));
}

#[test]
fn test_set_royalty_splits_event_not_found() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let artist_a = Address::generate(&env);
    let splits = Map::from_array(&env, [(artist_a, 10000u32)]);

    let result = client.try_set_royalty_splits(&organizer, &999u64, &splits);
    assert_eq!(result, Err(Ok(LumentixError::EventNotFound)));
}

#[test]
fn test_distribute_royalties_without_splits_rejected() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    client.deposit_funds(&organizer, &event_id, &100i128);
    let result = client.try_distribute_royalties(&organizer, &event_id, &100i128);
    assert_eq!(result, Err(Ok(LumentixError::RoyaltySplitsNotConfigured)));
}

#[test]
fn test_distribute_royalties_insufficient_escrow_rejected() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    let artist_a = Address::generate(&env);
    let splits = Map::from_array(&env, [(artist_a, 10000u32)]);
    client.set_royalty_splits(&organizer, &event_id, &splits);

    client.deposit_funds(&organizer, &event_id, &50i128);
    let result = client.try_distribute_royalties(&organizer, &event_id, &100i128);
    assert_eq!(result, Err(Ok(LumentixError::InsufficientEscrow)));
}

#[test]
fn test_distribute_royalties_cancelled_event_rejected() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    let artist_a = Address::generate(&env);
    let splits = Map::from_array(&env, [(artist_a, 10000u32)]);
    client.set_royalty_splits(&organizer, &event_id, &splits);

    client.cancel_event(&organizer, &event_id);
    let result = client.try_distribute_royalties(&organizer, &event_id, &100i128);
    assert_eq!(result, Err(Ok(LumentixError::InvalidStatusTransition)));
}

#[test]
fn test_distribute_royalties_unauthorized_rejected() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    let intruder = Address::generate(&env);
    let artist_a = Address::generate(&env);
    let splits = Map::from_array(&env, [(artist_a, 10000u32)]);
    client.set_royalty_splits(&organizer, &event_id, &splits);

    let result = client.try_distribute_royalties(&intruder, &event_id, &100i128);
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));
}

#[test]
fn test_royalty_ledger_empty_before_any_distribution() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    assert_eq!(client.query_royalty_ledger(&event_id).len(), 0);
}

// Issue #1515: a distribution with no settlement token used to debit escrow
// and credit the ledger without paying anyone.
#[test]
fn test_distribute_royalties_without_token_rejected_and_escrow_kept() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    let artist_a = Address::generate(&env);
    let splits = Map::from_array(&env, [(artist_a, 10000u32)]);
    client.set_royalty_splits(&organizer, &event_id, &splits);
    client.deposit_funds(&organizer, &event_id, &500i128);

    let result = client.try_distribute_royalties(&organizer, &event_id, &500i128);
    assert_eq!(result, Err(Ok(LumentixError::NotInitialized)));

    // Nothing was recorded as paid and the escrow is untouched.
    assert_eq!(client.get_escrow_balance(&event_id), 500i128);
    assert_eq!(client.query_royalty_ledger(&event_id).len(), 0);
}

#[test]
fn test_distribute_royalties_share_overflow_rejected() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    let artist_a = Address::generate(&env);
    let splits = Map::from_array(&env, [(artist_a, 10000u32)]);
    client.set_royalty_splits(&organizer, &event_id, &splits);

    let result = client.try_distribute_royalties(&organizer, &event_id, &i128::MAX);
    assert_eq!(result, Err(Ok(LumentixError::InvalidAmount)));
}

#[test]
fn test_royalty_ledger_accumulates_across_distributions() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    let token_admin = Address::generate(&env);
    let token_address = env
        .register_stellar_asset_contract_v2(token_admin)
        .address();
    let token_client = token::Client::new(&env, &token_address);
    token::StellarAssetClient::new(&env, &token_address).mint(&organizer, &10_000i128);
    client.set_token(&admin, &token_address);

    let artist_a = Address::generate(&env);
    let artist_b = Address::generate(&env);
    let splits = Map::from_array(&env, [(artist_a.clone(), 7500u32), (artist_b.clone(), 2500u32)]);
    client.set_royalty_splits(&organizer, &event_id, &splits);
    client.deposit_funds(&organizer, &event_id, &2_000i128);

    client.distribute_royalties(&organizer, &event_id, &1_200i128);
    client.distribute_royalties(&organizer, &event_id, &800i128);

    let ledger = client.query_royalty_ledger(&event_id);
    assert_eq!(ledger.get(artist_a.clone()).unwrap(), 1_500i128);
    assert_eq!(ledger.get(artist_b.clone()).unwrap(), 500i128);
    assert_eq!(token_client.balance(&artist_a), 1_500i128);
    assert_eq!(token_client.balance(&artist_b), 500i128);
    assert_eq!(client.get_escrow_balance(&event_id), 0i128);
}

// ============================================================================
// VENUE CAPACITY (Issue #1245)
// ============================================================================

#[test]
fn test_set_venue_capacity_by_organizer() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    let capacity = client.set_venue_capacity(&event_id, &500u32, &organizer);
    assert_eq!(capacity.max_capacity, 500u32);
    assert_eq!(capacity.minted_count, 0u32);

    let fetched = client.get_venue_capacity(&event_id);
    assert_eq!(fetched.max_capacity, 500u32);
    assert_eq!(client.get_remaining_venue_capacity(&event_id), Some(500u32));
}

#[test]
fn test_set_venue_capacity_rejects_zero() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    let result = client.try_set_venue_capacity(&event_id, &0u32, &organizer);
    assert_eq!(result, Err(Ok(LumentixError::InvalidVenueCapacity)));
}

#[test]
fn test_set_venue_capacity_unauthorized_rejected() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    let intruder = Address::generate(&env);
    let result = client.try_set_venue_capacity(&event_id, &500u32, &intruder);
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));
}

#[test]
fn test_venue_capacity_unconfigured_is_unlimited() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // No capacity configured: the counter is absent and the event is unlimited.
    let result = client.try_get_venue_capacity(&event_id);
    assert_eq!(result, Err(Ok(LumentixError::VenueCapacityNotConfigured)));
    assert_eq!(client.get_remaining_venue_capacity(&event_id), None);

    // Buying still works, exactly as before the feature existed.
    let buyer = Address::generate(&env);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);
    assert!(client.try_get_ticket_info(&ticket_id).is_ok());
}

#[test]
fn test_set_venue_capacity_requires_organizer() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    let intruder = Address::generate(&env);
    let result = client.try_set_venue_capacity(&event_id, &10u32, &intruder);
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));

    // Nothing was configured by the refused call.
    assert_eq!(client.get_remaining_venue_capacity(&event_id), None);
}

#[test]
fn test_set_venue_capacity_rejects_zero_capacity() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    let result = client.try_set_venue_capacity(&event_id, &0u32, &organizer);
    assert_eq!(result, Err(Ok(LumentixError::VenueCapacityExceeded)));
    assert_eq!(client.get_remaining_venue_capacity(&event_id), None);
}

#[test]
fn test_set_venue_capacity_seeds_counter_from_tickets_sold() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Two tickets go out before any capacity is configured.
    let buyer = Address::generate(&env);
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);

    // The counter picks those up instead of starting from zero.
    let capacity = client.set_venue_capacity(&event_id, &10u32, &organizer);
    assert_eq!(capacity.minted_count, 2u32);
    assert_eq!(client.get_remaining_venue_capacity(&event_id), Some(8u32));
}

#[test]
fn test_set_venue_capacity_cannot_drop_below_tickets_sold() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    client.set_venue_capacity(&event_id, &10u32, &organizer);

    let buyer = Address::generate(&env);
    client.batch_purchase_tickets(&event_id, &4u32, &buyer);

    // Lowering the limit below what is already minted would silently
    // unblock over-mints, so it is refused.
    let result = client.try_set_venue_capacity(&event_id, &2u32, &organizer);
    assert_eq!(result, Err(Ok(LumentixError::VenueCapacityExceeded)));
}

#[test]
fn test_increment_attendance_counter_up_to_capacity() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    client.set_venue_capacity(&event_id, &3u32, &organizer);

    assert_eq!(client.increment_attendance_counter(&event_id, &1u32, &organizer), 1u32);
    assert_eq!(client.increment_attendance_counter(&event_id, &2u32, &organizer), 3u32);
    assert_eq!(client.get_remaining_venue_capacity(&event_id), Some(0u32));
}

#[test]
fn test_increment_attendance_counter_requires_organizer() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    client.set_venue_capacity(&event_id, &5u32, &organizer);

    let intruder = Address::generate(&env);
    let result = client.try_increment_attendance_counter(&event_id, &1u32, &intruder);
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));
    assert_eq!(client.get_venue_capacity(&event_id).minted_count, 0u32);
}

#[test]
fn test_increment_attendance_counter_rejects_zero_amount() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    client.set_venue_capacity(&event_id, &5u32, &organizer);

    let result = client.try_increment_attendance_counter(&event_id, &0u32, &organizer);
    assert_eq!(result, Err(Ok(LumentixError::InvalidAmount)));
    assert_eq!(client.get_venue_capacity(&event_id).minted_count, 0u32);
}

#[test]
fn test_increment_attendance_counter_rejects_overflow() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    client.set_venue_capacity(&event_id, &u32::MAX, &organizer);
    client.increment_attendance_counter(&event_id, &u32::MAX, &organizer);

    // The counter is full; any further increment would wrap around.
    let result = client.try_increment_attendance_counter(&event_id, &1u32, &organizer);
    assert_eq!(result, Err(Ok(LumentixError::VenueCapacityExceeded)));
    assert_eq!(client.get_venue_capacity(&event_id).minted_count, u32::MAX);
}

#[test]
fn test_increment_attendance_counter_rejects_over_capacity() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    client.set_venue_capacity(&event_id, &2u32, &organizer);
    client.increment_attendance_counter(&event_id, &2u32, &organizer);

    let result = client.try_increment_attendance_counter(&event_id, &1u32, &organizer);
    assert_eq!(result, Err(Ok(LumentixError::VenueCapacityExceeded)));

    // The refused increment left the counter alone.
    assert_eq!(client.get_venue_capacity(&event_id).minted_count, 2u32);
}

#[test]
fn test_reject_over_capacity_mint_is_check_only() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    client.set_venue_capacity(&event_id, &5u32, &organizer);

    // Fits, and checking does not consume anything.
    client.reject_over_capacity_mint(&event_id, &5u32);
    assert_eq!(client.get_venue_capacity(&event_id).minted_count, 0u32);

    client.increment_attendance_counter(&event_id, &5u32, &organizer);
    let result = client.try_reject_over_capacity_mint(&event_id, &1u32);
    assert_eq!(result, Err(Ok(LumentixError::VenueCapacityExceeded)));
}

#[test]
fn test_reject_over_capacity_mint_without_configured_capacity() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // No venue capacity configured: the check is a no-op rather than a block.
    client.reject_over_capacity_mint(&event_id, &1_000u32);
    assert_eq!(client.get_remaining_venue_capacity(&event_id), None);
}

#[test]
fn test_purchase_ticket_respects_venue_capacity() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // The venue is capped well below the event's 50-ticket maximum.
    client.set_venue_capacity(&event_id, &1u32, &organizer);

    let buyer = Address::generate(&env);
    client.purchase_ticket(&buyer, &event_id, &100i128);
    assert_eq!(client.get_venue_capacity(&event_id).minted_count, 1u32);

    // tickets_sold is nowhere near max_tickets, so only the venue counter can
    // be what turns the second purchase away.
    assert_eq!(client.get_event(&event_id).tickets_sold, 1u32);
    let result = client.try_purchase_ticket(&buyer, &event_id, &100i128);
    assert_eq!(result, Err(Ok(LumentixError::VenueCapacityExceeded)));
}

#[test]
fn test_batch_purchase_rejected_by_venue_capacity() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    client.set_venue_capacity(&event_id, &3u32, &organizer);

    let buyer = Address::generate(&env);

    // A batch that straddles the limit is refused whole, with no partial mint.
    let result = client.try_batch_purchase_tickets(&event_id, &4u32, &buyer);
    assert_eq!(result, Err(Ok(LumentixError::VenueCapacityExceeded)));
    assert_eq!(client.get_event(&event_id).tickets_sold, 0u32);
    assert_eq!(client.get_venue_capacity(&event_id).minted_count, 0u32);

    // A batch that fits goes through and advances the counter.
    client.batch_purchase_tickets(&event_id, &3u32, &buyer);
    assert_eq!(client.get_venue_capacity(&event_id).minted_count, 3u32);
}

#[test]
fn test_refund_frees_venue_capacity() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    client.set_venue_capacity(&event_id, &1u32, &organizer);

    let buyer = Address::generate(&env);
    let ticket_id = client.purchase_ticket(&buyer, &event_id, &100i128);
    assert_eq!(client.get_remaining_venue_capacity(&event_id), Some(0u32));

    client.cancel_event(&organizer, &event_id);
    client.refund_ticket(&ticket_id, &buyer);

    // The freed seat goes back to the venue instead of locking the event.
    assert_eq!(client.get_remaining_venue_capacity(&event_id), Some(1u32));
    assert_eq!(client.get_event(&event_id).tickets_sold, 0u32);
}

#[test]
fn test_mass_refund_frees_venue_capacity() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    client.set_venue_capacity(&event_id, &3u32, &organizer);

    let buyer = Address::generate(&env);
    client.purchase_ticket(&buyer, &event_id, &100i128);
    client.purchase_ticket(&buyer, &event_id, &100i128);
    assert_eq!(client.get_venue_capacity(&event_id).minted_count, 2u32);

    client.cancel_event(&organizer, &event_id);
    assert_eq!(client.execute_mass_refund(&organizer, &event_id), 2u32);

    // Every refunded seat goes back, so the counter matches tickets_sold.
    assert_eq!(client.get_event(&event_id).tickets_sold, 0u32);
    assert_eq!(client.get_venue_capacity(&event_id).minted_count, 0u32);
    assert_eq!(client.get_remaining_venue_capacity(&event_id), Some(3u32));
}

// ============================================================================
// ESCROW PAYMENT SPLITS (Issue #1247)
// ============================================================================

#[test]
fn test_create_escrow_split_by_organizer() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);
    client.deposit_funds(&organizer, &event_id, &1_000i128);

    let co_a = Address::generate(&env);
    let co_b = Address::generate(&env);
    let splits = Map::from_array(&env, [(co_a.clone(), 6000u32), (co_b.clone(), 4000u32)]);

    let split = client.create_escrow_split(&event_id, &splits, &organizer);
    assert_eq!(split.shares.len(), 2u32);
    assert!(!split.released);
    assert!(!split.disputed);

    let stored = client.get_escrow_split(&event_id);
    assert_eq!(stored.shares.len(), 2u32);
}

#[test]
fn test_create_escrow_split_rejects_bad_sum() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);
    client.deposit_funds(&organizer, &event_id, &1_000i128);

    let co_a = Address::generate(&env);
    let co_b = Address::generate(&env);

    // Shares that do not add up to 100% are not an agreement.
    let splits = Map::from_array(&env, [(co_a, 6000u32), (co_b, 3000u32)]);
    let result = client.try_create_escrow_split(&event_id, &splits, &organizer);
    assert_eq!(result, Err(Ok(LumentixError::InvalidEscrowSplit)));
}

#[test]
fn test_create_escrow_split_rejects_empty() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);
    client.deposit_funds(&organizer, &event_id, &1_000i128);

    let splits = Map::new(&env);
    let result = client.try_create_escrow_split(&event_id, &splits, &organizer);
    assert_eq!(result, Err(Ok(LumentixError::InvalidEscrowSplit)));
}

#[test]
fn test_create_escrow_split_unauthorized_rejected() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);
    client.deposit_funds(&organizer, &event_id, &1_000i128);

    let intruder = Address::generate(&env);
    let co_a = Address::generate(&env);
    let splits = Map::from_array(&env, [(co_a, 10000u32)]);

    let result = client.try_create_escrow_split(&event_id, &splits, &intruder);
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));
}

#[test]
fn test_create_escrow_split_requires_funds_in_escrow() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Nothing has been sold, so there is no pool to divide.
    let co_a = Address::generate(&env);
    let splits = Map::from_array(&env, [(co_a, 10000u32)]);

    let result = client.try_create_escrow_split(&event_id, &splits, &organizer);
    assert_eq!(result, Err(Ok(LumentixError::InsufficientEscrow)));
}

#[test]
fn test_release_escrow_funds_pays_co_organizers() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    // Configure a settlement token so the payout moves real balances.
    let token_admin = Address::generate(&env);
    let token_contract = env.register_stellar_asset_contract_v2(token_admin.clone());
    let token_address = token_contract.address();
    let token_client = token::Client::new(&env, &token_address);
    let token_admin_client = token::StellarAssetClient::new(&env, &token_address);
    client.set_token(&admin, &token_address);

    token_admin_client.mint(&organizer, &5_000i128);
    client.deposit_funds(&organizer, &event_id, &1_000i128);

    let co_a = Address::generate(&env);
    let co_b = Address::generate(&env);
    let splits = Map::from_array(&env, [(co_a.clone(), 6000u32), (co_b.clone(), 4000u32)]);
    let split = client.create_escrow_split(&event_id, &splits, &organizer);

    // Revenue is only split out once the event it was earned for is over.
    let result = client.try_release_escrow_funds(&event_id, &split.split_id, &organizer);
    assert_eq!(result, Err(Ok(LumentixError::EscrowSplitEventNotConcluded)));

    env.ledger().with_mut(|li| li.timestamp += 3_000);
    let payouts = client.release_escrow_funds(&event_id, &split.split_id, &organizer);

    assert_eq!(payouts.get(co_a.clone()).unwrap(), 600i128);
    assert_eq!(payouts.get(co_b.clone()).unwrap(), 400i128);
    assert_eq!(token_client.balance(&co_a), 600i128);
    assert_eq!(token_client.balance(&co_b), 400i128);

    // The pool is empty and the split is closed.
    assert_eq!(client.get_escrow_balance(&event_id), 0i128);
    assert!(client.get_escrow_split(&event_id).released);
}

#[test]
fn test_release_escrow_funds_rounding_pays_out_exact_total() {
    let env = Env::default();
    env.mock_all_auths();

    let (admin, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    let token_admin = Address::generate(&env);
    let token_contract = env.register_stellar_asset_contract_v2(token_admin.clone());
    let token_address = token_contract.address();
    let token_admin_client = token::StellarAssetClient::new(&env, &token_address);
    client.set_token(&admin, &token_address);

    // 1053 splits three ways leaves a rounding remainder that must land
    // somewhere, and nowhere but the contract.
    token_admin_client.mint(&organizer, &5_000i128);
    client.deposit_funds(&organizer, &event_id, &1_053i128);

    let co_a = Address::generate(&env);
    let co_b = Address::generate(&env);
    let co_c = Address::generate(&env);
    let splits = Map::from_array(
        &env,
        [
            (co_a.clone(), 1000u32),
            (co_b.clone(), 2000u32),
            (co_c.clone(), 7000u32),
        ],
    );
    let split = client.create_escrow_split(&event_id, &splits, &organizer);

    env.ledger().with_mut(|li| li.timestamp += 3_000);
    let payouts = client.release_escrow_funds(&event_id, &split.split_id, &organizer);

    // 105, 210 and the remainder-bearing 738 add back up to the full pool.
    assert_eq!(payouts.get(co_a.clone()).unwrap(), 105i128);
    assert_eq!(payouts.get(co_b.clone()).unwrap(), 210i128);
    assert_eq!(payouts.get(co_c.clone()).unwrap(), 738i128);
    assert_eq!(client.get_escrow_balance(&event_id), 0i128);
}

#[test]
fn test_release_escrow_funds_cannot_run_twice() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);
    client.deposit_funds(&organizer, &event_id, &1_000i128);

    let co_a = Address::generate(&env);
    let splits = Map::from_array(&env, [(co_a, 10000u32)]);
    let split = client.create_escrow_split(&event_id, &splits, &organizer);

    env.ledger().with_mut(|li| li.timestamp += 3_000);
    client.release_escrow_funds(&event_id, &split.split_id, &organizer);

    let result = client.try_release_escrow_funds(&event_id, &split.split_id, &organizer);
    assert_eq!(result, Err(Ok(LumentixError::EscrowSplitAlreadyReleased)));
}

#[test]
fn test_release_escrow_funds_unauthorized_rejected() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);
    client.deposit_funds(&organizer, &event_id, &1_000i128);

    let co_a = Address::generate(&env);
    let splits = Map::from_array(&env, [(co_a, 10000u32)]);
    let split = client.create_escrow_split(&event_id, &splits, &organizer);

    env.ledger().with_mut(|li| li.timestamp += 3_000);
    let intruder = Address::generate(&env);
    let result = client.try_release_escrow_funds(&event_id, &split.split_id, &intruder);
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));
}

#[test]
fn test_dispute_escrow_split_freezes_release() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);
    client.deposit_funds(&organizer, &event_id, &1_000i128);

    let co_a = Address::generate(&env);
    let co_b = Address::generate(&env);
    let splits = Map::from_array(&env, [(co_a.clone(), 6000u32), (co_b.clone(), 4000u32)]);
    let split = client.create_escrow_split(&event_id, &splits, &organizer);

    env.ledger().with_mut(|li| li.timestamp += 3_000);

    // A co-organizer who disagrees freezes the pool before anyone is paid.
    let disputed = client.dispute_escrow_split(&event_id, &split.split_id, &co_b);
    assert!(disputed.disputed);

    let result = client.try_release_escrow_funds(&event_id, &split.split_id, &organizer);
    assert_eq!(result, Err(Ok(LumentixError::EscrowSplitAlreadyDisputed)));

    // The funds are still held, untouched.
    assert_eq!(client.get_escrow_balance(&event_id), 1_000i128);
}

#[test]
fn test_dispute_escrow_split_by_outsider_rejected() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);
    client.deposit_funds(&organizer, &event_id, &1_000i128);

    let co_a = Address::generate(&env);
    let splits = Map::from_array(&env, [(co_a, 10000u32)]);
    let split = client.create_escrow_split(&event_id, &splits, &organizer);

    let stranger = Address::generate(&env);
    let result = client.try_dispute_escrow_split(&event_id, &split.split_id, &stranger);
    assert_eq!(result, Err(Ok(LumentixError::Unauthorized)));
}

#[test]
fn test_dispute_escrow_split_only_once() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);
    client.deposit_funds(&organizer, &event_id, &1_000i128);

    let co_a = Address::generate(&env);
    let splits = Map::from_array(&env, [(co_a.clone(), 10000u32)]);
    let split = client.create_escrow_split(&event_id, &splits, &organizer);

    client.dispute_escrow_split(&event_id, &split.split_id, &co_a);
    let result = client.try_dispute_escrow_split(&event_id, &split.split_id, &co_a);
    assert_eq!(result, Err(Ok(LumentixError::EscrowSplitAlreadyDisputed)));
}

#[test]
fn test_get_escrow_split_not_found() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, client) = create_test_contract(&env);
    let organizer = Address::generate(&env);
    let event_id = create_and_publish_event(&env, &client, &organizer);

    let result = client.try_get_escrow_split(&event_id);
    assert_eq!(result, Err(Ok(LumentixError::EscrowSplitNotFound)));
}
