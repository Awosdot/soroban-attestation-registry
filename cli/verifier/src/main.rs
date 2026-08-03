//! Verifier CLI for the Soroban Attestation Registry.
//!
//! Wraps `stellar contract invoke --send=no` (see ARCHITECTURE.md §4 for why
//! v1 shells out rather than talking to RPC directly) and reports one of
//! three exit codes so it's scriptable:
//!
//!   0 -> VALID        the attestation exists and has not been revoked
//!   1 -> REVOKED       the attestation existed but was revoked by its issuer
//!   2 -> NONEXISTENT   no such (issuer, subject, credential) was ever issued
//!   3 -> ERROR         couldn't reach the network, bad contract id, etc.

use clap::Parser;
use std::process::{exit, Command};

/// Check whether a wallet holds a valid, non-revoked attestation from an issuer.
#[derive(Parser, Debug)]
#[command(name = "attestation-verify", version, about)]
struct Args {
    /// Contract ID (or configured alias) of the deployed attestation registry.
    #[arg(long)]
    contract_id: String,

    /// Issuer's Stellar address (G...).
    #[arg(long)]
    issuer: String,

    /// Subject's Stellar address (G...) — the wallet being checked.
    #[arg(long)]
    subject: String,

    /// Credential name, e.g. "verified_safe_space". Must match Soroban's
    /// Symbol charset: letters, digits, and underscores, 32 characters max.
    #[arg(long)]
    credential: String,

    /// Network to query: testnet, futurenet, mainnet, or local. Must match
    /// a network already configured in stellar-cli (`stellar network ls`).
    #[arg(long, default_value = "testnet")]
    network: String,

    /// Any stellar-cli identity to use as the simulation's source account.
    /// It does not need to be the issuer or subject, and does not need to
    /// be funded — `get_status` requires no auth and costs no fee. See
    /// README.md for how to create one with `stellar keys generate`.
    #[arg(long)]
    source_account: String,
}

fn validate_address(label: &str, address: &str) {
    if address.len() != 56 || !address.starts_with('G') {
        eprintln!(
            "error: --{label} '{address}' doesn't look like a Stellar public address (expected 56 chars, starting with 'G')"
        );
        exit(3);
    }
}

fn validate_credential(credential: &str) {
    let valid = !credential.is_empty()
        && credential.len() <= 32
        && credential
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !valid {
        eprintln!(
            "error: --credential '{credential}' is not a valid Soroban Symbol (letters, digits, underscores only, max 32 characters)"
        );
        exit(3);
    }
}

fn main() {
    let args = Args::parse();

    validate_address("issuer", &args.issuer);
    validate_address("subject", &args.subject);
    validate_credential(&args.credential);

    let output = Command::new("stellar")
        .args([
            "contract",
            "invoke",
            "--id",
            &args.contract_id,
            "--source-account",
            &args.source_account,
            "--network",
            &args.network,
            "--send=no",
            "--",
            "get_status",
            "--issuer",
            &args.issuer,
            "--subject",
            &args.subject,
            "--credential",
            &args.credential,
        ])
        .output();

    let output = match output {
        Ok(output) => output,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            eprintln!(
                "error: couldn't find the `stellar` CLI on PATH. Install it first: https://developers.stellar.org/docs/tools/cli/install-cli"
            );
            exit(3);
        }
        Err(e) => {
            eprintln!("error: failed to run `stellar contract invoke`: {e}");
            exit(3);
        }
    };

    if !output.status.success() {
        eprintln!(
            "error: stellar-cli reported a failure:\n{}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
        exit(3);
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let status: String = match serde_json::from_str(stdout.trim()) {
        Ok(s) => s,
        Err(_) => {
            eprintln!("error: couldn't parse stellar-cli output as a status:\n{stdout}");
            exit(3);
        }
    };

    match status.as_str() {
        "Valid" => {
            println!("VALID: {} attests {} holds '{}'", args.issuer, args.subject, args.credential);
            exit(0);
        }
        "Revoked" => {
            println!(
                "REVOKED: {} previously attested {} held '{}', but revoked it",
                args.issuer, args.subject, args.credential
            );
            exit(1);
        }
        "NonExistent" => {
            println!(
                "NONEXISTENT: {} has never attested {} holds '{}'",
                args.issuer, args.subject, args.credential
            );
            exit(2);
        }
        other => {
            eprintln!("error: unrecognized status from contract: {other}");
            exit(3);
        }
    }
}
