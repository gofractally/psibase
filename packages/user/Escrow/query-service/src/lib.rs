//! The escrow's queries (`escrow+1`; `../DESIGN.md` section 7), default
//! deny. What they decide is in `logic`, which has no chain under it and
//! is tested natively; this is its binding to the chain: the escrow's
//! tables, the token service asked as the escrow's own sub-account
//! (`getEscrow`, and the token query service's `heldBy` and `eventsOf`,
//! which answer a trustee's sub-accounts), and the stored events.
//!
//! - `agents`, `agent`: public.
//! - `tickets(user)`, `opened(user, seed)`, `waiting(user)`: the request's
//!   own user only.
//! - `ticket(id)`, `history(ticket)`: by the access rule (`logic::access`).
//!   Anybody else is answered `null`, which is also the answer for a
//!   number no ticket ever had: nothing is said about whether a ticket
//!   exists.
#![allow(non_snake_case)]

pub mod logic;

/// The header the node puts on a request it hands on from another app's
/// host (`https://<app>/proxy/<this service>/<path>`), naming that app.
/// The node strips it from every request that did not come that way.
pub const VIA_HEADER: &str = "X-Psibase-Via";

/// Whether the request was made by another app's page, through the node.
pub fn came_through_another_app(request: &psibase::HttpRequest) -> bool {
    request
        .headers
        .iter()
        .any(|header| header.matches(VIA_HEADER))
}

/// The most rows one page of a list holds.
pub const MAX_LIST: usize = 50;
/// The most stored events of one ticket a query reads from each of
/// its two sources (the token service's transfers, the escrow's own
/// events). A ticket with more is refused, and the refusal says so.
pub const MAX_EVENTS: usize = 1000;
/// The most reads of the token service's list `waiting` makes.
pub const MAX_SEEKS: usize = 16;

/// A page size as asked for, held to what one query may return.
pub fn page_size(asked: Option<i32>) -> usize {
    asked.map_or(MAX_LIST, |n| (n.max(0) as usize).min(MAX_LIST))
}

/// A step's name, as the site shows it.
pub fn step_name(step: u8) -> &'static str {
    use escrow_core::step::*;
    match step {
        OPEN => "open",
        RELEASE => "release",
        REFUND => "refund",
        DISPUTE => "dispute",
        RESOLVE => "resolve",
        PROPOSE => "propose",
        WITHDRAW => "withdraw",
        ACCEPT => "accept",
        CLAIM => "claim",
        ABANDON => "abandon",
        RECLAIM => "reclaim",
        FINISH => "finish",
        _ => "unknown",
    }
}

#[psibase::service(name = "escrow+1", query = "Query")]
mod service {
    use crate::logic::{self, Access, Deal, Entry, Parties, What};
    use crate::logic::{number_text, number_value};
    use crate::{page_size, step_name, MAX_EVENTS, MAX_SEEKS};
    use async_graphql::connection::{Connection, Edge};
    use async_graphql::*;
    use core::ops::Bound;
    use escrow::tables::*;
    use escrow_core::{Addr, KIND_HELD, KIND_RELEASED};
    use psibase::services::http_server;
    use psibase::services::tokens::{Kind, Tag};
    use psibase::*;

    const ESCROW: AccountNumber = escrow::Wrapper::SERVICE;

    fn n(account: u64) -> AccountNumber {
        AccountNumber::new(account)
    }

    /// A registered agent and what it says of itself.
    #[derive(SimpleObject)]
    struct Agent {
        account: AccountNumber,
        description: String,
    }

    /// What is public of a token, for showing an amount of it.
    #[derive(SimpleObject)]
    struct TokenFacts {
        id: u32,
        precision: u8,
        /// What the token is called: its issuer's name of it (the tokens
        /// service's `label`: "alice.GOLD"; "alice.#7" while its issuer
        /// has not named it).
        label: String,
        cancelled: bool,
        /// The token is run by its issuer's contract: its issuer may
        /// answer some of the token service's actions itself.
        issuer_run: bool,
    }

    /// A ticket, as much of it as the asker reads. Amounts are digits, in
    /// the token's smallest unit, READ FROM THE TOKEN SERVICE'S ROWS when
    /// the query is answered: the escrow stores none.
    #[derive(SimpleObject)]
    #[graphql(complex)]
    struct Ticket {
        /// THE TICKET'S NUMBER, as decimal digits (a 64-bit number): the
        /// escrow's count at its opening, and the tag of the ticket's
        /// rows in the token service.
        id: String,
        #[graphql(skip)]
        number: u64,
        /// The escrow has this ticket now. False: it is over (what was
        /// released may still wait to be collected).
        open: bool,
        token_id: u32,
        buyer: AccountNumber,
        seller: AccountNumber,
        agent: AccountNumber,
        /// From when (seconds) the seller may claim what is held.
        expires: u32,
        /// The asker's part: "buyer", "seller", "agent".
        roles: Vec<String>,
        /// The asker reads all of it. False for the named agent before a
        /// dispute: every field below is then null.
        full: bool,
        /// The seed its creator, the buyer, opened it under: the tag of
        /// the buyer's funding row the escrow pulled from. Open tickets
        /// only (a ticket that is over is read from its events, which do
        /// not name it).
        seed: Option<u32>,
        /// The seller's time (seconds) to collect, counted from `releasedAt`.
        window: Option<u32>,
        /// When the seller was last paid (0: not yet). Open tickets only.
        released_at: Option<u32>,
        disputed: Option<bool>,
        /// Who proposed the pending settlement; null for none.
        proposer: Option<AccountNumber>,
        proposal_to_seller: Option<String>,
        proposal_to_buyer: Option<String>,
    }

    impl Ticket {
        /// The row of the token service, for those who read the ticket in full.
        fn row(&self, beneficiary: AccountNumber, kind: u8) -> Option<tokens::Escrow> {
            if !self.full {
                return None;
            }
            let address = tokens::Address {
                trustee: ESCROW,
                beneficiary,
                kind: Kind(kind),
                tag: Tag(self.number),
            };
            Some(tokens::Wrapper::call().getEscrow(self.token_id, address))
        }
        fn amount(&self, beneficiary: AccountNumber, kind: u8) -> Option<String> {
            self.row(beneficiary, kind)
                .map(|row| row.amount.value.to_string())
        }
    }

    #[ComplexObject]
    impl Ticket {
        /// What the escrow holds for the deal: only the escrow moves it.
        async fn held(&self) -> Option<String> {
            self.amount(self.seller, KIND_HELD)
        }
        /// What was released to the seller and it has not collected.
        async fn released_to_seller(&self) -> Option<String> {
            self.amount(self.seller, KIND_RELEASED)
        }
        /// What was paid back to the buyer and it has not collected.
        async fn released_to_buyer(&self) -> Option<String> {
            self.amount(self.buyer, KIND_RELEASED)
        }
        /// The terms of the held row as the token service has them (1:
        /// only its trustee, the escrow, withdraws); null where no row is
        /// stored there (nothing is held).
        async fn held_terms(&self) -> Option<u8> {
            self.row(self.seller, KIND_HELD)
                .filter(|row| row.exists)
                .map(|row| row.terms.0)
        }
        async fn token(&self) -> Option<TokenFacts> {
            token_facts(self.token_id)
        }
    }

    /// What a token is called, by the tokens service's rule (its query
    /// type `Token.label`, `psibase::services::token_types::label`).
    fn token_label(id: u32, issuer: AccountNumber) -> String {
        psibase::services::tokens::label_of(id, issuer)
    }

    fn token_facts(id: u32) -> Option<TokenFacts> {
        tokens::Wrapper::call().getToken(id).map(|t| TokenFacts {
            id,
            precision: t.precision,
            label: token_label(id, t.issuer),
            cancelled: t.cancelled != 0,
            issuer_run: !t.may_proxy.is_empty(),
        })
    }

    /// One end of a movement: a row of the token service.
    #[derive(SimpleObject)]
    struct Place {
        trustee: AccountNumber,
        beneficiary: AccountNumber,
        kind: u8,
    }

    fn place(a: &Addr) -> Place {
        Place {
            trustee: n(a.trustee),
            beneficiary: n(a.beneficiary),
            kind: a.kind,
        }
    }

    /// One line of a ticket's history.
    #[derive(SimpleObject)]
    struct Line {
        /// The line's place in history, as decimal digits: the number of
        /// the chain's sequence its transfer was given by the token
        /// service, or (a step that moved nothing) the escrow took for
        /// its own event. The order of the lines, and a page's cursor.
        rowid: String,
        /// The step's number and name; null for a movement that is no
        /// step of the ticket (somebody collecting, the seller adding to
        /// its row).
        step: Option<u8>,
        step_name: Option<String>,
        /// Who acted.
        by: AccountNumber,
        /// Funds moved: `amount`, `from` and `to` say what.
        moved: bool,
        token_id: u32,
        amount: Option<String>,
        from: Option<Place>,
        to: Option<Place>,
        /// What the escrow held for the deal after a step that paid.
        held_after: Option<String>,
        memo: String,
        /// The digital memo, as hex digits.
        data: String,
        /// The step removed the ticket.
        closed: bool,
        /// The ticket was disputed after the step.
        disputed: bool,
        /// The pending settlement after a step that moved nothing.
        proposer: Option<AccountNumber>,
        proposal_to_seller: Option<String>,
        proposal_to_buyer: Option<String>,
    }

    fn line(deal: &Deal, entry: &Entry) -> Line {
        let t = entry.transfer.as_ref();
        let moved = Line {
            rowid: entry.rowid.to_string(),
            step: entry.step(),
            step_name: entry.step().map(|s| step_name(s).to_string()),
            by: n(t.map_or(0, |t| t.by)),
            moved: t.is_some(),
            token_id: t.map_or(deal.token, |t| t.token),
            amount: t.map(|t| t.amount.to_string()),
            from: t.map(|t| place(&t.from)),
            to: t.map(|t| place(&t.to)),
            held_after: None,
            memo: t.map_or(String::new(), |t| t.memo.clone()),
            data: t.map_or(String::new(), |t| logic::hex(&t.data)),
            closed: entry.closed(),
            disputed: entry.disputed(),
            proposer: None,
            proposal_to_seller: None,
            proposal_to_buyer: None,
        };
        match &entry.what {
            What::Paid(e) => Line {
                by: n(e.by),
                held_after: Some(e.held.to_string()),
                data: logic::hex(&e.data),
                ..moved
            },
            What::Said(s) => Line {
                by: n(s.by),
                token_id: s.token,
                memo: s.memo.clone(),
                data: logic::hex(&s.data),
                proposer: (s.proposer != 0).then_some(n(s.proposer)),
                proposal_to_seller: (s.proposer != 0).then(|| s.prop_seller.to_string()),
                proposal_to_buyer: (s.proposer != 0).then(|| s.prop_buyer.to_string()),
                ..moved
            },
            What::Moved => moved,
        }
    }

    /// A released row that waits for an account to collect it.
    #[derive(SimpleObject)]
    struct Waiting {
        token_id: u32,
        /// The ticket's number, as decimal digits.
        ticket: String,
        amount: String,
    }

    #[derive(SimpleObject)]
    struct WaitingList {
        rows: Vec<Waiting>,
        /// The list was cut short: there may be more.
        more: bool,
    }

    fn parties(row: &TicketRow) -> Parties {
        Parties {
            buyer: row.buyer.value,
            seller: row.seller.value,
            agent: row.agent.value,
        }
    }

    fn ticket_row(id: u64) -> Option<TicketRow> {
        TicketTable::with_service(ESCROW).get_index_pk().get(&id)
    }

    /// The ticket the escrow has now, as much of it as `access` gives.
    fn open_ticket(asker: u64, row: &TicketRow, access: Access) -> Ticket {
        let full = access == Access::Full;
        Ticket {
            id: number_text(row.id),
            number: row.id,
            open: true,
            token_id: row.token,
            buyer: row.buyer,
            seller: row.seller,
            agent: row.agent,
            expires: row.expires,
            roles: logic::roles(asker, &parties(row))
                .into_iter()
                .map(String::from)
                .collect(),
            full,
            seed: full.then_some(row.seed),
            window: full.then_some(row.window),
            released_at: full.then_some(row.released_at),
            disputed: full.then_some(row.disputed),
            proposer: (full && row.proposer.value != 0).then_some(row.proposer),
            proposal_to_seller: (full && row.proposer.value != 0)
                .then(|| row.to_seller.to_string()),
            proposal_to_buyer: (full && row.proposer.value != 0).then(|| row.to_buyer.to_string()),
        }
    }

    /// A ticket that is over, from its stored events.
    fn past_ticket(asker: u64, id: u64, deal: &Deal, access: Access) -> Ticket {
        let full = access == Access::Full;
        Ticket {
            id: number_text(id),
            number: id,
            open: false,
            token_id: deal.token,
            buyer: n(deal.parties.buyer),
            seller: n(deal.parties.seller),
            agent: n(deal.parties.agent),
            expires: deal.expires,
            roles: logic::roles(asker, &deal.parties)
                .into_iter()
                .map(String::from)
                .collect(),
            full,
            seed: None,
            window: None,
            released_at: None,
            disputed: full.then_some(deal.disputed),
            proposer: None,
            proposal_to_seller: None,
            proposal_to_buyer: None,
        }
    }

    /// The escrow's own transfers in and out of its rows under a tag, from
    /// the token service's history log (`transfersIn`, the escrow's own
    /// list, ascending by the transfers' numbers), all pages of it, into
    /// `found` by number. `kind`: only the rows of that kind.
    fn transfers_of(
        tag: u64,
        token: Option<u32>,
        kind: Option<u8>,
        found: &mut std::collections::BTreeMap<u64, logic::Transfer>,
    ) -> async_graphql::Result<()> {
        let mut after = psibase::services::tokens::Seq::NONE;
        loop {
            // (The tag's upper half narrows what is read; the tag itself
            // is held to below.)
            let page = r_tokens::Wrapper::call().transfersIn(
                ESCROW,
                token,
                None,
                kind.map(Kind),
                kind.map(|_| (tag >> 32) as u32),
                after,
                100,
            );
            let of_tag = |a: &psibase::services::tokens::Address| {
                a.trustee == ESCROW && a.tag.0 == tag && kind.is_none_or(|kind| a.kind.0 == kind)
            };
            found.extend(
                page.transfers
                    .iter()
                    .filter(|t| of_tag(&t.from) || of_tag(&t.to))
                    .map(|t| (t.seq.0, logic::Transfer::of(t))),
            );
            if !page.more {
                return Ok(());
            }
            if found.len() >= MAX_EVENTS {
                return Err(async_graphql::Error::new(
                    "this ticket has more history than a query reads",
                ));
            }
            after = page.last;
        }
    }

    /// The stored events of a ticket's number from both sources, merged and cut
    /// into deals. Refused where there are more than a query reads.
    ///
    /// The token service reads one ticket's transfers from an index when
    /// it is given the token, the kind and the tag: so they are asked for
    /// under each token the ticket is known by (its row's, `token`, and
    /// those its own events name) and each of the two kinds, and a
    /// movement from the held row to a released one, which is in both
    /// answers, is counted once. A ticket that is over and has no event
    /// of the escrow's own is known by no token: its transfers are then
    /// asked for by the tag alone, which the token service answers by
    /// going through the escrow's transfers.
    fn deals_of(id: u64, token: Option<u32>) -> async_graphql::Result<Vec<Deal>> {
        // (The stored column is the number's bits as a signed number. It
        // is written into the query's text: as a parameter it is text to
        // the events reader and equals no number.)
        let stored = logic::stored(id);
        let mut stepped = Vec::new();
        let mut after = 0;
        loop {
            let query = format!("SELECT ROWID, * FROM \"history.escrow.stepped\" WHERE ticket = {stored} AND ROWID > {after} ORDER BY ROWID ASC LIMIT 100");
            let json = psibase::services::r_events::Wrapper::call().sqlQuery(query, Vec::new());
            let page = logic::stepped_from_json(&String::from_utf8(json).unwrap_or_default())
                .map_err(async_graphql::Error::new)?;
            let (count, last) = (page.len(), page.last().map(|s| s.rowid));
            stepped.extend(page);
            if count < 100 {
                break;
            }
            if stepped.len() >= MAX_EVENTS {
                return Err(async_graphql::Error::new(
                    "this ticket has more history than a query reads",
                ));
            }
            after = last.unwrap_or(after);
        }
        let mut tokens: Vec<u32> = token
            .into_iter()
            .chain(stepped.iter().map(|s| s.token))
            .collect();
        tokens.sort();
        tokens.dedup();
        let mut transfers = std::collections::BTreeMap::new();
        if tokens.is_empty() {
            transfers_of(id, None, None, &mut transfers)?;
        }
        for token in tokens.into_iter().take(4) {
            for kind in [KIND_HELD, KIND_RELEASED] {
                transfers_of(id, Some(token), Some(kind), &mut transfers)?;
            }
        }
        Ok(logic::deals(
            ESCROW.value,
            logic::merge(ESCROW.value, transfers.into_values().collect(), stepped),
        ))
    }

    #[derive(Default)]
    struct Query {
        /// The account whose session the request carries, on the
        /// escrow's own host; nobody otherwise.
        user: Option<AccountNumber>,
    }

    impl Query {
        fn asker(&self) -> Option<u64> {
            self.user.map(|u| u.value)
        }
        fn only(&self, user: AccountNumber) -> async_graphql::Result<()> {
            if self.user != Some(user) {
                return Err(async_graphql::Error::new(format!(
                    "permission denied: '{user}' must authorize your app to make this query. Send it through `escrow:plugin/authorized::graphql`."
                )));
            }
            Ok(())
        }
    }

    #[Object]
    impl Query {
        /// The registered agents, by account: a connection of at most 50
        /// a page. Public.
        async fn agents(
            &self,
            first: Option<i32>,
            after: Option<String>,
        ) -> async_graphql::Result<Connection<String, Agent>> {
            let size = page_size(first);
            let start = match after {
                Some(name) => Bound::Excluded(
                    AccountNumber::from_exact(&name)
                        .map_err(|_| async_graphql::Error::new("not a place in the list"))?,
                ),
                None => Bound::Unbounded,
            };
            let table = AgentInfoTable::with_service(ESCROW);
            let mut rows: Vec<AgentInfoRow> = table
                .get_index_pk()
                .range((start, Bound::Unbounded))
                .take(size + 1)
                .collect();
            let more = rows.len() > size;
            rows.truncate(size);
            let mut connection = Connection::new(false, more);
            connection.edges.extend(rows.into_iter().map(|r| {
                Edge::new(
                    r.account.to_string(),
                    Agent {
                        account: r.account,
                        description: r.description,
                    },
                )
            }));
            Ok(connection)
        }

        /// One agent; null if the account is not registered. Public.
        async fn agent(&self, account: AccountNumber) -> Option<Agent> {
            AgentInfoTable::with_service(ESCROW)
                .get_index_pk()
                .get(&account)
                .map(|r| Agent {
                    account: r.account,
                    description: r.description,
                })
        }

        /// The open tickets `user` is the buyer, the seller or the agent
        /// of: a connection of at most 50 a page, by number. For `user`'s own
        /// session and nobody else. A ticket `user` is the agent of and
        /// that is not disputed is listed with its parties, token and
        /// expiry only.
        async fn tickets(
            &self,
            user: AccountNumber,
            first: Option<i32>,
            after: Option<String>,
        ) -> async_graphql::Result<Connection<String, Ticket>> {
            self.only(user)?;
            let size = page_size(first);
            let start = match after {
                Some(id) => {
                    let id = number_value(&id)
                        .ok_or_else(|| async_graphql::Error::new("not a place in the list"))?;
                    Bound::Excluded((user, id))
                }
                None => Bound::Included((user, 0)),
            };
            let index = ByPartyTable::with_service(ESCROW);
            let mut ids: Vec<ByPartyRow> = index
                .get_index_pk()
                .range((start, Bound::Included((user, u64::MAX))))
                .take(size + 1)
                .collect();
            let more = ids.len() > size;
            ids.truncate(size);
            let mut connection = Connection::new(false, more);
            for entry in ids {
                let id = entry.id;
                // (The index is display data written with the ticket; a
                // ticket is shown by its own row all the same.)
                let Some(row) = ticket_row(id) else { continue };
                let access = logic::access(Some(user.value), &parties(&row), row.disputed);
                if access != Access::None {
                    connection.edges.push(Edge::new(
                        number_text(id),
                        open_ticket(user.value, &row, access),
                    ));
                }
            }
            Ok(connection)
        }

        /// THE OPEN TICKETS `user` CREATED UNDER `seed`, newest first (50
        /// at most): how a buyer's page finds the ticket it just opened,
        /// whose number the escrow made when the transaction ran. (A
        /// service that opens a deal reads the number from the action's
        /// answer instead.) Usually one; a buyer that opened several
        /// deals under one seed is given them all. For `user`'s own
        /// session and nobody else.
        async fn opened(
            &self,
            user: AccountNumber,
            seed: u32,
        ) -> async_graphql::Result<Vec<Ticket>> {
            self.only(user)?;
            let index = BySeedTable::with_service(ESCROW);
            Ok(index
                .get_index_pk()
                .range((user, seed, 0)..=(user, seed, u64::MAX))
                .rev()
                .take(crate::MAX_LIST)
                .filter_map(|entry| ticket_row(entry.id))
                // (The index is display data: a ticket is shown by its
                // own row, and only as its creator's under that seed.)
                .filter(|row| row.buyer == user && row.seed == seed)
                .map(|row| open_ticket(user.value, &row, Access::Full))
                .collect())
        }

        /// One ticket, by its number: the open one, or, once it is over, what
        /// its stored events say of it. For its buyer and its seller; for
        /// its agent in full once it is disputed, and before that with
        /// its parties, token and expiry only. Null for anybody else and
        /// for a number no ticket ever had.
        async fn ticket(&self, id: String) -> async_graphql::Result<Option<Ticket>> {
            let (Some(asker), Some(id)) = (self.asker(), number_value(&id)) else {
                return Ok(None);
            };
            let row = ticket_row(id);
            if let Some(row) = &row {
                let access = logic::access(Some(asker), &parties(row), row.disputed);
                if access != Access::None {
                    return Ok(Some(open_ticket(asker, row, access)));
                }
            }
            let deals = deals_of(id, row.as_ref().map(|r| r.token))?;
            let open = row.as_ref().map(|r| (parties(r), r.disputed));
            Ok(logic::pick(Some(asker), open, &deals).and_then(|picked| {
                picked
                    .deal
                    .map(|deal| past_ticket(asker, id, deal, picked.access))
            }))
        }

        /// The history of a ticket, oldest first: the steps that paid
        /// (the token service's stored transfers that the escrow itself
        /// sent, with what the escrow recorded in them), the steps that
        /// moved nothing (the escrow's own stored events), and the other
        /// movements of the ticket's rows (a party collecting), in the
        /// order they happened. A connection of at most 50 a page;
        /// `after` is a line's `rowid`. For those who read the ticket in
        /// full (`ticket`); null for anybody else.
        async fn history(
            &self,
            ticket: String,
            first: Option<i32>,
            after: Option<String>,
        ) -> async_graphql::Result<Option<Connection<String, Line>>> {
            let (Some(asker), Some(id)) = (self.asker(), number_value(&ticket)) else {
                return Ok(None);
            };
            let row = ticket_row(id);
            let open = row.as_ref().map(|r| (parties(r), r.disputed));
            let deals = deals_of(id, row.as_ref().map(|r| r.token))?;
            let Some(picked) = logic::pick(Some(asker), open, &deals) else {
                return Ok(None);
            };
            if picked.access != Access::Full {
                return Ok(None);
            }
            let Some(deal) = picked.deal else {
                return Ok(Some(Connection::new(false, false)));
            };
            let after: u64 = match after {
                Some(after) => after
                    .parse()
                    .map_err(|_| async_graphql::Error::new("not a place in the history"))?,
                None => 0,
            };
            let size = page_size(first);
            let mut lines = deal.entries.iter().filter(|e| e.rowid > after);
            let page: Vec<&Entry> = lines.by_ref().take(size).collect();
            let mut connection = Connection::new(after > 0, lines.next().is_some());
            connection.edges.extend(
                page.into_iter()
                    .map(|e| Edge::new(e.rowid.to_string(), line(deal, e))),
            );
            Ok(Some(connection))
        }

        /// What the escrow holds released for `user` to collect, in any
        /// token, of tickets open or over (a refund that closed its
        /// ticket waits here). For `user`'s own session. Read from the
        /// token service's list of what the escrow holds, which is in the
        /// order of tokens: one read for each token the escrow holds
        /// anything of, 16 reads at most; `more` says the list was cut.
        async fn waiting(&self, user: AccountNumber) -> async_graphql::Result<WaitingList> {
            self.only(user)?;
            let mut rows = Vec::new();
            let mut seek: Option<logic::Seek> = Some((0, user.value, KIND_RELEASED, 0));
            let mut reads = 0;
            while let Some(asked) = seek {
                if reads == MAX_SEEKS || rows.len() >= 100 {
                    return Ok(WaitingList { rows, more: true });
                }
                reads += 1;
                let after = r_tokens::HeldKey {
                    token_id: asked.0,
                    beneficiary: n(asked.1),
                    kind: Kind(asked.2),
                    tag: Tag(asked.3),
                };
                let page = r_tokens::Wrapper::call().heldBy(ESCROW, Some(after), 20);
                let read: Vec<logic::Row> = page
                    .rows
                    .iter()
                    .map(|r| logic::Row {
                        token: r.token_id,
                        beneficiary: r.beneficiary.value,
                        kind: r.kind.0,
                        tag: r.tag.0,
                        amount: r.amount,
                    })
                    .collect();
                let (mine, next) = logic::next_seek(user.value, asked, &read, page.more);
                rows.extend(mine.into_iter().filter(|r| r.amount > 0).map(|r| Waiting {
                    token_id: r.token,
                    ticket: number_text(r.tag),
                    amount: r.amount.to_string(),
                }));
                seek = next;
            }
            Ok(WaitingList { rows, more: false })
        }

        /// The head block's number, as this answer was read. A page that
        /// was told of a step by an event of block N asks again once this
        /// is N or more: events are sent while their block is still being
        /// built, and a query reads what is in a finished block.
        async fn head_block(&self) -> u32 {
            let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
            kv_get::<StatusRow, _>(&native, &status_key())
                .ok()
                .flatten()
                .and_then(|status| status.head)
                .map_or(0, |head| head.header.blockNum)
        }

        /// What is public of a token: what it takes to show an amount.
        async fn token(&self, id: u32) -> Option<TokenFacts> {
            token_facts(id)
        }
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        assert_eq!(
            get_sender(),
            http_server::SERVICE,
            "permission denied: only 'http-server' may call serveSys"
        );

        // Who is asking. A registered server may be reused by another
        // account: a session for that account's host is nobody here. Nor
        // is the session of a request that came through another app's
        // host (the node's `/proxy/escrow/...`): it is that app's page
        // that asks, and it is told what anybody is.
        let root = http_server::Wrapper::call().rootHost(request.host.clone());
        let root = root.to_string_lossy();
        let own_host = format!("{ESCROW}.{root}");
        let user = (!crate::came_through_another_app(&request)
            && request.host.eq_ignore_ascii_case(&own_host))
        .then_some(user)
        .flatten();

        // The queries, then the site: the pages are the folder `site` of
        // this account's files in the file store (`site-store = "files"`
        // in ../service/Cargo.toml), which an account with a server of its
        // own names itself.
        None.or_else(|| serve_graphql(&request, Query { user }))
            .or_else(|| serve_graphiql(&request))
            .or_else(|| psibase::serve_site(&request, "site"))
    }
}

#[cfg(test)]
mod tests;
