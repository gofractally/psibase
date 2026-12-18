//! EXAMPLE ISSUER: a token that moves only where its issuer allows.
//!
//! Its tokens proxy `transfer` (`Proxies::TRANSFER`); the handler aborts,
//! with its own message, unless the token's rule holds, and otherwise
//! answers "continue". Rule 0, NON-TRANSFERABLE: funds move only from
//! the issuer or back to the issuer (its balance or the retired
//! address): a badge, a ticket, a credential. Rule 1, ALLOW-LISTED: in
//! addition, to an address whose beneficiary is on this service's list.
//! One account issues both kinds: the handler is told which token.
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

    /// An account a rule-1 token may be paid to.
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

#[psibase::service(name = "ti-allow", tables = "tables")]
pub mod service {
    use crate::tables::*;
    use crate::{check, TOKENS};
    use psibase::services::token_types::{Precision, Quantity};
    use psibase::services::tokens::{self, Address, Terms, TransferFlags, Wrapper as Tokens};
    use psibase::*;

    fn only_me() {
        check(
            get_sender() == get_service(),
            "only this service's own account",
        );
    }

    /// Creates a token (rule 0 non-transferable, 1 allow-listed), mints
    /// 1,000 of it and gives its number.
    #[action]
    fn newToken(rule: u8) -> u32 {
        only_me();
        let tokens = Tokens::call();
        let token = tokens.createWith(
            Precision::new(0).unwrap(),
            Quantity::new(1_000_000),
            tokens::TokenSettings::ISSUER_SEES_ALL,
            tokens::Proxies::TRANSFER,
        );
        tokens.mint(token, Quantity::new(1_000), "".into());
        tokens.setProxies(token, tokens::Proxies::TRANSFER);
        TokenTable::read_write()
            .put(&Token { token, rule })
            .unwrap();
        token
    }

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

    /// THE HANDLER: abort unless the rule holds, else "continue".
    #[action]
    #[allow(clippy::too_many_arguments, unused_variables)]
    fn onTransfer(
        token_id: u32,
        sender: AccountNumber,
        from: Address,
        to: Address,
        amount: Quantity,
        memo: String,
        data: Vec<u8>,
        flags: TransferFlags,
        terms: Terms,
    ) -> bool {
        check(
            get_sender() == TOKENS,
            "only the token service asks an issuer",
        );
        let me = get_service();
        let Some(token) = TokenTable::read().get_index_pk().get(&token_id) else {
            abort_message("ti-allow: not a token of this issuer");
        };
        let to_issuer = to.trustee == me && to.beneficiary == me;
        if sender == me || to_issuer {
            return false;
        }
        if token.rule == 1
            && AllowedTable::read()
                .get_index_pk()
                .get(&(token_id, to.beneficiary))
                .is_some()
        {
            return false;
        }
        abort_message(if token.rule == 1 {
            "ti-allow: the receiver is not on this token's list"
        } else {
            "ti-allow: this token is not transferable"
        });
    }
}
