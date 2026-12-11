use anyhow::{Context, Result, anyhow};
use clap::{Parser, Subcommand};
use reqwest::Client;
use serde::Serialize;
use serde_json::{Value, json};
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
}

struct RpcClient {
    endpoint: String,
    http: Client,
    request_id: AtomicU64,
}

impl RpcClient {
    fn new(endpoint: String) -> Result<Self> {
        let http = Client::builder()
            .timeout(Duration::from_secs(25))
            .build()
            .context("could not initialize HTTP client")?;
        Ok(Self {
            endpoint,
            http,
            request_id: AtomicU64::new(1),
        })
    }

    async fn call(&self, method: &str, params: Value) -> Result<Value> {
        let id = self.request_id.fetch_add(1, Ordering::Relaxed);
        let response = self
            .http
            .post(&self.endpoint)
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

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let rpc = RpcClient::new(cli.rpc_url)?;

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
    }

    Ok(())
}

async fn inspect(rpc: &RpcClient, signature: String) -> Result<TransactionReport> {
    let transaction = rpc
        .call(
            "getTransaction",
            json!([
                signature,
                {
                    "encoding": "json",
                    "commitment": "confirmed",
                    "maxSupportedTransactionVersion": 1
                }
            ]),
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
    let fee_payer = transaction
        .pointer("transaction.message.accountKeys.0")
        .and_then(|key| {
            key.as_str()
                .or_else(|| key.get("pubkey").and_then(Value::as_str))
        })
        .map(str::to_owned);
    let (instruction_index, custom_error) = raw_error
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
            let (diagnosis, next_step) = diagnose_failure(error, &logs, custom_error.as_deref());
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
        .call(
            "getSignatureStatuses",
            json!([[signature], { "searchTransactionHistory": true }]),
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
            diagnosis: "This RPC did not return a transaction status. That can mean it was never broadcast, has not landed, or is outside this provider's retained history.".to_owned(),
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

fn parse_instruction_error(error: &Value) -> (Option<u64>, Option<String>) {
    let Some(values) = error.get("InstructionError").and_then(Value::as_array) else {
        return (None, None);
    };
    let index = values.first().and_then(Value::as_u64);
    let instruction_error = values.get(1);
    let custom = instruction_error
        .and_then(|value| value.get("Custom"))
        .and_then(Value::as_u64)
        .map(|code| code.to_string());
    let named = instruction_error
        .and_then(Value::as_object)
        .and_then(|object| object.keys().next())
        .filter(|name| name.as_str() != "Custom")
        .cloned();
    (index, custom.or(named))
}

fn find_failing_program(logs: &[String]) -> Option<String> {
    logs.iter().rev().find_map(|line| {
        let rest = line.strip_prefix("Program ")?;
        let (program, _) = rest.split_once(" failed:")?;
        Some(program.to_owned())
    })
}

fn diagnose_failure(error: &Value, logs: &[String], error_kind: Option<&str>) -> (String, String) {
    let evidence = format!("{} {}", error, logs.join(" ")).to_ascii_lowercase();
    if evidence.contains("slippage") || evidence.contains("minimum output") {
        return (
            "A program reported a slippage or minimum-output condition. The trade did not meet the price limit encoded in the transaction.".to_owned(),
            "Refresh the quote and review the minimum output before deciding whether to try again. Increasing slippage changes the price limit you accept.".to_owned(),
        );
    }
    if evidence.contains("insufficient funds") || evidence.contains("insufficient lamports") {
        return (
            "A program reported insufficient funds. The RPC error does not identify whether the missing amount was SOL or a token.".to_owned(),
            "Check the fee payer's SOL balance and the relevant token account balance before retrying.".to_owned(),
        );
    }
    if evidence.contains("accountnotfound")
        || evidence.contains("account not found")
        || evidence.contains("accountnotinitialized")
        || evidence.contains("account not initialized")
        || evidence.contains("invalidaccountdata")
    {
        return (
            "The transaction refers to an account that appears to be missing, uninitialized, or invalid.".to_owned(),
            "Check the token account and transaction route in the wallet or app that created this transaction.".to_owned(),
        );
    }
    if evidence.contains("computationalbudgetexceeded")
        || evidence.contains("compute budget exceeded")
        || evidence.contains("exceeded maximum number of instructions")
    {
        return (
            "The runtime or program reported that the transaction exceeded a compute or instruction limit.".to_owned(),
            "Rebuild the transaction through its wallet or app and check whether the route or instruction set has changed.".to_owned(),
        );
    }
    if let Some(code) = error_kind {
        if code.parse::<u64>().is_ok() {
            return (
                format!("A program returned custom error {code}. Custom error meanings are specific to the program and version; Lamport Lens cannot safely decode it without that program's error table."),
                "Use the failing program ID and raw logs to look up the matching program documentation or source version.".to_owned(),
            );
        }
        return (
            format!("The transaction failed with instruction error {code}."),
            "Review the raw RPC error and logs with the app or program that created the transaction.".to_owned(),
        );
    }
    (
        "The transaction failed during execution. The RPC record does not expose a failure clue that Lamport Lens can decode safely.".to_owned(),
        "Review the raw RPC error and logs with the app or program that created the transaction.".to_owned(),
    )
}

fn format_sol(lamports: u64) -> String {
    format!(
        "{}.{:09}",
        lamports / LAMPORTS_PER_SOL,
        lamports % LAMPORTS_PER_SOL
    )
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
