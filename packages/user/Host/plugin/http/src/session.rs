//! The current user's session, as a request sees it.
//!
//! Every request this plugin sends carries the current user's token when
//! there is one; nothing here tells a private endpoint from a public one.
//! So when the session has expired (host:auth then answers no token), a
//! request goes out without a token: a public read is answered as for a
//! visitor, and the node refuses a private one itself. Only a call that
//! cannot be made without the user's token (`required`) fails here.

pub const EXPIRED: &str = "Your session has expired. Sign in again.";
pub const NOBODY: &str = "No authenticated user";

#[derive(Debug, PartialEq)]
pub enum Session {
    /// Nobody is signed in to the app.
    Nobody,
    /// A user is signed in and their token can be used.
    Live(String),
    /// A user is signed in and no usable token is held for them.
    Expired,
}

impl Session {
    /// `user`: who the app is signed in as. `token_of`: their token, if
    /// one that can still be used is held.
    pub fn of(user: Option<String>, token_of: impl FnOnce(&str) -> Option<String>) -> Self {
        match user {
            None => Session::Nobody,
            Some(user) => token_of(&user).map_or(Session::Expired, Session::Live),
        }
    }

    /// The token a request is sent with; none sends it as a visitor's.
    pub fn bearer(&self) -> Option<&str> {
        match self {
            Session::Live(token) => Some(token),
            Session::Nobody | Session::Expired => None,
        }
    }

    /// The token, for a call that cannot be made without one.
    pub fn required(&self) -> Result<&str, &'static str> {
        match self {
            Session::Live(token) => Ok(token),
            Session::Nobody => Err(NOBODY),
            Session::Expired => Err(EXPIRED),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expired() -> Session {
        Session::of(Some("alice".to_string()), |_| None)
    }

    #[test]
    fn a_call_that_needs_the_session_is_refused_when_it_has_expired() {
        assert_eq!(
            expired().required(),
            Err("Your session has expired. Sign in again.")
        );
    }

    #[test]
    fn a_read_goes_out_without_a_token_when_the_session_has_expired() {
        assert_eq!(expired().bearer(), None);
    }

    #[test]
    fn a_live_session_sends_the_users_token() {
        let session = Session::of(Some("alice".to_string()), |user| {
            assert_eq!(user, "alice");
            Some("token".to_string())
        });
        assert_eq!(session.bearer(), Some("token"));
        assert_eq!(session.required(), Ok("token"));
    }

    #[test]
    fn nobody_signed_in_is_not_an_expired_session() {
        let session = Session::of(None, |_| panic!("no user to ask for"));
        assert_eq!(session.bearer(), None);
        assert_eq!(session.required(), Err("No authenticated user"));
    }
}
