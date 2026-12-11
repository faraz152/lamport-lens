# Research: make Solana transaction failures understandable

**Research window:** November 1–December 11, 2026
**Decision:** Build a read-only Rust CLI that tells a user what the RPC record proves about a Solana transaction, including retained fees on confirmed failures, and checks SOL balance for fee readiness.

## User pain observed

### November: users cannot tell where a cross-chain attempt stopped

- On November 20, a new user reported USDC transfers from Solana to Ethereum getting stuck in “pending,” with no transaction hash and no clear indication whether funds had moved. They also did not know which bridge the wallet selected. Replies explained that a bridge starts with a source-chain transaction and needs SOL for source-chain fees; ETH on the destination chain does not pay that fee. [Reddit: “Swaps failing”](https://www.reddit.com/r/CryptoHelp/comments/1y19q1k/swaps_failing/)
- On November 17, a wallet user explained they had USDC on Solana but no SOL, could not meet an exchange’s minimum SOL purchase, and asked strangers to send the small amount needed to move their funds. This is a concrete “token balance exists, but I cannot pay the network” support problem. [Reddit: “I AM STUCK PLS HELP”](https://www.reddit.com/r/USDC/comments/1y6q5hy/i_am_stuck/)
- A November 17 explainer describes why a confirmed Solana transaction may fail while still charging fees: fees are charged for processing, ordinary state changes roll back, and the fee remains. It also distinguishes a pre-submission error or expired attempt from a confirmed execution failure. [Crypto.news: “Why does a failed Solana trade still take money from your wallet?”](https://crypto.news/why-does-a-failed-solana-trade-still-take-money-from-your-wallet/)

### December: incident handling and transaction formats keep changing

- A December 5 user reported an unsuccessful cross-chain USDC-to-SOL bridge and could not tell where funds had gone. Replies had to inspect the bridge explorer and distinguish a source-chain failure from destination-side completion. [Reddit: “USDC - SOL bridge failed, no refund, I don't know where my funds went”](https://www.reddit.com/r/Metamask/comments/1yd56ao/usdc_sol_bridge_failed_no_refund_i_dont_know/)
- The Solana Foundation’s December 3 developer changelog says applications should prepare to support v1 transactions by default as v0 transactions are scheduled for removal. This reinforces the value of using a maintained Rust client/parser and keeping RPC-version support explicit. [Solana Changelog, December 3](https://solana.com/news/solana-changelog-december-3-2026)

## Ecosystem evidence

- Solana’s fee documentation says the total fee combines a base fee and optional priority fee, is deducted before execution, and remains charged when a transaction fails. [Solana fee structure](https://solana.com/developers/docs/core/fees/fee-structure)
- In a measurement of Solana swap activity from October 30, 2025 to October 7, 2026, Bitquery estimated at least $11.3M in fees on failed swaps in its observed data and explicitly says its dataset misses failures and venues. This is bot-heavy chain activity, not a representative estimate of ordinary wallet users; it shows the cost mechanism is material but is not used as a consumer-loss claim. [Bitquery investigation and caveats](https://bitquery.io/investigations/solana-failed-swaps-arbitrage-bots)
- Recent GitHub search results show several nascent transaction-explainer projects, many with few stars. The area has interest, but a generic AI explainer would be undifferentiated. Lamport Lens focuses on verifiable status, fee amount, instruction/log evidence, and SOL-fee readiness, without requiring an API key or sending wallet secrets to an AI service.

## Product decision

Build `lamport-lens`, a local Rust command-line utility with three jobs:

1. `inspect <signature>` checks transaction detail and status. It separates a confirmed on-chain failure from a status-only response or an RPC lookup that returned no record.
2. For confirmed records, it shows the RPC-reported fee, fee payer, failing instruction, program, and logs when available. It explains that an included failed transaction can still cost SOL, while avoiding a claim about fees when the transaction was not found.
3. `balance <address>` reports the SOL balance and explains that SPL tokens cannot pay a Solana network fee. It does not guess an exact fee without the transaction message.

### Why Rust

Rust is a first-class language in Solana’s client and program ecosystem. A Rust CLI is easy to install in builder environments, script from CI, and extend into a library without introducing a browser or hosted service. The first implementation uses Rust for the application and performs only documented JSON-RPC reads.

### Out of scope for the first release

- Bridging, swap routing, transaction submission, wallet integration, or key management.
- Judging a token or bridge as safe, estimating fiat loss, or claiming a failure cause that is absent from logs.
- Indexing whole-wallet history or promising results from a pruned/limited RPC provider.
- Treating the measured bot failure fee total as a measure of retail-user losses.

## Acceptance criteria

- A user can inspect a confirmed signature and see status and recorded fee in both human and JSON output.
- A confirmed failure is clearly distinguished from a pre-submit wallet error or an RPC result with no transaction record.
- An address balance is shown in lamports and SOL, with the SPL-token fee-payer explanation.
- No command requests a signing key or broadcasts a transaction.
- Unknown custom program errors remain clearly marked as unknown and retain the raw RPC/log evidence.
