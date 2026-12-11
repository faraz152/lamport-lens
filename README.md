# Lamport Lens

**A Rust CLI for figuring out what happened to a Solana transaction, or what a dry run predicts.**

Lamport Lens checks a transaction signature, explains whether it landed and failed on-chain, shows the network fee, and gives a grounded next step. It can check SOL fee readiness and simulate a serialized transaction against current RPC state before it is submitted.

Lamport Lens is read-only. It never asks for a seed phrase or private key, signs transactions, or broadcasts them.

## Why this exists

In a November 20, 2026 support thread, a user trying to move USDC from Solana to Ethereum had a wallet stuck on “pending,” no transaction hash, and did not know which bridge the wallet had selected. Replies pointed out that the source-chain transaction needs SOL, even if the user has ETH on the destination chain. On November 27, another new user with USDC but no SOL asked strangers to send enough SOL to make a transfer.

There is a second confusing case: a transaction can be processed, fail, roll back its normal account changes, and still charge its network fee. A November 17 explainer describes the difference between an executed failure, a pre-submit failure, and an expired or unresolved attempt. Solana’s fee documentation confirms that the fee is deducted before execution and remains charged if execution fails.

Lamport Lens makes those states legible from the chain record. It does not guess from a wallet toast, and it labels missing RPC history as unknown rather than claiming that nothing was ever sent.

See [the research notes](docs/RESEARCH.md) and [three-day build plan](ROADMAP.md) for the evidence, scope, and commit targets.

## Install

Download a prebuilt Windows, macOS, or Linux binary from the [latest release](https://github.com/faraz152/lamport-lens/releases/latest). Archives include SHA-256 checksum files.

Or install from source with a current Rust toolchain:

```sh
cargo install --git https://github.com/faraz152/lamport-lens
```

Or build a local checkout:

```sh
cargo build --release
```

## Use

Inspect a transaction signature:

```sh
lamport-lens inspect 5Nf...your-signature
```

Check the fee-paying SOL balance for an address:

```sh
lamport-lens balance 7xK...wallet-address
```

Simulate a base64 serialized unsigned transaction from a file:

```sh
lamport-lens simulate --file unsigned-transaction.b64
```

Or pass base64 directly, or read it from standard input with `--file -`:

```sh
lamport-lens simulate BASE64_TRANSACTION
cat unsigned-transaction.b64 | lamport-lens simulate --file -
```

Simulation replaces the recent blockhash and skips signature verification. It reports the RPC's fee estimate and token balance changes when the provider returns them. The dry run does not sign, broadcast, or charge a fee. Simulation uses a snapshot; on-chain state can change before a later transaction executes.

Use machine-readable JSON:

```sh
lamport-lens --json inspect 5Nf...your-signature
```

Use a custom RPC endpoint (also supported through `SOLANA_RPC_URL`):

```sh
lamport-lens --rpc-url https://your-rpc.example inspect 5Nf...your-signature
```

Add history-capable or backup endpoints with repeated `--fallback-rpc-url` flags or a comma-separated `SOLANA_FALLBACK_RPC_URLS` value:

```sh
lamport-lens --rpc-url https://rpc-one.example --fallback-rpc-url https://archive-rpc.example inspect 5Nf...your-signature
```

Lamport Lens checks configured fallbacks when an RPC has no record or cannot be reached. Use endpoints you trust: transaction simulations, signatures, and public addresses are sent to each endpoint queried.

The default endpoint is Solana’s public mainnet RPC and may rate-limit requests. Use a provider you trust for regular use. A transaction not found by the configured endpoints may be missing from their history; it is not proof the transaction was never submitted.

## What it reports

- Confirmed success, confirmed on-chain failure, status-only, or not found by the selected RPC.
- The recorded network fee in lamports and SOL, plus the fee payer when available.
- The failing instruction index and program ID when the transaction record exposes them.
- Known failure clues from RPC errors and logs, with the original error preserved.
- A SOL balance check and a clear reminder that SPL tokens do not pay Solana network fees.
- Unsigned transaction simulation with an estimated fee and token balance deltas when returned by the RPC.
- Program-specific custom error decoding for Solana System, SPL Token, Token-2022, and Jupiter Swap v6 error codes.

Lamport Lens does not claim a specific cause when program logs do not reveal one. Numeric custom errors are decoded only when the failing program ID and code match a documented decoder; all other custom errors remain unknown. A simulation or previous successful attempt also cannot guarantee a later transaction will succeed; on-chain state can change.

## Safety and privacy

- Read-only RPC calls: `getTransaction`, `getSignatureStatuses`, `getBalance`, and `simulateTransaction`.
- No wallet keys, signing, transaction submission, analytics, or telemetry.
- A signature, public address, or simulated transaction is sent to the RPC URL you select. These are public chain identifiers or transaction data, but each queried RPC provider can observe them.
- Output is diagnostic information, not financial advice or a guarantee about a wallet or bridge.

## Project status

The current CLI, fixture-based decoder coverage, and multi-platform release pipeline are complete. See [ROADMAP.md](ROADMAP.md) and [docs/RESEARCH.md](docs/RESEARCH.md) for project scope and evidence.

## Contributing

Bug reports and small, focused pull requests are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) for local development notes and [SECURITY.md](SECURITY.md) for responsible vulnerability reporting.

To download and run the published Windows binary through live Solana mainnet cases, see [the end-to-end test guide](docs/E2E-TESTING.md).

## License

MIT. See [LICENSE](LICENSE).
