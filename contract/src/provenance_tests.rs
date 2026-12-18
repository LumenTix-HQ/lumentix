//! Tests for ticket ownership provenance (#1837): `fetch_provenance_chain`.

use crate::error::LumentixError;
use crate::lumentix_contract::{LumentixContract, LumentixContractClient};
use crate::types::EventStatus;
use soroban_sdk::testutils::{Address as _, Ledger as _};
use soroban_sdk::{Address, Env, String};

const NOW: u64 = 100;

fn setup(env: &Env) -> (LumentixContractClient<'_>, u64) {
    env.mock_all_auths();
    env.ledger().with_mut(|li| li.timestamp = NOW);
    let contract_id = env.register(LumentixContract, ());
    let client = LumentixContractClient::new(env, &contract_id);
    client.initialize(&Address::generate(env));

    let organizer = Address::generate(env);
    let event_id = client.create_event(
        &organizer,
        &String::from_str(env, "Provenance Event"),
        &String::from_str(env, "Desc"),
        &String::from_str(env, "Venue"),
        &(NOW + 1_000),
        &(NOW + 2_000),
        &100i128,
        &50u32,
    );
    client.update_event_status(&event_id, &EventStatus::Published, &organizer);
    (client, event_id)
}

#[test]
fn untransferred_ticket_has_an_empty_continuous_chain() {
    let env = Env::default();
    let (client, event_id) = setup(&env);
    let alice = Address::generate(&env);
    let ticket_id = client.purchase_ticket(&alice, &event_id, &100i128);

    let chain = client.fetch_provenance_chain(&ticket_id);
    assert_eq!(chain.ticket_id, ticket_id);
    assert_eq!(chain.event_id, event_id);
    assert_eq!(chain.original_owner, alice);
    assert_eq!(chain.current_owner, alice);
    assert_eq!(chain.transfers.len(), 0);
    assert!(chain.is_continuous);
}

#[test]
fn resold_ticket_lists_every_hop_in_order() {
    let env = Env::default();
    let (client, event_id) = setup(&env);
    let (alice, bob, carol) = (
        Address::generate(&env),
        Address::generate(&env),
        Address::generate(&env),
    );
    let ticket_id = client.purchase_ticket(&alice, &event_id, &100i128);

    client.transfer_ticket(&ticket_id, &alice, &bob);
    env.ledger().with_mut(|li| li.timestamp = NOW + 10);
    client.transfer_ticket(&ticket_id, &bob, &carol);

    let chain = client.fetch_provenance_chain(&ticket_id);
    assert_eq!(chain.original_owner, alice);
    assert_eq!(chain.current_owner, carol);
    assert_eq!(chain.transfers.len(), 2);
    let first = chain.transfers.get(0).unwrap();
    let second = chain.transfers.get(1).unwrap();
    assert_eq!((first.from, first.to, first.timestamp), (alice, bob.clone(), NOW));
    assert_eq!((second.from, second.to, second.timestamp), (bob, carol, NOW + 10));
    assert!(chain.is_continuous);
}

#[test]
fn unrecorded_owner_change_breaks_the_chain() {
    let env = Env::default();
    let (client, event_id) = setup(&env);
    let (alice, bob) = (Address::generate(&env), Address::generate(&env));
    let ticket_id = client.purchase_ticket(&alice, &event_id, &100i128);
    client.transfer_ticket(&ticket_id, &alice, &bob);

    // Simulate a code path that moves the ticket without recording it.
    let mallory = Address::generate(&env);
    env.as_contract(&client.address, || {
        let mut ticket = crate::storage::get_ticket(&env, ticket_id).unwrap();
        ticket.owner = mallory.clone();
        crate::storage::set_ticket(&env, ticket_id, &ticket);
    });

    let chain = client.fetch_provenance_chain(&ticket_id);
    assert_eq!(chain.current_owner, mallory);
    assert!(!chain.is_continuous);
}

#[test]
fn unknown_ticket_is_not_found() {
    let env = Env::default();
    let (client, _) = setup(&env);
    assert_eq!(
        client.try_fetch_provenance_chain(&999u64),
        Err(Ok(LumentixError::TicketNotFound))
    );
}
