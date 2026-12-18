//! EXAMPLE ISSUER: a token that charges a fee on every payment.
//!
//! Its tokens proxy `transfer` (`Proxies::TRANSFER`). On each call the
//! handler takes 1% of the amount (at least one unit) from the address
//! the funds leave to this service's own balance (its treasury), by the
//! token service's `baseTransfer`, and then answers "continue": the
//! token service runs the transfer the sender asked for, as the sender.
//! So the standard wallet, an exchange or any other caller uses the
//! token with the ordinary `transfer`; the fee is this contract's.
//!
//! WHAT PAYS A FEE: a transfer out of the sender's OWN BALANCE to an
//! address that is not this issuer's and not the retired address. What
//! does not: the issuer's own transfers (it would pay itself), a burn,
//! a transfer to the issuer, and anything out of an escrow (claiming a
//! payment that waited, a withdrawal): the fee was charged when the
//! funds left a balance. The base actions never ask the issuer, so the
//! fee's own movement is not charged again.
//!
//! A sender needs the amount and the fee: with less, the built-in
//! transfer that follows fails and the whole transaction with it, the
//! fee included.
#![allow(non_snake_case)]

/// The token service: the only caller a handler answers.
pub const TOKENS: psibase::AccountNumber = psibase::account!("tokens");

/// Aborts the transaction with `message` unless `ok`.
pub fn check(ok: bool, message: &str) {
    if !ok {
        psibase::abort_message(message);
    }
}

/// The fee on `amount`: 1%, at least one unit.
pub fn fee(amount: u64) -> u64 {
    (amount / 100).max(1)
}

#[psibase::service_tables]
pub mod tables {
    /// A token this service issues, and what it has collected.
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
        pub collected: u64,
    }
}

#[psibase::service(name = "fee-issuer", tables = "tables")]
pub mod service {
    use crate::tables::*;
    use crate::{check, TOKENS};
    use psibase::services::token_types::{Precision, Quantity};
    use psibase::services::tokens::{self, Address, Terms, TransferFlags, Wrapper as Tokens};
    use psibase::*;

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

    /// Creates a fee token, mints 1,000,000 of it and gives its number.
    #[action]
    fn newToken() -> u32 {
        check(
            get_sender() == get_service(),
            "only this service's own account",
        );
        let tokens = Tokens::call();
        let token = tokens.createWith(
            Precision::new(4).unwrap(),
            Quantity::new(1_000_000_000_0000),
            tokens::TokenSettings::ISSUER_SEES_ALL,
            tokens::Proxies::TRANSFER,
        );
        tokens.mint(token, Quantity::new(1_000_000_0000), "".into());
        tokens.setProxies(token, tokens::Proxies::TRANSFER);
        TokenTable::read_write()
            .put(&Token {
                token,
                collected: 0,
            })
            .unwrap();
        token
    }

    /// The first token this service created; 0 if none.
    #[action]
    fn getToken() -> u32 {
        TokenTable::read()
            .get_index_pk()
            .iter()
            .next()
            .map_or(0, |t| t.token)
    }

    /// FOR TESTS AND DEMONSTRATIONS, by anybody: mints `amount` of the
    /// first token and pays it to `account` (by the base transfer: it
    /// lands, waits or is refused as that account's balance says).
    #[action]
    fn fund(account: AccountNumber, amount: Quantity) {
        let token = TokenTable::read()
            .get_index_pk()
            .iter()
            .next()
            .map(|t| t.token);
        let Some(token) = token else {
            abort_message("fee-issuer: no token yet");
        };
        let tokens = Tokens::call();
        tokens.mint(token, amount, "".into());
        tokens.baseTransfer(
            token,
            Address::own(get_service()),
            Address::own(account),
            amount,
            "".into(),
            Vec::new(),
            TransferFlags::NONE,
            Terms::NONE,
        );
    }

    /// What the token has collected in fees.
    #[action]
    fn collected(token_id: u32) -> u64 {
        TokenTable::read()
            .get_index_pk()
            .get(&token_id)
            .map_or(0, |t| t.collected)
    }

    /// THE HANDLER: takes the fee, then "continue".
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
        let table = TokenTable::read_write();
        let Some(mut token) = table.get_index_pk().get(&token_id) else {
            abort_message("fee-issuer: not a token of this issuer");
        };
        let from_own_balance = from == Address::own(sender);
        let to_issuer = to.trustee == me && to.beneficiary == me;
        if sender != me && from_own_balance && !to_issuer {
            let fee = crate::fee(amount.value);
            Tokens::call().baseTransfer(
                token_id,
                from,
                Address::own(me),
                Quantity::new(fee),
                "fee".into(),
                Vec::new(),
                TransferFlags::NONE,
                Terms::NONE,
            );
            token.collected += fee;
            table.put(&token).unwrap();
        }
        false
    }
}
