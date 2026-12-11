# Lamport Lens

**A Rust CLI for figuring out what happened to a Solana transaction.**

Lamport Lens checks a transaction signature, explains whether it landed and failed on-chain, shows the network fee, and gives a grounded next step. It can also check whether a wallet has SOL available for network fees.

The first release is read-only. It never asks for a seed phrase or private key, signs transactions, or broadcasts them.

## Why this exists

In a November 20, 2026 support thread, a user trying to move USDC from Solana to Ethereum had a wallet stuck on “pending,” no transaction hash, and did not know which bridge the wallet had selected. Replies pointed out that the source-chain transaction needs SOL, even if the user has ETH on the destination chain. On November 27, another new user with USDC but no SOL asked strangers to send enough SOL to make a transfer.

There is a second confusing case: a transaction can be processed, fail, roll back its normal account changes, and still charge its network fee. A November 17 explainer describes the difference between an executed failure, a pre-submit failure, and an expired or unresolved attempt. Solana’s fee documentation confirms that the fee is deducted before execution and remains charged if execution fails.

Lamport Lens makes those states legible from the chain record. It does not guess from a wallet toast, and it labels missing RPC history as unknown rather than claiming that nothing was ever sent.

See [the research notes](docs/RESEARCH.md) and [three-day build plan](ROADMAP.md) for the evidence, scope, and commit targets.

## Install

Requires a current Rust toolchain. Install from source with Cargo:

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

Use machine-readable JSON:

```sh
lamport-lens --json inspect 5Nf...your-signature
```

Use a custom RPC endpoint (also supported through `SOLANA_RPC_URL`):

```sh
lamport-lens --rpc-url https://your-rpc.example inspect 5Nf...your-signature
```

The default endpoint is Solana’s public mainnet RPC and may rate-limit requests. Use a provider you trust for regular use. A transaction not found by one RPC may be missing from that provider’s history; it is not proof the transaction was never submitted.

## What it reports

- Confirmed success, confirmed on-chain failure, status-only, or not found by the selected RPC.
- The recorded network fee in lamports and SOL, plus the fee payer when available.
- The failing instruction index and program ID when the transaction record exposes them.
- Known failure clues from RPC errors and logs, with the original error preserved.
- A SOL balance check and a clear reminder that SPL tokens do not pay Solana network fees.

Lamport Lens does not claim a specific cause when program logs do not reveal one. A simulation or previous successful attempt also cannot guarantee a later transaction will succeed; on-chain state can change.

## Safety and privacy

- Read-only RPC calls: `getTransaction`, `getSignatureStatuses`, and `getBalance`.
- No wallet keys, signing, transaction submission, analytics, or telemetry.
- A signature or public address is sent to the RPC URL you select. These are public chain identifiers, but your RPC provider can observe the lookup.
- Output is diagnostic information, not financial advice or a guarantee about a wallet or bridge.

## Project status

The initial CLI is complete. Near-term extensions are tracked in [ROADMAP.md](ROADMAP.md). The research behind the first scope is in [docs/RESEARCH.md](docs/RESEARCH.md).

## Contributing

Bug reports and small, focused pull requests are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) for local development notes and [SECURITY.md](SECURITY.md) for responsible vulnerability reporting.

## License

MIT. See [LICENSE](LICENSE).
