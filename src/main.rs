mod decoder;
mod simulation;

use anyhow::{Context, Result, anyhow};
use clap::{Parser, Subcommand};
use decoder::{diagnose_failure, find_failing_program, parse_instruction_error};
use reqwest::Client;
use serde::Serialize;
use serde_json::{Value, json};
use simulation::{TokenBalanceChange, token_balance_changes};
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

const DEFAULT_RPC_URL: &str = "https://api.mainnet-beta.solana.com";
const LAMPORTS_PER_SOL: u64 = 1_000_000_000;
const MAX_LOG_LINES: usize = 24;

#[derive(Parser)]
#[command(
    version,
    about = "Explain Solana transaction status, fees, and SOL fee readiness."
)]
struct Cli {
    /// Solana JSON-RPC URL. Can also be set with SOLANA_RPC_URL.
    #[arg(long, env = "SOLANA_RPC_URL", global = true, default_value = DEFAULT_RPC_URL)]
    rpc_url: String,

    /// Additional trusted RPC URLs to try when an endpoint has no history or is unavailable.
    #[arg(
        long = "fallback-rpc-url",
        env = "SOLANA_FALLBACK_RPC_URLS",
        value_delimiter = ',',
        global = true
    )]
    fallback_rpc_urls: Vec<String>,

    /// Print a machine-readable JSON report.
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Inspect a transaction signature using the selected RPC provider.
    Inspect {
        /// Base58 transaction signature.
        signature: String,
    },
    /// Check an address's SOL balance for paying network fees.
    Balance {
        /// Base58 wallet or fee-payer address.
        address: String,
    },
    /// Simulate an unsigned or signed base64 transaction without broadcasting it.
    Simulate {
        /// Base64 serialized transaction. Use --file for large transactions.
        #[arg(
            value_name = "BASE64_TRANSACTION",
            required_unless_present = "file",
            conflicts_with = "file"
        )]
        transaction_base64: Option<String>,
        /// Read the base64 transaction from a file, or use '-' to read standard input.
        #[arg(
            long,
            value_name = "PATH",
            required_unless_present = "transaction_base64"
        )]
        file: Option<String>,
    },
}

struct RpcClient {
    endpoints: Vec<String>,
    http: Client,
    request_id: AtomicU64,
}

impl RpcClient {
    fn new(primary: String, fallbacks: Vec<String>) -> Result<Self> {
        let http = Client::builder()
            .timeout(Duration::from_secs(25))
            .build()
            .context("could not initialize HTTP client")?;
        let mut endpoints = vec![primary];
        for endpoint in fallbacks {
            let endpoint = endpoint.trim().to_owned();
            if !endpoint.is_empty() && !endpoints.contains(&endpoint) {
                endpoints.push(endpoint);
            }
        }
        Ok(Self {
            endpoints,
            http,
            request_id: AtomicU64::new(1),
        })
    }

    async fn call(&self, method: &str, params: Value) -> Result<Value> {
        self.call_matching(method, params, |_| true).await
    }

    async fn call_matching<F>(&self, method: &str, params: Value, accept: F) -> Result<Value>
    where
        F: Fn(&Value) -> bool,
    {
        let mut saw_nonmatching_response = false;
        let mut last_error = None;
        for endpoint in &self.endpoints {
            match self.call_endpoint(endpoint, method, params.clone()).await {
                Ok(value) if accept(&value) => return Ok(value),
                Ok(_) => saw_nonmatching_response = true,
                Err(error) => last_error = Some(error),
            }
        }
        if saw_nonmatching_response && last_error.is_none() {
            return Ok(Value::Null);
        }
        if let Some(error) = last_error {
            return Err(error);
        }
        Ok(Value::Null)
    }

    async fn call_endpoint(&self, endpoint: &str, method: &str, params: Value) -> Result<Value> {
        let id = self.request_id.fetch_add(1, Ordering::Relaxed);
        let response = self
            .http
            .post(endpoint)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": id,
                "method": method,
                "params": params,
            }))
            .send()
            .await
            .map_err(|_| anyhow!("could not reach the selected RPC endpoint"))?;

        if !response.status().is_success() {
            return Err(anyhow!("RPC endpoint returned HTTP {}", response.status()));
        }

        let body: Value = response
            .json()
            .await
            .map_err(|_| anyhow!("RPC endpoint returned invalid JSON"))?;
        if let Some(error) = body.get("error") {
            let code = error.get("code").and_then(Value::as_i64);
            let message = error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("unspecified JSON-RPC error");
            return Err(match code {
                Some(code) => anyhow!("RPC error {code}: {message}"),
                None => anyhow!("RPC error: {message}"),
            });
        }

        body.get("result")
            .cloned()
            .ok_or_else(|| anyhow!("RPC response did not contain a result"))
    }
}

#[derive(Serialize)]
struct TransactionReport {
    signature: String,
    outcome: &'static str,
    confirmation_status: Option<String>,
    slot: Option<u64>,
    fee_lamports: Option<u64>,
    fee_sol: Option<String>,
    fee_payer: Option<String>,
    instruction_index: Option<u64>,
    failing_program: Option<String>,
    raw_error: Option<Value>,
    diagnosis: String,
    fee_note: Option<String>,
    next_step: String,
    log_excerpt: Vec<String>,
    logs_truncated: bool,
}

#[derive(Serialize)]
struct BalanceReport {
    address: String,
    balance_lamports: u64,
    balance_sol: String,
    fee_readiness: &'static str,
    explanation: String,
}

#[derive(Serialize)]
struct SimulationReport {
    outcome: &'static str,
    slot: Option<u64>,
    estimated_fee_lamports: Option<u64>,
    estimated_fee_sol: Option<String>,
    units_consumed: Option<u64>,
    instruction_index: Option<u64>,
    failing_program: Option<String>,
    raw_error: Option<Value>,
    diagnosis: String,
    fee_note: String,
    next_step: String,
    token_balance_changes: Vec<TokenBalanceChange>,
    log_excerpt: Vec<String>,
    logs_truncated: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let rpc = RpcClient::new(cli.rpc_url, cli.fallback_rpc_urls)?;

    match cli.command {
        Command::Inspect { signature } => {
            let report = inspect(&rpc, signature).await?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                print_transaction_report(&report);
            }
        }
        Command::Balance { address } => {
            let report = balance(&rpc, address).await?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                print_balance_report(&report);
            }
        }
        Command::Simulate {
            transaction_base64,
            file,
        } => {
            let transaction = read_simulation_input(transaction_base64, file)?;
            let report = simulate(&rpc, transaction).await?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                print_simulation_report(&report);
            }
        }
    }

    Ok(())
}

async fn inspect(rpc: &RpcClient, signature: String) -> Result<TransactionReport> {
    let transaction = rpc
        .call_matching(
            "getTransaction",
            json!([
                signature,
                {
                    "encoding": "json",
                    "commitment": "confirmed",
                    "maxSupportedTransactionVersion": 1
                }
            ]),
            |response| !response.is_null(),
        )
        .await?;

    if transaction.is_null() {
        return signature_status(rpc, signature).await;
    }

    let slot = transaction.get("slot").and_then(Value::as_u64);
    let meta = transaction.get("meta");
    let Some(meta) = meta.filter(|value| !value.is_null()) else {
        return Ok(TransactionReport {
            signature,
            outcome: "status_only",
            confirmation_status: Some("confirmed".to_owned()),
            slot,
            fee_lamports: None,
            fee_sol: None,
            fee_payer: None,
            instruction_index: None,
            failing_program: None,
            raw_error: None,
            diagnosis: "The RPC returned a transaction but no execution metadata, so its fee and outcome cannot be confirmed from this response.".to_owned(),
            fee_note: None,
            next_step: "Try an archive-capable RPC provider or inspect the signature in the wallet's explorer.".to_owned(),
            log_excerpt: Vec::new(),
            logs_truncated: false,
        });
    };

    let raw_error = meta.get("err").filter(|error| !error.is_null()).cloned();
    let logs = meta
        .get("logMessages")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let fee_lamports = meta.get("fee").and_then(Value::as_u64);
    let fee_payer = extract_fee_payer(&transaction);
    let (instruction_index, error_kind) = raw_error
        .as_ref()
        .map(parse_instruction_error)
        .unwrap_or((None, None));
    let failing_program = find_failing_program(&logs);
    let (outcome, diagnosis, next_step) = match raw_error.as_ref() {
        None => (
            "confirmed_success",
            "The transaction completed successfully according to the RPC record.".to_owned(),
            "If the expected asset is not visible, check the destination account and the wallet's token view.".to_owned(),
        ),
        Some(error) => {
            let (diagnosis, next_step) = diagnose_failure(
                error,
                &logs,
                error_kind.as_deref(),
                failing_program.as_deref(),
            );
            ("confirmed_failure", diagnosis, next_step)
        }
    };
    let fee_note = raw_error.as_ref().map(|_| {
        "This transaction was included and failed during execution. Solana retained the recorded network fee even though ordinary state changes were rolled back.".to_owned()
    });

    let log_excerpt = logs
        .iter()
        .rev()
        .take(MAX_LOG_LINES)
        .cloned()
        .collect::<Vec<_>>();
    let mut log_excerpt = log_excerpt;
    log_excerpt.reverse();

    Ok(TransactionReport {
        signature,
        outcome,
        confirmation_status: Some("confirmed".to_owned()),
        slot,
        fee_lamports,
        fee_sol: fee_lamports.map(format_sol),
        fee_payer,
        instruction_index,
        failing_program,
        raw_error,
        diagnosis,
        fee_note,
        next_step,
        logs_truncated: logs.len() > MAX_LOG_LINES,
        log_excerpt,
    })
}

async fn signature_status(rpc: &RpcClient, signature: String) -> Result<TransactionReport> {
    let response = rpc
        .call_matching(
            "getSignatureStatuses",
            json!([[signature], { "searchTransactionHistory": true }]),
            |response| {
                response
                    .pointer("/value/0")
                    .is_some_and(|status| !status.is_null())
            },
        )
        .await?;
    let status = response
        .get("value")
        .and_then(Value::as_array)
        .and_then(|items| items.first())
        .filter(|value| !value.is_null());

    let Some(status) = status else {
        return Ok(TransactionReport {
            signature,
            outcome: "not_found_by_rpc",
            confirmation_status: None,
            slot: None,
            fee_lamports: None,
            fee_sol: None,
            fee_payer: None,
            instruction_index: None,
            failing_program: None,
            raw_error: None,
            diagnosis: "No configured RPC endpoint returned a transaction status. That can mean it was never broadcast, has not landed, or is outside the providers' retained history.".to_owned(),
            fee_note: None,
            next_step: "Do not infer that funds moved or did not move from this result alone. Check the sending wallet, then try a history-capable RPC or explorer.".to_owned(),
            log_excerpt: Vec::new(),
            logs_truncated: false,
        });
    };

    let confirmation_status = status
        .get("confirmationStatus")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let slot = status.get("slot").and_then(Value::as_u64);
    let raw_error = status.get("err").filter(|error| !error.is_null()).cloned();
    let (outcome, diagnosis, next_step) = match raw_error.as_ref() {
        Some(error) => (
            "status_only_failure",
            format!("The RPC reports an execution error, but did not return transaction metadata or the fee amount. Raw status error: {}", error),
            "Try an archive-capable RPC or inspect this signature in an explorer to retrieve the fee and instruction logs.".to_owned(),
        ),
        None => (
            "status_only",
            "The RPC has a signature status but no transaction details, so this result does not include the fee or instruction logs.".to_owned(),
            "Try an archive-capable RPC provider or inspect the signature in an explorer.".to_owned(),
        ),
    };
    let fee_note = raw_error.as_ref().map(|_| {
        "The RPC reports an execution error, but transaction metadata was unavailable, so the fee amount cannot be confirmed here.".to_owned()
    });

    Ok(TransactionReport {
        signature,
        outcome,
        confirmation_status,
        slot,
        fee_lamports: None,
        fee_sol: None,
        fee_payer: None,
        instruction_index: None,
        failing_program: None,
        raw_error,
        diagnosis,
        fee_note,
        next_step,
        log_excerpt: Vec::new(),
        logs_truncated: false,
    })
}

async fn balance(rpc: &RpcClient, address: String) -> Result<BalanceReport> {
    let response = rpc
        .call(
            "getBalance",
            json!([address, { "commitment": "confirmed" }]),
        )
        .await?;
    let lamports = response
        .get("value")
        .and_then(Value::as_u64)
        .ok_or_else(|| anyhow!("RPC response did not contain a lamport balance"))?;
    let (fee_readiness, explanation) = if lamports == 0 {
        (
            "no_sol",
            "This address has no SOL. SPL tokens cannot pay Solana network fees, so a transaction needs a fee payer with SOL or an app that sponsors the fee.".to_owned(),
        )
    } else {
        (
            "has_sol",
            "This address has SOL available, but the exact fee depends on the transaction and its fee settings. SPL tokens cannot pay the network fee.".to_owned(),
        )
    };

    Ok(BalanceReport {
        address,
        balance_lamports: lamports,
        balance_sol: format_sol(lamports),
        fee_readiness,
        explanation,
    })
}

fn read_simulation_input(inline: Option<String>, file: Option<String>) -> Result<String> {
    let raw = if let Some(path) = file {
        if path == "-" {
            let mut input = String::new();
            std::io::stdin()
                .read_to_string(&mut input)
                .context("could not read base64 transaction from standard input")?;
            input
        } else {
            std::fs::read_to_string(PathBuf::from(&path))
                .with_context(|| format!("could not read transaction file: {path}"))?
        }
    } else {
        inline.ok_or_else(|| anyhow!("provide a base64 transaction or --file"))?
    };
    let normalized = raw.split_whitespace().collect::<String>();
    if normalized.is_empty() {
        return Err(anyhow!("transaction input is empty"));
    }
    Ok(normalized)
}

async fn simulate(rpc: &RpcClient, transaction_base64: String) -> Result<SimulationReport> {
    let response = rpc
        .call(
            "simulateTransaction",
            json!([
                transaction_base64,
                {
                    "encoding": "base64",
                    "commitment": "confirmed",
                    "sigVerify": false,
                    "replaceRecentBlockhash": true,
                    "innerInstructions": true
                }
            ]),
        )
        .await?;
    let value = response
        .get("value")
        .ok_or_else(|| anyhow!("RPC simulation response did not contain a value"))?;
    let raw_error = value.get("err").filter(|error| !error.is_null()).cloned();
    let logs = value
        .get("logs")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let (instruction_index, error_kind) = raw_error
        .as_ref()
        .map(parse_instruction_error)
        .unwrap_or((None, None));
    let failing_program = find_failing_program(&logs);
    let (outcome, diagnosis, next_step) = match raw_error.as_ref() {
        Some(error) => {
            let (diagnosis, next_step) = diagnose_failure(
                error,
                &logs,
                error_kind.as_deref(),
                failing_program.as_deref(),
            );
            ("simulation_failure", diagnosis, next_step)
        }
        None => (
            "simulation_success",
            "The RPC simulation completed without an execution error at this state snapshot.".to_owned(),
            "Review the token changes, recipient, and transaction limits before signing. A later execution can differ if on-chain state changes.".to_owned(),
        ),
    };
    let estimated_fee_lamports = value.get("fee").and_then(Value::as_u64);
    let token_changes = if raw_error.is_none() {
        token_balance_changes(
            value.get("preTokenBalances"),
            value.get("postTokenBalances"),
        )
    } else {
        Vec::new()
    };
    let (log_excerpt, logs_truncated) = log_excerpt(&logs);

    Ok(SimulationReport {
        outcome,
        slot: response.pointer("/context/slot").and_then(Value::as_u64),
        estimated_fee_lamports,
        estimated_fee_sol: estimated_fee_lamports.map(format_sol),
        units_consumed: value.get("unitsConsumed").and_then(Value::as_u64),
        instruction_index,
        failing_program,
        raw_error,
        diagnosis,
        fee_note: "This was a dry run: the simulation request did not sign, submit, or charge a transaction. The fee shown is an RPC estimate only.".to_owned(),
        next_step,
        token_balance_changes: token_changes,
        log_excerpt,
        logs_truncated,
    })
}

fn log_excerpt(logs: &[String]) -> (Vec<String>, bool) {
    let mut excerpt = logs
        .iter()
        .rev()
        .take(MAX_LOG_LINES)
        .cloned()
        .collect::<Vec<_>>();
    excerpt.reverse();
    (excerpt, logs.len() > MAX_LOG_LINES)
}

fn format_sol(lamports: u64) -> String {
    format!(
        "{}.{:09}",
        lamports / LAMPORTS_PER_SOL,
        lamports % LAMPORTS_PER_SOL
    )
}

fn extract_fee_payer(transaction: &Value) -> Option<String> {
    transaction
        .pointer("/transaction/message/accountKeys/0")
        .and_then(|key| {
            key.as_str()
                .or_else(|| key.get("pubkey").and_then(Value::as_str))
        })
        .map(str::to_owned)
}

fn print_transaction_report(report: &TransactionReport) {
    println!("Lamport Lens — transaction report");
    println!("Signature: {}", report.signature);
    println!("Outcome: {}", report.outcome.replace('_', " "));
    if let Some(status) = &report.confirmation_status {
        println!("Confirmation: {status}");
    }
    if let Some(slot) = report.slot {
        println!("Slot: {slot}");
    }
    match (report.fee_lamports, &report.fee_sol) {
        (Some(lamports), Some(sol)) => println!("Network fee: {sol} SOL ({lamports} lamports)"),
        _ => println!("Network fee: unavailable from this RPC response"),
    }
    if let Some(payer) = &report.fee_payer {
        println!("Fee payer: {payer}");
    }
    if let Some(index) = report.instruction_index {
        println!("Failing instruction: {index}");
    }
    if let Some(program) = &report.failing_program {
        println!("Failing program: {program}");
    }
    println!("\nWhat this means: {}", report.diagnosis);
    if let Some(fee_note) = &report.fee_note {
        println!("Fee note: {fee_note}");
    }
    println!("Next step: {}", report.next_step);
    if !report.log_excerpt.is_empty() {
        println!("\nRecent program logs:");
        for line in &report.log_excerpt {
            println!("  {line}");
        }
        if report.logs_truncated {
            println!("  … older log lines omitted");
        }
    }
}

fn print_balance_report(report: &BalanceReport) {
    println!("Lamport Lens — fee readiness");
    println!("Address: {}", report.address);
    println!(
        "SOL balance: {} SOL ({} lamports)",
        report.balance_sol, report.balance_lamports
    );
    println!("Status: {}", report.fee_readiness.replace('_', " "));
    println!("{}", report.explanation);
}

fn print_simulation_report(report: &SimulationReport) {
    println!("Lamport Lens — transaction simulation");
    println!("Outcome: {}", report.outcome.replace('_', " "));
    if let Some(slot) = report.slot {
        println!("State slot: {slot}");
    }
    match (report.estimated_fee_lamports, &report.estimated_fee_sol) {
        (Some(lamports), Some(sol)) => {
            println!("Estimated fee: {sol} SOL ({lamports} lamports; not charged)")
        }
        _ => println!("Estimated fee: unavailable"),
    }
    if let Some(units) = report.units_consumed {
        println!("Compute units: {units}");
    }
    if let Some(index) = report.instruction_index {
        println!("Failing instruction: {index}");
    }
    if let Some(program) = &report.failing_program {
        println!("Failing program: {program}");
    }
    println!("\nWhat this means: {}", report.diagnosis);
    println!("Fee note: {}", report.fee_note);
    if !report.token_balance_changes.is_empty() {
        println!("\nSimulated token balance changes:");
        for change in &report.token_balance_changes {
            let owner = change.owner.as_deref().unwrap_or("owner unavailable");
            println!(
                "  {} {} (account {}): {}",
                change.delta_ui, change.mint, change.account_index, owner
            );
        }
    } else if report.outcome == "simulation_success" {
        println!("Token balance changes: unavailable from this RPC response");
    }
    println!("Next step: {}", report.next_step);
    if !report.log_excerpt.is_empty() {
        println!("\nRecent program logs:");
        for line in &report.log_excerpt {
            println!("  {line}");
        }
        if report.logs_truncated {
            println!("  … older log lines omitted");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::extract_fee_payer;
    use serde_json::json;

    #[test]
    fn extracts_fee_payer_from_json_and_parsed_account_keys() {
        let json_keys = json!({
            "transaction": {"message": {"accountKeys": ["fee-payer", "program"]}}
        });
        let parsed_keys = json!({
            "transaction": {"message": {"accountKeys": [{"pubkey": "fee-payer"}]}}
        });

        assert_eq!(extract_fee_payer(&json_keys).as_deref(), Some("fee-payer"));
        assert_eq!(
            extract_fee_payer(&parsed_keys).as_deref(),
            Some("fee-payer")
        );
    }
}
