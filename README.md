# Soroban Attestation Registry

A lightweight, well-documented Soroban primitive for issuing, verifying, and
instantly revoking soulbound (non-transferable) on-chain attestations.

Read [PRD.md](./PRD.md) for the problem and scope, and
[ARCHITECTURE.md](./ARCHITECTURE.md) for the technical design and Soroban
integration details. This README is about running and reproducing the
project.

## Status: Phase 1

Phase 1 delivers a working issue → revoke → verify lifecycle, deployed and
demonstrated on Stellar **testnet** (not mainnet — see PRD.md §4). Later
phases are tracked as [GitHub issues](../../issues), not built yet.

## Live testnet deployment

| | |
|---|---|
| Contract ID | `CAHQAAGID72DAI4CTHYDXH5V5LWNFMY2D5JNLX4UAQ74LQFHIGE4S7BH` |
| Network | Stellar Testnet |
| Issuer used in the demo below (`ein-issuer`) | `GCU2CXB5BYFDV3JFF3XAN53QPJ4QOWYGRNVJI4GKXDDDEKCUBZNDPJE5` |
| Subject used in the demo below (`demo-holder`) | `GARRXMR6TATO6HIHDYUA4BL2BMEQIJELY4MP2C63Q4NKXI7X2WMV4UAX` |

Live state on this deployment right now, which you can verify yourself with
the commands in "Verify a badge" below:

- `(ein-issuer, demo-holder, community_partner)` → **Valid**
- `(ein-issuer, demo-holder, verified_safe_space)` → **Revoked** (issued, then
  revoked, to demonstrate the full lifecycle)
- Any other `(issuer, subject, credential)` triple → **NonExistent**

## Repository layout

```
contracts/attestation-registry/   the Soroban contract (issue / revoke / get_status)
cli/verifier/                     the verifier CLI (attestation-verify)
PRD.md                            problem, users, v1 scope, explicit non-goals
ARCHITECTURE.md                   tech stack, Soroban integration, soulbound design
```

## Prerequisites

- [Rust](https://www.rust-lang.org/tools/install) (stable) with the
  `wasm32v1-none` target: `rustup target add wasm32v1-none`
- [`stellar-cli`](https://developers.stellar.org/docs/tools/cli/install-cli)
  v27+ (`stellar --version`)

## Build and test the contract

```sh
cargo test --workspace          # unit tests (fast, no network)
stellar contract build          # produces contracts/attestation-registry's .wasm
```

## Reproducing the testnet deployment yourself

You don't need to redeploy to use the demo above, but to deploy your own
instance and run the full lifecycle end-to-end:

```sh
# 1. Create and fund two testnet identities: one issuer, one subject.
stellar keys generate my-issuer --network testnet --fund
stellar keys generate my-subject --network testnet --fund

# 2. Build and deploy.
stellar contract build
stellar contract deploy \
  --wasm target/wasm32v1-none/release/attestation_registry.wasm \
  --source-account my-issuer \
  --network testnet \
  --alias my-attestation-registry

ISSUER=$(stellar keys address my-issuer)
SUBJECT=$(stellar keys address my-subject)

# 3. Issue a badge. Requires the issuer's signature.
stellar contract invoke \
  --id my-attestation-registry --source-account my-issuer --network testnet \
  -- issue --issuer "$ISSUER" --subject "$SUBJECT" --credential verified_safe_space

# 4. Verify it's valid (read-only, no signature required to succeed against
#    the contract — any funded-or-not identity works as --source-account).
stellar contract invoke \
  --id my-attestation-registry --source-account my-subject --network testnet --send=no \
  -- get_status --issuer "$ISSUER" --subject "$SUBJECT" --credential verified_safe_space
# => "Valid"

# 5. Revoke it. Requires the *same issuer's* signature — the subject cannot
#    revoke, un-revoke, or transfer it.
stellar contract invoke \
  --id my-attestation-registry --source-account my-issuer --network testnet \
  -- revoke --issuer "$ISSUER" --subject "$SUBJECT" --credential verified_safe_space

# 6. Verify again.
stellar contract invoke \
  --id my-attestation-registry --source-account my-subject --network testnet --send=no \
  -- get_status --issuer "$ISSUER" --subject "$SUBJECT" --credential verified_safe_space
# => "Revoked"
```

## Verify a badge with the CLI

The verifier CLI (`attestation-verify`) wraps the read-only invocation above
into a single command with a clear valid/revoked/nonexistent report and
scriptable exit codes (`0` valid, `1` revoked, `2` nonexistent, `3` error).
See ARCHITECTURE.md §4 for why it's a thin wrapper over `stellar-cli` rather
than a from-scratch RPC client.

```sh
cargo build -p attestation-verify --release
BIN=./target/release/attestation-verify

# You need any stellar-cli identity to act as the query's source account.
# It does not need to be funded and does not need to be the issuer or
# subject — verification requires no signature and costs no fee.
stellar keys generate my-verifier --network testnet

$BIN \
  --contract-id CAHQAAGID72DAI4CTHYDXH5V5LWNFMY2D5JNLX4UAQ74LQFHIGE4S7BH \
  --issuer GCU2CXB5BYFDV3JFF3XAN53QPJ4QOWYGRNVJI4GKXDDDEKCUBZNDPJE5 \
  --subject GARRXMR6TATO6HIHDYUA4BL2BMEQIJELY4MP2C63Q4NKXI7X2WMV4UAX \
  --credential community_partner \
  --network testnet \
  --source-account my-verifier
# => VALID: ...
# => exit code 0

$BIN \
  --contract-id CAHQAAGID72DAI4CTHYDXH5V5LWNFMY2D5JNLX4UAQ74LQFHIGE4S7BH \
  --issuer GCU2CXB5BYFDV3JFF3XAN53QPJ4QOWYGRNVJI4GKXDDDEKCUBZNDPJE5 \
  --subject GARRXMR6TATO6HIHDYUA4BL2BMEQIJELY4MP2C63Q4NKXI7X2WMV4UAX \
  --credential verified_safe_space \
  --network testnet \
  --source-account my-verifier
# => REVOKED: ...
# => exit code 1
```

## Contributing

This project is being submitted to the Stellar Wave Program. Phase 2+ work
is tracked as [GitHub issues](../../issues) with explicit scope, acceptance
criteria, and a complexity tier — see the issue list for what's available to
pick up.

## License

Apache-2.0 — see [LICENSE](./LICENSE).

## JSON output

Pass `--json` to `attestation-verify` for a single-line JSON object on stdout:

```bash
attestation-verify --json \
  --contract-id ... --issuer G... --subject G... \
  --credential verified_safe_space --source-account ...
```

Example success payload:

```json
{"status":"Valid","issuer":"G...","subject":"G...","credential":"verified_safe_space"}
```

On failures, `{"error":"..."}` is written to stderr when `--json` is set. Exit codes stay 0/1/2/3.
