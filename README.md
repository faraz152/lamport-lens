# Lamport Lens — Solana Transaction Debugger

[![Rust CI](https://github.com/faraz152/lamport-lens/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/faraz152/lamport-lens/actions/workflows/ci.yml) [![Latest release](https://img.shields.io/github/v/release/faraz152/lamport-lens)](https://github.com/faraz152/lamport-lens/releases/latest) [![MIT license](https://img.shields.io/github/license/faraz152/lamport-lens)](LICENSE)

**An open-source Rust CLI for Solana transaction debugging, fee inspection, SOL fee-payer checks, and safe simulation.**

Lamport Lens checks a Solana transaction signature against JSON-RPC and explains whether the transaction succeeded, failed on-chain, or was not found by the selected RPC. It reports recorded network fees, the fee payer, instruction logs, and selected program errors. It can also check an address's SOL balance and simulate a serialized transaction before signing.

It never requests wallet secrets, signs transactions, or broadcasts them. The CLI is useful for wallet support, Solana developers, and shell-enabled automation agents that need a machine-readable transaction report.

## Features

- Distinguishes confirmed success, confirmed execution failure, status-only results, and missing RPC history.
- Shows the recorded Solana transaction fee and fee payer, including the fee retained by a failed on-chain transaction.
- Explains selected System Program, SPL Token, Token-2022, and Jupiter Swap v6 errors while preserving raw errors and logs.
- Checks SOL fee readiness and explains why SPL tokens cannot pay Solana network fees.
- Dry-runs a base64 transaction with an estimated fee and token balance changes when returned by the RPC.
- Supports JSON output, custom RPC endpoints, and fallback/history-capable RPC endpoints.

## Quick start

### Download a release

Download the archive for Windows, macOS, or Linux from the [latest release](https://github.com/faraz152/lamport-lens/releases/latest). Each archive includes the executable, README, license, and a `.sha256` checksum file.

On Windows, with [GitHub CLI](https://cli.github.com/) installed, download and run the latest Windows x64 build:

```powershell
gh release download --repo faraz152/lamport-lens --pattern "*windows-x86_64.zip" --pattern "*.zip.sha256" --dir lamport-lens
$archive = Get-ChildItem .\lamport-lens\*windows-x86_64.zip | Select-Object -First 1
$expected = (Get-Content "$($archive.FullName).sha256" -Raw).Trim().Split(' ')[0]
$actual = (Get-FileHash $archive.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
if ($actual -ne $expected) { throw "Checksum mismatch" }
Expand-Archive -LiteralPath $archive.FullName -DestinationPath .\lamport-lens\app
.\lamport-lens\app\lamport-lens.exe --help
```

### Install or build with Cargo

With stable Rust installed:

```sh
cargo install --git https://github.com/faraz152/lamport-lens
```

Or build a local checkout:

```sh
git clone https://github.com/faraz152/lamport-lens.git
cd lamport-lens
cargo build --release --locked
```

## How to use

Replace the uppercase placeholders below with the complete base58 value. Do not include ellipses or angle brackets.

### Explain a transaction

```sh
lamport-lens inspect FULL_BASE58_TRANSACTION_SIGNATURE
```

The result reports the transaction status, recorded fee, fee payer, failing instruction when available, logs, and a next step. A `not_found_by_rpc` result means that the selected RPC did not return the transaction; it does not prove the transaction was never submitted.

### Check SOL for network fees

```sh
lamport-lens balance FEE_PAYER_BASE58_ADDRESS
```

Use the sender or fee-payer address, not a token mint or token account unless that account is also the fee payer. The command reports SOL in lamports and SOL. A nonzero balance does not guarantee that it covers a particular transaction's fee.

### Simulate before signing

Save the base64 serialized transaction bytes to a text file, then run:

```sh
lamport-lens simulate --file unsigned-transaction.b64
```

Or pass base64 directly or through standard input:

```sh
lamport-lens simulate BASE64_SERIALIZED_TRANSACTION
cat unsigned-transaction.b64 | lamport-lens simulate --file -
```

Simulation skips signature verification and replaces the recent blockhash. It does not sign, submit, or charge a fee. The fee is an RPC estimate, and the result reflects one state snapshot: a later execution can differ if on-chain state changes. The RPC receives the transaction bytes.

### Use JSON in scripts and agents

Put the global `--json` option before the command:

```sh
lamport-lens --json inspect FULL_BASE58_TRANSACTION_SIGNATURE
lamport-lens --json balance FEE_PAYER_BASE58_ADDRESS
lamport-lens --json simulate --file unsigned-transaction.b64
```

JSON reports have stable outcome fields such as `confirmed_success`, `confirmed_failure`, `status_only`, and `not_found_by_rpc`. Shell-enabled agents can invoke the CLI and parse this output. **There is not yet a published MCP server or MCP registry listing** for direct tool discovery by MCP-only agent hosts.

## RPC configuration

The default endpoint is Solana's public mainnet RPC. It may rate-limit requests or lack older transaction history. Set a trusted endpoint with `--rpc-url` or `SOLANA_RPC_URL`:

```sh
lamport-lens --rpc-url https://your-rpc.example inspect FULL_BASE58_TRANSACTION_SIGNATURE
```

Add trusted backup or archive endpoints with repeated `--fallback-rpc-url` options or a comma-separated `SOLANA_FALLBACK_RPC_URLS` value:

```sh
lamport-lens --rpc-url https://rpc-one.example --fallback-rpc-url https://archive-rpc.example inspect FULL_BASE58_TRANSACTION_SIGNATURE
```

Inspect and status lookups try configured endpoints when a result is missing or an endpoint is unavailable. Other RPC calls use a fallback when the primary endpoint is unavailable. Each endpoint queried can observe the signatures, addresses, or transaction bytes sent to it.

## Understand the result

- `confirmed_success`: the RPC returned transaction metadata with no execution error.
- `confirmed_failure`: the transaction was included but failed during execution; the fee shown is the fee recorded by the RPC.
- `status_only`: the RPC knows a signature status but did not return full transaction metadata.
- `not_found_by_rpc`: the selected endpoints returned no transaction or status. Try a history-capable RPC before drawing conclusions.
- Unknown custom errors remain unknown unless both the failing program ID and error code match a documented decoder.
- A simulation is a dry run at one RPC state snapshot, not a guarantee that a later transaction will succeed.

## Safety and privacy

- Uses JSON-RPC methods `getTransaction`, `getSignatureStatuses`, `getBalance`, and `simulateTransaction`.
- Never requests seed phrases or private keys, signs transactions, or submits transactions.
- Sends the requested public identifier or serialized transaction to the RPC endpoint you select.
- Provides diagnostic information, not financial advice or a guarantee about a wallet, transaction, or bridge.

## Research, roadmap, and testing

The project grew from user reports about stuck Solana transfers, missing SOL for fees, and fees retained by failed transactions. See the [research notes](docs/RESEARCH.md), [three-day roadmap](ROADMAP.md), and [changelog](CHANGELOG.md).

To download and run the published Windows binary through live mainnet success, failure, balance, simulation, and fallback cases, follow the [end-to-end test guide](docs/E2E-TESTING.md).

## Contributing

Bug reports and focused pull requests are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) for development guidance and [SECURITY.md](SECURITY.md) for responsible vulnerability reporting.

## License

MIT. See [LICENSE](LICENSE).
