# Product Requirements Document

## Product: Soroban Attestation Registry

### 1. Problem

Trust-network applications — vetted-provider directories, credential systems,
membership/certification programs — need a way to say "this on-chain address
is currently endorsed by this issuer" and to have that claim be:

- **Non-transferable.** The endorsement is tied to the entity that earned it,
  not a tradeable asset. A vetted clinic's badge should not be sellable to an
  unvetted one.
- **Revocable, instantly and unilaterally.** Trust is not static. An issuer
  must be able to pull an endorsement the moment it's no longer warranted,
  without waiting on the holder's cooperation or a multi-party process.
- **Verifiable without a public list.** The naive version of this problem —
  "publish a list of approved addresses" — creates a static, scrapeable,
  screenshot-able artifact. In adversarial contexts (see 2.1), that artifact
  becomes a targeting list for the people and organizations it was meant to
  protect. Verification needs to be a live, per-query on-chain check, not a
  downloadable directory.

Soroban has soulbound-token examples, but nearly all of them treat minting as
the interesting problem and revocation as an afterthought (a single
`burn`-style call, if present at all). None ship a documented, TTL-aware
issue → revoke → verify lifecycle as a reusable primitive. Anyone who needs
this today rebuilds it from scratch, including the parts that are easy to get
subtly wrong (storage TTL expiry silently deleting valid attestations,
transfer paths left open, revocation checks that can be bypassed by reading
stale state).

### 2. Target Users

**2.1 Primary: community organizations running vetted-provider networks in
contexts where public disclosure creates risk.**

Concretely: EIN, a queer-rights NGO operating in Nigeria, vets clinics,
lawyers, and allied businesses willing to serve LGBTQ+ community members
safely. A static public list of "safe space" providers is precisely the
artifact that would let a hostile actor identify and target both the
providers and the people who visit them. This user needs the vetting result
to be checkable on demand, by anyone with the app, without that check itself
constituting a publishable directory.

**2.2 Secondary: developers needing revocable, non-transferable on-chain
credentials without building attestation logic from scratch.**

E.g., teams building professional certification systems, DAO membership
credentials, KYC-adjacent allowlists, or any "issuer says X about wallet Y,
and can take it back" pattern. This user wants a drop-in contract and a
verifier they can integrate (CLI or SDK) rather than a whitepaper describing
how they might build one.

**2.3 Tertiary: Stellar Wave Program contributors.**

Developers looking for a well-scoped Soroban project to contribute to as an
onboarding path into Stellar development. They need issues with clear scope,
concrete acceptance criteria, and a codebase small enough to read in full
before their first PR.

### 3. Core Scope for v1 (Phase 1)

v1 must be a genuinely working demonstration of the full lifecycle on
Stellar testnet, not a skeleton:

- **Issuer-scoped attestations.** Any Stellar address can act as an issuer.
  There is no global admin or single trusted authority baked into the
  contract — trust is rooted in "did *this specific issuer* attest to
  this," which the verifier checks explicitly (issuer address is always a
  required input, never implicit).
- **Issue.** An issuer calls a contract function to attest that a given
  subject address holds a named credential (e.g. `"verified-safe-space"`).
  This requires the issuer's authorization (`require_auth`). One attestation
  per (issuer, subject, credential-type) — re-issuing overwrites/refreshes
  it rather than creating duplicates.
- **Non-transferability.** There is no transfer function, no approve/allowance
  mechanism, and no path by which a subject can move an attestation to
  another address. The attestation is a fact recorded about an address, not
  an asset the address owns.
- **Revoke.** The *same issuer* who issued an attestation can revoke it at
  any time, unilaterally, without the subject's cooperation. Revocation is
  effective immediately for the next verification query — there is no grace
  period, no timelock, no subject veto.
- **TTL-aware storage.** Attestations use Soroban's persistent storage with
  explicit TTL extension on issue/revoke. Storage-expiry (archival) is
  treated as a first-class state the verifier must be able to distinguish
  from "revoked" and from "never issued" — because on Soroban, an expired
  persistent entry is not the same as a positively-revoked one, and a
  reference implementation that conflates them is exactly the kind of bug
  this project exists to prevent others from writing.
- **Verify.** A read-only contract call that, given `(issuer, subject,
  credential-type)`, returns one of: `Valid`, `Revoked`, `NonExistent`. This
  is the function any external verifier (CLI, app, another contract) calls.
- **Verifier CLI.** A standalone command-line tool that takes an issuer
  address, a subject address, and a credential type, queries the contract on
  a given network (testnet at minimum), and reports the result in
  human-readable form with distinct, scriptable exit codes.
- **Deployed and demonstrated on Stellar testnet.** Real contract ID, real
  transactions, real issuer and subject keypairs — not just passing unit
  tests.

### 4. Explicitly Out of Scope (v1)

These are real, valuable extensions — tracked as Phase 2+ issues, not built
now:

- **Delegated / sub-issuer authorization.** An issuer authorizing another
  address to issue on its behalf (e.g. EIN authorizing a regional partner).
  v1 has flat, single-level issuer trust only.
- **Expiry-based (TTL) auto-revocation as a *policy* concept** — i.e. an
  attestation that is issued with a caller-specified expiration timestamp
  and treated as invalid after it passes, distinct from Soroban storage TTL
  mechanics (which v1 does handle, per §3). v1's `verify` does not evaluate
  issuer-supplied expiry timestamps.
- **Batch verification** (checking N subjects against one issuer in a single
  call).
- **Web-based verifier widget / frontend.** v1 ships a CLI only.
- **Issuer-rotation guidance/tooling** (what happens when the issuing
  org's signing key changes).
- **On-chain issuer registry / issuer metadata** (names, logos, categories).
  v1 issuers are bare Stellar addresses with no on-chain profile.
- **Multiple credential schemas beyond a simple string/symbol credential
  type.** No structured claims, no attached metadata/evidence payloads.
- **Governance, staking, or economic mechanisms of any kind.**
- **Mainnet deployment.** v1 targets testnet only; mainnet is a explicit,
  separate future decision requiring its own security review.

### 5. Success Criteria for Phase 1

- Contract deployed on Stellar testnet with a public contract ID.
- One issuer identity issues a non-transferable attestation to one subject
  identity, on testnet, via a real signed transaction.
- The issuer revokes it via a real signed transaction.
- The verifier CLI correctly reports `Valid` before revocation, `Revoked`
  after, and `NonExistent` for a subject/issuer pair that was never issued
  to — all against live testnet state, not mocks.
- README documents how to reproduce all of the above from a clean checkout.
