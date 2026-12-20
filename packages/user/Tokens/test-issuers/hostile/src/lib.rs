//! TEST ISSUER: a hostile issuer, for the tests that hold the token
//! service to "whatever an issuer's contract does, the damage stays in
//! its own token". Not an example to copy.
//!
//! Its token proxies `transfer`. What `onTransfer` does is a mode this
//! service's account sets (`setMode`):
//!
//! | mode | the handler |
//! |---|---|
//! | 0 | "continue" |
//! | 1 | takes the whole amount from the source by `baseTransfer`, then "continue" |
//! | 2 | freezes the source, then "continue" |
//! | 3 | calls the proxied `transfer` of the same token again (it is asked again, and so on); the fourth time it is asked it aborts |
//! | 8 | the same, twice deep, and then "continue" all the way out |
//! | 9 | the same WITHOUT END: it never stops itself. The node must end the transaction cleanly. In the tester this kills the run today (gofractally/psibase#2409: the trace of calls nested that deep cannot be packed), so no test that runs by default uses it |
//! | 4 | clears its proxy bit, then "continue" |
//! | 5 | "handled", having done nothing |
//! | 6 | aborts, with its message |
//! | 7 | takes HALF the amount from the source by `baseTransfer`, then "continue" |
//! | 10 to 19 | `attack(mode - 10, ..)` on ANOTHER issuer's token, then "continue" |
//!
//! `attack` is also an action of its own, for the same attempts made
//! outside a handler.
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

    #[table(name = "ModeTable", index = 0)]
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
    pub struct Mode {
        pub mode: u8,
        /// Another issuer's token, and an account that holds it.
        pub other: u32,
        pub victim: AccountNumber,
        /// How many times the handler has been entered.
        pub asked: u32,
    }
    impl Mode {
        #[primary_key]
        fn pk(&self) {}
    }
}

// (Recursive: in mode 3 its handler calls the token service's proxied
// transfer, which calls this handler again; without it the service
// library would stop the second entry here, before the token service's
// own bound, the node's call depth, is what ends it.)
#[psibase::service(name = "ti-hostile", tables = "tables", recursive = true)]
pub mod service {
    use crate::tables::*;
    use crate::{check, TOKENS};
    use psibase::services::token_types::{Precision, Quantity};
    use psibase::services::tokens::{
        self, Address, Proxies, Terms, TransferFlags, Wrapper as Tokens,
    };
    use psibase::*;

    fn only_me() {
        check(
            get_sender() == get_service(),
            "only this service's own account",
        );
    }

    /// Creates a token that proxies transfers (and may proxy set-up and
    /// reads), mints 1,000 and gives its number.
    #[action]
    fn newToken() -> u32 {
        only_me();
        let tokens = Tokens::call();
        let token = tokens.createWith(
            Precision::new(0).unwrap(),
            Quantity::new(1_000_000),
            tokens::TokenSettings::ISSUER_SEES_ALL,
            tokens::Proxies::TRANSFER | tokens::Proxies::SET_UP | tokens::Proxies::READ,
        );
        tokens.mint(token, Quantity::new(1_000), "".into());
        tokens.setProxies(token, tokens::Proxies::TRANSFER);
        token
    }

    #[action]
    fn setMode(mode: u8, other: u32, victim: AccountNumber) {
        only_me();
        ModeTable::read_write()
            .put(&Mode {
                mode,
                other,
                victim,
                asked: 0,
            })
            .unwrap();
    }

    /// How many times the handler has been entered since `setMode`.
    #[action]
    fn asked() -> u32 {
        ModeTable::read()
            .get_index_pk()
            .get(&())
            .map_or(0, |m| m.asked)
    }

    /// One attempt on ANOTHER issuer's token `other`, of which `victim`
    /// holds some. Each must fail, and with it the transaction.
    #[action]
    fn attack(kind: u8, other: u32, victim: AccountNumber) {
        attempt(kind, other, victim);
    }

    fn attempt(kind: u8, other: u32, victim: AccountNumber) {
        let tokens = Tokens::call();
        let me = get_service();
        let theirs = Address::own(victim);
        match kind {
            0 => drop(tokens.baseTransfer(
                other,
                theirs,
                Address::own(me),
                Quantity::new(1),
                "".into(),
                Vec::new(),
                TransferFlags::NONE,
                Terms::NONE,
            )),
            1 => drop(tokens.issuerEvent(
                other,
                theirs,
                Address::own(me),
                Quantity::new(1),
                "".into(),
                Vec::new(),
            )),
            2 => tokens.freeze(other, theirs, true),
            3 => tokens.setProxies(other, tokens::Proxies::TRANSFER),
            4 => tokens.cancel(other, 0),
            5 => tokens.sweep(other, vec![theirs], Vec::new(), Vec::new(), false),
            6 => tokens.baseSetOrder(other, theirs, true, None),
            7 => tokens.baseSetOffer(
                other,
                tokens::Kind::FIRST_FREE,
                Some(tokens::Terms::TRUSTEE_WITHDRAWS),
            ),
            8 => {
                tokens.baseGetEscrow(other, theirs);
            }
            // The ordinary transfer, as a stranger to the address.
            9 => drop(tokens.transfer(
                other,
                theirs,
                Address::own(me),
                Quantity::new(1),
                "".into(),
                Vec::new(),
                TransferFlags::NONE,
                Terms::NONE,
            )),
            _ => abort_message("ti-hostile: no such attack"),
        }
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
        check(
            get_sender() == TOKENS,
            "only the token service asks an issuer",
        );
        let table = ModeTable::read_write();
        let mut mode = table.get_index_pk().get(&()).unwrap_or(Mode {
            mode: 0,
            other: 0,
            victim: AccountNumber::new(0),
            asked: 0,
        });
        mode.asked += 1;
        table.put(&mode).unwrap();
        let tokens = Tokens::call();
        let me = get_service();
        match mode.mode {
            1 => drop(tokens.baseTransfer(
                token_id,
                from,
                Address::own(me),
                amount,
                "taken".into(),
                Vec::new(),
                TransferFlags::NONE,
                Terms::NONE,
            )),
            7 => drop(tokens.baseTransfer(
                token_id,
                from,
                Address::own(me),
                Quantity::new(amount.value / 2),
                "half".into(),
                Vec::new(),
                TransferFlags::NONE,
                Terms::NONE,
            )),
            2 => tokens.freeze(token_id, from, true),
            // (Left to itself this goes on until the node's stack budget
            // ends the transaction. It stops itself earlier only because
            // the tester cannot hand back the trace of calls nested that
            // deep: a packed trace nests about four levels for each call,
            // and the packing stops at 64.)
            3 if mode.asked >= 4 => abort_message("ti-hostile: deep enough"),
            3 | 9 => drop(tokens.transfer(
                token_id,
                Address::own(me),
                to,
                Quantity::new(1),
                "again".into(),
                Vec::new(),
                TransferFlags::NONE,
                Terms::NONE,
            )),
            8 if mode.asked <= 2 => drop(tokens.transfer(
                token_id,
                Address::own(me),
                to,
                Quantity::new(1),
                "again".into(),
                Vec::new(),
                TransferFlags::NONE,
                Terms::NONE,
            )),
            4 => tokens.setProxies(token_id, Proxies::NONE),
            5 => return true,
            6 => abort_message("ti-hostile: refused"),
            kind @ 10..=19 => attempt(kind - 10, mode.other, mode.victim),
            _ => {}
        }
        false
    }
}
