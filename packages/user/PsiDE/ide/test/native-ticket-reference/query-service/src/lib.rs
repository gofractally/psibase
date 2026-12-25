//! Bounded service queries. Private answers are scoped to the identity
//! supplied by http-server. A proxy request carries no such identity.
//! The shared PQL dispatcher is also used by the plugin over its picture.

#[psibase::service(name = "tickets+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use psibase::services::http_server;
    use psibase::*;
    use tickets::tables::*;
    use tickets_core::query::{Query, Read, PAGE};
    use tickets_core::{Desk, Receipt, Scan, Stats, Usher, TICKETS};

    struct Reader {
        user: Option<AccountNumber>,
    }

    impl Read for Reader {
        fn desk(&self, after: u64, first: u32) -> Desk {
            let n = first.min(PAGE) as usize;
            let mut result = Desk::default();
            let Some(start) = after.checked_add(1) else {
                return result;
            };
            let events = EventTable::with_service(TICKETS);
            result.events = events
                .get_index_pk()
                .range(start..)
                .take(n)
                .map(|r| r.data)
                .collect();
            if let Ok(lo) = u32::try_from(start) {
                result.listings = ListingTable::with_service(TICKETS)
                    .get_index_pk()
                    .range(lo..)
                    .take(n)
                    .map(|r| r.data)
                    .collect();
                if let Some(user) = self.user {
                    let table = TicketTable::with_service(TICKETS);
                    let range = (user, lo)..=(user, u32::MAX);
                    result.tickets = table
                        .get_index_by_owner()
                        .range(range.clone())
                        .take(n)
                        .map(|r| r.data)
                        .chain(
                            table
                                .get_index_by_recipient()
                                .range(range)
                                .take(n)
                                .map(|r| r.incoming()),
                        )
                        .collect();
                    result.tickets.sort_unstable_by_key(|t| t.id);
                    result.tickets.truncate(n);
                }
            }
            if let Some(user) = self.user {
                result.stats = events
                    .get_index_by_organizer()
                    .range((user, start)..=(user, u64::MAX))
                    .take(n)
                    .map(|r| Stats {
                        event: r.id,
                        admitted: r.admitted,
                    })
                    .collect();
                let table = UsherTable::with_service(TICKETS);
                let first = (user, start, AccountNumber::new(0));
                let last = (user, u64::MAX, AccountNumber::new(u64::MAX));
                result.ushers = table
                    .get_index_by_organizer()
                    .range(first..=last)
                    .take(n)
                    .chain(
                        table
                            .get_index_by_usher()
                            .range((user, start)..=(user, u64::MAX))
                            .take(n),
                    )
                    .map(|r| Usher {
                        event: r.event,
                        account: r.account,
                    })
                    .collect();
                result.ushers.sort_unstable_by_key(|u| (u.event, u.account));
                result.ushers.dedup();
                result.ushers.truncate(n);
            }
            result
        }

        fn roster(&self, event: u64, after: u64, first: u32) -> Vec<Usher> {
            let Some(start) = after.checked_add(1) else {
                return vec![];
            };
            let Some(user) = self.user else {
                return vec![];
            };
            let Some(row) = EventTable::with_service(TICKETS).get_index_pk().get(&event) else {
                return vec![];
            };
            if row.organizer != user {
                return vec![];
            }
            UsherTable::with_service(TICKETS)
                .get_index_pk()
                .range((event, AccountNumber::new(start))..=(event, AccountNumber::new(u64::MAX)))
                .take(first.min(PAGE) as usize)
                .map(|r| Usher {
                    event,
                    account: r.account,
                })
                .collect()
        }

        fn brochure(&self, id: u64, revision: u64) -> Option<String> {
            Some(
                BrochureTable::with_service(TICKETS)
                    .get_index_pk()
                    .get(&(id, revision))?
                    .markdown,
            )
        }

        fn scan(&self, event: u64, id: u32) -> Option<Scan> {
            UsherTable::with_service(TICKETS)
                .get_index_pk()
                .get(&(event, self.user?))?;
            let t = TicketTable::with_service(TICKETS)
                .get_index_pk()
                .get(&id)?
                .data;
            if t.event != event {
                return None;
            }
            let eligible =
                t.used == 0 && t.offered.is_none() && t.key.len() == 32 && t.context.len() == 32;
            Some(Scan {
                event,
                id,
                revision: t.revision,
                key: t.key,
                context: t.context,
                used: t.used,
                eligible,
            })
        }

        fn receipt(&self, event: u64, id: u32) -> Option<Receipt> {
            let user = self.user?;
            let r = ReceiptTable::with_service(TICKETS)
                .get_index_pk()
                .get(&id)?
                .data;
            (r.event == event && r.usher == user).then_some(r)
        }
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        if get_sender() != http_server::SERVICE {
            abort_message("only http-server may serve Tickets");
        }
        serve_pql(&request, &Query(Box::new(Reader { user })))
            .or_else(|| serve_site(&request, "site"))
    }
}
