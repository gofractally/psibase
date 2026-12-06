#![allow(non_snake_case)]

pub mod events;

/// The type of the escrow a buyer pays in to at this service, in the
/// `tokens2` service: the first of the types a trustee names itself.
pub const PAYMENT: u8 = 16;

#[psibase::service_tables]
pub mod tables {
    use async_graphql::{ComplexObject, SimpleObject};
    use psibase::services::diff_adjust::Wrapper as DiffAdjust;
    use psibase::services::nft::{notify, Nft as NftRecord, Wrapper as Nft, NID};
    use psibase::services::tokens::Wrapper as Tokens;
    use psibase::services::token_types::{Decimal, Quantity, TID};
    // The old ledger's record of a token: only the old permanent mapping
    // (`mapSymbol`) reads it, and it leaves with it.
    use psibase::services::tokens::TokenRecord;
    use psibase::{
        get_sender, get_service, AccountNumber, ServiceWrapper, Table, };

    use crate::service::{CREATED, MAPPED};

    #[table(name = "InitTable", index = 0)]
    #[derive(Debug, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct InitRow {}
    impl InitRow {
        #[primary_key]
        fn pk(&self) {}
    }

    #[table(name = "SymbolLengthTable", index = 1)]
    #[derive(Debug, SimpleObject, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    #[graphql(complex)]
    pub struct SymbolLength {
        #[primary_key]
        pub symbolLength: u8,

        /// The owner of this NFT can change the price behavior for symbols of this length
        #[graphql(name = "priceNftId")]
        pub nftId: NID,
    }

    impl SymbolLength {
        fn new(symbolLength: u8, nftId: NID) -> Self {
            Self {
                symbolLength,
                nftId,
            }
        }

        pub fn get(symbol_length: u8) -> Option<Self> {
            SymbolLengthTable::read().get_index_pk().get(&symbol_length)
        }

        pub fn get_assert(symbol_length: u8) -> Self {
            Self::get(symbol_length)
                .expect(format!("symbol length of {} not supported", symbol_length).as_str())
        }

        /// Takes the price of one symbol of this length from what `buyer`
        /// has paid in to this service: its escrow of type `PAYMENT`
        /// here, in the token this service sells for (`setSaleToken`), of
        /// the `tokens2` service. Nothing
        /// is pulled from a balance: the buyer deposited it, and what is
        /// not spent stays theirs to withdraw. Gives the price.
        pub fn charge(&self, buyer: AccountNumber, max_price: u64) -> u64 {
            let token = SaleRow::token();
            assert!(token != 0, "the symbol service has not named the token symbols are sold in");
            let price = DiffAdjust::call().increment(self.nftId, 1);
            assert!(
                price <= max_price,
                "{}",
                format!("the price is now {price}, more than the {max_price} offered"),
            );
            if price > 0 {
                let service = get_service();
                tokens2::Wrapper::call().transfer(
                    token,
                    tokens2::Address {
                        trustee: service,
                        beneficiary: buyer,
                        kind: crate::PAYMENT,
                        tag: String::new(),
                    },
                    tokens2::Address::own(service),
                    price.into(),
                    "symbol purchase".into(),
                    Vec::new(),
                    0,
                    0,
                );
            }
            price
        }

        pub fn delete(&self) {
            DiffAdjust::call().delete(self.nftId);
            SymbolLengthTable::read_write().erase(&self.symbolLength);
            crate::events::emit(&crate::events::Event::LengthDelisted { length: self.symbolLength });
        }

        pub fn add(symbol_length: u8, initial_price: u64, target: u32, floor_price: u64) -> Self {
            assert!(
                Self::get(symbol_length).is_none(),
                "sale of symbol length already exists",
            );
            assert!(
                symbol_length >= 3 && symbol_length <= 7,
                "symbol length must be between 3 - 7 chars",
            );

            const TIME_WINDOW: u32 = 86_400; // 1 day (seconds)
            const RATE_OF_CHANGE: u32 = 50_000; // 5 percent (ppm)

            let nft_id = DiffAdjust::call().create(
                initial_price,
                TIME_WINDOW,
                target,
                target,
                floor_price,
                RATE_OF_CHANGE,
                RATE_OF_CHANGE,
            );
            let new_instance = Self::new(symbol_length, nft_id);
            new_instance.save();
            crate::events::emit(&crate::events::Event::LengthListed { length: symbol_length, nft: nft_id });
            new_instance
        }

        pub fn price(&self) -> Quantity {
            DiffAdjust::call().get_diff(self.nftId).into()
        }

        fn save(&self) {
            SymbolLengthTable::read_write().put(&self).unwrap();
        }
    }

    #[ComplexObject]
    impl SymbolLength {
        /// The price of the moment, written with the decimal places of the
        /// token symbols are sold for (`billingToken`).
        pub async fn current_price(&self) -> Decimal {
            let places = tokens2::Wrapper::call()
                .getToken(SaleRow::token())
                .map_or(0, |token| token.precision);
            Decimal::new(
                self.price(),
                psibase::services::token_types::Precision::new(places).expect("a token's decimal places"),
            )
        }

        /// The token of the `tokens2` service that symbols are sold for,
        /// which the price is in; 0 if this service has named none.
        pub async fn billing_token(&self) -> u32 {
            SaleRow::token()
        }
    }

    #[table(name = "SymbolTable", index = 2)]
    #[derive(Default, Debug, SimpleObject, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    #[graphql(complex)]
    pub struct Symbol {
        #[primary_key]
        pub symbolId: AccountNumber,
        #[graphql(skip)]
        pub ownerNft: NID,
    }

    impl Symbol {
        fn new(symbolId: AccountNumber, ownerNft: NID) -> Self {
            Self { symbolId, ownerNft }
        }

        pub fn get(symbol: AccountNumber) -> Option<Self> {
            SymbolTable::read().get_index_pk().get(&symbol)
        }

        /// By the NFT that carries it: `nft` names an NFT by its number.
        #[secondary_key(1)]
        fn by_nft(&self) -> NID {
            self.ownerNft
        }

        pub fn of_nft(nft: NID) -> Option<Self> {
            SymbolTable::read().get_index_by_nft().get(&nft)
        }

        pub fn get_assert(symbol: AccountNumber) -> Self {
            Self::get(symbol).expect("Symbol does not exist")
        }

        pub fn add(symbol: AccountNumber, recipient: AccountNumber) -> Self {
            assert!(Symbol::get(symbol).is_none(), "Symbol already exists");
            assert!(
                symbol.to_string().chars().all(|c| c.is_ascii_lowercase()),
                "Symbol may only contain lowercase alphabetic characters",
            );
            let sender = get_sender();

            // Bought, not made by this service: the price comes out of what
            // the buyer has paid in to this service (`charge`), as for a
            // symbol bought for a token. How much they paid in is the most
            // they pay; what is not spent stays theirs to withdraw.
            let is_billable = sender != get_service();
            if is_billable {
                SymbolLength::get(symbol.to_string().len() as u8)
                    .expect("Symbol length is not for sale")
                    .charge(sender, u64::MAX);
            }

            crate::Wrapper::emit()
                .history()
                .symEvent(symbol, sender, CREATED);

            let new_instance = Self::new(symbol, Nft::call().mint(None));
            new_instance.save();
            crate::events::emit(&crate::events::Event::Created {
                symbol: symbol.value,
                nft: new_instance.ownerNft,
                recipient: recipient.value,
            });

            Nft::call().credit(
                new_instance.ownerNft,
                recipient,
                format!("This NFT conveys ownership of symbol: {}", symbol)
                    .as_str()
                    .into(),
            );
            Held::moved(&new_instance, notify::OFFERED, get_service(), recipient);

            new_instance
        }

        fn check_is_owner_of_nft(nft_id: NID, user: AccountNumber) {
            assert_eq!(
                Nft::call().getNft(nft_id).expect("NFT was burned").owner,
                user,
                "Missing required authority",
            );
        }

        pub fn map_symbol(&mut self, token_id: TID) {
            let token_owner_nft = Tokens::call().getToken(token_id).nft_id;
            let symbol_owner_nft = self.ownerNft;
            let sender = get_sender();

            Self::check_is_owner_of_nft(token_owner_nft, sender);
            Self::check_is_owner_of_nft(symbol_owner_nft, sender);

            Nft::call().debit(symbol_owner_nft, "mapping symbol to token".into());
            Held::moved(self, notify::TAKEN, sender, get_service());
            Nft::call().burn(symbol_owner_nft);
            Mapping::add(token_id, self.symbolId);
            crate::events::emit(&crate::events::Event::Mapped {
                symbol: self.symbolId.value,
                token: token_id,
            });

            crate::Wrapper::emit()
                .history()
                .symEvent(self.symbolId, get_sender(), MAPPED);
        }

        fn save(&self) {
            SymbolTable::read_write().put(&self).unwrap();
        }
    }

    #[ComplexObject]
    impl Symbol {
        pub async fn owner_nft(&self) -> Option<NftRecord> {
            Nft::call().getNft(self.ownerNft)
        }

        pub async fn mapping(&self) -> Option<Mapping> {
            Mapping::get_by_symbol(self.symbolId)
        }
    }

    #[table(name = "MappingTable", index = 3)]
    #[derive(Default, Debug, SimpleObject, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    #[graphql(complex)]
    pub struct Mapping {
        #[primary_key]
        pub tokenId: TID,
        #[graphql(skip)]
        pub symbolId: AccountNumber,
    }

    impl Mapping {
        #[secondary_key(1)]
        fn by_symbol(&self) -> AccountNumber {
            self.symbolId
        }

        fn new(tokenId: TID, symbolId: AccountNumber) -> Self {
            Self { tokenId, symbolId }
        }

        pub fn get(tokenId: TID) -> Option<Self> {
            MappingTable::read().get_index_pk().get(&tokenId)
        }

        pub fn get_assert(tokenId: TID) -> Self {
            Self::get(tokenId).expect("mapping does not exist")
        }

        pub fn get_by_symbol(symbol: AccountNumber) -> Option<Self> {
            MappingTable::read().get_index_by_symbol().get(&symbol)
        }

        pub fn add(tokenId: TID, symbol: AccountNumber) {
            assert!(
                Self::get_by_symbol(symbol).is_none(),
                "Symbol is already mapped to a token"
            );
            Self::new(tokenId, symbol).save();
        }

        fn save(&self) {
            MappingTable::read_write().put(&self).unwrap();
        }
    }

    #[ComplexObject]
    impl Mapping {
        pub async fn symbol(&self) -> Symbol {
            Symbol::get_assert(self.symbolId)
        }

        pub async fn token(&self) -> TokenRecord {
            Tokens::call().getToken(self.tokenId)
        }
    }

    /// The token of the `tokens2` service that symbols are sold for.
    #[table(name = "SaleTable", index = 5)]
    #[derive(Debug, Clone, Default, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct SaleRow {
        pub token: u32,
    }
    impl SaleRow {
        #[primary_key]
        fn pk(&self) {}

        /// 0 if none has been named.
        pub fn token() -> u32 {
            SaleTable::read().get_index_pk().get(&()).map_or(0, |row| row.token)
        }
    }

    /// The symbols an account could put on a token: one row for an account
    /// and a symbol whose NFT the account owns, or has been offered and has
    /// not taken yet. A symbol that is on a token has no row (this service
    /// holds its NFT, and keeps no row for itself), nor has a symbol whose
    /// NFT was burned.
    ///
    /// Kept as the NFTs move: by this service where it moves one itself,
    /// and from what `nft` tells it (`nftMoved`) where somebody else does.
    /// `freeSymbols` reads an account's rows as one range of this table, in
    /// place of asking `nft` about every symbol there is. The rows of an
    /// account are in the order owned, then offered, so that what anybody
    /// is told (owned) and what the account alone is told (offered too)
    /// are each one range.
    #[table(name = "HeldTable", index = 6)]
    #[derive(Debug, Clone, SimpleObject, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Held {
        #[graphql(skip)]
        pub account: AccountNumber,
        /// Offered to the account and not accepted yet: it is theirs to
        /// accept. Otherwise the account owns it.
        pub offered: bool,
        #[graphql(name = "symbol")]
        pub symbolId: AccountNumber,
        /// The NFT that carries the symbol.
        pub nft: NID,
    }

    impl Held {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, bool, AccountNumber) {
            (self.account, self.offered, self.symbolId)
        }

        /// Whether the record is whole: this service has been told of every
        /// movement since it was first started. A service started by an
        /// earlier version was not (it never asked `nft` to be told), so
        /// its record lacks the symbols that moved before; what reads the
        /// record says so instead of answering with what it has.
        pub fn is_whole() -> bool {
            HeldSinceTable::read().get_index_pk().get(&()).is_some()
        }

        /// Applies one movement of a symbol's NFT, as `nft` describes
        /// movements: `what` is one bit of its `notify`, `from` and `to`
        /// the two accounts as that bit names them.
        pub fn moved(symbol: &Symbol, what: u8, from: AccountNumber, to: AccountNumber) {
            match what {
                // Offered: it is still `from`'s, and `to` may take it.
                notify::OFFERED => Self::set(to, symbol, Some(true)),
                notify::TAKEN_BACK => Self::set(to, symbol, None),
                notify::TAKEN => {
                    Self::set(from, symbol, None);
                    Self::set(to, symbol, Some(false));
                }
                notify::BURNED => Self::set(from, symbol, None),
                _ => {}
            }
        }

        /// `account` has been offered the symbol (`Some(true)`), owns it
        /// (`Some(false)`), or neither (`None`).
        fn set(account: AccountNumber, symbol: &Symbol, held: Option<bool>) {
            // What this service holds is on a token or on its way to one.
            if account == crate::Wrapper::SERVICE {
                return;
            }
            let table = HeldTable::read_write();
            for offered in [false, true] {
                if held != Some(offered) {
                    table.erase(&(account, offered, symbol.symbolId));
                }
            }
            if let Some(offered) = held {
                table
                    .put(&Self { account, offered, symbolId: symbol.symbolId, nft: symbol.ownerNft })
                    .unwrap();
            }
        }
    }

    /// Present when `HeldTable` has been kept since this service was first
    /// started: written by `init` where it asks `nft` to be told.
    #[table(name = "HeldSinceTable", index = 7)]
    #[derive(Debug, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct HeldSince {}
    impl HeldSince {
        #[primary_key]
        fn pk(&self) {}
    }

    /// A symbol in use by a token of the `tokens2` service. While it is,
    /// this service holds the symbol's NFT; taking the symbol off the
    /// token offers the NFT back. One symbol per token, one token per
    /// symbol.
    #[table(name = "AssignedTable", index = 4)]
    #[derive(Debug, Clone, SimpleObject, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Assigned {
        #[primary_key]
        pub tokenId: u32,
        pub symbolId: AccountNumber,
    }

    impl Assigned {
        #[secondary_key(1)]
        fn by_symbol(&self) -> AccountNumber {
            self.symbolId
        }

        pub fn of_token(token_id: u32) -> Option<Self> {
            AssignedTable::read().get_index_pk().get(&token_id)
        }

        pub fn of_symbol(symbol: AccountNumber) -> Option<Self> {
            AssignedTable::read().get_index_by_symbol().get(&symbol)
        }

        /// Puts `symbol` on `token_id`, for `owner`, who must own the
        /// token and must have offered the symbol's NFT to this service.
        pub fn assign(token_id: u32, symbol: AccountNumber, owner: AccountNumber) {
            let sym = Symbol::get_assert(symbol);
            let token = tokens2::Wrapper::call().getToken(token_id).expect("token not found");
            // (A token's issuer is the account that created it: the token
            // row says who.)
            assert_eq!(
                Some(token.issuer),
                Some(owner),
                "only the token's owner may give it a symbol",
            );
            assert!(Self::of_token(token_id).is_none(), "token already has a symbol");
            assert!(Self::of_symbol(symbol).is_none(), "symbol is already in use");
            // The NFT has to have been offered by this owner: an offer
            // somebody else left open is not theirs to use.
            let offer = Nft::call()
                .getCredRecord(sym.ownerNft)
                .expect("offer the symbol's NFT to the symbol service first");
            assert!(
                offer.creditor == owner && offer.debitor == get_service(),
                "the symbol's NFT is not on offer from the token's owner",
            );
            Nft::call().debit(sym.ownerNft, "symbol in use".into());
            Held::moved(&sym, notify::TAKEN, owner, get_service());
            AssignedTable::read_write().put(&Self { tokenId: token_id, symbolId: symbol }).unwrap();
            // The token service keeps a token's symbol with the token, so
            // that it is read and reported with it: it is told.
            tokens2::Wrapper::call().setSymbol(token_id, Some(symbol));
            crate::events::emit(&crate::events::Event::Assigned { symbol: symbol.value, token: token_id });
            crate::Wrapper::emit().history().symEvent(symbol, owner, crate::service::ASSIGNED);
        }

        /// Buys `symbol` for `buyer` and puts it on `token_id`, which
        /// `buyer` must own, in one step. The price is taken from what
        /// the buyer has paid in to this service (`SymbolLength::charge`).
        ///
        /// The symbol's NFT is never handed over and back: this service
        /// mints it and keeps it, as it holds the NFT of every symbol
        /// that is on a token. Taking the symbol off offers it to the
        /// token's owner, as for any other.
        pub fn buy(token_id: u32, symbol: AccountNumber, max_price: u64, buyer: AccountNumber) {
            let token = tokens2::Wrapper::call().getToken(token_id).expect("token not found");
            // (A token's issuer is the account that created it: the token
            // row says who.)
            assert_eq!(
                Some(token.issuer),
                Some(buyer),
                "only the token's owner may give it a symbol",
            );
            assert!(Self::of_token(token_id).is_none(), "token already has a symbol");
            assert!(Symbol::get(symbol).is_none(), "Symbol already exists");
            let text = symbol.to_string();
            assert!(
                text.chars().all(|c| c.is_ascii_lowercase()),
                "Symbol may only contain lowercase alphabetic characters",
            );
            SymbolLength::get(text.len() as u8)
                .expect("Symbol length is not for sale")
                .charge(buyer, max_price);

            let sym = Symbol::new(symbol, Nft::call().mint(None));
            sym.save();
            crate::Wrapper::emit().history().symEvent(symbol, buyer, CREATED);
            crate::events::emit(&crate::events::Event::Created {
                symbol: symbol.value,
                nft: sym.ownerNft,
                recipient: get_service().value,
            });
            AssignedTable::read_write().put(&Self { tokenId: token_id, symbolId: symbol }).unwrap();
            tokens2::Wrapper::call().setSymbol(token_id, Some(symbol));
            crate::events::emit(&crate::events::Event::Assigned { symbol: symbol.value, token: token_id });
            crate::Wrapper::emit().history().symEvent(symbol, buyer, crate::service::ASSIGNED);
        }

        /// Takes the symbol off `token_id` and offers its NFT to `owner`,
        /// who must own the token.
        pub fn unassign(token_id: u32, owner: AccountNumber) {
            let row = Self::of_token(token_id).expect("token has no symbol");
            let token = tokens2::Wrapper::call().getToken(token_id).expect("token not found");
            // (A token's issuer is the account that created it: the token
            // row says who.)
            assert_eq!(
                Some(token.issuer),
                Some(owner),
                "only the token's owner may take its symbol off",
            );
            AssignedTable::read_write().erase(&token_id);
            tokens2::Wrapper::call().setSymbol(token_id, None);
            let sym = Symbol::get_assert(row.symbolId);
            Nft::call().credit(sym.ownerNft, owner, "symbol no longer in use".into());
            Held::moved(&sym, notify::OFFERED, get_service(), owner);
            crate::events::emit(&crate::events::Event::Unassigned {
                symbol: row.symbolId.value,
                token: token_id,
            });
            crate::Wrapper::emit().history().symEvent(row.symbolId, owner, crate::service::UNASSIGNED);
        }
    }
}

// Entered again while it runs, in one place: `newToken` offers the symbol's
// NFT to this service AS THE SENDER, so `nft` tells this service (the
// NFT's issuer) of the offer while `newToken` is still running. An offer to
// this service writes nothing (`Held` keeps no row for it), and `newToken`
// has written nothing of its own by then. No other call this service makes
// comes back to it: `nft` tells an issuer only of what somebody else does,
// and the token service calls nothing of this one.
#[psibase::service(name = "symbol", tables = "tables", recursive = true)]
pub mod service {
    use crate::tables::{
        Assigned, Held, HeldSince, HeldSinceTable, InitRow, InitTable, Mapping, SaleRow, SaleTable, Symbol, SymbolLength,
        SymbolLengthTable,
    };
    use psibase::services::symbol::SID;
    use psibase::services::token_types::{Precision, Quantity, TID};
    use psibase::*;

    use psibase::services::events;

    use psibase::services::nft::Wrapper as Nft;

    #[action]
    fn init() {
        let table = InitTable::new();

        if InitTable::read().get_index_pk().get(&()).is_none() {
            table.put(&InitRow {}).unwrap();

            Nft::call().setAutoDebit(Some(false));
            // To be told when a symbol's NFT moves by somebody else's act:
            // the record of who holds which symbol is kept from it.
            Nft::call().setNotify(psibase::services::nft::notify::ALL);
            HeldSinceTable::read_write().put(&HeldSince {}).unwrap();

            let add_index = |method: &str, column: u8| {
                events::Wrapper::call().addIndex(
                    EventDb::HistoryEvent,
                    Wrapper::SERVICE,
                    MethodNumber::from(method),
                    column,
                );
            };

            add_index("symEvent", 0);
            add_index("symEvent", 1);
        }
    }

    #[action]
    fn sellLength(length: u8, initial_price: Quantity, target: u32, floor_price: Quantity) {
        // A price is in a token: the token of the `tokens2` service that
        // this service has named (`setSaleToken`). It has to exist for a
        // price to mean anything.
        assert!(SaleRow::token() != 0, "name the token symbols are sold in first");
        assert!(
            get_sender() == get_service(),
            "only symbols account can sell lengths",
        );
        SymbolLength::add(length, initial_price.value, target, floor_price.value);
    }

    /// Offers, in `token` of the `tokens2` service, an escrow of type
    /// `PAYMENT` that anyone may open for themselves, deposit into, and
    /// take back from in part; `false` withdraws the offer.
    fn offer_payment(token: u32, open: bool) {
        // tokens2's escrow terms: 1 the trustee may withdraw (this
        // service takes the price), 2 the beneficiary may withdraw (the
        // buyer takes back what is not spent). The beneficiary always
        // deposits, and any part may leave: neither needs a bit.
        // (This service accepts the token it is paid in: a trustee holds
        // only a token it has accepted. Accepting again is nothing.)
        if open {
            tokens2::Wrapper::call().accept(token);
        }
        const TRUSTEE_WITHDRAWS: u8 = 1;
        const BENEFICIARY_WITHDRAWS: u8 = 2;
        tokens2::Wrapper::call().setOffer(
            token,
            crate::PAYMENT,
            open.then_some(TRUSTEE_WITHDRAWS | BENEFICIARY_WITHDRAWS),
        );
    }

    /// Names the token of the `tokens2` service that symbols are sold
    /// for, and lets buyers pay in: it offers, in that token, an escrow of
    /// type `PAYMENT` that anyone may open for themselves, deposit into,
    /// and take back from in part. The token service has no token of the
    /// network's: each service says which token it takes, and this is
    /// where this one does. Only this service's own account.
    ///
    /// The prices of the lengths on sale are amounts of this token, so it
    /// cannot be changed while any length is on sale: another token, with
    /// other decimal places or another worth, would reprice all of them
    /// without anybody having said so. With none on sale another token may
    /// be named; the offer in the earlier one is withdrawn, and what
    /// buyers paid in of it stays theirs to take back.
    #[action]
    fn setSaleToken(token_id: u32) {
        assert!(
            get_sender() == get_service(),
            "only symbols account can name the token symbols are sold in",
        );
        assert!(
            tokens2::Wrapper::call().getToken(token_id).is_some(),
            "token not found",
        );
        let now = SaleRow::token();
        if now == token_id {
            return;
        }
        if now != 0 {
            assert!(
                SymbolLengthTable::read().get_index_pk().into_iter().next().is_none(),
                "{}",
                format!("the lengths on sale are priced in token #{now}: take them off sale first"),
            );
            offer_payment(now, false);
        }
        SaleTable::read_write().put(&SaleRow { token: token_id }).unwrap();
        offer_payment(token_id, true);
    }

    /// The token of the `tokens2` service that symbols are sold for; 0
    /// if none has been named.
    #[action]
    fn getSaleToken() -> u32 {
        SaleRow::token()
    }

    /// Buys a symbol and puts it on a `tokens2` token the sender owns.
    ///
    /// The sender first pays in: a transfer of the price, in the token
    /// symbols are sold for, from its balance to what this service holds for
    /// it (`symbol.<sender>`, type `PAYMENT`), in this transaction or an
    /// earlier one. The price of the moment, at most `max_price`, is
    /// taken from there; what is left stays the sender's to withdraw.
    /// The symbol is on the token from then on.
    #[action]
    fn buyFor(token_id: u32, symbol: AccountNumber, max_price: Quantity) {
        Assigned::buy(token_id, symbol, max_price.value, get_sender());
    }

    #[action]
    fn delLength(length: u8) {
        assert!(
            get_sender() == get_service(),
            "only symbols account can delete lengths",
        );
        SymbolLength::get_assert(length).delete();
    }

    /// Buys `symbol` for the sender, with no token to put it on yet: its
    /// NFT is offered to the sender, who accepts it to hold the symbol and
    /// can put it on a token later (`assign`).
    ///
    /// The price of the moment is taken from what the sender has paid in to
    /// this service: its escrow of type `PAYMENT` here, in the token this
    /// service sells for (`setSaleToken`), of the `tokens2` service. It
    /// fails if that is less than the price. What is not spent stays the
    /// sender's, to withdraw or to spend on the next one.
    #[action]
    fn create(symbol: AccountNumber) {
        Symbol::add(symbol, get_sender());
    }

    #[action]
    fn admin_create(symbol: AccountNumber, recipient: AccountNumber) {
        assert_eq!(
            get_sender(),
            get_service(),
            "only symbol service can call this action",
        );
        Symbol::add(symbol, recipient);
    }

    #[action]
    #[allow(non_snake_case)]
    fn getPrice(length: u8) -> Quantity {
        SymbolLength::get_assert(length).price()
    }

    #[action]
    #[allow(non_snake_case)]
    fn getSymbolType(length: u8) -> SymbolLength {
        SymbolLength::get_assert(length)
    }

    #[action]
    #[allow(non_snake_case)]
    fn getSymbol(symbol: AccountNumber) -> Symbol {
        Symbol::get_assert(symbol)
    }

    #[action]
    #[allow(non_snake_case)]
    fn getTokenSym(token_id: TID) -> SID {
        Mapping::get_assert(token_id).symbolId
    }

    #[action]
    #[allow(non_snake_case)]
    fn getByToken(token_id: TID) -> Option<Mapping> {
        Mapping::get(token_id)
    }

    #[action]
    fn getMapBySym(symbol: AccountNumber) -> Option<Mapping> {
        Mapping::get_by_symbol(symbol)
    }

    #[action]
    fn exists(symbol: AccountNumber) -> bool {
        Symbol::get(symbol).is_some()
    }

    #[action]
    #[allow(non_snake_case)]
    fn mapSymbol(token_id: TID, symbol: AccountNumber) {
        Symbol::get_assert(symbol).map_symbol(token_id);
    }

    /// Puts a symbol the sender owns on a `tokens2` token the sender
    /// owns. The sender first offers the symbol's NFT to this service
    /// (`nft.credit`), in the same transaction; this service accepts it
    /// and holds it while the symbol is in use. A token has at most one
    /// symbol and a symbol at most one token. Without a symbol a token is
    /// known by its number; a symbol is never all digits, so the two
    /// cannot be confused.
    #[action]
    fn assign(token_id: u32, symbol: AccountNumber) {
        Assigned::assign(token_id, symbol, get_sender());
    }

    /// Takes the symbol off a token the sender owns, and offers the
    /// symbol's NFT back to the sender, who accepts it (`nft.debit`) to
    /// have the symbol again.
    #[action]
    fn unassign(token_id: u32) {
        Assigned::unassign(token_id, get_sender());
    }

    /// Creates a `tokens2` token for the sender with a symbol the sender
    /// owns, in one action, and gives the token's number.
    ///
    /// The steps that are the sender's own (creating the token, of which
    /// the sender is then the issuer, and offering the symbol's NFT) are
    /// done as the sender, which needs the sender to have allowed it for
    /// this call: send this action through `transact.runAs` with
    /// `tokens2.create` and `nft.credit` allowed. The numbers involved never have to
    /// travel to the sender and back.
    #[action]
    fn newToken(symbol: AccountNumber, precision: Precision, max_issued: Quantity) -> u32 {
        let sender = get_sender();
        let token_id = tokens2::Wrapper::call_as(sender).create(precision, max_issued);
        // (Created as the sender, who is its issuer from then on.)
        let sym = Symbol::get_assert(symbol);
        Nft::call_as(sender).credit(sym.ownerNft, get_service(), "symbol for a token".into());
        Assigned::assign(token_id, symbol, sender);
        token_id
    }

    /// The symbol of a `tokens2` token, if it has one.
    #[action]
    fn getAssigned(token_id: u32) -> Option<AccountNumber> {
        Assigned::of_token(token_id).map(|row| row.symbolId)
    }

    /// The `tokens2` token a symbol is on, if it is in use.
    #[action]
    fn getTokenOf(symbol: AccountNumber) -> Option<u32> {
        Assigned::of_symbol(symbol).map(|row| row.tokenId)
    }

    /// From the `nft` service and nobody else: an NFT this service issued,
    /// which carries a symbol, moved by somebody else's act (`what` is one
    /// bit of `nft`'s `notify`: offered, an offer taken back, taken,
    /// burned). Keeps the record of who holds which symbol, which
    /// `freeSymbols` reads. It refuses no movement.
    #[action]
    fn nftMoved(nft_id: u32, what: u8, from: AccountNumber, to: AccountNumber) {
        if get_sender() != psibase::services::nft::SERVICE {
            abort_message("not authorized: only the nft service says that an NFT moved");
        }
        if let Some(symbol) = Symbol::of_nft(nft_id) {
            Held::moved(&symbol, what, from, to);
        }
    }

    #[pre_action(exclude(init, getByToken))]
    fn check_init() {
        InitTable::read()
            .get_index_pk()
            .get(&())
            .expect("service not inited");
    }

    pub const CREATED: u8 = 0;
    pub const MAPPED: u8 = 1;
    pub const ASSIGNED: u8 = 2;
    pub const UNASSIGNED: u8 = 3;
    #[event(history)]
    fn symEvent(symbol: SID, actor: AccountNumber, action: u8) {}
}

#[cfg(test)]
mod tests;
