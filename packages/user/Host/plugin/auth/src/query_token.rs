use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::{de, Deserialize, Deserializer};
use std::fmt;

// The chain checks `exp` against its own clock, which can run ahead of the
// browser's, so a token about to expire can fail its first query.
const EXPIRY_MARGIN_SECS: i64 = 30;

// Must match the 30-day query-token lifetime minted by `RTransact`
// (`std::chrono::days(30)` in `packages/system/Transact/src/RTransact.cpp`).
const CHAIN_TOKEN_LIFETIME_SECS: i64 = 30 * 24 * 60 * 60;

const REFRESH_AGE_SECS: i64 = 24 * 60 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TokenState {
    Fresh,
    Stale,
    Expired,
}

impl TokenState {
    pub(crate) fn is_live(self) -> bool {
        !matches!(self, Self::Expired)
    }

    pub(crate) fn is_fresh(self) -> bool {
        matches!(self, Self::Fresh)
    }
}

/// Unix seconds as a decimal string, psio's JSON form for a 64-bit integer.
struct UnixSeconds(i64);

impl<'de> Deserialize<'de> for UnixSeconds {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> de::Visitor<'de> for Visitor {
            type Value = UnixSeconds;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("Unix seconds as a decimal string")
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                if v.starts_with('+') {
                    return Err(E::invalid_value(de::Unexpected::Str(v), &self));
                }
                v.parse().map(UnixSeconds).map_err(E::custom)
            }
        }

        deserializer.deserialize_any(Visitor)
    }
}

#[derive(Deserialize)]
struct Claims {
    exp: UnixSeconds,
}

fn token_expiry(token: &str) -> Result<i64, String> {
    let mut segments = token.split('.');
    let (Some(_), Some(payload), Some(_), None) = (
        segments.next(),
        segments.next(),
        segments.next(),
        segments.next(),
    ) else {
        return Err("expected 3 JWT segments".to_string());
    };
    let payload = URL_SAFE_NO_PAD
        .decode(payload)
        .map_err(|e| format!("JWT payload is not unpadded base64url: {e}"))?;
    let claims: Claims = serde_json::from_slice(&payload)
        .map_err(|e| format!("JWT payload has no readable exp: {e}"))?;
    Ok(claims.exp.0)
}

fn remaining_lifetime_from_exp(exp: i64, now: i64) -> i64 {
    exp.saturating_sub(EXPIRY_MARGIN_SECS).saturating_sub(now)
}

/// Seconds `token` stays usable as of `now` (Unix seconds); zero or negative
/// once it is to be treated as expired. Errs when the token has no readable `exp`.
pub fn remaining_lifetime(token: &str, now: i64) -> Result<i64, String> {
    token_expiry(token).map(|exp| remaining_lifetime_from_exp(exp, now))
}

/// Classifies `token` as of `now` (Unix seconds): `Fresh` when live and issued
/// less than 24 hours ago, `Stale` when live but at least 24 hours old, or
/// `Expired` once past the expiry margin. Errs when the token has no readable `exp`.
pub(crate) fn token_state(token: &str, now: i64) -> Result<TokenState, String> {
    let exp = token_expiry(token)?;
    if remaining_lifetime_from_exp(exp, now) <= 0 {
        return Ok(TokenState::Expired);
    }
    let issued_at = exp.saturating_sub(CHAIN_TOKEN_LIFETIME_SECS);
    if now.saturating_sub(issued_at) < REFRESH_AGE_SECS {
        Ok(TokenState::Fresh)
    } else {
        Ok(TokenState::Stale)
    }
}

/// Cookie `Max-Age` for a token with `remaining` seconds of lifetime, clamped
/// to the non-negative `int` that `set-host-cookie` accepts; 0 expires the cookie.
pub fn cookie_max_age(remaining: i64) -> i32 {
    remaining.clamp(0, i64::from(i32::MAX)) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token_with_payload(payload: &str) -> String {
        format!(
            "{}.{}.{}",
            URL_SAFE_NO_PAD.encode(r#"{"alg":"HS256","typ":"JWT"}"#),
            URL_SAFE_NO_PAD.encode(payload),
            URL_SAFE_NO_PAD.encode("signature")
        )
    }

    #[test]
    fn expired_from_margin_before_exp() {
        let token = token_with_payload(r#"{"exp":"1000"}"#);
        assert_eq!(remaining_lifetime(&token, 969), Ok(1));
        assert_eq!(remaining_lifetime(&token, 970), Ok(0));
        assert_eq!(remaining_lifetime(&token, 2000), Ok(-1030));
    }

    #[test]
    fn unreadable_exp_is_an_error() {
        for payload in [
            r#"{"sub":"alice"}"#,
            r#"{"exp":null}"#,
            r#"{"exp":1000}"#,
            r#"{"exp":-1}"#,
            r#"{"exp":1000.5}"#,
            r#"{"exp":"1e3"}"#,
            r#"{"exp":"+1000"}"#,
            r#"{"exp":" 1000"}"#,
            "not json",
        ] {
            assert!(
                remaining_lifetime(&token_with_payload(payload), 0).is_err(),
                "{payload}"
            );
        }
    }

    #[test]
    fn malformed_token_is_an_error() {
        let token = token_with_payload(r#"{"exp":"1000"}"#);
        let padded_payload = format!(
            "{}.{}.{}",
            URL_SAFE_NO_PAD.encode("{}"),
            base64::engine::general_purpose::URL_SAFE.encode(r#"{"exp":"1000"}"#),
            URL_SAFE_NO_PAD.encode("signature")
        );
        for bad in [
            "",
            "abc",
            &token[..token.rfind('.').unwrap()],
            &format!("{token}.extra"),
            &padded_payload,
            &token.replace('.', "+."),
        ] {
            assert!(remaining_lifetime(bad, 0).is_err(), "{bad}");
        }
    }

    #[test]
    fn max_age_clamped_to_cookie_range() {
        assert_eq!(cookie_max_age(-5), 0);
        assert_eq!(cookie_max_age(0), 0);
        assert_eq!(cookie_max_age(3600), 3600);
        assert_eq!(cookie_max_age(i64::MAX), i32::MAX);
    }
}
