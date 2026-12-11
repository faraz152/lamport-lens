# Changelog

## 0.2.1

- Fix fee-payer extraction from standard JSON-RPC transaction responses.
- Add an opt-in live mainnet end-to-end script covering confirmed success, confirmed Jupiter slippage failure, not-found status, balance, simulation, and RPC fallback.

## 0.2.0

- Add unsigned transaction simulation with explicit dry-run and fee-estimate reporting.
- Show simulated SPL token balance deltas when the selected RPC returns them.
- Add System, SPL Token, Token-2022, and Jupiter Swap v6 custom error decoders backed by program-ID checks.
- Add configurable fallback RPC endpoints for lookup history and endpoint availability.
- Add fixture-based decoder and token-delta tests.
- Add tag-triggered Windows, Linux, and macOS release builds with SHA-256 checksums.

## 0.1.0

- Inspect confirmed Solana transaction signatures and report status, fee, payer, logs, and failure clues.
- Check an address's SOL balance for paying network fees.
- Emit human-readable and JSON reports.
