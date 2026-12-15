//! The name market: account names that are not free are sold here.
//!
//! A name anybody may register has at least four characters and a digit
//! (`psibase::services::accounts::is_free_account_name`, the one statement
//! of the rule). Every other name, short or without a digit, is bought:
//! `buy` takes the price of the moment for a name of that length from what
//! the buyer paid in to this service, and has the accounts service let
//! that name be registered for the rest of the transaction. The account
//! itself is made by whoever bought it, in the same transaction, the way
//! any account is made.
//!
//! A length has a price that rises as names of that length sell and falls
//! back while none do (the `diff-adjust` service). Names of a length that
//! was not put on sale cannot be bought.

#![allow(non_snake_case)]

/// The type of the escrow a buyer pays in to at this service, in the
/// `tokens` service: the first of the types a trustee names itself.
pub const PAYMENT: u8 = 16;

/// Why `name` cannot be sold whatever is paid, or nothing if it can.
pub fn not_sold(name: &str) -> Option<&'static str> {
    use psibase::services::accounts::{is_free_account_name, RESERVED_PREFIX};
    if !psibase::is_account_name(name) {
        Some("that is not an account name")
    } else if name.starts_with(RESERVED_PREFIX) {
        Some("names that begin with x- are kept for infrastructure providers")
    } else if is_free_account_name(name) {
        Some("that name is free: it needs no purchase")
    } else {
        None
    }
}

#[psibase::service_tables]
pub mod tables {
    use psibase::services::diff_adjust::Wrapper as DiffAdjust;
    use psibase::services::nft::NID;
    use psibase::services::token_types::Quantity;
    use psibase::{get_service, AccountNumber, ServiceWrapper, Table};

    #[table(name = "InitTable", index = 0)]
    #[derive(
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct InitRow {}
    impl InitRow {
        #[primary_key]
        fn pk(&self) {}
    }

    /// A length of name that is on sale.
    #[table(name = "NameLengthTable", index = 1)]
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
    pub struct NameLength {
        #[primary_key]
        pub length: u8,
        /// The price's record in `diff-adjust`. Whoever owns this NFT
        /// can change how the price of this length moves.
        pub nftId: NID,
    }

    impl NameLength {
        pub fn get(length: u8) -> Option<Self> {
            NameLengthTable::read().get_index_pk().get(&length)
        }

        /// The price of the moment, in the sale token's smallest unit.
        pub fn price(&self) -> Quantity {
            DiffAdjust::call().get_diff(self.nftId).into()
        }

        /// Takes the price of one name of this length from what `buyer`
        /// paid in to this service (its escrow of type `PAYMENT` here, in
        /// the sale token) and counts the sale, which moves the price.
        /// Nothing is pulled from a balance. Gives the price taken.
        pub fn charge(&self, buyer: AccountNumber, max_price: u64) -> u64 {
            let token = SaleRow::token();
            assert!(
                token != 0,
                "the name market has not named the token names are sold in"
            );
            let price = DiffAdjust::call().increment(self.nftId, 1);
            assert!(
                price <= max_price,
                "{}",
                format!("the price is now {price}, more than the {max_price} offered"),
            );
            if price > 0 {
                let service = get_service();
                tokens::Wrapper::call().transfer(
                    token,
                    tokens::Address {
                        trustee: service,
                        beneficiary: buyer,
                        kind: crate::PAYMENT,
                        tag: String::new(),
                    },
                    tokens::Address::own(service),
                    price.into(),
                    "account name".into(),
                    Vec::new(),
                    0,
                    0,
                );
            }
            price
        }
    }

    /// The token names are sold for.
    #[table(name = "SaleTable", index = 2)]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct SaleRow {
        pub token: u32,
    }
    impl SaleRow {
        #[primary_key]
        fn pk(&self) {}

        /// 0 if none has been named.
        pub fn token() -> u32 {
            SaleTable::read()
                .get_index_pk()
                .get(&())
                .map_or(0, |row| row.token)
        }
    }
}

/// What the market says of one name.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Quote {
    /// Anybody may register it without buying it.
    pub free: bool,
    /// An account has this name already.
    pub taken: bool,
    /// It can be bought now: it is not free, not reserved, not taken, and
    /// names of its length are on sale.
    pub forSale: bool,
    /// The price of the moment in the smallest unit of `token`; 0 unless
    /// `forSale`.
    pub price: u64,
    /// The token names are sold for; 0 if the market has named none.
    pub token: u32,
}

/// What the market says of `name` now. Reads only.
pub fn quote_of(name: &str) -> Quote {
    use psibase::services::accounts;
    use psibase::{AccountNumber, ServiceWrapper};
    let token = tables::SaleRow::token();
    let taken = psibase::is_account_name(name)
        && accounts::Wrapper::call().exists(AccountNumber::from_exact(name).unwrap());
    let length = (not_sold(name).is_none() && !taken && token != 0)
        .then(|| tables::NameLength::get(name.len() as u8))
        .flatten();
    Quote {
        free: accounts::is_free_account_name(name),
        taken,
        forSale: length.is_some(),
        price: length.map_or(0, |length| length.price().value),
        token,
    }
}

#[psibase::service(name = "namemarket", tables = "tables")]
pub mod service {
    use crate::tables::{InitRow, InitTable, NameLength, NameLengthTable, SaleRow, SaleTable};
    use psibase::services::accounts;
    use psibase::services::diff_adjust::Wrapper as DiffAdjust;
    use psibase::services::events;
    use psibase::services::nft::Wrapper as Nft;
    use psibase::services::token_types::Quantity;
    use psibase::*;

    fn only_the_market(what: &str) {
        assert!(
            get_sender() == get_service(),
            "{}",
            format!("only the name market's own account can {what}"),
        );
    }

    #[action]
    fn init() {
        if InitTable::read().get_index_pk().get(&()).is_none() {
            InitTable::read_write().put(&InitRow {}).unwrap();
            Nft::call().setAutoDebit(Some(false));
            for column in [0, 1] {
                events::Wrapper::call().addIndex(
                    EventDb::HistoryEvent,
                    Wrapper::SERVICE,
                    MethodNumber::from("bought"),
                    column,
                );
            }
        }
    }

    /// Offers, in `token` of the `tokens` service, an escrow of type
    /// `PAYMENT` that anyone may open for themselves, deposit into, and
    /// take back from in part; `false` withdraws the offer.
    fn offer_payment(token: u32, open: bool) {
        // The escrow's terms: 1 the trustee may withdraw (this service
        // takes the price), 2 the beneficiary may withdraw (the buyer
        // takes back what is not spent).
        if open {
            tokens::Wrapper::call().accept(token);
        }
        const TRUSTEE_WITHDRAWS: u8 = 1;
        const BENEFICIARY_WITHDRAWS: u8 = 2;
        tokens::Wrapper::call().setOffer(
            token,
            crate::PAYMENT,
            open.then_some(TRUSTEE_WITHDRAWS | BENEFICIARY_WITHDRAWS),
        );
    }

    /// Names the token of the `tokens` service that names are sold for,
    /// and lets buyers pay in: it offers, in that token, an escrow of type
    /// `PAYMENT` that anyone may open for themselves. Only this service's
    /// own account.
    ///
    /// The prices of the lengths on sale are amounts of this token, so it
    /// cannot be changed while any length is on sale. With none on sale
    /// another token may be named; the offer in the earlier one is
    /// withdrawn, and what buyers paid in of it stays theirs to take back.
    #[action]
    fn setSaleToken(token_id: u32) {
        only_the_market("name the token names are sold in");
        assert!(
            tokens::Wrapper::call().getToken(token_id).is_some(),
            "token not found",
        );
        let now = SaleRow::token();
        if now == token_id {
            return;
        }
        if now != 0 {
            assert!(
                NameLengthTable::read()
                    .get_index_pk()
                    .into_iter()
                    .next()
                    .is_none(),
                "{}",
                format!("the lengths on sale are priced in token #{now}: take them off sale first"),
            );
            offer_payment(now, false);
        }
        SaleTable::read_write()
            .put(&SaleRow { token: token_id })
            .unwrap();
        offer_payment(token_id, true);
    }

    /// The token names are sold for; 0 if none has been named.
    #[action]
    fn getSaleToken() -> u32 {
        SaleRow::token()
    }

    /// Puts names of `length` characters on sale: at `initial_price` now,
    /// rising 5% each day more than `target` of them sold and falling 5%
    /// each day fewer did, never below `floor_price`. Amounts of the sale
    /// token, in its smallest unit. Only this service's own account.
    #[action]
    fn sellLength(length: u8, initial_price: Quantity, target: u32, floor_price: Quantity) {
        only_the_market("put a length on sale");
        assert!(
            SaleRow::token() != 0,
            "name the token names are sold in first"
        );
        assert!(
            length >= MIN_ACCOUNT_NAME_LENGTH && length <= MAX_ACCOUNT_NAME_LENGTH,
            "{}",
            format!("a name has {MIN_ACCOUNT_NAME_LENGTH} to {MAX_ACCOUNT_NAME_LENGTH} characters"),
        );
        assert!(
            NameLength::get(length).is_none(),
            "names of that length are on sale already",
        );

        const TIME_WINDOW: u32 = 86_400; // 1 day (seconds)
        const RATE_OF_CHANGE: u32 = 50_000; // 5 percent (ppm)
        let nft_id = DiffAdjust::call().create(
            initial_price.value,
            TIME_WINDOW,
            target,
            target,
            floor_price.value,
            RATE_OF_CHANGE,
            RATE_OF_CHANGE,
        );
        NameLengthTable::read_write()
            .put(&NameLength {
                length,
                nftId: nft_id,
            })
            .unwrap();
    }

    /// Takes names of `length` characters off sale. Only this service's
    /// own account.
    #[action]
    fn delLength(length: u8) {
        only_the_market("take a length off sale");
        let row = NameLength::get(length).expect("names of that length are not on sale");
        DiffAdjust::call().delete(row.nftId);
        NameLengthTable::read_write().erase(&length);
    }

    /// The price of the moment of a name of `length` characters.
    #[action]
    fn getPrice(length: u8) -> Quantity {
        NameLength::get(length)
            .expect("names of that length are not on sale")
            .price()
    }

    /// What the market says of `name` now: free, taken, for sale, and at
    /// what price in which token.
    #[action]
    fn quote(name: String) -> crate::Quote {
        crate::quote_of(&name)
    }

    /// Buys the right to register `name` in this transaction.
    ///
    /// The sender first pays in: a transfer of the price, in the token
    /// names are sold for, from its balance to what this service holds for
    /// it (`namemarket.<sender>`, type `PAYMENT`), in this transaction or
    /// an earlier one. The price of the moment for a name of that length,
    /// at most `max_price`, is taken from there; what is left stays the
    /// sender's to withdraw. Gives the price taken.
    ///
    /// The accounts service then lets `name` be registered until this
    /// transaction ends: the action that makes the account follows this
    /// one in the same transaction. A transaction that buys and does not
    /// register has paid for nothing.
    #[action]
    fn buy(name: String, max_price: Quantity) -> Quantity {
        if let Some(why) = crate::not_sold(&name) {
            abort_message(why);
        }
        let account = AccountNumber::from_exact(&name).unwrap();
        assert!(
            !accounts::Wrapper::call().exists(account),
            "that name is taken",
        );
        let length =
            NameLength::get(name.len() as u8).expect("names of that length are not for sale");
        let buyer = get_sender();
        let price = length.charge(buyer, max_price.value);
        accounts::Wrapper::call().preapproveAcc(account);
        Wrapper::emit()
            .history()
            .bought(buyer, account, name, price.into());
        price.into()
    }

    /// `buyer` bought the right to register `account`, spelled `name`,
    /// for `price` of the sale token.
    #[event(history)]
    fn bought(buyer: AccountNumber, account: AccountNumber, name: String, price: Quantity) {}
}

#[cfg(test)]
mod tests;
