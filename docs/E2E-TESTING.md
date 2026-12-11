# Live end-to-end test

The opt-in Windows script downloads the latest public Windows x64 release, verifies its SHA-256 file, and runs it against live Solana mainnet RPC data. It exercises:

- A recent successful transaction, including its fee payer and recorded fee.
- A recent Jupiter v6 slippage failure, including the decoded custom error and retained fee.
- A signature not found by the RPC, preserving the distinction between missing history and proof that nothing happened.
- A live SOL balance lookup for the successful transaction's fee payer.
- A dry-run simulation of the real successful transaction bytes.
- RPC fallback after a deliberately unreachable local primary endpoint.

The script makes read-only RPC calls and calls `simulateTransaction`; it does not sign or submit a transaction. Simulation can return either success or failure as chain state changes, but must return a state slot and fee estimate.

## Run

On Windows with PowerShell and GitHub CLI installed:

```powershell
pwsh -File scripts/e2e-mainnet.ps1
```

To test a specific release or a locally built executable:

```powershell
pwsh -File scripts/e2e-mainnet.ps1 -ReleaseTag v0.2.1
pwsh -File scripts/e2e-mainnet.ps1 -BinaryPath target/release/lamport-lens.exe
```

The script writes the downloaded files, simulated transaction input, and a JSON report beneath `target/`. Use `-RpcUrl` to select a trusted history-capable mainnet endpoint. The script needs recent System Program successes and Jupiter v6 error 6001 examples from that RPC; it reports a clear failure if those samples are not available.
