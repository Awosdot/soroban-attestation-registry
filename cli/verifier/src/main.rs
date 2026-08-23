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

    /// Emit a single-line JSON object instead of human-readable text.
    #[arg(long, default_value_t = false)]
    json: bool,
}


fn emit_error(json: bool, msg: impl AsRef<str>) -> ! {
    let msg = msg.as_ref();
    if json {
        eprintln!("{}", serde_json::json!({ "error": msg }));
    } else {
        eprintln!("error: {msg}");
    }
    exit(3);
}

fn emit_status(json: bool, status: &str, issuer: &str, subject: &str, credential: &str) -> ! {
    let code = match status {
        "Valid" => 0,
        "Revoked" => 1,
        "NonExistent" => 2,
        _ => 3,
    };
    if json {
        if code == 3 {
            eprintln!("{}", serde_json::json!({ "error": format!("unrecognized status from contract: {status}") }));
        } else {
            println!("{}", serde_json::json!({
                "status": status,
                "issuer": issuer,
                "subject": subject,
                "credential": credential,
            }));
        }
        exit(code);
    }
    match status {
        "Valid" => { println!("VALID: {issuer} attests {subject} holds '{credential}'"); exit(0); }
        "Revoked" => { println!("REVOKED: {issuer} previously attested {subject} held '{credential}', but revoked it"); exit(1); }
        "NonExistent" => { println!("NONEXISTENT: {issuer} has never attested {subject} holds '{credential}'"); exit(2); }
        other => { eprintln!("error: unrecognized status from contract: {other}"); exit(3); }
    }
}

fn main() {
    let args = Args::parse();

    let mut err: Option<String> = None;
    if args.issuer.len() != 56 || !args.issuer.starts_with('G') {
        err = Some(format!("--issuer '{}' doesn't look like a Stellar public address (expected 56 chars, starting with 'G')", args.issuer));
    } else if args.subject.len() != 56 || !args.subject.starts_with('G') {
        err = Some(format!("--subject '{}' doesn't look like a Stellar public address (expected 56 chars, starting with 'G')", args.subject));
    } else {
        let valid = !args.credential.is_empty()
            && args.credential.len() <= 32
            && args.credential.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !valid {
            err = Some(format!("--credential '{}' is not a valid Soroban Symbol (letters, digits, underscores only, max 32 characters)", args.credential));
        }
    }
    if let Some(msg) = err {
        emit_error(args.json, msg);
    }

    let output = Command::new("stellar")
        .args([
            "contract", "invoke", "--id", &args.contract_id,
            "--source-account", &args.source_account,
            "--network", &args.network, "--send=no", "--", "get_status",
            "--issuer", &args.issuer, "--subject", &args.subject,
            "--credential", &args.credential,
        ])
        .output();

    let output = match output {
        Ok(output) => output,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            emit_error(args.json, "couldn't find the `stellar` CLI on PATH. Install it first: https://developers.stellar.org/docs/tools/cli/install-cli");
        }
        Err(e) => emit_error(args.json, format!("failed to run `stellar contract invoke`: {e}")),
    };

    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
        emit_error(args.json, format!("stellar-cli reported a failure:
{detail}"));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let status: String = match serde_json::from_str(stdout.trim()) {
        Ok(s) => s,
        Err(_) => emit_error(args.json, format!("couldn't parse stellar-cli output as a status:
{stdout}")),
    };

    emit_status(args.json, status.as_str(), &args.issuer, &args.subject, &args.credential);
}
