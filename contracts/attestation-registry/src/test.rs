#![cfg(test)]

use super::*;
use soroban_sdk::testutils::Address as _;
use soroban_sdk::Env;

fn setup() -> (
    Env,
    AttestationRegistryClient<'static>,
    Address,
    Address,
    Symbol,
) {
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register(AttestationRegistry, ());
    let client = AttestationRegistryClient::new(&env, &contract_id);

    let issuer = Address::generate(&env);
    let subject = Address::generate(&env);
    let credential = Symbol::new(&env, "verified_safe_space");

    (env, client, issuer, subject, credential)
}

#[test]
fn unissued_attestation_is_non_existent() {
    let (_env, client, issuer, subject, credential) = setup();
    assert_eq!(
        client.get_status(&issuer, &subject, &credential),
        Status::NonExistent
    );
}

#[test]
fn issue_then_verify_is_valid() {
    let (_env, client, issuer, subject, credential) = setup();
    client.issue(&issuer, &subject, &credential);
    assert_eq!(
        client.get_status(&issuer, &subject, &credential),
        Status::Valid
    );
}

#[test]
fn revoke_then_verify_is_revoked() {
    let (_env, client, issuer, subject, credential) = setup();
    client.issue(&issuer, &subject, &credential);
    client.revoke(&issuer, &subject, &credential);
    assert_eq!(
        client.get_status(&issuer, &subject, &credential),
        Status::Revoked
    );
}

#[test]
fn revoke_is_idempotent() {
    let (_env, client, issuer, subject, credential) = setup();
    client.issue(&issuer, &subject, &credential);
    client.revoke(&issuer, &subject, &credential);
    client.revoke(&issuer, &subject, &credential);
    assert_eq!(
        client.get_status(&issuer, &subject, &credential),
        Status::Revoked
    );
}

#[test]
fn revoking_unissued_attestation_errors() {
    let (_env, client, issuer, subject, credential) = setup();
    let result = client.try_revoke(&issuer, &subject, &credential);
    assert_eq!(result, Err(Ok(Error::NotFound)));
}

#[test]
fn reissuing_clears_prior_revocation() {
    let (_env, client, issuer, subject, credential) = setup();
    client.issue(&issuer, &subject, &credential);
    client.revoke(&issuer, &subject, &credential);
    client.issue(&issuer, &subject, &credential);
    assert_eq!(
        client.get_status(&issuer, &subject, &credential),
        Status::Valid
    );
}

#[test]
fn different_issuers_are_independent_for_same_subject() {
    let (env, client, issuer, subject, credential) = setup();
    let other_issuer = Address::generate(&env);

    client.issue(&issuer, &subject, &credential);
    client.revoke(&issuer, &subject, &credential);

    // A different issuer's attestation about the same subject/credential
    // is a wholly separate record.
    assert_eq!(
        client.get_status(&other_issuer, &subject, &credential),
        Status::NonExistent
    );
    client.issue(&other_issuer, &subject, &credential);
    assert_eq!(
        client.get_status(&other_issuer, &subject, &credential),
        Status::Valid
    );
    assert_eq!(
        client.get_status(&issuer, &subject, &credential),
        Status::Revoked
    );
}

#[test]
fn issue_requires_issuer_auth() {
    let (env, client, issuer, subject, credential) = setup();
    client.issue(&issuer, &subject, &credential);

    let auths = env.auths();
    assert_eq!(auths.len(), 1);
    assert_eq!(auths[0].0, issuer);
}

#[test]
fn revoke_requires_issuer_auth_not_subject() {
    let (env, client, issuer, subject, credential) = setup();
    client.issue(&issuer, &subject, &credential);
    client.revoke(&issuer, &subject, &credential);

    let auths = env.auths();
    assert_eq!(auths.len(), 1);
    assert_eq!(auths[0].0, issuer);
}
