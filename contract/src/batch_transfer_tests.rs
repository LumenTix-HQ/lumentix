#![allow(warnings)]
//! Gap tests for batch ticket transfers for group bookings (#1819):
//! `batch_transfer_tickets`, `batch_transfer_to_recipients`, and the
//! shared `validate_batch_recipients` / event emission paths. The basic
//! happy paths, unowned-ticket atomicity, length mismatch and self-recipient
//! cases live in `test.rs`.

extern crate std;

use crate::error::LumentixError;
use crate::lumentix_contract::{LumentixContract, LumentixContractClient, MAX_BATCH_TRANSFER_SIZE};
use crate::types::EventStatus;
use soroban_sdk::{
    testutils::{Address as _, Events, Ledger},
    xdr, Address, Env, String, Vec,
};

const NOW: u64 = 1_000;

fn setup(env: &Env) -> (Address, LumentixContractClient<'_>) {
    env.mock_all_auths();
    env.ledger().with_mut(|li| li.timestamp = NOW);
    let contract_id = env.register(LumentixContract, ());
    let client = LumentixContractClient::new(env, &contract_id);
    let admin = Address::generate(env);
    client.initialize(&admin);
    (admin, client)
}

fn publish_event(env: &Env, client: &LumentixContractClient, organizer: &Address) -> u64 {
    let event_id = client.create_event(
        organizer,
        &String::from_str(env, "Group Night"),
        &String::from_str(env, "Desc"),
        &String::from_str(env, "Venue"),
        &(NOW + 10_000),
        &(NOW + 20_000),
        &100i128,
        &50u32,
    );
    client.update_event_status(&event_id, &EventStatus::Published, organizer);
    event_id
}

/// Buy `count` tickets for `buyer`, in chunks under the batch-mint limit.
fn buy(
    env: &Env,
    client: &LumentixContractClient,
    event_id: u64,
    buyer: &Address,
    count: u32,
) -> Vec<u64> {
    let mut ids = Vec::new(env);
    let mut left = count;
    while left > 0 {
        let chunk = if left > 10 { 10 } else { left };
        for id in client
            .batch_purchase_tickets(&event_id, &chunk, buyer)
            .iter()
        {
            ids.push_back(id);
        }
        left -= chunk;
    }
    ids
}

fn repeat(env: &Env, to: &Address, n: u32) -> Vec<Address> {
    let mut v = Vec::new(env);
    for _ in 0..n {
        v.push_back(to.clone());
    }
    v
}

/// Topic symbols of every event the last invocation emitted, in order.
fn topics(env: &Env) -> std::vec::Vec<std::vec::Vec<u8>> {
    let mut out = std::vec::Vec::new();
    for e in env.events().all().events().iter() {
        if let xdr::ContractEventBody::V0(body) = &e.body {
            if let xdr::ScVal::Symbol(sym) = &body.topics[0] {
                out.push(sym.as_slice().to_vec());
            }
        }
    }
    out
}

fn assert_all_owned_by(client: &LumentixContractClient, ids: &Vec<u64>, owner: &Address) {
    for id in ids.iter() {
        assert_eq!(client.get_ticket_info(&id).owner, *owner);
    }
}

#[test]
fn empty_batch_is_rejected() {
    let env = Env::default();
    let (_admin, client) = setup(&env);
    let from = Address::generate(&env);
    let to = Address::generate(&env);

    let empty: Vec<u64> = Vec::new(&env);
    assert_eq!(
        client.try_batch_transfer_tickets(&empty, &to, &from),
        Err(Ok(LumentixError::InvalidAmount))
    );
    assert_eq!(
        client.try_batch_transfer_to_recipients(&empty, &Vec::new(&env), &from),
        Err(Ok(LumentixError::InvalidAmount))
    );
}

#[test]
fn duplicate_ticket_id_in_batch_is_rejected_without_partial_transfer() {
    let env = Env::default();
    let (_admin, client) = setup(&env);
    let organizer = Address::generate(&env);
    let booker = Address::generate(&env);
    let guest_a = Address::generate(&env);
    let guest_b = Address::generate(&env);
    let event_id = publish_event(&env, &client, &organizer);
    let owned = buy(&env, &client, event_id, &booker, 2);

    let first = owned.get(0).unwrap();
    let mut ids = Vec::new(&env);
    ids.push_back(first);
    ids.push_back(owned.get(1).unwrap());
    ids.push_back(first);

    assert_eq!(
        client.try_batch_transfer_tickets(&ids, &guest_a, &booker),
        Err(Ok(LumentixError::InvalidAmount))
    );

    // Same ticket to two different guests must not be possible either.
    let mut recipients = Vec::new(&env);
    recipients.push_back(guest_a.clone());
    recipients.push_back(guest_a.clone());
    recipients.push_back(guest_b.clone());
    assert_eq!(
        client.try_batch_transfer_to_recipients(&ids, &recipients, &booker),
        Err(Ok(LumentixError::InvalidAmount))
    );

    assert_all_owned_by(&client, &owned, &booker);
}

#[test]
fn batch_at_max_size_succeeds() {
    let env = Env::default();
    let (_admin, client) = setup(&env);
    let organizer = Address::generate(&env);
    let booker = Address::generate(&env);
    let guest = Address::generate(&env);
    let event_id = publish_event(&env, &client, &organizer);
    let ids = buy(&env, &client, event_id, &booker, MAX_BATCH_TRANSFER_SIZE);

    client.batch_transfer_tickets(&ids, &guest, &booker);

    assert_all_owned_by(&client, &ids, &guest);
}

#[test]
fn batch_over_max_size_is_rejected_by_both_entrypoints() {
    let env = Env::default();
    let (_admin, client) = setup(&env);
    let organizer = Address::generate(&env);
    let booker = Address::generate(&env);
    let guest = Address::generate(&env);
    let event_id = publish_event(&env, &client, &organizer);
    let ids = buy(
        &env,
        &client,
        event_id,
        &booker,
        MAX_BATCH_TRANSFER_SIZE + 1,
    );

    assert_eq!(
        client.try_batch_transfer_tickets(&ids, &guest, &booker),
        Err(Ok(LumentixError::BatchTransferLimitExceeded))
    );
    let recipients = repeat(&env, &guest, MAX_BATCH_TRANSFER_SIZE + 1);
    assert_eq!(
        client.try_batch_transfer_to_recipients(&ids, &recipients, &booker),
        Err(Ok(LumentixError::BatchTransferLimitExceeded))
    );

    assert_all_owned_by(&client, &ids, &booker);
}

#[test]
fn batch_transfer_to_self_is_rejected() {
    let env = Env::default();
    let (_admin, client) = setup(&env);
    let organizer = Address::generate(&env);
    let booker = Address::generate(&env);
    let event_id = publish_event(&env, &client, &organizer);
    let ids = buy(&env, &client, event_id, &booker, 2);

    assert_eq!(
        client.try_batch_transfer_tickets(&ids, &booker, &booker),
        Err(Ok(LumentixError::InvalidAddress))
    );
}

#[test]
fn used_ticket_in_batch_rejects_whole_batch() {
    let env = Env::default();
    let (_admin, client) = setup(&env);
    let organizer = Address::generate(&env);
    let booker = Address::generate(&env);
    let guest = Address::generate(&env);
    let event_id = publish_event(&env, &client, &organizer);
    let ids = buy(&env, &client, event_id, &booker, 3);

    client.use_ticket(&ids.get(2).unwrap(), &organizer);

    assert_eq!(
        client.try_batch_transfer_tickets(&ids, &guest, &booker),
        Err(Ok(LumentixError::TicketAlreadyUsed))
    );
    let recipients = repeat(&env, &guest, 3);
    assert_eq!(
        client.try_batch_transfer_to_recipients(&ids, &recipients, &booker),
        Err(Ok(LumentixError::TicketAlreadyUsed))
    );
    assert_all_owned_by(&client, &ids, &booker);
}

#[test]
fn revoked_ticket_in_batch_rejects_whole_batch() {
    let env = Env::default();
    let (admin, client) = setup(&env);
    let organizer = Address::generate(&env);
    let booker = Address::generate(&env);
    let guest = Address::generate(&env);
    let event_id = publish_event(&env, &client, &organizer);
    let ids = buy(&env, &client, event_id, &booker, 3);

    client.revoke_ticket(&admin, &ids.get(1).unwrap());

    assert_eq!(
        client.try_batch_transfer_tickets(&ids, &guest, &booker),
        Err(Ok(LumentixError::RevokedTicket))
    );
    assert_all_owned_by(&client, &ids, &booker);
}

#[test]
fn cancelled_event_blocks_batch_transfer_like_single_transfer() {
    let env = Env::default();
    let (_admin, client) = setup(&env);
    let organizer = Address::generate(&env);
    let booker = Address::generate(&env);
    let guest = Address::generate(&env);
    let event_id = publish_event(&env, &client, &organizer);
    let ids = buy(&env, &client, event_id, &booker, 2);

    client.cancel_event(&organizer, &event_id);

    let single = client.try_transfer_ticket(&ids.get(0).unwrap(), &booker, &guest);
    let batch = client.try_batch_transfer_tickets(&ids, &guest, &booker);
    assert_eq!(single, Err(Ok(LumentixError::InvalidStatusTransition)));
    assert_eq!(batch, single);
    assert_all_owned_by(&client, &ids, &booker);
}

#[test]
fn transfer_blackout_blocks_batch_transfer_like_single_transfer() {
    let env = Env::default();
    let (_admin, client) = setup(&env);
    let organizer = Address::generate(&env);
    let booker = Address::generate(&env);
    let guest = Address::generate(&env);
    let event_id = publish_event(&env, &client, &organizer);
    let ids = buy(&env, &client, event_id, &booker, 2);

    client.set_transfer_blackout(&organizer, &event_id, &(NOW - 1), &(NOW + 100));

    let single = client.try_transfer_ticket(&ids.get(0).unwrap(), &booker, &guest);
    assert_eq!(single, Err(Ok(LumentixError::TransferBlackoutActive)));
    assert_eq!(
        client.try_batch_transfer_tickets(&ids, &guest, &booker),
        Err(Ok(LumentixError::TransferBlackoutActive))
    );
    let recipients = repeat(&env, &guest, 2);
    assert_eq!(
        client.try_batch_transfer_to_recipients(&ids, &recipients, &booker),
        Err(Ok(LumentixError::TransferBlackoutActive))
    );
    assert_all_owned_by(&client, &ids, &booker);
}

#[test]
fn tickets_from_different_events_can_share_a_batch() {
    let env = Env::default();
    let (_admin, client) = setup(&env);
    let organizer = Address::generate(&env);
    let booker = Address::generate(&env);
    let guest_a = Address::generate(&env);
    let guest_b = Address::generate(&env);
    let event_a = publish_event(&env, &client, &organizer);
    let event_b = publish_event(&env, &client, &organizer);
    let a = client.purchase_ticket(&booker, &event_a, &100i128);
    let b = client.purchase_ticket(&booker, &event_b, &100i128);

    let mut ids = Vec::new(&env);
    ids.push_back(a);
    ids.push_back(b);
    let mut recipients = Vec::new(&env);
    recipients.push_back(guest_a.clone());
    recipients.push_back(guest_b.clone());

    client.batch_transfer_to_recipients(&ids, &recipients, &booker);

    assert_eq!(client.get_ticket_info(&a).owner, guest_a);
    assert_eq!(client.get_ticket_info(&b).owner, guest_b);
}

#[test]
fn batch_transfer_emits_one_event_per_ticket_and_one_batch_event() {
    let env = Env::default();
    let (_admin, client) = setup(&env);
    let organizer = Address::generate(&env);
    let booker = Address::generate(&env);
    let guest = Address::generate(&env);
    let event_id = publish_event(&env, &client, &organizer);
    let ids = buy(&env, &client, event_id, &booker, 3);

    client.batch_transfer_tickets(&ids, &guest, &booker);

    let t = topics(&env);
    assert_eq!(t.iter().filter(|s| s.as_slice() == b"tkttrans").count(), 3);
    assert_eq!(t.iter().filter(|s| s.as_slice() == b"batchtrn").count(), 1);
    assert_eq!(t.iter().filter(|s| s.as_slice() == b"batchdst").count(), 0);
}

#[test]
fn batch_to_recipients_emits_per_ticket_events_and_distribution_event() {
    let env = Env::default();
    let (_admin, client) = setup(&env);
    let organizer = Address::generate(&env);
    let booker = Address::generate(&env);
    let guest_a = Address::generate(&env);
    let guest_b = Address::generate(&env);
    let event_id = publish_event(&env, &client, &organizer);
    let ids = buy(&env, &client, event_id, &booker, 2);

    let mut recipients = Vec::new(&env);
    recipients.push_back(guest_a.clone());
    recipients.push_back(guest_b.clone());
    client.batch_transfer_to_recipients(&ids, &recipients, &booker);

    let t = topics(&env);
    assert_eq!(t.iter().filter(|s| s.as_slice() == b"tkttrans").count(), 2);
    assert_eq!(t.iter().filter(|s| s.as_slice() == b"batchdst").count(), 1);
    assert_eq!(t.iter().filter(|s| s.as_slice() == b"batchtrn").count(), 0);

    // The per-ticket provenance chain records the right hop for each guest.
    let history_a = client.get_ticket_transfer_history(&ids.get(0).unwrap());
    let history_b = client.get_ticket_transfer_history(&ids.get(1).unwrap());
    assert_eq!(history_a.len(), 1);
    assert_eq!(history_a.get(0).unwrap().to, guest_a);
    assert_eq!(history_b.get(0).unwrap().to, guest_b);
}

#[test]
fn batch_to_recipients_requires_sender_auth_only() {
    let env = Env::default();
    let (_admin, client) = setup(&env);
    let organizer = Address::generate(&env);
    let booker = Address::generate(&env);
    let guest_a = Address::generate(&env);
    let guest_b = Address::generate(&env);
    let event_id = publish_event(&env, &client, &organizer);
    let ids = buy(&env, &client, event_id, &booker, 2);

    let mut recipients = Vec::new(&env);
    recipients.push_back(guest_a);
    recipients.push_back(guest_b);
    client.batch_transfer_to_recipients(&ids, &recipients, &booker);

    let auths = env.auths();
    assert_eq!(auths.len(), 1);
    assert_eq!(auths.first().unwrap().0, booker);
}

#[test]
fn batch_transfer_without_sender_auth_fails() {
    let env = Env::default();
    let (_admin, client) = setup(&env);
    let organizer = Address::generate(&env);
    let booker = Address::generate(&env);
    let thief = Address::generate(&env);
    let event_id = publish_event(&env, &client, &organizer);
    let ids = buy(&env, &client, event_id, &booker, 2);

    // Drop the blanket auth mock: nobody has signed for `booker`.
    env.set_auths(&[]);
    assert!(client
        .try_batch_transfer_tickets(&ids, &thief, &booker)
        .is_err());

    env.mock_all_auths();
    assert_all_owned_by(&client, &ids, &booker);
}
