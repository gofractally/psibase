//! Which token is handed out, and what a sign-in plants.
//!
//! Every read of a stored token that hands it to a caller, a request or a
//! cookie goes through `read_stored`: a token that has expired, is within
//! the margin of expiring or has no readable `exp` (query_token.rs) is
//! forgotten and not handed out.

use crate::query_token;

/// Seconds `token` can still be used for as of `now` (Unix seconds); none
/// when it is to be treated as expired or its `exp` cannot be read.
fn usable_for(token: &str, now: i64) -> Option<i64> {
    query_token::remaining_lifetime(token, now)
        .ok()
        .filter(|remaining| *remaining > 0)
}

/// The stored token, if it can still be used; otherwise `forget` is called
/// and there is none.
pub fn read_stored(stored: Option<String>, now: i64, forget: impl FnOnce()) -> Option<String> {
    let token = stored?;
    if usable_for(&token, now).is_some() {
        Some(token)
    } else {
        forget();
        None
    }
}

/// What a sign-in stores and plants as the app's cookie.
#[derive(Debug, PartialEq)]
pub struct Planted {
    pub token: String,
    /// The cookie's `Max-Age`: the token's remaining life.
    pub max_age: i32,
}

/// Said when the token just minted cannot be used. The node gives a token
/// with life left by its own clock, so this device's clock is the likely cause.
pub const UNUSABLE: &str =
    "The session the node gave has already expired. Check this device's clock.";

#[derive(Debug, PartialEq)]
pub enum SignInError<E> {
    /// No token could be minted.
    Mint(E),
    /// The token just minted cannot be used: nothing is planted.
    Unusable,
}

/// The token a sign-in uses: the stored one while it can still be used,
/// otherwise a new one from `mint` (the stored one is forgotten first).
pub fn for_sign_in<E>(
    stored: Option<String>,
    now: i64,
    forget: impl FnOnce(),
    mint: impl FnOnce() -> Result<String, E>,
) -> Result<Planted, SignInError<E>> {
    let token = match read_stored(stored, now, forget) {
        Some(token) => token,
        None => mint().map_err(SignInError::Mint)?,
    };
    let remaining = usable_for(&token, now).ok_or(SignInError::Unusable)?;
    Ok(Planted {
        token,
        max_age: query_token::cookie_max_age(remaining),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
    use std::cell::Cell;

    const NOW: i64 = 1_000_000;

    fn token(payload: &str) -> String {
        format!(
            "{}.{}.{}",
            URL_SAFE_NO_PAD.encode(r#"{"alg":"HS256","typ":"JWT"}"#),
            URL_SAFE_NO_PAD.encode(payload),
            URL_SAFE_NO_PAD.encode("signature")
        )
    }

    fn expiring_in(seconds: i64) -> String {
        token(&format!(r#"{{"exp":{}}}"#, NOW + seconds))
    }

    /// Stored tokens that must not be handed out: expired, within 30
    /// seconds of `exp`, and without a readable `exp`.
    fn dead_tokens() -> Vec<String> {
        vec![
            expiring_in(-3600),
            expiring_in(0),
            expiring_in(30),
            token(r#"{"sub":"alice"}"#),
            "not a token".to_string(),
        ]
    }

    #[test]
    fn a_stored_token_that_cannot_be_used_is_forgotten_and_not_handed_back() {
        for dead in dead_tokens() {
            let forgotten = Cell::new(false);
            let read = read_stored(Some(dead.clone()), NOW, || forgotten.set(true));
            assert_eq!(read, None, "{dead}");
            assert!(forgotten.get(), "{dead}");
        }
    }

    #[test]
    fn a_stored_token_with_life_left_is_handed_back_and_kept() {
        let live = expiring_in(31);
        let read = read_stored(Some(live.clone()), NOW, || panic!("forgotten"));
        assert_eq!(read, Some(live));
        assert_eq!(read_stored(None, NOW, || panic!("forgotten")), None);
    }

    #[test]
    fn sign_in_with_a_dead_stored_token_mints_and_does_not_plant_it_again() {
        let minted = expiring_in(3600);
        for dead in dead_tokens() {
            let forgotten = Cell::new(false);
            let planted = for_sign_in(
                Some(dead.clone()),
                NOW,
                || forgotten.set(true),
                || Ok::<_, ()>(minted.clone()),
            )
            .unwrap();
            assert_eq!(planted.token, minted, "{dead}");
            assert!(forgotten.get(), "{dead}");
        }
    }

    #[test]
    fn sign_in_reuses_a_stored_token_with_life_left() {
        let live = expiring_in(600);
        let planted = for_sign_in(
            Some(live.clone()),
            NOW,
            || panic!("forgotten"),
            || -> Result<String, ()> { panic!("minted") },
        )
        .unwrap();
        assert_eq!(planted.token, live);
    }

    #[test]
    fn the_cookie_lasts_as_long_as_the_token() {
        // 30 seconds short of `exp`: the margin of query_token.rs.
        let stored = for_sign_in(
            Some(expiring_in(600)),
            NOW,
            || (),
            || -> Result<String, ()> { panic!("minted") },
        )
        .unwrap();
        assert_eq!(stored.max_age, 570);

        let minted = for_sign_in(None, NOW, || (), || Ok::<_, ()>(expiring_in(3600))).unwrap();
        assert_eq!(minted.max_age, 3570);
    }

    #[test]
    fn nothing_is_planted_when_no_usable_token_can_be_had() {
        let failed = for_sign_in(Some(expiring_in(-1)), NOW, || (), || Err("no node"));
        assert_eq!(failed, Err(SignInError::Mint("no node")));

        for dead in dead_tokens() {
            let unusable = for_sign_in(None, NOW, || (), || Ok::<_, ()>(dead.clone()));
            assert_eq!(unusable, Err(SignInError::Unusable), "{dead}");
        }
        assert_eq!(
            UNUSABLE,
            "The session the node gave has already expired. Check this device's clock."
        );
    }
}
