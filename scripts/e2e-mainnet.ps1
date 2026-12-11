[CmdletBinding()]
param(
    [string]$RpcUrl = "https://api.mainnet-beta.solana.com",
    [string]$ReleaseTag,
    [string]$BinaryPath
)

$ErrorActionPreference = "Stop"
$repository = "faraz152/lamport-lens"
$repoRoot = Split-Path -Parent $PSScriptRoot
$testDirectory = Join-Path $repoRoot ("target\e2e-mainnet-{0}" -f (Get-Date -Format "yyyyMMdd-HHmmss"))
New-Item -ItemType Directory -Force -Path $testDirectory | Out-Null

if ($BinaryPath) {
    $lensBinary = (Resolve-Path -LiteralPath $BinaryPath).Path
    $releaseLabel = "local binary"
} else {
    $downloadArgs = @("release", "download")
    if ($ReleaseTag) {
        $downloadArgs += $ReleaseTag
    }
    $downloadArgs += @(
        "--repo", $repository,
        "--pattern", "*windows-x86_64.zip",
        "--pattern", "*.zip.sha256",
        "--dir", $testDirectory
    )
    & gh @downloadArgs
    if ($LASTEXITCODE -ne 0) {
        throw "GitHub CLI failed to download the release assets."
    }

    $archive = Get-ChildItem -LiteralPath $testDirectory -Filter "*windows-x86_64.zip" | Select-Object -First 1
    if (-not $archive) {
        throw "The release did not provide a Windows x64 archive."
    }
    $checksumFile = Get-Item -LiteralPath ("{0}.sha256" -f $archive.FullName)
    $expectedHash = ((Get-Content -LiteralPath $checksumFile.FullName -Raw) -split "\s+")[0].ToLowerInvariant()
    $actualHash = (Get-FileHash -LiteralPath $archive.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actualHash -ne $expectedHash) {
        throw "Release checksum mismatch: expected $expectedHash, got $actualHash."
    }

    $unpackDirectory = Join-Path $testDirectory "unpacked"
    Expand-Archive -LiteralPath $archive.FullName -DestinationPath $unpackDirectory -Force
    $lensBinary = Join-Path $unpackDirectory "lamport-lens.exe"
    $releaseLabel = if ($ReleaseTag) { $ReleaseTag } else { "latest release" }
}

if (-not (Test-Path -LiteralPath $lensBinary -PathType Leaf)) {
    throw "Lamport Lens executable not found: $lensBinary"
}

function Invoke-SolanaRpc {
    param(
        [Parameter(Mandatory)][string]$Method,
        [Parameter(Mandatory)][object[]]$Params
    )

    $body = @{
        jsonrpc = "2.0"
        id      = 1
        method  = $Method
        params  = $Params
    } | ConvertTo-Json -Depth 20 -Compress
    $response = Invoke-RestMethod -Uri $RpcUrl -Method Post -ContentType "application/json" -Body $body -TimeoutSec 45
    if ($null -ne $response.error) {
        throw "Solana RPC error in $Method`: $($response.error | ConvertTo-Json -Compress -Depth 10)"
    }
    return $response.result
}

function Invoke-LensJson {
    param([Parameter(Mandatory)][string[]]$Arguments)

    $output = & $lensBinary @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "Lamport Lens failed ($LASTEXITCODE): $($output -join [Environment]::NewLine)"
    }
    return ($output -join [Environment]::NewLine) | ConvertFrom-Json
}

$systemProgram = "11111111111111111111111111111111"
$jupiterV6 = "JUP6LkbZbjS1jKKwapdHNy74zcZ3tLUZoi5QNyVTaV4"
$systemSignatures = Invoke-SolanaRpc -Method "getSignaturesForAddress" -Params @($systemProgram, @{ limit = 100 })
$successCandidate = $systemSignatures | Where-Object { $null -eq $_.err } | Select-Object -First 1
if (-not $successCandidate) {
    throw "No recent successful System Program transaction was returned by $RpcUrl."
}

$jupiterSignatures = Invoke-SolanaRpc -Method "getSignaturesForAddress" -Params @($jupiterV6, @{ limit = 100 })
$failureCandidate = $jupiterSignatures | Where-Object {
    $instructionError = $_.err.InstructionError
    $null -ne $instructionError -and $instructionError.Count -ge 2 -and $instructionError[1].Custom -eq 6001
} | Select-Object -First 1
if (-not $failureCandidate) {
    throw "No recent Jupiter v6 slippage failure (custom error 6001) was returned by $RpcUrl."
}

$globalOptions = @("--json", "--rpc-url", $RpcUrl)
$success = Invoke-LensJson -Arguments ($globalOptions + @("inspect", $successCandidate.signature))
$failure = Invoke-LensJson -Arguments ($globalOptions + @("inspect", $failureCandidate.signature))
$missing = Invoke-LensJson -Arguments ($globalOptions + @("inspect", ("1" * 64)))

if ($success.outcome -ne "confirmed_success" -or -not $success.fee_payer -or $null -eq $success.fee_lamports) {
    throw "Live successful transaction inspection failed its status, fee, or fee-payer checks."
}
if ($failure.outcome -ne "confirmed_failure" -or $failure.failing_program -ne $jupiterV6 -or $failure.raw_error.InstructionError[1].Custom -ne 6001) {
    throw "Live Jupiter failure was not reported with its program ID and raw custom error."
}
if ($failure.fee_lamports -le 0 -or $failure.diagnosis -notmatch "SlippageToleranceExceeded" -or $failure.fee_note -notmatch "retained") {
    throw "Live Jupiter failure did not report its decoded slippage cause and retained fee."
}
if ($missing.outcome -ne "not_found_by_rpc" -or $missing.diagnosis -notmatch "That can mean") {
    throw "The not-found case did not preserve the RPC-history uncertainty."
}

$balance = Invoke-LensJson -Arguments ($globalOptions + @("balance", $success.fee_payer))
if ($balance.address -ne $success.fee_payer -or $balance.balance_lamports -lt 0) {
    throw "Live fee-payer balance check did not return a valid balance."
}

$transactionResponse = Invoke-SolanaRpc -Method "getTransaction" -Params @(
    $successCandidate.signature,
    @{ encoding = "base64"; commitment = "confirmed"; maxSupportedTransactionVersion = 1 }
)
$transactionBase64 = $transactionResponse.transaction[0]
if (-not $transactionBase64) {
    throw "The RPC did not return base64 transaction bytes for the successful transaction."
}
$simulationInput = Join-Path $testDirectory "live-transaction.b64"
[System.IO.File]::WriteAllText($simulationInput, $transactionBase64, [System.Text.Encoding]::ASCII)
$simulation = Invoke-LensJson -Arguments ($globalOptions + @("simulate", "--file", $simulationInput))
if ($simulation.outcome -notin @("simulation_success", "simulation_failure") -or $null -eq $simulation.slot -or $null -eq $simulation.estimated_fee_lamports) {
    throw "Live simulation did not return an outcome, state slot, and fee estimate."
}

$fallback = Invoke-LensJson -Arguments @(
    "--json", "--rpc-url", "http://127.0.0.1:9", "--fallback-rpc-url", $RpcUrl,
    "inspect", $successCandidate.signature
)
if ($fallback.outcome -ne "confirmed_success" -or $fallback.fee_payer -ne $success.fee_payer) {
    throw "The live fallback RPC check did not recover after the primary endpoint failed."
}

$summary = [pscustomobject]@{
    release                    = $releaseLabel
    binary_version             = (& $lensBinary --version)
    rpc_url                    = $RpcUrl
    success_signature          = $success.signature
    success_slot               = $success.slot
    success_fee_lamports       = $success.fee_lamports
    fee_payer                  = $success.fee_payer
    failure_signature          = $failure.signature
    failure_slot               = $failure.slot
    failure_fee_lamports       = $failure.fee_lamports
    failure_diagnosis          = $failure.diagnosis
    not_found_outcome          = $missing.outcome
    fee_payer_balance_lamports = $balance.balance_lamports
    simulation_outcome         = $simulation.outcome
    simulation_slot            = $simulation.slot
    simulation_fee_estimate    = $simulation.estimated_fee_lamports
    fallback_outcome           = $fallback.outcome
    artifact_directory         = $testDirectory
}
$summary | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath (Join-Path $testDirectory "report.json") -Encoding UTF8
$summary | Format-List
