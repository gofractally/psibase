//! `hosts+1`: what the pages of Hosts read. ONE GraphQL schema, SERVED AS
//! pql AND NOTHING ELSE (`POST /pql`, `GET /pql-schema`); anything else is
//! a file of the app's own site, kept in Files (the folder `site`).
//!
//! Everything a host wrote (name, line, points, text, countries) is given
//! out as text, as the host's own statement. Whether a domain is truly a
//! host's is NOT said here: the chain knows only the claim; a page asks
//! the node at the domain (`x-files`: `/whoami`, `/challenge`).
//!
//! A REQUEST ANOTHER APP'S PAGE PASSED ON (`/proxy/<this service>/...` at
//! that app's host) HAS NO USER: the node's HTTP service hands it on "from
//! nobody" (`packages/system/HttpServer/src/HttpServer.cpp`: `proxied ?
//! {} : user`), and takes the mark `X-Psibase-Via` off whatever a client
//! sent. THAT IS WHERE THE GUARD LIVES. There is none here on purpose: no
//! request can reach `serveSys` with both a user and the mark, so a check
//! of the header here would be a branch no test can fail. The service's
//! tests ask through another app's host and hold the rule.
#![allow(non_snake_case)]

/// The most hosts one request is given.
pub const MAX_PAGE: usize = 48;
/// The most rows one request reads to order and filter a page.
pub const MAX_SCAN: usize = 400;
/// The most reviews one request is given.
pub const MAX_REVIEWS: usize = 20;

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[psibase::service(name = "hosts+1", query = "Query")]
mod service {
    use crate::{hex, MAX_PAGE, MAX_REVIEWS, MAX_SCAN};
    use hosts::admission::{self, Outcome};
    use hosts::tables::*;
    use hosts::{asking as state, average_says, offers, votes_of};
    use psibase::services::http_server;
    use psibase::services::producers::Wrapper as Producers;
    use psibase::services::transact::Wrapper as Transact;
    use psibase::*;

    const HOSTS: AccountNumber = hosts::Wrapper::SERVICE;

    #[derive(psio::GraphqlObject, Clone, Default)]
    struct RatingSummary {
        reviews: u64,
        /// The average in tenths of a star; 0 for none.
        tenths: u32,
        /// "4.6"; "" for none.
        average: String,
        /// How many reviews gave 5, 4, 3, 2 and 1 stars, in that order.
        bars: Vec<u32>,
    }

    #[derive(psio::GraphqlObject, Clone)]
    struct ReviewNode {
        account: String,
        /// The account's own name for itself (Profile), or "".
        name: String,
        stars: u32,
        time: u32,
        text: String,
    }

    #[derive(psio::GraphqlObject, Default)]
    struct ReviewPage {
        /// Newest first.
        reviews: Vec<ReviewNode>,
        has_next_page: bool,
        end_cursor: String,
    }

    /// A host asking to produce, as it stands at the head block.
    #[derive(psio::GraphqlObject, Clone)]
    struct Asking {
        host: String,
        asked: u32,
        /// Seconds: when the voting closes.
        closes: u32,
        /// "asked" or "accepted".
        state: String,
        /// The votes of accounts that are producers now.
        yes: u32,
        no: u32,
        producers: u32,
        /// The fewest votes that decide.
        // (Proposed rule; see DESIGN.md.)
        quorum: u32,
        /// "open", "admitted" or "refused": what the count says now.
        outcome: String,
        /// How the asker voted, if it is a producer and did: "yes", "no"; else "".
        my_vote: String,
    }

    /// A host as a card and as its page show it.
    #[derive(psio::GraphqlObject, Clone)]
    struct HostNode {
        account: String,
        /// The listing's name; where it has none, the account's Profile name; else "".
        name: String,
        pitch: String,
        props: Vec<String>,
        about: String,
        /// "files", "mailbox", "relay".
        services: Vec<String>,
        /// As the host says: ISO 3166-1 alpha-2.
        // Not checked by anybody.
        countries: Vec<String>,
        /// The domains the account CLAIMS.
        domains: Vec<String>,
        addresses: Vec<String>,
        /// Decimal digits: amounts of the network token's smallest unit.
        cpu_price: String,
        net_price: String,
        /// Per gigabyte stored for thirty days.
        storage_price: String,
        credit_limit: String,
        /// Hex of the 33-byte key its nodes sign with; "" for none.
        host_key: String,
        since: u32,
        rating: RatingSummary,
        /// Accounts whose first host it is, and accounts that list it.
        primary: u32,
        listed: u32,
        /// Whether it is in the consensus set now.
        producer: bool,
        asking: Option<Asking>,
    }

    #[derive(psio::GraphqlObject, Default)]
    struct HostPage {
        hosts: Vec<HostNode>,
        has_next_page: bool,
        /// How many hosts matched, of those read (at most `MAX_SCAN`).
        matched: u32,
    }

    /// Two different counts: an account that registered is not thereby a
    /// producer, and neither number says how many independent operators
    /// there are.
    #[derive(psio::GraphqlObject)]
    struct Totals {
        hosts: u32,
        producers: u32,
        /// Registered hosts that are producers.
        both: u32,
    }

    /// An account's deposit with a host: where it is paid, what the host
    /// drew, the notice. Amounts are in the smallest unit of `token`, as
    /// digits. WHAT IS THERE NOW is not said here: the token ledger tells
    /// a balance only to its two parties (the account reads it in its
    /// wallet, or from the host itself: `x-files` `/v1/stats`).
    #[derive(psio::GraphqlObject, Clone, Default)]
    struct Deposit {
        account: String,
        host: String,
        /// The token deposits are in (the network's); 0: deposits are not set up.
        token: u32,
        /// All the host has ever drawn from this account.
        claimed: String,
        /// The host's wait between notice and taking back, in seconds: the one in force now.
        noticeSecs: u32,
        /// A longer wait the host has said, and from when it holds (seconds); 0 and 0: none is waiting.
        noticeNext: u32,
        noticeFrom: u32,
        /// When the account gave notice (seconds), 0: it has not.
        noticeGiven: u32,
        /// From when it may take back what the notice is for, 0: no notice.
        noticeUntil: u32,
        /// What the notice is for: the deposit when it was given, less what the host has drawn since. What was
        /// paid in after the notice is not in it. "0": no notice.
        noticeFrees: String,
        /// THE ACCOUNT'S CAP: the most the host may draw in one calendar
        /// month. "0": none is set, and the host draws nothing.
        cap: String,
        /// A lower cap the account asked for, and the month (year * 100 +
        /// month) it holds from; 0: none is waiting.
        capLower: String,
        capLowerFrom: u32,
        /// This month, and what the host has drawn in it.
        month: u32,
        drawnThisMonth: String,
        /// The address in the token ledger a deposit is paid to, by the
        /// account's own transfer: trustee, kind and tag (the beneficiary
        /// is the account).
        trustee: String,
        kind: psibase::services::tokens::Kind,
        tag: psibase::services::tokens::Tag,
    }

    /// One month's claims of a host on an account's deposit.
    #[derive(psio::GraphqlObject, Clone, Default)]
    struct ClaimNode {
        host: String,
        account: String,
        app: String,
        /// Year * 100 + month.
        period: u32,
        /// All drawn against that month.
        amount: String,
        /// The digest (hex) of the statement the host named with its last
        /// claim: `sha256` as the host's key signed it. Whoever holds the
        /// statement compares.
        statement: String,
        time: u32,
    }

    /// One change of a host's key.
    #[derive(psio::GraphqlObject, Clone, Default)]
    struct KeyNode {
        /// The 33 bytes (hex); empty: the host withdrew its key.
        key: String,
        time: u32,
    }

    struct Query {
        user: Option<AccountNumber>,
    }

    type Answer<T> = Result<T, String>;

    fn account_of(text: &str) -> Answer<AccountNumber> {
        account(text)
    }

    fn account(text: &str) -> Answer<AccountNumber> {
        AccountNumber::from_exact(text).map_err(|_| "that is not an account".to_string())
    }

    fn now() -> u32 {
        let act = Transact::pack_from(get_service()).currentBlock();
        let header = call_or_abort(act.sender, act.service, act.method, &act.rawData, 0);
        use psibase::BlockHeaderPsszAccessors;
        let time = psio::PsszView::<BlockHeader>::trusted(&header).time();
        u32::from_le_bytes(time.bytes()[..4].try_into().unwrap())
    }

    fn display_name(account: AccountNumber) -> String {
        profiles::Wrapper::call()
            .getProfile(account)
            .map(|profile| {
                profile
                    .display_name
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(60)
                    .collect()
            })
            .unwrap_or_default()
    }

    fn rating(host: AccountNumber) -> RatingSummary {
        let bars = RatingTable::with_service(HOSTS)
            .get_index_pk()
            .get(&host)
            .map(|row| row.bars())
            .unwrap_or_default();
        RatingSummary {
            reviews: bars.reviews(),
            tenths: bars.tenths(),
            average: average_says(bars.tenths()),
            bars: bars.0.into_iter().rev().collect(),
        }
    }

    fn review_node(row: Review) -> ReviewNode {
        ReviewNode {
            account: row.account.to_string(),
            name: display_name(row.account),
            stars: row.stars as u32,
            time: row.time,
            text: row.text,
        }
    }

    fn domains(host: AccountNumber) -> Vec<String> {
        DomainTable::with_service(HOSTS)
            .get_index_pk()
            .range((host, String::new())..)
            .take_while(|d| d.host == host)
            .map(|d| d.domain)
            .collect()
    }

    fn asking(
        host: AccountNumber,
        set: &[AccountNumber],
        user: Option<AccountNumber>,
        time: u32,
    ) -> Option<Asking> {
        let row = CandidacyTable::with_service(HOSTS)
            .get_index_pk()
            .get(&host)?;
        let (yes, no) = votes_of(HOSTS, host, set);
        let closes = row.asked.saturating_add(admission::VOTING_SECONDS);
        let outcome = match admission::tally(set.len() as u32, yes, no, time >= closes) {
            Outcome::Open => "open",
            Outcome::Admitted => "admitted",
            Outcome::Refused => "refused",
        };
        let my_vote = user
            .filter(|u| set.contains(u))
            .and_then(|u| {
                VoteTable::with_service(HOSTS)
                    .get_index_pk()
                    .get(&(host, u))
            })
            .map_or("", |vote| if vote.admit { "yes" } else { "no" });
        Some(Asking {
            host: host.to_string(),
            asked: row.asked,
            closes,
            state: if row.state == state::ACCEPTED {
                "accepted"
            } else {
                "asked"
            }
            .to_string(),
            yes,
            no,
            producers: set.len() as u32,
            quorum: admission::quorum(set.len() as u32),
            outcome: outcome.to_string(),
            my_vote: my_vote.to_string(),
        })
    }

    fn node(
        row: Host,
        set: &[AccountNumber],
        user: Option<AccountNumber>,
        time: u32,
        with_name: bool,
    ) -> HostNode {
        let chosen = ChosenTable::with_service(HOSTS)
            .get_index_pk()
            .get(&row.account)
            .unwrap_or_default();
        HostNode {
            account: row.account.to_string(),
            name: if row.name.is_empty() && with_name {
                display_name(row.account)
            } else {
                row.name
            },
            pitch: row.pitch,
            props: row.props,
            about: row.about,
            services: offers::NAMES
                .iter()
                .filter(|(bit, _)| row.services & bit != 0)
                .map(|(_, name)| name.to_string())
                .collect(),
            countries: row.countries,
            domains: domains(row.account),
            addresses: row.addresses,
            cpu_price: row.cpu_price.to_string(),
            net_price: row.net_price.to_string(),
            storage_price: row.storage_price.to_string(),
            credit_limit: row.credit_limit.to_string(),
            host_key: hex(&row.host_key),
            since: row.since,
            rating: rating(row.account),
            primary: chosen.primary,
            listed: chosen.listed,
            producer: set.contains(&row.account),
            asking: asking(row.account, set, user, time),
        }
    }

    /// WHAT IS SAID OF ONE ACCOUNT'S DEALINGS WITH ONE HOST (its deposit,
    /// what was drawn from it) is said only to that account and that
    /// host, signed in: to nobody else, and not to a request another
    /// app's page passed on (it is answered as nobody). The honest limit:
    /// the rows themselves are chain state, which whoever runs a node
    /// reads; this hides them from apps and from other accounts, not
    /// from node operators.
    impl Query {
        fn party(&self, account: AccountNumber, host: AccountNumber) -> Answer<()> {
            match self.user {
                Some(user) if user == account || user == host => Ok(()),
                Some(_) => Err("that is told only to the account and to the host".to_string()),
                None => {
                    Err("sign in: that is told only to the account and to the host".to_string())
                }
            }
        }
    }

    #[psio::graphql_object]
    impl Query {
        /// One host. None: the account is not a registered host.
        fn host(&self, account: String) -> Option<HostNode> {
            let row = HostTable::with_service(HOSTS)
                .get_index_pk()
                .get(&AccountNumber::from_exact(&account).ok()?)?;
            Some(node(
                row,
                &Producers::call().getProducers(),
                self.user,
                now(),
                true,
            ))
        }

        /// The hosts. `sort`: "primary" (accounts whose first host it is;
        /// the default), "listed", "rating", "storage" (cheapest storage
        /// first), "newest", "name". `country`: only hosts that list it.
        /// `service`: only hosts that offer it ("files", "mailbox",
        /// "relay"). `first`: at most 48; `skip`: how many to pass over.
        /// At most 400 hosts are read; `matched` says how many matched.
        fn hosts(
            &self,
            sort: Option<String>,
            country: Option<String>,
            service: Option<String>,
            first: Option<u32>,
            skip: Option<u32>,
        ) -> Answer<HostPage> {
            let bit = match service.as_deref().filter(|s| !s.is_empty()) {
                None => 0,
                Some(name) => offers::NAMES
                    .iter()
                    .find(|(_, n)| *n == name)
                    .map(|(bit, _)| *bit)
                    .ok_or_else(|| "not a service a host offers".to_string())?,
            };
            let country = country.filter(|c| !c.is_empty());
            let set = Producers::call().getProducers();
            let time = now();
            let mut all: Vec<HostNode> = HostTable::with_service(HOSTS)
                .get_index_pk()
                .iter()
                .take(MAX_SCAN)
                .filter(|row| {
                    (bit == 0 || row.services & bit != 0)
                        && country.as_ref().map_or(true, |c| row.countries.contains(c))
                })
                .map(|row| node(row, &set, self.user, time, false))
                .collect();
            let price = |n: &HostNode| n.storage_price.parse::<u64>().unwrap_or(u64::MAX);
            match sort.as_deref().unwrap_or("primary") {
                "" | "primary" => all.sort_by(|a, b| {
                    b.primary
                        .cmp(&a.primary)
                        .then(b.listed.cmp(&a.listed))
                        .then(a.account.cmp(&b.account))
                }),
                "listed" => all.sort_by(|a, b| {
                    b.listed
                        .cmp(&a.listed)
                        .then(b.primary.cmp(&a.primary))
                        .then(a.account.cmp(&b.account))
                }),
                "rating" => all.sort_by(|a, b| {
                    b.rating
                        .tenths
                        .cmp(&a.rating.tenths)
                        .then(b.rating.reviews.cmp(&a.rating.reviews))
                        .then(a.account.cmp(&b.account))
                }),
                "storage" => {
                    all.sort_by(|a, b| price(a).cmp(&price(b)).then(a.account.cmp(&b.account)))
                }
                "newest" => {
                    all.sort_by(|a, b| b.since.cmp(&a.since).then(a.account.cmp(&b.account)))
                }
                "name" => all.sort_by(|a, b| a.account.cmp(&b.account)),
                _ => return Err("not an order of this list".to_string()),
            }
            let matched = all.len() as u32;
            let skip = skip.unwrap_or(0) as usize;
            let first = (first.unwrap_or(MAX_PAGE as u32) as usize).clamp(1, MAX_PAGE);
            let mut hosts: Vec<HostNode> = all.into_iter().skip(skip).take(first).collect();
            for host in &mut hosts {
                if host.name.is_empty() {
                    host.name = AccountNumber::from_exact(&host.account)
                        .map(display_name)
                        .unwrap_or_default();
                }
            }
            Ok(HostPage {
                has_next_page: skip + hosts.len() < matched as usize,
                hosts,
                matched,
            })
        }

        /// The countries any host lists, in order of the alphabet.
        fn countries(&self) -> Vec<String> {
            let mut all: Vec<String> = HostTable::with_service(HOSTS)
                .get_index_pk()
                .iter()
                .take(MAX_SCAN)
                .flat_map(|row| row.countries)
                .collect();
            all.sort();
            all.dedup();
            all
        }

        /// Whether `host` has registered `domain`. A CLAIM: believed only
        /// when the node at the domain names the same account.
        fn claims(&self, host: String, domain: String) -> Answer<bool> {
            Ok(DomainTable::with_service(HOSTS)
                .get_index_pk()
                .get(&(account(&host)?, domain))
                .is_some())
        }

        /// Every account that claims a domain, at most 20.
        fn claimants(&self, domain: String) -> Vec<String> {
            DomainTable::with_service(HOSTS)
                .get_index_by_domain()
                .range((domain.clone(), AccountNumber::new(0))..)
                .take_while(|d: &Domain| d.domain == domain)
                .take(20)
                .map(|d| d.host.to_string())
                .collect()
        }

        fn rating(&self, host: String) -> Answer<RatingSummary> {
            Ok(rating(account(&host)?))
        }

        /// The reviews of `host`, newest first, at most 20 at a time;
        /// `after`: the `endCursor` of the page before.
        fn reviews(
            &self,
            host: String,
            first: Option<u32>,
            after: Option<String>,
        ) -> Answer<ReviewPage> {
            let host = account(&host)?;
            let first = (first.unwrap_or(MAX_REVIEWS as u32) as usize).clamp(1, MAX_REVIEWS);
            let table = ReviewTable::with_service(HOSTS);
            use std::ops::Bound::{Excluded, Included};
            let upper = match after.as_deref().filter(|c| !c.is_empty()) {
                None => Included((host, u32::MAX, AccountNumber::new(u64::MAX))),
                Some(cursor) => {
                    let author = AccountNumber::from_exact(cursor)
                        .map_err(|_| "not a cursor of this list".to_string())?;
                    let row = table
                        .get_index_pk()
                        .get(&(host, author))
                        .ok_or_else(|| "that review is no longer there: start again".to_string())?;
                    Excluded((host, row.time, author))
                }
            };
            let mut page = ReviewPage::default();
            let index = table.get_index_by_time();
            for row in index
                .range((Included((host, 0, AccountNumber::new(0))), upper))
                .rev()
            {
                if page.reviews.len() == first {
                    page.has_next_page = true;
                    break;
                }
                page.end_cursor = row.account.to_string();
                page.reviews.push(review_node(row));
            }
            Ok(page)
        }

        /// The asker's own review of `host`.
        fn myReview(&self, host: String) -> Option<ReviewNode> {
            ReviewTable::with_service(HOSTS)
                .get_index_pk()
                .get(&(AccountNumber::from_exact(&host).ok()?, self.user?))
                .map(review_node)
        }

        /// `account`'s hosts, the one it prefers first; only those that
        /// are registered hosts now. PUBLISHED: THE WHOLE LIST, IN ITS
        /// ORDER, TO ANY SIGNED-IN ACCOUNT (these hosts hold the
        /// account's inbox and outbox; one who writes to it tries them in
        /// this order). Nobody not signed in is told anything.
        fn hostsOf(&self, account: String) -> Vec<String> {
            if self.user.is_none() {
                return Vec::new();
            }
            let Ok(account) = AccountNumber::from_exact(&account) else {
                return Vec::new();
            };
            let hosts = HostTable::with_service(HOSTS);
            let Some(row) = MyHostsTable::with_service(HOSTS)
                .get_index_pk()
                .get(&account)
            else {
                return Vec::new();
            };
            row.hosts
                .iter()
                .filter(|host| hosts.get_index_pk().get(host).is_some())
                .map(|host| host.to_string())
                .collect()
        }

        /// The asker's own list.
        fn myHosts(&self) -> Vec<String> {
            self.user
                .map(|user| self.hostsOf(user.to_string()))
                .unwrap_or_default()
        }

        /// The hosts that asked to produce, oldest asking first, at most 48.
        fn askings(&self) -> Vec<Asking> {
            let set = Producers::call().getProducers();
            let time = now();
            let mut all: Vec<Asking> = CandidacyTable::with_service(HOSTS)
                .get_index_pk()
                .iter()
                .take(MAX_SCAN)
                .filter_map(|row| asking(row.host, &set, self.user, time))
                .collect();
            all.sort_by(|a, b| a.asked.cmp(&b.asked).then(a.host.cmp(&b.host)));
            all.truncate(MAX_PAGE);
            all
        }

        /// `account`'s deposit with `host`. TOLD ONLY TO THE TWO OF THEM.
        fn deposit(&self, account: String, host: String) -> Answer<Deposit> {
            let (who, at) = (account_of(&account)?, account_of(&host)?);
            self.party(who, at)?;
            let token = ConfigTable::with_service(HOSTS)
                .get_index_pk()
                .get(&())
                .map_or(0, |c| c.token);
            let address = hosts::deposits::address(HOSTS, who, at);
            let notice = NoticeTable::with_service(HOSTS)
                .get_index_pk()
                .get(&(who, at));
            let time = now();
            let month = hosts::deposits::period_of(time);
            let cap = CapTable::with_service(HOSTS)
                .get_index_pk()
                .get(&(who, at))
                .map(|row| row.at(month))
                .unwrap_or_default();
            let row = HostTable::with_service(HOSTS).get_index_pk().get(&at);
            Ok(Deposit {
                cap: cap.cap.to_string(),
                capLower: cap.lower.to_string(),
                capLowerFrom: cap.lower_from,
                month,
                drawnThisMonth: cap.drawn.to_string(),
                account,
                host,
                token,
                claimed: ClaimedTable::with_service(HOSTS)
                    .get_index_pk()
                    .get(&(at, who))
                    .map_or(0, |c| c.total)
                    .to_string(),
                noticeSecs: row.as_ref().map_or(0, |row| row.notice_at(time)),
                noticeNext: row
                    .as_ref()
                    .filter(|row| row.notice_from > time)
                    .map_or(0, |row| row.notice_next),
                noticeFrom: row
                    .as_ref()
                    .filter(|row| row.notice_from > time)
                    .map_or(0, |row| row.notice_from),
                noticeGiven: notice.as_ref().map_or(0, |n| n.given),
                noticeUntil: notice.as_ref().map_or(0, |n| n.until),
                noticeFrees: notice
                    .as_ref()
                    .map_or(0, |n| {
                        hosts::deposits::freed(
                            n.amount,
                            n.claimed,
                            ClaimedTable::with_service(HOSTS)
                                .get_index_pk()
                                .get(&(at, who))
                                .map_or(0, |c| c.total),
                        )
                    })
                    .to_string(),
                trustee: HOSTS.to_string(),
                kind: hosts::deposits::KIND_DEPOSIT,
                tag: address.tag,
            })
        }

        /// The claims of `host` on `account`'s deposit by app and month,
        /// the latest month first, at most 48 (from its latest 400 claims,
        /// read from the `claimed` events: no row is kept of a claim).
        /// TOLD ONLY TO THE TWO OF THEM: a claim names
        /// the app, the month and the statement, so that the account can
        /// hold it against the statement it has, and show it to whom it
        /// likes.
        fn drawn(&self, account: String, host: String) -> Answer<Vec<ClaimNode>> {
            let (who, at) = (account_of(&account)?, account_of(&host)?);
            self.party(who, at)?;
            // THE CLAIMS ARE EVENTS (`claimed`), not rows: the latest `MAX_SCAN` of this host on this account,
            // the newest first, put together by app and month. (Private events: the chain's reader answers
            // them to this service, and this service to the two of them, above.)
            let json = psibase::services::r_events::Wrapper::call().sqlQuery(
                format!(
                    "SELECT app, period, amount, statement, time FROM \"history.hosts.claimed\" \
                     WHERE host = ? AND account = ? ORDER BY ROWID DESC LIMIT {MAX_SCAN}"
                ),
                vec![at.to_string().into(), who.to_string().into()],
            );
            let claims: Vec<serde_json::Value> = serde_json::from_slice(&json).unwrap_or_default();
            let number = |value: &serde_json::Value| {
                value
                    .as_u64()
                    .or_else(|| value.as_str().and_then(|text| text.parse::<u64>().ok()))
            };
            let mut rows: Vec<ClaimNode> = Vec::new();
            let mut sums: Vec<u64> = Vec::new();
            for claim in &claims {
                let (Some(app), Some(period), Some(amount), Some(statement), Some(time)) = (
                    claim["app"].as_str(),
                    number(&claim["period"]).and_then(|n| u32::try_from(n).ok()),
                    number(&claim["amount"]),
                    claim["statement"].as_str(),
                    number(&claim["time"]).and_then(|n| u32::try_from(n).ok()),
                ) else {
                    return Err("a claim's record cannot be read".to_string());
                };
                match rows
                    .iter()
                    .position(|row| row.app == app && row.period == period)
                {
                    // (An earlier claim against the same month: its amount is added; the statement and
                    // the time are those of the latest, which came first.)
                    Some(at) => sums[at] = sums[at].saturating_add(amount),
                    None => {
                        sums.push(amount);
                        rows.push(ClaimNode {
                            host: host.clone(),
                            account: account.clone(),
                            app: app.to_string(),
                            period,
                            amount: String::new(),
                            statement: statement.to_ascii_lowercase(),
                            time,
                        });
                    }
                }
            }
            for (row, sum) in rows.iter_mut().zip(&sums) {
                row.amount = sum.to_string();
            }
            rows.sort_by(|a, b| b.period.cmp(&a.period).then(a.app.cmp(&b.app)));
            rows.truncate(MAX_PAGE);
            Ok(rows)
        }

        /// Every change of a host's key, the latest first, at most 48
        /// (read from the `keySet` events). Told to anybody, as the key
        /// in force is: whoever holds something signed under an earlier
        /// key sees when the host left it.
        fn keys(&self, host: String) -> Answer<Vec<KeyNode>> {
            let at = account_of(&host)?;
            // (`hex(key)`: the reader's own JSON of a BLOB column comes out null where it should be hex,
            // gofractally/psibase#2537. When that is mended, select `key` and drop the `hex`.)
            let json = psibase::services::r_events::Wrapper::call().sqlQuery(
                format!(
                    "SELECT hex(key) AS key, time FROM \"history.hosts.keySet\" \
                     WHERE host = ? ORDER BY ROWID DESC LIMIT {MAX_PAGE}"
                ),
                vec![at.to_string().into()],
            );
            let changes: Vec<serde_json::Value> = serde_json::from_slice(&json).unwrap_or_default();
            changes
                .iter()
                .map(|change| {
                    let time = change["time"]
                        .as_u64()
                        .or_else(|| change["time"].as_str().and_then(|text| text.parse().ok()))
                        .and_then(|n| u32::try_from(n).ok());
                    match (change["key"].as_str(), time) {
                        (Some(key), Some(time)) => Ok(KeyNode {
                            key: key.to_ascii_lowercase(),
                            time,
                        }),
                        _ => Err("a key's record cannot be read".to_string()),
                    }
                })
                .collect()
        }

        /// Whether the asker is a producer now (it may vote on a host).
        fn iProduce(&self) -> bool {
            self.user
                .is_some_and(|user| Producers::call().getProducers().contains(&user))
        }

        fn totals(&self) -> Totals {
            let set = Producers::call().getProducers();
            let table = HostTable::with_service(HOSTS);
            Totals {
                hosts: table.get_index_pk().iter().take(100_000).count() as u32,
                producers: set.len() as u32,
                both: set
                    .iter()
                    .filter(|p| table.get_index_pk().get(p).is_some())
                    .count() as u32,
            }
        }
    }

    #[action]
    fn serveSys(
        request: HttpRequest,
        _socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        if get_sender() != http_server::SERVICE {
            abort_message("only the HTTP service may call serveSys");
        }
        // (A request passed on from another app's page arrives with no user: the header comment.)
        serve_pql(&request, &Query { user }).or_else(|| psibase::serve_site(&request, "site"))
    }
}
