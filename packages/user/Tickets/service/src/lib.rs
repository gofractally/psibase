//! Tickets owns the event and admission ledgers. NFT owns title. Every
//! movement is either initiated here or governed synchronously by nftMoved.
//! A quote covers one ticket in one token. All token and NFT movements in
//! a purchase are part of the buyer's single transaction.
#![allow(non_snake_case)]

#[cfg(test)]
mod tests;

#[psibase::service_tables]
pub mod tables {
    use psibase::AccountNumber;
    use tickets_core::{Event, Listing, Receipt, Ticket};

    #[table(name = "EventTable", index = 0)]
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
    pub struct EventRow {
        pub id: u64,
        pub organizer: AccountNumber,
        pub data: Event,
        pub admitted: u32,
    }
    impl EventRow {
        #[primary_key]
        fn pk(&self) -> u64 {
            self.id
        }
        #[secondary_key(1)]
        fn by_organizer(&self) -> (AccountNumber, u64) {
            (self.organizer, self.id)
        }
    }

    #[table(name = "BrochureTable", index = 1)]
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
    pub struct BrochureRow {
        pub event: u64,
        pub revision: u64,
        pub markdown: String,
    }
    impl BrochureRow {
        #[primary_key]
        fn pk(&self) -> (u64, u64) {
            (self.event, self.revision)
        }
    }

    #[table(name = "TicketTable", index = 2)]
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
    pub struct TicketRow {
        pub id: u32,
        pub owner: AccountNumber,
        pub recipient: AccountNumber,
        pub data: Ticket,
    }
    impl TicketRow {
        #[primary_key]
        fn pk(&self) -> u32 {
            self.id
        }
        #[secondary_key(1)]
        fn by_owner(&self) -> (AccountNumber, u32) {
            (self.owner, self.id)
        }
        #[secondary_key(2)]
        fn by_recipient(&self) -> (AccountNumber, u32) {
            (self.recipient, self.id)
        }

        /// Only an owner sees their own binding. A prospective recipient
        /// sees the offer, without receiving the sender's admission data.
        pub fn incoming(mut self) -> Ticket {
            self.data.key.clear();
            self.data.context.clear();
            self.data
        }
    }

    #[table(name = "ListingTable", index = 3)]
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
    pub struct ListingRow {
        pub id: u32,
        pub data: Listing,
    }
    impl ListingRow {
        #[primary_key]
        fn pk(&self) -> u32 {
            self.id
        }
    }

    #[table(name = "UsherTable", index = 4)]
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
    pub struct UsherRow {
        pub event: u64,
        pub account: AccountNumber,
        pub organizer: AccountNumber,
    }
    impl UsherRow {
        #[primary_key]
        fn pk(&self) -> (u64, AccountNumber) {
            (self.event, self.account)
        }
        #[secondary_key(1)]
        fn by_organizer(&self) -> (AccountNumber, u64, AccountNumber) {
            (self.organizer, self.event, self.account)
        }
        #[secondary_key(2)]
        fn by_usher(&self) -> (AccountNumber, u64) {
            (self.account, self.event)
        }
    }

    #[table(name = "ReceiptTable", index = 5)]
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
    pub struct ReceiptRow {
        pub id: u32,
        pub data: Receipt,
    }
    impl ReceiptRow {
        #[primary_key]
        fn pk(&self) -> u32 {
            self.id
        }
    }

    #[table(name = "SequenceTable", index = 6)]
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
    pub struct SequenceRow {
        pub latest: u64,
    }
    impl SequenceRow {
        #[primary_key]
        fn pk(&self) {}
    }
}

#[psibase::service(
    name = "tickets",
    tables = "tables",
    ui_events = "tickets_core::TicketsUi"
)]
pub mod service {
    use crate::tables::*;
    use psibase::services::tokens::{Address, Kind, Terms, TransferFlags};
    use psibase::services::{accounts, nft, tokens, transact};
    use psibase::*;
    use tickets_core::{Event, Listing, Price, Receipt, Stats, Ticket, TicketsUi, Usher, TICKETS};

    fn require(ok: bool, why: &'static str) {
        if !ok {
            abort_message(why);
        }
    }

    fn status() -> StatusRow {
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        kv_get::<StatusRow, _>(&native, &status_key())
            .unwrap()
            .unwrap()
    }

    fn event_row(id: u64) -> EventRow {
        EventTable::read()
            .get_index_pk()
            .get(&id)
            .unwrap_or_else(|| abort_message("unknown event"))
    }

    fn ticket(id: u32) -> Ticket {
        TicketTable::read()
            .get_index_pk()
            .get(&id)
            .unwrap_or_else(|| abort_message("unknown ticket"))
            .data
    }

    fn check_owner(t: &Ticket, owner: AccountNumber, offered: Option<AccountNumber>) {
        require(t.used == 0, "already used");
        let nft = nft::Wrapper::call()
            .getNft(t.id)
            .unwrap_or_else(|| abort_message("missing NFT"));
        require(
            nft.issuer == TICKETS && nft.owner == owner && t.owner == owner,
            "not the ticket owner",
        );
        let actual = nft::Wrapper::call()
            .getCredRecord(t.id)
            .map(|r| (r.creditor, r.debitor));
        require(
            t.offered == offered && actual == offered.map(|to| (owner, to)),
            "ticket offer changed",
        );
    }

    fn bump(revision: u64) -> u64 {
        revision
            .checked_add(1)
            .unwrap_or_else(|| abort_message("revision exhausted"))
    }

    fn change(t: &mut Ticket, clear: bool) {
        t.revision = bump(t.revision);
        if clear {
            t.key.clear();
        }
        t.context = match <[u8; 32]>::try_from(t.key.as_slice()) {
            Ok(hash) => {
                tickets_core::context(status().chainId, t.event, t.id, t.owner, t.revision, hash)
                    .to_vec()
            }
            Err(_) => vec![],
        };
    }

    fn save(t: Ticket) {
        let row = TicketRow {
            id: t.id,
            owner: t.owner,
            recipient: t.offered.unwrap_or_default(),
            data: t,
        };
        TicketTable::read_write().put(&row).unwrap();
        let id = row.data.id;
        let owner = row.data.owner;
        if owner != TICKETS {
            TicketsUi::Ticket {
                ticket: row.data.clone(),
            }
            .emit(&[owner]);
        }
        if let Some(to) = row.data.offered.filter(|to| *to != TICKETS) {
            TicketsUi::Ticket {
                ticket: row.incoming(),
            }
            .emit(&[to]);
        }
        // An event may have more ushers than a UI event can name. No
        // association to a holder, event or key is made in this notice.
        TicketsUi::Changed { id }.emit_public();
    }

    fn check_token(token: u32) {
        let row = tokens::Wrapper::call()
            .getToken(token)
            .unwrap_or_else(|| abort_message("token not found"));
        require(row.cancelled == 0, "cancelled token");
        // The checkout inspects the built-in ledger. A proxy that handles
        // transfers or reads outside that ledger cannot prove settlement.
        require(
            row.proxies.0 & (tokens::Proxies::TRANSFER.0 | tokens::Proxies::READ.0) == 0,
            "this token uses external settlement",
        );
    }

    fn check_prices(prices: &[Price]) {
        require(
            !prices.is_empty() && prices.len() <= tickets_core::MAX_PRICES,
            "choose one to eight tokens",
        );
        for (i, p) in prices.iter().enumerate() {
            require(
                p.amount > 0 && !prices[..i].iter().any(|q| p.token == q.token),
                "invalid or duplicate price",
            );
            check_token(p.token);
            // Catch a seller's "ask" or "reject" setting before guests see
            // an offer. Check again at settlement, as preferences can change.
            require(
                tokens::Wrapper::call().canReceive(
                    p.token,
                    Address::own(TICKETS),
                    Address::own(get_sender()),
                ) == tokens::RECEIVE_LANDS,
                "In Wallet, enable automatic payments for every sale token before publishing",
            );
        }
    }

    /// Install the issuer policy. Repeating this on a package upgrade
    /// leaves all events, bindings, receipts and counters intact.
    #[action]
    fn init() {
        require(get_sender() == TICKETS, "only Tickets may initialize");
        nft::Wrapper::call().setNotify(nft::notify::ALL);
    }

    /// Publish a capped event and immutable Markdown. Limits in bytes are
    /// 120 for title, 240 for venue, 64 for time zone and 7168 for Markdown.
    /// Broadcasts Event and privately initializes the organizer's Stats.
    #[action]
    #[allow(clippy::too_many_arguments)]
    fn create(
        title: String,
        venue: String,
        zone: String,
        starts: u32,
        ends: u32,
        sale: u32,
        capacity: u32,
        prices: Vec<Price>,
        brochure: String,
    ) -> u64 {
        require(
            title.len() <= tickets_core::MAX_TITLE && !title.trim().is_empty(),
            "invalid event name",
        );
        require(
            venue.len() <= tickets_core::MAX_VENUE && !venue.trim().is_empty(),
            "invalid venue",
        );
        require(
            zone.len() <= tickets_core::MAX_ZONE && !zone.trim().is_empty(),
            "invalid time zone",
        );
        require(
            brochure.len() <= tickets_core::MAX_BROCHURE,
            "brochure too long",
        );
        require(
            capacity > 0 && sale <= starts && starts < ends && ends > status().current.time.ticks(),
            "invalid event dates or capacity",
        );
        check_prices(&prices);
        require(
            nft::Wrapper::call().getNotify(TICKETS) == nft::notify::ALL,
            "ticket policy not installed",
        );
        let organizer = get_sender();
        let seq = SequenceTable::read_write();
        let id = bump(seq.get_index_pk().get(&()).map_or(0, |r| r.latest));
        seq.put(&SequenceRow { latest: id }).unwrap();
        let data = Event {
            id,
            organizer,
            title,
            venue,
            zone,
            starts,
            ends,
            sale,
            capacity,
            issued: 0,
            revision: 1,
            prices,
        };
        BrochureTable::read_write()
            .put(&BrochureRow {
                event: id,
                revision: 1,
                markdown: brochure,
            })
            .unwrap();
        EventTable::read_write()
            .put(&EventRow {
                id,
                organizer,
                data: data.clone(),
                admitted: 0,
            })
            .unwrap();
        TicketsUi::Event { event: data }.emit_public();
        TicketsUi::Stats {
            stats: Stats {
                event: id,
                admitted: 0,
            },
        }
        .emit(&[organizer]);
        id
    }

    /// Appoint or remove an usher. Sent only to the organizer and the account.
    #[action]
    fn assign(event: u64, account: AccountNumber, active: bool) {
        let organizer = event_row(event).data.organizer;
        require(
            organizer == get_sender(),
            "only the organizer may assign ushers",
        );
        let table = UsherTable::read_write();
        if table.get_index_pk().get(&(event, account)).is_some() == active {
            return;
        }
        if active {
            require(
                accounts::Wrapper::call().getAccount(account).is_some(),
                "unknown usher account",
            );
            table
                .put(&UsherRow {
                    event,
                    account,
                    organizer,
                })
                .unwrap();
        } else {
            table.erase(&(event, account));
        }
        let readers = [organizer, account];
        TicketsUi::Assigned {
            usher: Usher { event, account },
            active,
        }
        .emit(&readers[..if account == organizer { 1 } else { 2 }]);
    }

    /// Prepare Wallet's same-transaction deposit. Both parties may withdraw,
    /// so a person who sends a deposit alone can take it back in Wallet.
    #[action]
    fn open(token: u32) {
        check_token(token);
        tokens::Wrapper::call().accept(token);
        tokens::Wrapper::call().setOffer(
            token,
            Kind::FIRST_FREE,
            Some(Terms(
                Terms::TRUSTEE_WITHDRAWS.0 | Terms::BENEFICIARY_WITHDRAWS.0,
            )),
        );
    }

    fn pay(token: u32, amount: u64, buyer: AccountNumber, seller: AccountNumber) {
        check_token(token);
        let from = Address::held(TICKETS, buyer, Kind::FIRST_FREE);
        let to = Address::own(seller);
        require(
            tokens::Wrapper::call().canReceive(token, from, to) == tokens::RECEIVE_LANDS,
            "seller must allow immediate payment in this token",
        );
        let seq = tokens::Wrapper::call().transfer(
            token,
            from,
            to,
            amount.into(),
            Memo::new("Tickets".into()).unwrap(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        );
        require(!seq.is_none(), "unconfirmed payment");
        let waiting = Address::tagged(TICKETS, seller, Kind::WAITING, seq.tag());
        require(
            !tokens::Wrapper::call().getEscrow(token, waiting).exists,
            "payment waiting",
        );
    }

    fn accepts(a: &Action, buyer: AccountNumber, id: u32) -> bool {
        a.sender == buyer
            && a.service == nft::SERVICE
            && a.method == MethodNumber::from("debit")
            && matches!(
                psio::from_pssz::<nft::action_structs::debit>(&a.rawData),
                Ok(args) if args.nftId == id
            )
    }

    // Require the wallet payment and buyer acceptance to surround this
    // purchase. The buyer's holding is separate from every other buyer's.
    // A failure in any leg rolls back the whole transaction.
    fn checkout(buyer: AccountNumber, id: u32, token: u32, amount: u64) {
        let tx = transact::Wrapper::call().getTransaction();
        let order = get_current_action();
        let ok = tx.actions.windows(3).any(|w| {
            let [payment, buy, take] = w else {
                return false;
            };
            if payment.service != tokens::SERVICE
                || payment.sender != buyer
                || payment.method != MethodNumber::from("transfer")
                || buy != &order
                || !accepts(take, buyer, id)
            {
                return false;
            }
            let Ok(args) = psio::from_pssz::<tokens::action_structs::transfer>(&payment.rawData)
            else {
                return false;
            };
            args.token_id == token
                && args.amount.value == amount
                && args.to == Address::held(TICKETS, buyer, Kind::FIRST_FREE)
                && args.from.beneficiary == buyer
        });
        require(ok, "checkout needs Wallet payment and NFT acceptance");
    }

    fn unlist(id: u32) {
        let table = ListingTable::read_write();
        if table.get_index_pk().get(&id).is_some() {
            table.erase(&id);
            TicketsUi::Unlisted { id }.emit_public();
        }
    }

    /// Fulfill one primary quote or an existing NFT resale. The Wallet
    /// transfer before this action and NFT debit after it are mandatory.
    #[action]
    fn buy(event: u64, id: u32, revision: u64, resale: bool, token: u32, amount: u64) {
        let buyer = get_sender();
        let mut ev = event_row(event);
        let now = status().current.time.ticks();
        require(
            now >= ev.data.sale && now < ev.data.ends,
            "sales are closed",
        );
        let quote = Price { token, amount };
        checkout(buyer, id, token, amount);
        let data = if resale {
            let l = ListingTable::read()
                .get_index_pk()
                .get(&id)
                .unwrap_or_else(|| abort_message("listing no longer available"))
                .data;
            let mut t = ticket(id);
            require(
                l.event == event
                    && t.event == event
                    && revision == l.revision
                    && revision == t.revision
                    && l.prices.contains(&quote),
                "resale terms changed",
            );
            require(buyer != l.seller, "you already own this ticket");
            check_owner(&t, l.seller, Some(TICKETS));
            pay(token, amount, buyer, l.seller);
            // The issuer's own debit and credit do not call nftMoved.
            nft::Wrapper::call().debit(id, Memo::default());
            unlist(id);
            TicketsUi::Lost { id }.emit(&[l.seller]);
            t.owner = TICKETS;
            change(&mut t, true);
            t
        } else {
            require(
                ev.data.revision == revision && ev.data.prices.contains(&quote),
                "sale terms changed",
            );
            require(ev.data.issued < ev.data.capacity, "sold out");
            pay(token, amount, buyer, ev.data.organizer);
            nft::Wrapper::call().mint(Some(id));
            ev.data.issued += 1;
            EventTable::read_write().put(&ev).unwrap();
            let serial = ev.data.issued;
            TicketsUi::Event { event: ev.data }.emit_public();
            Ticket {
                id,
                event,
                serial,
                owner: TICKETS,
                revision: 1,
                ..Default::default()
            }
        };
        nft::Wrapper::call().credit(id, buyer, Memo::default());
        let mut t = data;
        t.offered = Some(buyer);
        change(&mut t, true);
        save(t);
    }

    /// List one NFT already offered to Tickets. The seller keeps title
    /// until the buyer settles. Withdrawing the NFT revokes this quote.
    #[action]
    fn list(id: u32, prices: Vec<Price>) {
        let mut t = ticket(id);
        let seller = get_sender();
        check_owner(&t, seller, Some(TICKETS));
        require(
            status().current.time.ticks() < event_row(t.event).data.ends,
            "event ended",
        );
        check_prices(&prices);
        change(&mut t, false);
        let data = Listing {
            id,
            event: t.event,
            seller,
            revision: t.revision,
            prices,
        };
        ListingTable::read_write()
            .put(&ListingRow {
                id,
                data: data.clone(),
            })
            .unwrap();
        save(t);
        TicketsUi::Listing { listing: data }.emit_public();
    }

    /// Enforce the same transfer policy for other apps. Called inline by
    /// NFT after a movement. Refusing here rolls back the movement itself.
    #[action]
    fn nftMoved(nft_id: u32, what: u8, from: AccountNumber, to: AccountNumber) {
        require(get_sender() == nft::SERVICE, "only nft may report movement");
        let id = nft_id;
        let mut t = ticket(id);
        require(t.used == 0, "used tickets cannot move");
        require(t.owner == from, "ticket owner changed");
        match what {
            nft::notify::OFFERED => {
                require(t.offered.is_none(), "ticket already offered");
                t.offered = Some(to);
            }
            nft::notify::TAKEN_BACK => {
                require(t.offered == Some(to), "different offer");
                t.offered = None;
                unlist(id);
                if to != TICKETS {
                    TicketsUi::Lost { id }.emit(&[to]);
                }
            }
            nft::notify::TAKEN => {
                require(t.offered == Some(to), "different recipient");
                if from != TICKETS {
                    TicketsUi::Lost { id }.emit(&[from]);
                }
                unlist(id);
                t.offered = None;
                t.owner = to;
            }
            nft::notify::BURNED => {
                TicketTable::read_write().erase(&id);
                TicketsUi::Lost { id }.emit(&[from]);
                TicketsUi::Changed { id }.emit_public();
                return;
            }
            _ => abort_message("invalid NFT movement"),
        }
        change(&mut t, what == nft::notify::TAKEN);
        save(t);
    }

    /// Register, replace or clear a device key commitment. Revision zero
    /// applies only to an unbound ticket just accepted by this transaction.
    #[action]
    fn bind(id: u32, revision: u64, key: Vec<u8>) {
        require(
            key.is_empty() || key.len() == 32,
            "invalid ticket key commitment",
        );
        let mut t = ticket(id);
        check_owner(&t, get_sender(), None);
        let acquired = revision == 0
            && t.key.is_empty()
            && !key.is_empty()
            && transact::Wrapper::call()
                .getTransaction()
                .actions
                .iter()
                .any(|a| accepts(a, get_sender(), id));
        require(
            revision == t.revision || acquired,
            "ticket revision changed",
        );
        t.key = key;
        change(&mut t, false);
        save(t);
    }

    /// Atomically admit the current presentation. All evidence is checked
    /// by verify-tkt. This action binds the exact claim to current state.
    #[action]
    fn consume(event: u64, id: u32, issued: u32, scan: u64) {
        let usher = get_sender();
        require(scan != 0, "missing scan id");
        require(
            UsherTable::read()
                .get_index_pk()
                .get(&(event, usher))
                .is_some(),
            "usher not assigned",
        );
        let mut ev = event_row(event);
        let current = status();
        let now = current.current.time.ticks();
        require(
            now >= ev.data.starts && now < ev.data.ends,
            "outside entry window",
        );
        let mut t = ticket(id);
        require(t.event == event, "wrong event");
        check_owner(&t, t.owner, None);
        require(
            ListingTable::read().get_index_pk().get(&id).is_none(),
            "ticket listed",
        );
        let Ok(key) = <[u8; 32]>::try_from(t.key.as_slice()) else {
            abort_message("ticket not prepared")
        };
        require(
            tickets_core::fresh(now, issued),
            "code expired or clock ahead",
        );
        let context = tickets_core::context(current.chainId, event, id, t.owner, t.revision, key);
        let message = tickets_core::statement(context, issued);
        let claim = [key, message].concat();
        require(
            transact::Wrapper::call()
                .getTransaction()
                .claims
                .iter()
                .any(|c| c.service == tickets_core::VERIFY_TKT && c.rawData == claim),
            "invalid entry code",
        );
        let receipt = Receipt {
            event,
            id,
            usher,
            scan,
            used: now,
            block: current.current.blockNum,
        };
        ReceiptTable::read_write()
            .put(&ReceiptRow {
                id,
                data: receipt.clone(),
            })
            .unwrap();
        t.used = now;
        change(&mut t, true);
        save(t);
        ev.admitted = ev
            .admitted
            .checked_add(1)
            .unwrap_or_else(|| abort_message("admission count overflow"));
        EventTable::read_write().put(&ev).unwrap();
        TicketsUi::Stats {
            stats: Stats {
                event,
                admitted: ev.admitted,
            },
        }
        .emit(&[ev.data.organizer]);
        TicketsUi::Admitted { receipt }.emit(&[usher]);
    }
}
