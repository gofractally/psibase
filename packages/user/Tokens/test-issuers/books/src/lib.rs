//! EXAMPLE ISSUER: a token that keeps ITS OWN BOOKS.
//!
//! Every group of the token's actions is proxied (`transfer`, `accept`,
//! set-up, reads) and every call is HANDLED here: the balances are rows
//! of THIS service's table, not the token service's, and the token
//! service runs none of its built-in rule for the token. What the token
//! service still gives it is the interface: a wallet calls the ordinary
//! `accept`, `transfer`, `getBalance` and the ordinary query, and is
//! answered by this contract. That is the whole promise of such a token:
//! the network guarantees its interface and nothing of its accounting.
//!
//! - `onAccept`: records the holder here; handled (the token service
//!   opens no balance row).
//! - `onTransfer`: between two accounts' own balances only, by the
//!   account the funds leave; moves the amount in this table and reports
//!   the movement with `issuerEvent`, which the token service emits as
//!   its own transfer event marked "by the issuer's override", so that
//!   the wallet's history has it. A burn (to the retired address) lowers
//!   the balance and the supply kept here. Handled.
//! - `onRead`: an account's own balance, for that account and for this
//!   issuer. Handled.
//! - `onSetOrder`, `onSetOffer`: refused: this token has no escrows and
//!   no standing orders.
//!
//! It starts with 1,000,000 units in this service's own balance; the
//! issuer pays them out with the ordinary `transfer`, which is proxied
//! like anyone's.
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
        /// What exists of it, in these books.
        pub supply: u64,
    }

    /// An account that accepted a token, and what it holds: THE BOOKS.
    #[table(name = "BalanceTable", index = 1)]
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
    pub struct Balance {
        pub token: u32,
        pub account: AccountNumber,
        pub amount: u64,
    }
    impl Balance {
        #[primary_key]
        fn pk(&self) -> (u32, AccountNumber) {
            (self.token, self.account)
        }
    }
}

#[psibase::service(name = "bk-issuer", tables = "tables")]
pub mod service {
    use crate::tables::*;
    use crate::{check, TOKENS};
    use psibase::services::token_types::{Precision, Quantity};
    use psibase::services::tokens::{
        self, Address, Kind, Orders, Terms, TransferFlags, Wrapper as Tokens,
    };
    use psibase::*;

    const ALL: tokens::Proxies = tokens::Proxies::TRANSFER
        .with(tokens::Proxies::ACCEPT)
        .with(tokens::Proxies::SET_UP)
        .with(tokens::Proxies::READ);

    fn only_tokens() {
        check(
            get_sender() == TOKENS,
            "only the token service asks an issuer",
        );
    }
    fn is_token(token_id: u32) -> Token {
        match TokenTable::read().get_index_pk().get(&token_id) {
            Some(token) => token,
            None => abort_message("bk-issuer: not a token of this issuer"),
        }
    }
    fn own_balance(address: &Address) -> AccountNumber {
        check(
            address.trustee == address.beneficiary
                && address.kind == tokens::Kind::NONE
                && address.tag.is_empty(),
            "bk-issuer: this token is held in balances only",
        );
        address.trustee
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

    /// Creates a token whose books are here, with 1,000,000 units in
    /// this service's balance, and gives its number.
    #[action]
    fn newToken() -> u32 {
        check(
            get_sender() == get_service(),
            "only this service's own account",
        );
        let tokens = Tokens::call();
        let token = tokens.createWith(
            Precision::new(4).unwrap(),
            Quantity::new(1_000_000_0000),
            tokens::TokenSettings::ISSUER_SEES_ALL,
            ALL,
        );
        tokens.setProxies(token, ALL);
        let supply = 1_000_000_0000;
        TokenTable::read_write()
            .put(&Token { token, supply })
            .unwrap();
        BalanceTable::read_write()
            .put(&Balance {
                token,
                account: get_service(),
                amount: supply,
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

    /// FOR TESTS AND DEMONSTRATIONS, by anybody: moves `amount` of the
    /// first token from this service's balance to `account`'s, in these
    /// books (opening the account's entry if it has none), and reports
    /// the movement.
    #[action]
    fn fund(account: AccountNumber, amount: Quantity) {
        let Some(token) = TokenTable::read()
            .get_index_pk()
            .iter()
            .next()
            .map(|t| t.token)
        else {
            abort_message("bk-issuer: no token yet");
        };
        let me = get_service();
        let table = BalanceTable::read_write();
        let mut source = table.get_index_pk().get(&(token, me)).unwrap();
        check(
            source.amount >= amount.value,
            "bk-issuer: insufficient balance",
        );
        source.amount -= amount.value;
        table.put(&source).unwrap();
        let mut dest = table
            .get_index_pk()
            .get(&(token, account))
            .unwrap_or(Balance {
                token,
                account,
                amount: 0,
            });
        dest.amount += amount.value;
        table.put(&dest).unwrap();
        Tokens::call().issuerEvent(
            token,
            Address::own(me),
            Address::own(account),
            amount,
            "".into(),
            Vec::new(),
        );
    }

    /// What these books say exists of a token.
    #[action]
    fn supply(token_id: u32) -> u64 {
        is_token(token_id).supply
    }

    /// HANDLED: the holder is recorded here.
    #[action]
    fn onAccept(token_id: u32, account: AccountNumber) -> bool {
        only_tokens();
        is_token(token_id);
        let table = BalanceTable::read_write();
        if table.get_index_pk().get(&(token_id, account)).is_none() {
            table
                .put(&Balance {
                    token: token_id,
                    account,
                    amount: 0,
                })
                .unwrap();
        }
        true
    }

    /// HANDLED: the amount moves in these books.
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
        let mut token = is_token(token_id);
        let payer = own_balance(&from);
        check(
            payer == sender,
            "bk-issuer: an account spends its own balance",
        );
        let table = BalanceTable::read_write();
        let Some(mut source) = table.get_index_pk().get(&(token_id, payer)) else {
            abort_message("bk-issuer: the sender has not accepted this token");
        };
        check(
            source.amount >= amount.value,
            "bk-issuer: insufficient balance",
        );
        source.amount -= amount.value;
        table.put(&source).unwrap();
        if to.kind == tokens::Kind::RETIRED {
            token.supply -= amount.value;
            TokenTable::read_write().put(&token).unwrap();
        } else {
            let receiver = own_balance(&to);
            let Some(mut dest) = table.get_index_pk().get(&(token_id, receiver)) else {
                abort_message("bk-issuer: the receiver has not accepted this token");
            };
            dest.amount += amount.value;
            table.put(&dest).unwrap();
        }
        let memo = match Memo::new(memo) {
            Ok(memo) => memo,
            Err(_) => abort_message("bk-issuer: memo"),
        };
        Tokens::call().issuerEvent(token_id, from, to, amount, memo, data);
        true
    }

    /// HANDLED: the balance in these books, for its account and for
    /// this issuer.
    #[action]
    fn onRead(token_id: u32, asker: AccountNumber, address: Address) -> Option<tokens::Escrow> {
        only_tokens();
        is_token(token_id);
        let account = own_balance(&address);
        check(
            asker == account || asker == get_service(),
            "bk-issuer: not authorized",
        );
        // The row as these books have it: an own balance that either party
        // (the one account) takes from, with no orders; there is one for
        // every account these books know.
        let balance = BalanceTable::read()
            .get_index_pk()
            .get(&(token_id, account));
        Some(tokens::Escrow {
            amount: Quantity::new(balance.as_ref().map_or(0, |b| b.amount)),
            terms: tokens::Terms::TRUSTEE_WITHDRAWS | tokens::Terms::BENEFICIARY_WITHDRAWS,
            orders: Orders::NONE,
            exists: balance.is_some(),
        })
    }

    /// REFUSED: no escrows, no standing orders.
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
        abort_message("bk-issuer: this token has no escrows");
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
        abort_message("bk-issuer: this token has no escrows");
    }
}
