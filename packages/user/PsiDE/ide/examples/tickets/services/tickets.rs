//! Tickets owns the event and admission ledgers. NFT owns title. Every
//! movement is either initiated here or governed synchronously by nftMoved.
//! A quote covers one ticket in one token. All token and NFT movements in
//! a purchase are part of the buyer's single transaction.
#![allow(non_snake_case)]

#[cfg(test)]
#[path = "../tests/tickets.rs"]
mod tests;

include!("tickets_tables.rs");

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

    /// @action init
    /// @brief Register for all NFT movement notifications without resetting the ticket ledger.
    /// @auth Only the tickets service account may initialize or renew this policy.
    #[action]
    fn init() {
        require(get_sender() == TICKETS, "only Tickets may initialize");
        nft::Wrapper::call().setNotify(nft::notify::ALL);
    }

    /// @action create
    /// @brief Publish a fixed-capacity event with an immutable Markdown brochure.
    /// @param title Event name, up to 120 UTF-8 bytes.
    /// @param venue Location or address, up to 240 UTF-8 bytes.
    /// @param zone Display time zone, up to 64 UTF-8 bytes.
    /// @param starts First second when ushers may admit guests.
    /// @label starts UnixSeconds
    /// @param ends First second when sales and admission are closed. Must be after starts.
    /// @label ends UnixSeconds
    /// @param sale First second when sales are open. Must be at or before starts.
    /// @label sale UnixSeconds
    /// @param capacity Maximum number of tickets to issue. Must be positive.
    /// @param prices One to eight positive prices in distinct tokens, each in the token's smallest units.
    /// @param brochure Event details in Markdown, up to 7,168 UTF-8 bytes.
    /// @auth Any account that accepts immediate payment in each listed token may organize the event.
    /// @return The new event ID.
    /// @emits Event publicly and initial Stats privately to the organizer.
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

    /// @action assign
    /// @brief Appoint an usher or revoke their authority to admit guests.
    /// @param event Event whose usher roster will change.
    /// @label event EventId
    /// @param account Account to appoint or remove.
    /// @param active True to appoint the usher, false to remove them.
    /// @auth Only the event organizer may change the roster.
    /// @emits Assigned to the organizer and affected account when the assignment changes.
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

    /// @action open
    /// @brief Prepare a Wallet deposit for checkout. The buyer can withdraw an unused deposit.
    /// @param token Payment token for the deposit.
    /// @label token TokenId
    /// @auth Anyone may prepare a supported token for checkout.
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

    /// @action buy
    /// @brief Buy one newly issued ticket or settle a resale at the quoted price.
    /// @param event Event for which the ticket is valid.
    /// @label event EventId
    /// @param id Available NFT ID to mint for a primary sale, or the listed NFT ID for a resale.
    /// @label id NftId
    /// @param revision Expected event revision for a primary sale or listing revision for a resale.
    /// @param resale True to buy a listed ticket, false to buy from the organizer.
    /// @param token One of the quoted payment tokens.
    /// @label token TokenId
    /// @param amount Exact quoted amount in the payment token's smallest units.
    /// @auth The buyer must transfer funds immediately before this action and debit the NFT immediately after it in the same transaction.
    /// @emits Issued on a primary sale or Unlisted and Lost on resale, followed by ticket updates.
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
            TicketsUi::Issued {
                event,
                revision: ev.data.revision,
                issued: serial,
            }
            .emit_public();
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

    /// @action list
    /// @brief Publish a resale quote. The seller keeps ownership until settlement and can withdraw the NFT to cancel.
    /// @param id Unused ticket NFT already offered to the tickets account.
    /// @label id NftId
    /// @param prices One to eight positive prices in distinct tokens, each in the token's smallest units.
    /// @auth Only the NFT owner may list the ticket and must accept immediate payment in each listed token.
    /// @emits Listing and Changed publicly and Ticket privately to the seller.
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

    /// @action nftMoved
    /// @brief Apply an NFT movement to the ticket ledger. A rejected callback rolls back the movement.
    /// @param nft_id Ticket NFT that moved.
    /// @label nft_id NftId
    /// @param what Movement flag. Use 1 for offered, 2 for withdrawn, 4 for accepted or 8 for burned.
    /// @label what NftMovement
    /// @param from Owner immediately before the movement.
    /// @param to Recipient of the offer or transfer, or the empty account for a burn.
    /// @auth Only the nft service may report a movement. Used tickets cannot move.
    /// @emits Changed publicly and private Ticket or Lost notices to affected accounts.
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

    /// @action bind
    /// @brief Register, replace or clear the device key commitment for admission.
    /// @param id Unused ticket NFT without an outstanding offer.
    /// @label id NftId
    /// @param revision Current ticket revision. Zero is allowed only for an unbound ticket accepted in this transaction.
    /// @param key SHA-256 digest of the compressed admission public key, exactly 32 bytes. Send an empty value to clear it.
    /// @auth Only the current ticket owner may change the binding.
    /// @emits Ticket privately to the owner and Changed publicly.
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

    /// @action consume
    /// @brief Admit the holder once using the current ticket binding and a signed presentation verified by verify-tkt.
    /// @param event Event where the usher is checking admission.
    /// @label event EventId
    /// @param id Ticket NFT presented by the holder.
    /// @label id NftId
    /// @param issued Signed issue time. The code expires after 60 seconds and may be up to 5 seconds ahead of chain time.
    /// @label issued UnixSeconds
    /// @param scan Nonzero scan ID used to match the admission receipt.
    /// @label scan ScanId
    /// @auth An assigned usher must submit the matching claim and proof during the event's entry window.
    /// @emits Admitted to the usher, Stats to the organizer, Ticket to the owner and Changed publicly.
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
