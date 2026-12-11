# Three-day build plan

This roadmap was scoped as three focused development days for a useful first release. Each phase has a commit target and a reviewable outcome. The initial project work is being shipped as separate phase commits; later contributors can use the final section for follow-up work.

## Day 1 — research and transaction records

**Goal:** establish the user problem and parse the authoritative RPC record.

- [x] Research current November and December user reports and official fee/RPC documentation.
- [x] Record the evidence, limitations, product decision, and acceptance criteria in `docs/RESEARCH.md`.
- [x] Set up the Cargo CLI and an RPC client that never handles wallet secrets.
- [x] Inspect signatures and distinguish confirmed success/failure, status-only, and not-found-by-this-RPC.
- [x] Emit structured JSON as well as terminal output.

**Commit target:** `feat: inspect Solana transaction status and fees`

## Day 2 — fee readiness and useful diagnosis

**Goal:** answer “why did I lose SOL?” and “why can’t I send my token?” without overclaiming.

- [x] Show fee amount in lamports and SOL, fee payer, instruction index, and failing program where available.
- [x] Explain retained network fees on confirmed execution failures.
- [x] Add cautious diagnoses for recognizable slippage, insufficient-balance, missing-account, and compute-budget errors.
- [x] Add a SOL balance command with the SPL-token network-fee explanation.
- [x] Preserve raw RPC error/log clues for cases the tool cannot decode.

**Commit target:** `feat: explain Solana failures and fee readiness`

## Day 3 — open-source release readiness

**Goal:** make the tool installable, understandable, and safe to contribute to.

- [x] Document install, examples, RPC limitations, privacy, and scope.
- [x] Add contribution and security-reporting instructions.
- [x] Add a CI workflow for formatting and compiling on pushes and pull requests.
- [x] Publish the public GitHub repository with the MIT license.
- [ ] Follow-up: add fixture-driven decoder coverage and release binaries after community review.

**Commit target:** `docs: prepare Lamport Lens for its first release`

## Follow-up ideas

- Optional `simulate` command for unsigned transaction payloads, with explicit state-drift limitations.
- Program-specific decoders contributed behind a small registry.
- Historical RPC fallbacks for providers with short retention windows.
- Release binaries for Windows, macOS, and Linux.
