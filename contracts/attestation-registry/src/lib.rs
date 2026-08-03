#![no_std]
use soroban_sdk::{contract, contracterror, contractimpl, contracttype, Address, Env, Symbol};

/// Ledger-close time on Stellar is ~5s, so ~17,280 ledgers/day.
/// Bump TTL whenever an attestation has less than ~30 days left...
const TTL_THRESHOLD: u32 = 518_400;
/// ...and extend it out to ~180 days, the practical ceiling most
/// network configs allow for a single bump. See ARCHITECTURE.md §3.3.
const TTL_EXTEND_TO: u32 = 3_110_400;

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    /// (issuer, subject, credential) -> Attestation
    Attestation(Address, Address, Symbol),
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Attestation {
    pub issued_at_ledger: u32,
    pub revoked: bool,
    pub revoked_at_ledger: Option<u32>,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Status {
    Valid,
    Revoked,
    NonExistent,
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    /// `revoke` was called for an (issuer, subject, credential) triple
    /// that was never issued.
    NotFound = 1,
}

#[contract]
pub struct AttestationRegistry;

#[contractimpl]
impl AttestationRegistry {
    /// Issuer attests that `subject` holds `credential`. Requires the
    /// issuer's own signature. Re-issuing an existing (issuer, subject,
    /// credential) triple overwrites it and clears any prior revocation —
    /// there is deliberately no separate "un-revoke" entry point, an
    /// issuer re-attests by issuing again.
    ///
    /// There is no transfer/approve counterpart to this function anywhere
    /// in the contract: the attestation is a fact about `subject`, not an
    /// asset `subject` can move. See ARCHITECTURE.md §3.1.
    pub fn issue(env: Env, issuer: Address, subject: Address, credential: Symbol) {
        issuer.require_auth();

        let key = DataKey::Attestation(issuer, subject, credential);
        let record = Attestation {
            issued_at_ledger: env.ledger().sequence(),
            revoked: false,
            revoked_at_ledger: None,
        };
        env.storage().persistent().set(&key, &record);
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
    }

    /// Issuer revokes a previously issued attestation, immediately and
    /// unilaterally. Requires the *same* issuer's signature as the
    /// original `issue` call. Idempotent: revoking an already-revoked
    /// attestation succeeds without changing its `revoked_at_ledger`.
    /// Revoking an attestation that was never issued is a caller error
    /// and returns `Error::NotFound` rather than silently succeeding.
    pub fn revoke(
        env: Env,
        issuer: Address,
        subject: Address,
        credential: Symbol,
    ) -> Result<(), Error> {
        issuer.require_auth();

        let key = DataKey::Attestation(issuer, subject, credential);
        let mut record: Attestation = env
            .storage()
            .persistent()
            .get(&key)
            .ok_or(Error::NotFound)?;

        if !record.revoked {
            record.revoked = true;
            record.revoked_at_ledger = Some(env.ledger().sequence());
            env.storage().persistent().set(&key, &record);
        }
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);

        Ok(())
    }

    /// Anyone may verify anyone: no auth required. Returns exactly one of
    /// `Valid`, `Revoked`, or `NonExistent` — see ARCHITECTURE.md §3.4 for
    /// why this is a three-way status and not a boolean.
    pub fn get_status(env: Env, issuer: Address, subject: Address, credential: Symbol) -> Status {
        let key = DataKey::Attestation(issuer, subject, credential);
        match env.storage().persistent().get::<DataKey, Attestation>(&key) {
            Some(record) if record.revoked => Status::Revoked,
            Some(_) => Status::Valid,
            None => Status::NonExistent,
        }
    }
}

mod test;
