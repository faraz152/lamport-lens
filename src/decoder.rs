use serde_json::Value;

const SYSTEM_PROGRAM: &str = "11111111111111111111111111111111";
const TOKEN_PROGRAM: &str = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA";
const TOKEN_2022_PROGRAM: &str = "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb";
const JUPITER_V6_PROGRAM: &str = "JUP6LkbZbjS1jKKwapdHNy74zcZ3tLUZoi5QNyVTaV4";

type ErrorDecoder = fn(u64) -> Option<(&'static str, &'static str)>;

struct ProgramDecoder {
    program_id: &'static str,
    program_name: &'static str,
    decode: ErrorDecoder,
}

const PROGRAM_DECODERS: &[ProgramDecoder] = &[
    ProgramDecoder {
        program_id: SYSTEM_PROGRAM,
        program_name: "Solana System Program",
        decode: decode_system_error,
    },
    ProgramDecoder {
        program_id: TOKEN_PROGRAM,
        program_name: "SPL Token Program",
        decode: decode_token_error,
    },
    ProgramDecoder {
        program_id: TOKEN_2022_PROGRAM,
        program_name: "SPL Token-2022 Program",
        decode: decode_token_error,
    },
    ProgramDecoder {
        program_id: JUPITER_V6_PROGRAM,
        program_name: "Jupiter Swap v6",
        decode: decode_jupiter_v6_error,
    },
];

pub fn parse_instruction_error(error: &Value) -> (Option<u64>, Option<String>) {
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

pub fn find_failing_program(logs: &[String]) -> Option<String> {
    logs.iter().rev().find_map(|line| {
        let rest = line.strip_prefix("Program ")?;
        let (program, _) = rest.split_once(" failed:")?;
        Some(program.to_owned())
    })
}

pub fn diagnose_failure(
    error: &Value,
    logs: &[String],
    error_kind: Option<&str>,
    program_id: Option<&str>,
) -> (String, String) {
    if let (Some(program_id), Some(code)) = (program_id, error_kind.and_then(parse_code)) {
        if let Some(decoder) = PROGRAM_DECODERS
            .iter()
            .find(|decoder| decoder.program_id == program_id)
            && let Some((name, advice)) = (decoder.decode)(code)
        {
            return (
                format!(
                    "{} returned {} (custom error {code}). {}",
                    decoder.program_name, name, advice
                ),
                program_next_step(program_id, code),
            );
        }
    }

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

fn parse_code(code: &str) -> Option<u64> {
    code.parse::<u64>().ok()
}

fn decode_system_error(code: u64) -> Option<(&'static str, &'static str)> {
    Some(match code {
        0 => (
            "AccountAlreadyInUse",
            "An account with the address being created already exists.",
        ),
        1 => (
            "ResultWithNegativeLamports",
            "The System Program reports that the SOL balance is too low for this operation.",
        ),
        2 => (
            "InvalidProgramId",
            "The requested account assignment uses an invalid program ID.",
        ),
        3 => (
            "InvalidAccountDataLength",
            "The requested account data length is invalid.",
        ),
        4 => (
            "MaxSeedLengthExceeded",
            "A derived-address seed exceeds the System Program limit.",
        ),
        5 => (
            "AddressWithSeedMismatch",
            "The supplied address does not match the base address and seed.",
        ),
        6 => (
            "NonceNoRecentBlockhashes",
            "The durable nonce cannot advance because recent blockhash data is unavailable.",
        ),
        7 => (
            "NonceBlockhashNotExpired",
            "The stored nonce blockhash is still recent and cannot yet be advanced.",
        ),
        8 => (
            "NonceUnexpectedBlockhashValue",
            "The transaction's nonce does not match the stored nonce value.",
        ),
        _ => return None,
    })
}

fn decode_token_error(code: u64) -> Option<(&'static str, &'static str)> {
    Some(match code {
        0 => (
            "NotRentExempt",
            "The account does not meet the token program's rent-exemption requirement.",
        ),
        1 => (
            "InsufficientFunds",
            "The token program reports that the source token account does not hold enough tokens.",
        ),
        2 => ("InvalidMint", "The supplied mint account is invalid."),
        3 => (
            "MintMismatch",
            "The token account belongs to a different mint than the instruction expects.",
        ),
        4 => (
            "OwnerMismatch",
            "The authority does not match the token account owner.",
        ),
        11 => (
            "NonNativeHasBalance",
            "A non-native token account with a remaining balance cannot be closed.",
        ),
        17 => (
            "AccountFrozen",
            "The token account is frozen and cannot be used by this instruction.",
        ),
        18 => (
            "MintDecimalsMismatch",
            "The supplied decimals do not match the token mint.",
        ),
        _ => return None,
    })
}

fn decode_jupiter_v6_error(code: u64) -> Option<(&'static str, &'static str)> {
    Some(match code {
        6001 => (
            "SlippageToleranceExceeded",
            "The swap's minimum-output condition was not met at execution time.",
        ),
        6008 => (
            "NotEnoughAccountKeys",
            "The instruction is missing account keys expected by Jupiter Swap v6.",
        ),
        6014 => (
            "IncorrectTokenProgramID",
            "The route supplied a token program ID that Jupiter Swap v6 did not expect.",
        ),
        6017 => (
            "ExactOutAmountNotMatched",
            "The exact-output swap did not meet its requested amount.",
        ),
        6024 => (
            "InsufficientFunds",
            "Jupiter reports an insufficient balance for the swap, fees, or required account rent.",
        ),
        6025 => (
            "InvalidTokenAccount",
            "A token account supplied to the route is invalid, uninitialized, or unexpected.",
        ),
        _ => return None,
    })
}

fn program_next_step(program_id: &str, code: u64) -> String {
    match (program_id, code) {
        (JUPITER_V6_PROGRAM, 6001 | 6017) => {
            "Refresh the quote and review the minimum output before retrying. Changing slippage changes the price limit you accept.".to_owned()
        }
        (JUPITER_V6_PROGRAM, 6024) => {
            "Check the input token balance, fee-payer SOL balance, and any account-creation rent required by the route.".to_owned()
        }
        (SYSTEM_PROGRAM, 1) => {
            "Check the fee-payer SOL balance and the SOL amount being transferred. SPL tokens cannot pay this fee.".to_owned()
        }
        (TOKEN_PROGRAM | TOKEN_2022_PROGRAM, 1) => {
            "Check the source token account balance for the token and amount in this instruction.".to_owned()
        }
        _ => "Review the instruction accounts and the matching program documentation before retrying.".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Value {
        let raw = match name {
            "jupiter_v6_slippage.json" => {
                include_str!("../tests/fixtures/jupiter_v6_slippage.json")
            }
            "system_insufficient_sol.json" => {
                include_str!("../tests/fixtures/system_insufficient_sol.json")
            }
            "token_insufficient.json" => include_str!("../tests/fixtures/token_insufficient.json"),
            "unknown_program.json" => include_str!("../tests/fixtures/unknown_program.json"),
            _ => panic!("unknown fixture"),
        };
        serde_json::from_str(raw).expect("fixture is valid JSON")
    }

    fn decode_fixture(value: &Value) -> (String, String) {
        let error = &value["err"];
        let logs = value["logs"]
            .as_array()
            .expect("fixture logs")
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let (index, error_kind) = parse_instruction_error(error);
        assert_eq!(index, value["instruction_index"].as_u64());
        diagnose_failure(
            error,
            &logs,
            error_kind.as_deref(),
            find_failing_program(&logs).as_deref(),
        )
    }

    #[test]
    fn decodes_jupiter_v6_slippage_by_program_and_code() {
        let (diagnosis, next_step) = decode_fixture(&fixture("jupiter_v6_slippage.json"));
        assert!(diagnosis.contains("Jupiter Swap v6"));
        assert!(diagnosis.contains("SlippageToleranceExceeded"));
        assert!(next_step.contains("Refresh the quote"));
    }

    #[test]
    fn distinguishes_system_sol_from_token_funds_errors() {
        let (system, system_step) = decode_fixture(&fixture("system_insufficient_sol.json"));
        let (token, token_step) = decode_fixture(&fixture("token_insufficient.json"));
        assert!(system.contains("too low for this operation"));
        assert!(system_step.contains("SOL balance"));
        assert!(token.contains("source token account"));
        assert!(token_step.contains("token account balance"));
    }

    #[test]
    fn leaves_unknown_program_custom_codes_unresolved() {
        let (diagnosis, _) = decode_fixture(&fixture("unknown_program.json"));
        assert!(diagnosis.contains("cannot safely decode it"));
    }
}
