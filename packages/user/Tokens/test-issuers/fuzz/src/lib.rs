//! TEST ISSUER: answers exactly as `tokens_core::model::fuzz::handler`
//! does in the model, so that the model and the chain can be played the
//! same random sequence with proxied tokens and must agree. The test
//! puts this code on each account that issues tokens in the sequence.
//!
//! A transfer: where the amount is a multiple of 5 it first takes one
//! unit from the source to its own balance by `baseTransfer`; then by
//! the amount modulo 3: continue, handled, refused. An acceptance: every
//! account with an even number. A set-up: lets setting through, swallows
//! clearing. A read: lets a balance be read, answers 42 for an escrow.
#![allow(non_snake_case)]

/// The token service: the only caller a handler answers.
pub const TOKENS: psibase::AccountNumber = psibase::account!("tokens");

/// Aborts the transaction with `message` unless `ok`.
pub fn check(ok: bool, message: &str) {
    if !ok {
        psibase::abort_message(message);
    }
}

#[psibase::service(name = "ti-fuzz")]
pub mod service {
    use crate::{check, TOKENS};
    use psibase::services::token_types::Quantity;
    use psibase::services::tokens::{
        self, Address, Kind, Orders, Terms, TransferFlags, Wrapper as Tokens,
    };
    use psibase::*;

    fn only_tokens() {
        check(
            get_sender() == TOKENS,
            "only the token service asks an issuer",
        );
    }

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
        only_tokens();
        let of_token = from.kind == tokens::Kind::UNISSUED || from.kind == tokens::Kind::RETIRED;
        if amount.value % 5 == 0 && !of_token {
            Tokens::call().baseTransfer(
                token_id,
                from,
                Address::own(get_service()),
                Quantity::new(1),
                "fee".into(),
                Vec::new(),
                TransferFlags::NONE,
                Terms::NONE,
            );
        }
        match amount.value % 3 {
            0 => false,
            1 => true,
            _ => abort_message("the issuer's service refused"),
        }
    }

    #[action]
    fn onAccept(token_id: u32, account: AccountNumber) -> bool {
        only_tokens();
        let _ = token_id;
        check(
            account.value % 2 == 0,
            "the issuer has not approved this account",
        );
        false
    }

    #[action]
    #[allow(unused_variables)]
    fn onSetOrder(
        token_id: u32,
        sender: AccountNumber,
        address: Address,
        on: bool,
        terms: Option<Terms>,
    ) -> bool {
        only_tokens();
        !on
    }

    #[action]
    #[allow(unused_variables)]
    fn onSetOffer(
        token_id: u32,
        sender: AccountNumber,
        kind: Kind,
        terms: Option<Terms>,
    ) -> bool {
        only_tokens();
        terms.is_none()
    }

    #[action]
    #[allow(unused_variables)]
    fn onRead(token_id: u32, asker: AccountNumber, address: Address) -> Option<tokens::Escrow> {
        only_tokens();
        let own = address.trustee == address.beneficiary
            && address.kind == tokens::Kind::NONE
            && address.tag.is_empty();
        if own {
            None
        } else {
            Some(tokens::Escrow {
                amount: Quantity::new(42),
                terms: Terms::NONE,
                orders: Orders::NONE,
                exists: true,
            })
        }
    }
}
