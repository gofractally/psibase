use serde::Deserialize;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use tokens_core::decimal;

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[cfg_attr(target_family = "wasm", derive(psibase_plugin::ErrorEnum))]
#[repr(u32)]
pub enum ErrorType {
    #[error("Invalid name market quote")]
    InvalidQuote = 1,
    #[error("Name is not available")]
    Unavailable,
    #[error("Invalid maximum cost for the quoted precision")]
    InvalidCap,
    #[error("Quoted price exceeds the maximum cost")]
    OverCap,
    #[error("Expected a nonzero NFT id")]
    InvalidId,
}

pub fn quote_query(name: &str) -> String {
    let name = serde_json::Value::String(name.into());
    format!("query {{ quote(name: {name}) {{ available price tokenId precision }} }}")
}

pub fn id_query(name: &str) -> String {
    // Spread purchases across the id space without drawing new randomness
    // when the host replays a call during signing.
    let mut hash = DefaultHasher::new();
    name.hash(&mut hash);
    let begin = (hash.finish() as u32).max(1);
    format!("query {{ firstAvailableId(begin: {begin}) }}")
}

#[derive(Deserialize)]
struct Response<T> {
    data: T,
}

pub fn available_id(json: &str) -> Result<u32, ErrorType> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Choice {
        first_available_id: std::num::NonZeroU32,
    }
    let response: Response<Choice> =
        serde_json::from_str(json).map_err(|_| ErrorType::InvalidId)?;
    Ok(response.data.first_available_id.get())
}

#[derive(Debug)]
pub struct Quote {
    pub price: u64,
    pub token_id: Option<u32>,
    pub precision: u8,
}

pub fn checked_quote(json: &str, max_cost: &str) -> Result<Quote, ErrorType> {
    #[derive(Deserialize)]
    struct Data {
        quote: RawQuote,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct RawQuote {
        available: bool,
        price: String,
        token_id: Option<u32>,
        precision: u8,
    }

    let response: Response<Data> =
        serde_json::from_str(json).map_err(|_| ErrorType::InvalidQuote)?;
    let raw = response.data.quote;
    if !raw.available {
        return Err(ErrorType::Unavailable);
    }
    if !raw.price.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ErrorType::InvalidQuote);
    }
    let price: u64 = raw.price.parse().map_err(|_| ErrorType::InvalidQuote)?;
    if (price == 0) != raw.token_id.is_none() {
        return Err(ErrorType::InvalidQuote);
    }
    let cap = decimal::parse(max_cost, raw.precision).ok_or(ErrorType::InvalidCap)?;
    if price > cap {
        return Err(ErrorType::OverCap);
    }
    Ok(Quote {
        price,
        token_id: raw.token_id,
        precision: raw.precision,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response(available: bool, price: &str, token: Option<u32>) -> String {
        serde_json::json!({"data": {"quote": {
            "available": available, "price": price, "tokenId": token, "precision": 2
        }}})
        .to_string()
    }

    #[test]
    fn cap_is_in_decimals_but_only_the_quote_is_paid() {
        let json = response(true, "125", Some(4));
        for cap in ["1.25", "2"] {
            let q = checked_quote(&json, cap).unwrap();
            assert_eq!(q.token_id, Some(4));
            assert_eq!(q.price, 125);
            assert_eq!(decimal::format(q.price, q.precision), "1.25");
        }
        assert_eq!(
            checked_quote(&json, "1.24").unwrap_err(),
            ErrorType::OverCap
        );
        for cap in ["-1", "1.251", "1e2", "18446744073709551616"] {
            assert_eq!(
                checked_quote(&json, cap).unwrap_err(),
                ErrorType::InvalidCap
            );
        }
    }

    #[test]
    fn free_names_have_no_payment_token() {
        let q = checked_quote(&response(true, "0", None), "0").unwrap();
        assert_eq!((q.price, q.token_id), (0, None));
        for json in [
            response(true, "1", None),
            response(true, "0", Some(4)),
            response(true, "1.25", Some(4)),
            response(true, "18446744073709551616", Some(4)),
        ] {
            assert_eq!(
                checked_quote(&json, "2").unwrap_err(),
                ErrorType::InvalidQuote
            );
        }
        let unavailable = response(false, "0", None);
        assert_eq!(
            checked_quote(&unavailable, "0").unwrap_err(),
            ErrorType::Unavailable
        );
    }

    #[test]
    fn queries_escape_names_and_use_the_nft_services_choice() {
        assert!(quote_query("a\"b\nc").contains(r#"quote(name: "a\"b\nc")"#));
        assert_eq!(id_query("alice"), id_query("alice"));
        assert_eq!(available_id(r#"{"data":{"firstAvailableId":42}}"#), Ok(42));
        assert_eq!(
            available_id(r#"{"data":{"firstAvailableId":0}}"#),
            Err(ErrorType::InvalidId)
        );
    }
}
