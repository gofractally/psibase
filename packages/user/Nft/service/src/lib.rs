#![allow(non_snake_case)]

#[psibase::service_tables]
pub mod tables {
    use nft_core::ui::NftUi;
    use psibase::{
        abort_message, get_sender, AccountNumber, Memo, ServiceWrapper, Table, UiEvents,
    };
    use psio::pssz::BoundedString;

    pub type NID = u32;

    pub const MINTED: u8 = 0;
    pub const BURNED: u8 = 1;
    pub const CREDITED: u8 = 2;
    pub const DEBITED: u8 = 3;
    pub const UNCREDITED: u8 = 4;

    pub use psibase::services::nft::notify;

    /// The movements of its NFTs an issuer asked to be told of. No row:
    /// none.
    #[table(name = "IssuerNotifyTable", index = 6)]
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
    pub struct IssuerNotify {
        #[primary_key]
        pub issuer: AccountNumber,
        /// `notify` bits.
        pub mask: u8,
    }

    impl IssuerNotify {
        pub fn mask(issuer: AccountNumber) -> u8 {
            IssuerNotifyTable::read()
                .get_index_pk()
                .get(&issuer)
                .map_or(0, |row| row.mask)
        }

        pub fn set(issuer: AccountNumber, mask: u8) {
            let table = IssuerNotifyTable::read_write();
            if mask == 0 {
                table.erase(&issuer);
            } else {
                table.put(&Self { issuer, mask }).unwrap();
            }
        }
    }

    /// Tells the issuer of `nft` that it moved, inline, if the issuer
    /// asked to be told of this kind of movement. Called after the
    /// movement is made, so the issuer sees it done if it looks; the call
    /// failing fails the movement (an issuer may refuse one).
    ///
    /// An issuer is not told of what it does itself (the sender of this
    /// action is the issuer): it knows, it is in the middle of doing it,
    /// and a service is not entered again while it runs. This is the
    /// rule for a policy asked about its own act: skip.
    fn tell(nft: &Nft, what: u8, from: AccountNumber, to: AccountNumber) {
        if get_sender() == nft.issuer || IssuerNotify::mask(nft.issuer) & what == 0 {
            return;
        }
        psibase::services::nft::issuer::Wrapper::call_to(nft.issuer)
            .nftMoved(nft.id, what, from, to);
    }

    /// The readers of an event, each once (an owner may be the issuer).
    fn readers(accounts: &[AccountNumber]) -> Vec<AccountNumber> {
        let mut list: Vec<AccountNumber> = Vec::with_capacity(accounts.len());
        for account in accounts {
            if !list.contains(account) {
                list.push(*account);
            }
        }
        list
    }

    #[table(name = "ConfigTable", index = 0)]
    #[derive(
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct ConfigRow {
        pub next_id: NID,
    }

    impl ConfigRow {
        #[primary_key]
        fn pk(&self) {}

        pub fn add() {
            assert!(Self::get().is_none(), "config row already exists");
            let new_instance = Self { next_id: 0 };
            new_instance.save();
        }

        pub fn get() -> Option<Self> {
            ConfigTable::read().get_index_pk().get(&())
        }

        pub fn get_assert() -> Self {
            Self::get().expect("config row does not exist")
        }

        pub fn get_next_id(&mut self) -> NID {
            let next_id = Nft::first_available_id(self.next_id.wrapping_add(1));
            self.next_id = next_id;
            self.save();
            next_id
        }

        fn save(&self) {
            ConfigTable::read_write().put(&self).unwrap();
        }
    }

    #[table(name = "NftTable", index = 1)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        psio::GraphqlObject,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Nft {
        #[primary_key]
        pub id: NID,
        pub issuer: AccountNumber,
        pub owner: AccountNumber,
    }

    #[derive(PartialEq)]
    pub enum NftStatus {
        Available,
        Burned,
        Active(Nft),
    }

    impl Nft {
        #[secondary_key(1)]
        fn by_owner(&self) -> (AccountNumber, AccountNumber, NID) {
            (self.owner, self.issuer, self.id)
        }

        #[secondary_key(2)]
        fn by_issuer(&self) -> (AccountNumber, AccountNumber, NID) {
            (self.issuer, self.owner, self.id)
        }

        pub fn get(nft_id: NID) -> Option<Self> {
            NftTable::read().get_index_pk().get(&nft_id)
        }

        pub fn status(id: NID) -> NftStatus {
            if let Some(nft) = Self::get(id) {
                NftStatus::Active(nft)
            } else if Burned::contains(id) {
                NftStatus::Burned
            } else {
                NftStatus::Available
            }
        }

        /// First id at or after `begin` that mint can create. Wraps, and never returns 0.
        pub fn first_available_id(begin: NID) -> NID {
            let mut id = if begin == 0 { 1 } else { begin };
            let start = id;
            loop {
                if Self::status(id) == NftStatus::Available {
                    return id;
                }
                id = id.wrapping_add(1);
                if id == 0 {
                    id = 1;
                }
                if id == start {
                    abort_message("no NFT id available");
                }
            }
        }

        pub fn check_is_owner(&self, account: AccountNumber) {
            assert_eq!(self.owner, account, "Missing required authority");
        }

        pub fn get_assert(nft_id: NID) -> Self {
            match Self::status(nft_id) {
                NftStatus::Active(nft) => nft,
                NftStatus::Burned => abort_message("NFT was burned"),
                NftStatus::Available => abort_message("NFT does not exist"),
            }
        }

        pub fn new(sender: AccountNumber, id: NID) -> Self {
            Self {
                id,
                issuer: sender,
                owner: sender,
            }
        }

        pub fn add(id: Option<NID>) -> Self {
            let sender = get_sender();
            let id = match id {
                Some(id) => {
                    assert!(id != 0, "NFT ID invalid");
                    match Self::status(id) {
                        NftStatus::Available => id,
                        NftStatus::Active(_) | NftStatus::Burned => {
                            abort_message("NFT ID already taken")
                        }
                    }
                }
                None => ConfigRow::get_assert().get_next_id(),
            };
            let nft = Self::new(sender, id);
            nft.save();
            super::Wrapper::emit().history().ownerChange(
                nft.id,
                MINTED,
                sender,
                super::Wrapper::SERVICE,
                "Minted".into(),
            );
            NftUi::Minted {
                nft: nft.id,
                issuer: sender,
            }
            .emit(&[sender]);
            nft
        }

        pub fn burn(&self) {
            assert!(
                CreditRecord::get(self.id).is_none(),
                "cannot burn nft while credited"
            );
            super::Wrapper::emit().history().ownerChange(
                self.id,
                BURNED,
                self.owner,
                super::Wrapper::SERVICE,
                "Burned".into(),
            );
            NftUi::Burned {
                nft: self.id,
                issuer: self.issuer,
                owner: self.owner,
            }
            .emit(&readers(&[self.owner, self.issuer]));
            Burned::add(self.id);
            self.erase();
            tell(self, notify::BURNED, self.owner, AccountNumber::new(0));
        }

        pub fn set_owner(&mut self, owner: AccountNumber) {
            self.owner = owner;
            self.save();
        }

        fn erase(&self) {
            NftTable::read_write().erase(&self.id);
        }

        fn save(&self) {
            NftTable::read_write().put(&self).unwrap()
        }
    }

    /// THE ISSUERS WHOSE NFTS AN ACCOUNT ACCEPTS AT ONCE when one is sent
    /// to it with `transfer`. A row is there only while that is on: with
    /// no row an NFT of that issuer waits until the account accepts it
    /// (`debit`), which is what every account has without doing anything.
    #[table(name = "AutoDebitTable", index = 2)]
    #[derive(
        psio::GraphqlObject,
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct AutoDebit {
        pub account: AccountNumber,
        pub issuer: AccountNumber,
    }

    #[table(name = "CreditTable", index = 3)]
    #[derive(
        Debug,
        Clone,
        psio::GraphqlObject,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    #[allow(non_snake_case)]
    pub struct CreditRecord {
        #[primary_key]
        pub nftId: NID,
        pub creditor: AccountNumber,
        pub debitor: AccountNumber,
    }

    impl CreditRecord {
        #[secondary_key(1)]
        fn by_creditor(&self) -> (AccountNumber, NID) {
            (self.creditor, self.nftId)
        }

        #[secondary_key(2)]
        fn by_debitor(&self) -> (AccountNumber, NID) {
            (self.debitor, self.nftId)
        }

        fn new(nftId: NID, creditor: AccountNumber, debitor: AccountNumber) -> Self {
            Self {
                nftId,
                creditor,
                debitor,
            }
        }

        pub fn get(nft_id: NID) -> Option<Self> {
            CreditTable::read().get_index_pk().get(&nft_id)
        }

        pub fn add(
            nft_id: NID,
            creditor: AccountNumber,
            debitor: AccountNumber,
            memo: Memo,
        ) -> Self {
            assert!(
                Self::get(nft_id).is_none(),
                "NFT already credited to an account"
            );
            assert!(
                creditor != debitor,
                "Creditor and debitor cannot be the same",
            );
            psibase::services::accounts::Wrapper::call()
                .getAccount(debitor)
                .expect("Receiver DNE");

            let new_instance = Self::new(nft_id, creditor, debitor);
            new_instance.save();

            let nft = Nft::get_assert(nft_id);
            NftUi::Offered {
                nft: nft_id,
                issuer: nft.issuer,
                creditor,
                debitor,
                memo: BoundedString(memo.to_string()),
            }
            .emit(&[creditor, debitor]);
            super::Wrapper::emit().history().ownerChange(
                new_instance.nftId,
                CREDITED,
                creditor,
                debitor,
                memo,
            );

            UserPending::add(creditor, debitor, nft_id);
            tell(&nft, notify::OFFERED, creditor, debitor);

            new_instance
        }

        pub fn debit(&self, memo: Memo) {
            let mut nft = Nft::get_assert(self.nftId);
            nft.set_owner(self.debitor);

            NftUi::Accepted {
                nft: self.nftId,
                issuer: nft.issuer,
                creditor: self.creditor,
                debitor: self.debitor,
                memo: BoundedString(memo.to_string()),
            }
            .emit(&readers(&[self.creditor, self.debitor, nft.issuer]));
            super::Wrapper::emit().history().ownerChange(
                self.nftId,
                DEBITED,
                self.debitor,
                self.creditor,
                memo,
            );

            UserPending::remove(self.creditor, self.debitor, self.nftId);
            self.erase();
            tell(&nft, notify::TAKEN, self.creditor, self.debitor);
        }

        pub fn uncredit(&self, memo: Memo) {
            let nft = Nft::get_assert(self.nftId);
            assert!(
                nft.owner == get_sender(),
                "Only the creditor may perform this action",
            );

            NftUi::TakenBack {
                nft: self.nftId,
                issuer: nft.issuer,
                creditor: self.creditor,
                debitor: self.debitor,
                memo: BoundedString(memo.to_string()),
            }
            .emit(&[self.creditor, self.debitor]);
            super::Wrapper::emit().history().ownerChange(
                self.nftId,
                UNCREDITED,
                self.creditor,
                self.debitor,
                memo,
            );

            UserPending::remove(self.creditor, self.debitor, self.nftId);
            self.erase();
            tell(&nft, notify::TAKEN_BACK, self.creditor, self.debitor);
        }

        fn save(&self) {
            CreditTable::read_write().put(&self).unwrap();
        }

        fn erase(&self) {
            CreditTable::read_write().erase(&self.nftId);
        }
    }

    #[table(name = "UserPendingTable", index = 4)]
    #[derive(
        Debug,
        Clone,
        psio::GraphqlObject,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    #[allow(non_snake_case)]
    #[graphql(complex)]
    pub struct UserPending {
        pub user: AccountNumber,
        pub nft_id: NID,
    }

    impl UserPending {
        #[primary_key]
        fn by_pk(&self) -> (AccountNumber, NID) {
            (self.user, self.nft_id)
        }

        fn new(user: AccountNumber, nft_id: NID) -> Self {
            Self { user, nft_id }
        }

        fn add(creditor: AccountNumber, debitor: AccountNumber, nft_id: NID) {
            Self::new(creditor, nft_id).save();
            Self::new(debitor, nft_id).save();
        }

        fn save(&self) {
            UserPendingTable::read_write().put(&self).unwrap();
        }

        fn remove(creditor: AccountNumber, debitor: AccountNumber, nft_id: NID) {
            let table = UserPendingTable::read_write();
            table.erase(&(creditor, nft_id));
            table.erase(&(debitor, nft_id));
        }
    }

    // What a query is told of a row beside its stored fields
    // (`psio::graphql`, answered as pql by `nft+1`).
    #[psio::graphql_object(complex)]
    impl UserPending {
        pub fn credit(&self) -> CreditRecord {
            CreditTable::with_service(crate::Wrapper::SERVICE)
                .get_index_pk()
                .get(&self.nft_id)
                .unwrap()
        }
    }

    #[table(name = "BurnedTable", index = 5)]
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
    pub struct Burned {
        #[primary_key]
        pub id: NID,
    }

    impl Burned {
        pub fn get(id: NID) -> Option<Self> {
            BurnedTable::read().get_index_pk().get(&id)
        }

        pub fn contains(id: NID) -> bool {
            Self::get(id).is_some()
        }

        fn add(id: NID) {
            BurnedTable::read_write().put(&Self { id }).unwrap();
        }
    }

    impl AutoDebit {
        #[primary_key]
        fn by_pk(&self) -> (AccountNumber, AccountNumber) {
            (self.account, self.issuer)
        }

        /// Whether `account` accepts `issuer`'s NFTs at once.
        pub fn is_on(account: AccountNumber, issuer: AccountNumber) -> bool {
            AutoDebitTable::read()
                .get_index_pk()
                .get(&(account, issuer))
                .is_some()
        }

        /// Turns it on (the row is written) or off (the row is removed).
        /// Whether anything changed.
        pub fn set(account: AccountNumber, issuer: AccountNumber, on: bool) -> bool {
            if Self::is_on(account, issuer) == on {
                return false;
            }
            let table = AutoDebitTable::read_write();
            if on {
                table.put(&Self { account, issuer }).unwrap();
            } else {
                table.erase(&(account, issuer));
            }
            true
        }
    }
}

#[psibase::service(
    name = "nft",
    tables = "tables",
    recursive = true,
    ui_events = "nft_core::ui::NftUi"
)]
pub mod service {
    use crate::tables::*;
    use psibase::{
        get_sender, services::events, AccountNumber, EventDb, Memo, MethodNumber, ServiceWrapper,
        UiEvents,
    };

    pub type NID = u32;

    pub use crate::tables::{BURNED, CREDITED, DEBITED, MINTED, UNCREDITED};

    #[action]
    fn init() {
        if ConfigRow::get().is_none() {
            ConfigRow::add();

            let add_index = |column: u8| {
                events::Wrapper::call().addIndex(
                    EventDb::HistoryEvent,
                    Wrapper::SERVICE,
                    MethodNumber::from("ownerChange"),
                    column,
                );
            };

            add_index(0); // nftId
            add_index(2); // account
            add_index(3); // counter_party
        }
    }

    #[pre_action(exclude(init))]
    fn check_init() {
        ConfigRow::get().expect("service not initialized");
    }

    #[action]
    pub fn mint(nftId: Option<NID>) -> NID {
        Nft::add(nftId).id
    }

    #[action]
    pub fn burn(nftId: NID) {
        let nft = Nft::get_assert(nftId);
        nft.check_is_owner(get_sender());
        nft.burn();
    }

    #[action]
    pub fn credit(nft_id: NID, debitor: AccountNumber, memo: Memo) {
        let creditor = get_sender();
        Nft::get_assert(nft_id).check_is_owner(creditor);
        CreditRecord::add(nft_id, creditor, debitor, memo);
    }

    #[action]
    pub fn transfer(nft_id: NID, debitor: AccountNumber, memo: Memo) {
        let creditor = get_sender();
        let nft = Nft::get_assert(nft_id);
        nft.check_is_owner(creditor);

        let credit_record = CreditRecord::add(nft_id, creditor, debitor, memo.clone());
        if AutoDebit::is_on(debitor, nft.issuer) {
            credit_record.debit(memo);
        }
    }

    /// Whether `account` accepts `issuer`'s NFTs at once when one is sent
    /// to it with `transfer`. For the account itself; nobody else is told:
    /// whoever sends it an NFT learns from the transfer whether it was
    /// accepted.
    #[action]
    fn getAutoDebit(account: AccountNumber, issuer: AccountNumber) -> bool {
        if get_sender() != account {
            psibase::abort_message(
                "not authorized: an account's NFT settings are told to the account",
            );
        }
        AutoDebit::is_on(account, issuer)
    }

    /// Who has offered an NFT to whom, while the offer stands. For the
    /// NFT's owner (who made the offer), the account it is offered to and
    /// the NFT's issuer. Anybody else is refused, and in the same words
    /// whether or not an offer stands: a refusal says nothing about it.
    ///
    /// An NFT that does not exist is on offer to nobody, and anybody is
    /// told so: that it does not exist is public (`exists`).
    #[action]
    fn getCredRecord(nftId: NID) -> Option<CreditRecord> {
        let nft = Nft::get(nftId)?;
        let asker = get_sender();
        let offer = CreditRecord::get(nftId);
        let its_own = nft.owner == asker
            || nft.issuer == asker
            || offer.as_ref().is_some_and(|offer| offer.debitor == asker);
        if !its_own {
            psibase::abort_message("not authorized: an offer of an NFT is told to its two accounts and to the NFT's issuer");
        }
        offer
    }

    #[action]
    pub fn uncredit(nftId: NID, memo: Memo) {
        CreditRecord::get(nftId)
            .expect("Nothing to uncredit. Must first credit.")
            .uncredit(memo);
    }

    #[action]
    pub fn debit(nftId: NID, memo: Memo) {
        let credit_record = CreditRecord::get(nftId).expect(&format!(
            "{} has no pending nft {} to debit.",
            get_sender().to_string(),
            nftId.to_string()
        ));
        assert_eq!(
            credit_record.debitor,
            get_sender(),
            "Missing required authority",
        );
        credit_record.debit(memo);
    }

    /// The sender accepts `issuer`'s NFTs at once when one is sent to it
    /// with `transfer` (`autodebit`), or no longer does.
    ///
    /// An account that has said nothing accepts nothing by itself: an NFT
    /// sent to it is an offer until the account accepts it (`debit`). The
    /// choice is made issuer by issuer; there is none for every issuer at
    /// once.
    #[action]
    pub fn setAutoDebit(issuer: AccountNumber, autodebit: bool) {
        let account = get_sender();
        if AutoDebit::set(account, issuer, autodebit) {
            nft_core::ui::NftUi::AutoDebitSet {
                account,
                issuer,
                autodebit,
            }
            .emit(&[account]);
        }
    }

    #[action]
    pub fn getNft(nftId: NID) -> Option<Nft> {
        Nft::get(nftId)
    }

    #[action]
    pub fn exists(nftId: NID) -> bool {
        Nft::get(nftId).is_some()
    }

    /// The sender, as an issuer, says which movements of the NFTs it
    /// issued it is told of: a mask of `notify` bits (offered, an offer
    /// taken back, taken, burned); 0 for none, which is also what an
    /// issuer that never called this has. It can be changed at any time.
    ///
    /// For each kind whose bit is set, `nft` calls `nftMoved(nft, what,
    /// from, to)` on the issuer's account inside the action that made the
    /// movement, and that action fails if the call does: an issuer may
    /// refuse a movement. So only an account with a service that has that
    /// action should set a bit; one without would stop its NFTs moving.
    /// A kind whose bit is not set costs its movements nothing. Minting
    /// has no bit: only the issuer mints, as itself, and an issuer is not
    /// told of what it does itself.
    #[action]
    pub fn setNotify(mask: u8) {
        if mask & !notify::ALL != 0 {
            psibase::abort_message("no such kind of movement");
        }
        IssuerNotify::set(get_sender(), mask);
    }

    /// The mask `issuer` set with `setNotify`; 0 for none. For the issuer
    /// itself: nobody else has a use for it.
    #[action]
    pub fn getNotify(issuer: AccountNumber) -> u8 {
        if get_sender() != issuer {
            psibase::abort_message(
                "not authorized: what an issuer is told of is told to the issuer",
            );
        }
        IssuerNotify::mask(issuer)
    }

    #[event(history)]
    pub fn ownerChange(
        nftId: NID,
        action: u8,
        account: AccountNumber,
        counter_party: AccountNumber,
        memo: Memo,
    ) {
    }
}

#[cfg(test)]
mod tests;
