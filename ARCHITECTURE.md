# Architecture

## 1. Tech Stack

| Layer | Choice | Why |
|---|---|---|
| Contract | Rust + `soroban-sdk` | The only supported language for Soroban contracts. |
| Toolchain | `stellar-cli` (formerly `soroban-cli`) | Official build/deploy/invoke tooling; also used as the verifier CLI's transport (see §4). |
| Verifier CLI | Rust binary (`clap` for args) | Same language as the contract, one toolchain for the whole repo, compiles to a single portable binary. |
| Network | Stellar Testnet (Soroban RPC) | v1 scope is explicitly testnet-only (see PRD §4). |
| Workspace | Cargo workspace, two members | Keeps contract and CLI independently versionable while sharing a lockfile and CI. |

No JS/TS, no database, no server component. This is a contract plus a thin
CLI — the whole point is that integrators can read the entire codebase in
one sitting.

## 2. Integration with Stellar / Soroban

```
 issuer wallet                 stellar-cli / RPC                Soroban RPC (testnet)
 (ein-issuer)  ── sign tx ──▶  builds + submits  ──────────▶   simulates, applies to ledger
                                                                      │
                                                                      ▼
                                                          contract instance storage
                                                          (persistent LedgerEntry per
                                                           issuer+subject+credential)
                                                                      ▲
                                                                      │  read-only simulate
 verifier CLI  ── get_status ─▶  stellar-cli invoke --send=no ───────┘
```

- **Deployment**: `stellar contract build` produces the `.wasm`; `stellar
  contract deploy` uploads it and instantiates a contract with a unique
  contract ID on testnet. That ID is the only coordinate a verifier needs
  (plus the issuer's address and the credential name) — there is no registry
  of registries, no indexer, no off-chain database. All state lives in the
  contract instance's own Soroban storage.
- **Auth**: `issue` and `revoke` both require the *issuer's* signature via
  `Address::require_auth()`. Soroban resolves this either against the
  transaction's source-account signature (when the issuer submits directly)
  or an explicit signed auth entry (when a third party submits on the
  issuer's behalf, e.g. a relayer paying fees). v1 uses the simple case:
  the issuer's own key signs and submits.
- **Reads**: `get_status` is called via `stellar contract invoke --send=no`,
  which simulates the invocation against current ledger state and returns
  the result without submitting a transaction. No fee, no signature from the
  querying party required for the call to succeed against the *contract* —
  `stellar-cli` still needs a `--source-account` to build the simulation
  envelope, but that account does not need to be the issuer or subject and
  pays nothing.
- **RPC endpoint**: standard public Soroban RPC for testnet
  (`https://soroban-testnet.stellar.org`), configured as the `testnet`
  network alias in `stellar-cli` — no custom infrastructure required to run
  or verify this project.

## 3. Soulbound Design

### 3.1 Non-transferability

Enforced by omission, not by a flag. The contract exposes exactly three
mutating/reading entry points — `issue`, `revoke`, `get_status` — and none of
them accept a "new owner" argument or move a record between addresses.
There is no `transfer`, `approve`, or `allowance` function anywhere in the
contract. An attestation is a fact recorded *about* `(issuer, subject,
credential)`; it is not a token instance any address can be said to "hold"
and hand off. The only way a subject's attestation status changes is the
issuing address calling `revoke` (or re-calling `issue`) — the subject has no
write path over their own record at all.

### 3.2 Revocation mechanism

Revocation is a same-issuer-only state flip, not a delete:

```rust
struct Attestation {
    issued_at_ledger: u32,
    revoked: bool,
    revoked_at_ledger: Option<u32>,
}
```

`revoke` requires `issuer.require_auth()` — the exact issuer address that
created the attestation, cryptographically, not merely "an issuer." It sets
`revoked = true` and records the ledger sequence. It does **not** delete the
storage entry. This distinction matters for verification semantics (§3.4):
deleting on revoke would make `Revoked` and `NonExistent` indistinguishable
to a verifier, destroying exactly the signal ("this was vetted, then
un-vetted") that the primary use case (EIN's safe-space network) depends on
for its safety story — a provider that loses vetted status should show as
revoked, an audit trail, not silently vanish as if it had never been vetted.

Revocation is unilateral and immediate: no timelock, no subject
confirmation, no multisig requirement. The next `get_status` call, in the
next ledger, reflects it. This is a deliberate v1 trust model — the issuer is
fully trusted to revoke correctly. Guarding against issuer key compromise or
misuse (rotation, delegation, multisig-issuer) is out of scope for v1 and
tracked as Phase 2+ issues.

### 3.3 Storage & TTL

Attestation records use **persistent** storage (not `instance` or
`temporary`): they need to outlive the contract-instance's own TTL budget and
survive independently of how often the contract itself is invoked, which is
exactly what Soroban's persistent storage tier is for.

The bug this project exists to prevent others from writing: treating
Soroban's storage TTL as background infrastructure you don't need to think
about. Every persistent `LedgerEntry` has a `live_until_ledger`; once passed,
the entry becomes eligible for archival and, if evicted, is no longer
readable without an explicit `RestoreFootprint` operation before it's
touched again. A soulbound-attestation contract that never bumps TTL will,
months after issuance, silently make `Valid` badges unreadable — which in a
safe-space-verification context is indistinguishable from "revoked" to a
naive caller, exactly the failure mode this registry is meant to make
impossible to stumble into by accident.

Mitigation in v1:

- Both `issue` and `revoke` call `extend_ttl` on the attestation's storage
  key every time they run, resetting its `live_until_ledger` forward.
- Constants (`TTL_THRESHOLD`, `TTL_EXTEND_TO`, in `contracts/attestation-registry/src/lib.rs`)
  are set conservatively (bump when under ~30 days remaining, extend out to
  ~180 days — the practical ceiling network configs allow) and documented
  inline with the ledger-close-time assumption they're based on, so a future
  maintainer changing network parameters knows exactly what to recompute.
- What v1 does **not** solve: an attestation nobody touches for the full TTL
  window (no re-issue, no revoke, no explicit keeper transaction) can still
  reach eviction eligibility. There is no on-chain scheduler in Soroban to
  self-renew unattended. A keeper/cron job that periodically calls a
  cheap "touch"/renew path is a real operational requirement for a
  production deployment and is tracked as a Phase 2+ issue rather than
  silently assumed away.

### 3.4 Verification semantics

`get_status(issuer, subject, credential) -> Status` where `Status` is
`Valid | Revoked | NonExistent`. This three-way split — not a boolean — is
the whole point: a verifier app needs to render "this provider was never
vetted" differently from "this provider was vetted and then removed," and a
naive boolean or delete-on-revoke design collapses that distinction.

`get_status` takes no auth — anyone can verify anyone, which is required for
the primary use case (a community member checking a provider before a visit,
with no account of their own).

## 4. Repository Structure

```
soroban-attestation-registry/
├── Cargo.toml                       # workspace root
├── contracts/
│   └── attestation-registry/
│       ├── Cargo.toml
│       └── src/
│           ├── lib.rs                # contract: issue / revoke / get_status
│           └── test.rs               # unit tests via soroban-sdk testutils
├── cli/
│   └── verifier/
│       ├── Cargo.toml
│       └── src/
│           └── main.rs               # verifier CLI
├── PRD.md
├── ARCHITECTURE.md
├── README.md
├── LICENSE
├── .env.example
└── .gitignore
```

### Issuer / verifier roles

- **Issuer**: any Stellar address. Not a role granted by the contract — the
  contract is multi-issuer and permissionless by design (see PRD §3, "no
  global admin"). Trust is established off-chain (a verifier app choosing
  which issuer address(es) to check against — e.g. "does EIN's known address
  vouch for this wallet") and is intentionally outside this contract's
  concern. This is what makes the contract reusable across unrelated trust
  networks without modification.
- **Subject**: the address being attested about. Has no write path at all
  (§3.1).
- **Verifier**: anyone, using the CLI (or, in later phases, an SDK/widget)
  against the public `get_status` entry point.

### CLI design (v1)

The v1 verifier CLI is a thin Rust wrapper around
`stellar contract invoke --send=no`, not a from-scratch RPC/XDR client. This
is a deliberate scope decision: `stellar-cli` already implements correct,
maintained transaction-building, simulation, and XDR encoding/decoding
against Soroban RPC. Reimplementing that from scratch for v1 would spend the
project's limited initial effort re-solving an already-solved problem
instead of the actual subject (issue/revoke/verify lifecycle design).

The CLI's job is to:

1. Accept `--contract-id`, `--issuer`, `--subject`, `--credential`,
   `--network` (defaults to `testnet`).
2. Shell out to `stellar contract invoke ... -- get_status --issuer <G...>
   --subject <G...> --credential <sym>` with `--send=no`.
3. Parse the result and print a clear, human-readable line (`VALID`,
   `REVOKED`, `NONEXISTENT`) plus distinct process exit codes (`0`, `1`,
   `2`) so it's scriptable in CI/app backends.
4. Surface `stellar-cli`/RPC failures (bad contract ID, unfunded/missing
   source account, network unreachable) as clear CLI errors rather than
   raw subprocess output.

Because the CLI's actual verification logic is "ask the contract," it stays
correct automatically as the contract evolves — there's no separate copy of
the issue/revoke/verify rules to keep in sync. The tradeoff — a runtime
dependency on `stellar-cli` being installed — is called out explicitly in
the README, and a standalone-SDK (no `stellar-cli` dependency, direct RPC)
is tracked as a Phase 2+ issue for teams that want to embed verification
without shelling out to another binary.
