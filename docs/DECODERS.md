# Built-in custom error decoders

Lamport Lens decodes a numeric custom error only when it can match both the failing program ID in the RPC logs and the code in the instruction error. A code on its own is not enough: unrelated programs reuse the same numbers.

## Current registry

| Program | Error codes currently decoded |
| --- | --- |
| Solana System Program | 0–8 |
| SPL Token | 0, 1, 2, 3, 4, 11, 17, 18 |
| SPL Token-2022 | 0, 1, 2, 3, 4, 11, 17, 18 |
| Jupiter Swap v6 | 6001, 6008, 6014, 6017, 6024, 6025 |

The System Program mapping follows the [`SystemError` enum](https://docs.rs/solana-system-interface/latest/solana_system_interface/error/enum.SystemError.html). Jupiter mappings follow its [documented common errors](https://developers.jup.ag/docs/swap/v1/common-errors). Token mappings use the stable common error names in the [SPL Token interface](https://github.com/solana-program/token/blob/main/interface/src/error.rs); Token-2022 extension errors are deliberately left undecoded.

If a code is not in this table, the CLI retains the RPC's raw error and logs and reports the code as program-specific and unknown. Error tables can change with deployed program versions, so contributors should update the fixture and source link when adding a code.

## Simulation behavior

`simulateTransaction` runs against one RPC node's current state. The CLI sets `sigVerify: false` and `replaceRecentBlockhash: true`, so an unsigned payload can be simulated without its stale blockhash or signatures. The RPC still receives the transaction bytes. Its fee field is an estimate; simulation does not broadcast or pay the fee. See [Solana's RPC method documentation](https://solana.com/developers/docs/rpc/http/simulatetransaction).

