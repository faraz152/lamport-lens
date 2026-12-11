use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct TokenBalanceChange {
    pub account_index: u64,
    pub mint: String,
    pub owner: Option<String>,
    pub delta_raw: String,
    pub delta_ui: String,
}

pub fn token_balance_changes(
    pre_balances: Option<&Value>,
    post_balances: Option<&Value>,
) -> Vec<TokenBalanceChange> {
    type Key = (u64, String);
    type Entry = (i128, i128, u8, Option<String>);
    let mut balances: BTreeMap<Key, Entry> = BTreeMap::new();
    accumulate_balances(pre_balances, false, &mut balances);
    accumulate_balances(post_balances, true, &mut balances);

    balances
        .into_iter()
        .filter_map(
            |((account_index, mint), (before, after, decimals, owner))| {
                let delta = after - before;
                (delta != 0).then(|| TokenBalanceChange {
                    account_index,
                    mint,
                    owner,
                    delta_raw: delta.to_string(),
                    delta_ui: format_amount(delta, decimals),
                })
            },
        )
        .collect()
}

fn accumulate_balances(
    value: Option<&Value>,
    is_post: bool,
    balances: &mut BTreeMap<(u64, String), (i128, i128, u8, Option<String>)>,
) {
    let Some(items) = value.and_then(Value::as_array) else {
        return;
    };
    for item in items {
        let Some(account_index) = item.get("accountIndex").and_then(Value::as_u64) else {
            continue;
        };
        let Some(mint) = item.get("mint").and_then(Value::as_str) else {
            continue;
        };
        let Some(amount) = item
            .pointer("/uiTokenAmount/amount")
            .and_then(Value::as_str)
            .and_then(|amount| amount.parse::<u64>().ok())
        else {
            continue;
        };
        let decimals = item
            .pointer("/uiTokenAmount/decimals")
            .and_then(Value::as_u64)
            .and_then(|decimals| u8::try_from(decimals).ok())
            .unwrap_or(0);
        let entry = balances
            .entry((account_index, mint.to_owned()))
            .or_insert((0, 0, decimals, None));
        if is_post {
            entry.1 += i128::from(amount);
            entry.3 = item
                .get("owner")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .or_else(|| entry.3.clone());
        } else {
            entry.0 += i128::from(amount);
            entry.2 = decimals;
            entry.3 = item.get("owner").and_then(Value::as_str).map(str::to_owned);
        }
    }
}

fn format_amount(amount: i128, decimals: u8) -> String {
    let negative = amount < 0;
    let mut digits = amount.unsigned_abs().to_string();
    let decimals = usize::from(decimals);
    if decimals > 0 {
        if digits.len() <= decimals {
            digits = format!("{}{}", "0".repeat(decimals + 1 - digits.len()), digits);
        }
        let split_at = digits.len() - decimals;
        let whole = &digits[..split_at];
        let fraction = digits[split_at..].trim_end_matches('0');
        let unsigned = if fraction.is_empty() {
            whole.to_owned()
        } else {
            format!("{whole}.{fraction}")
        };
        if negative {
            format!("-{unsigned}")
        } else {
            unsigned
        }
    } else if negative {
        format!("-{digits}")
    } else {
        digits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_exact_token_deltas_from_simulation_fixture() {
        let fixture: Value =
            serde_json::from_str(include_str!("../tests/fixtures/successful_simulation.json"))
                .expect("fixture is valid JSON");
        let value = &fixture["value"];
        let changes = token_balance_changes(
            value.get("preTokenBalances"),
            value.get("postTokenBalances"),
        );

        assert_eq!(changes.len(), 2);
        assert_eq!(changes[0].delta_raw, "-2500000");
        assert_eq!(changes[0].delta_ui, "-2.5");
        assert_eq!(changes[1].delta_raw, "2500000");
        assert_eq!(changes[1].delta_ui, "2.5");
    }

    #[test]
    fn ignores_incomplete_rpc_token_balance_entries() {
        let input = serde_json::json!([{"accountIndex": 0, "mint": "mint"}]);
        assert!(token_balance_changes(Some(&input), None).is_empty());
    }
}
