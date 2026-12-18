//! EXAMPLE ISSUER: an issuer that approves who may hold its token.
//!
//! Its tokens proxy `accept` (`Proxies::ACCEPT`): when an account for which
//! nothing was recorded in advance asks to hold one, the token service
//! calls `onAccept` here. The handler answers from this service's own
//! list: an account on it gets "continue" (the token service then opens
//! its balance), any other is refused, with this service's message.
//!
//! One account issues several tokens: a handler is told which. Token
//! rule 0 approves the accounts on the list; rule 1 approves everybody
//! (and exists to show that the number is honoured).
#![allow(non_snake_case)]

/// The token service: the only caller a handler answers.
pub const TOKENS: psibase::AccountNumber = psibase::account!("tokens");

/// Aborts the transaction with `message` unless `ok`.
pub fn check(ok: bool, message: &str) {
    if !ok {
        psibase::abort_message(message);
    }
}

#[psibase::service_tables]
pub mod tables {
    use psibase::AccountNumber;

    /// A token this service issues, and its rule.
    #[table(name = "TokenTable", index = 0)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Token {
        #[primary_key]
        pub token: u32,
        pub rule: u8,
    }

    /// An account that may hold a token.
    #[table(name = "AllowedTable", index = 1)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Allowed {
        pub token: u32,
        pub account: AccountNumber,
    }
    impl Allowed {
        #[primary_key]
        fn pk(&self) -> (u32, AccountNumber) {
            (self.token, self.account)
        }
    }
}

#[psibase::service(name = "ti-approve", tables = "tables")]
pub mod service {
    use crate::tables::*;
    use crate::{check, TOKENS};
    use psibase::services::token_types::{Precision, Quantity};
    use psibase::services::tokens::{self, Wrapper as Tokens};
    use psibase::*;

    fn only_me() {
        check(
            get_sender() == get_service(),
            "only this service's own account",
        );
    }

    /// THE TERMS PAGE of each token this service issues, at
    /// `/token/<symbol or number>/terms` on this service's host: the one
    /// every issuer serves (`tokens-terms`; gofractally/psibase#2404,
    /// decision 33). This service's own text is its site's file
    /// `/token/terms.txt`. Every other request goes to the site.
    #[action]
    #[allow(non_snake_case, unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        tokens_terms::serve(&request)
    }

    /// Creates a token that this service approves the holders of, mints
    /// 1,000 of it and gives its number. `rule`: 0 the list, 1 everybody.
    #[action]
    fn newToken(rule: u8) -> u32 {
        only_me();
        let tokens = Tokens::call();
        let token = tokens.createWith(
            Precision::new(4).unwrap(),
            Quantity::new(1_000_000_0000),
            tokens::TokenSettings::ISSUER_SEES_ALL,
            tokens::Proxies::ACCEPT,
        );
        tokens.mint(token, Quantity::new(1_000_0000), "".into());
        tokens.setProxies(token, tokens::Proxies::ACCEPT);
        TokenTable::read_write()
            .put(&Token { token, rule })
            .unwrap();
        token
    }

    /// Puts an account on a token's list, or takes it off.
    #[action]
    fn allow(token_id: u32, account: AccountNumber, allowed: bool) {
        only_me();
        let table = AllowedTable::read_write();
        if allowed {
            table
                .put(&Allowed {
                    token: token_id,
                    account,
                })
                .unwrap();
        } else {
            table.erase(&(token_id, account));
        }
    }

    /// THE HANDLER. "Continue" (false) for an approved account; abort
    /// for any other.
    #[action]
    fn onAccept(token_id: u32, account: AccountNumber) -> bool {
        check(
            get_sender() == TOKENS,
            "only the token service asks an issuer",
        );
        let Some(token) = TokenTable::read().get_index_pk().get(&token_id) else {
            abort_message("ti-approve: not a token of this issuer");
        };
        let listed = AllowedTable::read()
            .get_index_pk()
            .get(&(token_id, account))
            .is_some();
        check(
            token.rule == 1 || listed,
            "ti-approve: this account is not on the issuer's list",
        );
        false
    }
}
