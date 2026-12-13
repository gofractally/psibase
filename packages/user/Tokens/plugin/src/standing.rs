//! A standing permission: what the user lets an app take from their
//! balance without being asked each time.
//!
//! It is kept by this plugin in the user's browser and nowhere else: the
//! chain holds nothing about it, so nobody can read its limits there, and
//! taking it back needs no transaction. It names one app and one token,
//! and says how much one payment may be and how much the app may take in
//! any stretch of days. A payment under it goes to the app's own account
//! and to no other, and is made while the user is in that app.
//!
//! Every payment is counted before its transaction is sent and stays
//! counted whatever becomes of it. A count that came back when a
//! transaction failed could be kept low by an app that closes its page at
//! the right moment, so that the node has the payment and the browser
//! never hears of it. The price is that a payment that fails still uses
//! up its part of the limit.
//!
//! What needs no host is here and is tested natively; `plugin.rs` reads
//! and writes the store and asks who is calling.

use psio::{PsszPack, PsszUnpack};

/// The longest stretch a limit may be counted over.
pub const MAX_DAYS: u32 = 366;
/// How many payments are kept with their memo, to be shown to the user.
pub const KEPT_PAYMENTS: usize = 32;
/// How many permissions one user may have given on this browser.
pub const MAX_PERMISSIONS: usize = 64;

const DAY: u64 = 86_400;

/// A payment an app took.
#[derive(Clone, Debug, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Payment {
    /// Seconds since 1970.
    pub at: u64,
    pub amount: u64,
    pub memo: String,
}

/// What an app took on one day (days since 1970, UTC).
#[derive(Clone, Debug, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct DayTotal {
    pub day: u64,
    pub amount: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Permission {
    pub app: String,
    pub token_id: u32,
    /// The most one payment may be, in the token's smallest unit.
    pub each: u64,
    /// The most the app may take in any `days` days.
    pub total: u64,
    pub days: u32,
    /// When it was given.
    pub since: u64,
    /// What was taken, by day, for as long as it counts. Oldest first.
    pub by_day: Vec<DayTotal>,
    /// The latest payments, oldest first; at most `KEPT_PAYMENTS`.
    pub recent: Vec<Payment>,
}

/// Why a payment is not made, or a permission not given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// One payment may not be nothing, and the total not less than one
    /// payment.
    Limits,
    /// Counted over no days, or over more than `MAX_DAYS`.
    Days,
    Zero,
    /// More than one payment may be; the most it may be.
    OverEach(u64),
    /// More than is left for now; what is left.
    OverTotal(u64),
}

impl Permission {
    pub fn new(
        app: &str,
        token_id: u32,
        each: u64,
        total: u64,
        days: u32,
        now: u64,
    ) -> Result<Permission, Refusal> {
        if each == 0 || total < each {
            return Err(Refusal::Limits);
        }
        if days == 0 || days > MAX_DAYS {
            return Err(Refusal::Days);
        }
        Ok(Permission {
            app: app.to_string(),
            token_id,
            each,
            total,
            days,
            since: now,
            by_day: Vec::new(),
            recent: Vec::new(),
        })
    }

    /// The same permission with other limits. What the app has taken
    /// stays counted: asking again does not start the app afresh.
    pub fn with_limits(
        &self,
        each: u64,
        total: u64,
        days: u32,
        now: u64,
    ) -> Result<Permission, Refusal> {
        let mut next = Permission::new(&self.app, self.token_id, each, total, days, now)?;
        next.by_day = self.by_day.clone();
        next.recent = self.recent.clone();
        Ok(next)
    }

    /// Whether what was taken on `day` still counts on the day of `now`.
    ///
    /// A day counts for the `days` days after it as well as for itself.
    /// That is one day more than `days` calendar days: a payment late on
    /// one day and another early on the day `days` later are less than
    /// `days` times 24 hours apart, and "in any `days` days" has to hold
    /// for those too. A day that has not come yet (the clock was set
    /// back) counts.
    fn counts(&self, day: u64, now: u64) -> bool {
        day.saturating_add(self.days as u64) >= now / DAY
    }

    /// What the app has taken that counts against the total now.
    pub fn taken(&self, now: u64) -> u64 {
        self.by_day
            .iter()
            .filter(|d| self.counts(d.day, now))
            .fold(0u64, |sum, d| sum.saturating_add(d.amount))
    }

    /// What the app may still take now, a payment's limit aside.
    pub fn left(&self, now: u64) -> u64 {
        self.total.saturating_sub(self.taken(now))
    }

    pub fn check(&self, amount: u64, now: u64) -> Result<(), Refusal> {
        if amount == 0 {
            return Err(Refusal::Zero);
        }
        if amount > self.each {
            return Err(Refusal::OverEach(self.each));
        }
        let left = self.left(now);
        if amount > left {
            return Err(Refusal::OverTotal(left));
        }
        Ok(())
    }

    /// Counts a payment. To be stored before the payment is sent.
    pub fn record(&mut self, amount: u64, memo: &str, now: u64) {
        let today = now / DAY;
        let days = self.days as u64;
        self.by_day.retain(|d| d.day.saturating_add(days) >= today);
        match self.by_day.iter_mut().find(|d| d.day == today) {
            Some(d) => d.amount = d.amount.saturating_add(amount),
            None => {
                self.by_day.push(DayTotal { day: today, amount });
                self.by_day.sort_by_key(|d| d.day);
            }
        }
        self.recent.push(Payment {
            at: now,
            amount,
            memo: memo.to_string(),
        });
        if self.recent.len() > KEPT_PAYMENTS {
            let extra = self.recent.len() - KEPT_PAYMENTS;
            self.recent.drain(..extra);
        }
    }
}

/// Which permissions a user has given: the store cannot be listed, so the
/// list is kept beside them.
#[derive(Clone, Debug, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Listed {
    pub app: String,
    pub token_id: u32,
}

/// Adds to the list. False: the list is full.
pub fn list_add(list: &mut Vec<Listed>, app: &str, token_id: u32) -> bool {
    if list.iter().any(|l| l.app == app && l.token_id == token_id) {
        return true;
    }
    if list.len() >= MAX_PERMISSIONS {
        return false;
    }
    list.push(Listed {
        app: app.to_string(),
        token_id,
    });
    true
}

pub fn list_remove(list: &mut Vec<Listed>, app: &str, token_id: u32) {
    list.retain(|l| !(l.app == app && l.token_id == token_id));
}

/// The store's key of a permission. An account name has no colon in it.
pub fn key(user: &str, app: &str, token_id: u32) -> String {
    format!("{user}:{app}:{token_id}")
}

/// Whether the caller may take a payment at all: it is the app the user
/// is in (not a plugin that app called on the way), and the user is who
/// the app's page showed when the payment was asked for.
pub fn may_ask(active_app: &str, caller: &str, user: &str, expected_user: &str) -> bool {
    !caller.is_empty() && caller == active_app && !user.is_empty() && user == expected_user
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOON: u64 = 20_000 * DAY + DAY / 2;

    fn store() -> Permission {
        // 5.00 a payment, 12.00 in any 30 days, of a token with 2 places.
        Permission::new("store", 1, 500, 1200, 30, NOON).unwrap()
    }

    #[test]
    fn limits_must_make_sense() {
        assert_eq!(
            Permission::new("store", 1, 0, 100, 30, NOON),
            Err(Refusal::Limits)
        );
        assert_eq!(
            Permission::new("store", 1, 500, 499, 30, NOON),
            Err(Refusal::Limits)
        );
        assert_eq!(
            Permission::new("store", 1, 500, 500, 0, NOON),
            Err(Refusal::Days)
        );
        assert_eq!(
            Permission::new("store", 1, 500, 500, MAX_DAYS + 1, NOON),
            Err(Refusal::Days)
        );
        assert!(Permission::new("store", 1, 500, 500, MAX_DAYS, NOON).is_ok());
    }

    #[test]
    fn a_payment_is_within_both_limits() {
        let mut p = store();
        assert_eq!(p.check(0, NOON), Err(Refusal::Zero));
        assert_eq!(p.check(501, NOON), Err(Refusal::OverEach(500)));
        assert_eq!(p.check(500, NOON), Ok(()));
        p.record(500, "one", NOON);
        p.record(500, "two", NOON + 60);
        assert_eq!(p.taken(NOON + 60), 1000);
        assert_eq!(p.left(NOON + 60), 200);
        // Within one payment's limit, and more than is left.
        assert_eq!(p.check(300, NOON + 60), Err(Refusal::OverTotal(200)));
        assert_eq!(p.check(200, NOON + 60), Ok(()));
        p.record(200, "three", NOON + 120);
        assert_eq!(p.check(1, NOON + 120), Err(Refusal::OverTotal(0)));
    }

    #[test]
    fn what_was_taken_stops_counting_only_after_the_days_have_passed() {
        let mut p = store();
        p.record(500, "late", 20_000 * DAY + DAY - 1); // the last second of a day
        p.record(500, "", 20_000 * DAY + DAY - 1);
        // 30 days later, early: less than 30 times 24 hours have passed.
        let early = 20_030 * DAY + 1;
        assert_eq!(p.taken(early), 1000);
        assert_eq!(p.check(500, early), Err(Refusal::OverTotal(200)));
        // The day after that it no longer counts.
        let after = 20_031 * DAY;
        assert_eq!(p.taken(after), 0);
        assert_eq!(p.check(500, after), Ok(()));
        // And recording then drops the old day.
        p.record(100, "", after);
        assert_eq!(
            p.by_day,
            vec![DayTotal {
                day: 20_031,
                amount: 100
            }]
        );
    }

    #[test]
    fn no_stretch_of_the_days_holds_more_than_the_total() {
        // Take whatever is allowed twice a day for a year, and look at
        // every stretch of 30 times 24 hours.
        let mut p = Permission::new("store", 1, 700, 1200, 30, NOON).unwrap();
        let mut paid: Vec<(u64, u64)> = Vec::new();
        for step in 0..(2 * 365) {
            let now = NOON + step * (DAY / 2) + (step * 7919) % 3600;
            for amount in [700u64, 500, 100, 1] {
                if p.check(amount, now).is_ok() {
                    p.record(amount, "", now);
                    paid.push((now, amount));
                    break;
                }
            }
        }
        assert!(paid.len() > 20);
        for (start, _) in &paid {
            let within: u64 = paid
                .iter()
                .filter(|(at, _)| at >= start && *at < start + 30 * DAY)
                .map(|(_, amount)| amount)
                .sum();
            assert!(within <= 1200, "{within} within 30 days of {start}");
        }
    }

    #[test]
    fn a_clock_set_back_does_not_free_what_was_taken() {
        let mut p = store();
        p.record(500, "", NOON);
        p.record(500, "", NOON);
        assert_eq!(p.taken(NOON - 40 * DAY), 1000);
        assert_eq!(p.check(500, NOON - 40 * DAY), Err(Refusal::OverTotal(200)));
    }

    #[test]
    fn the_latest_payments_are_kept_and_no_more() {
        let mut p = Permission::new("store", 1, 1, 1_000_000, 30, NOON).unwrap();
        for i in 0..(KEPT_PAYMENTS as u64 + 5) {
            p.record(1, &format!("n{i}"), NOON + i);
        }
        assert_eq!(p.recent.len(), KEPT_PAYMENTS);
        assert_eq!(p.recent.first().unwrap().memo, "n5");
        assert_eq!(
            p.recent.last().unwrap().memo,
            format!("n{}", KEPT_PAYMENTS + 4)
        );
        // The count is of all of them, not of the ones kept.
        assert_eq!(p.taken(NOON + 100), KEPT_PAYMENTS as u64 + 5);
        assert_eq!(p.by_day.len(), 1);
    }

    #[test]
    fn asking_again_does_not_start_the_app_afresh() {
        let mut p = store();
        p.record(500, "one", NOON);
        let wider = p.with_limits(500, 2000, 30, NOON + 10).unwrap();
        assert_eq!(wider.taken(NOON + 10), 500);
        assert_eq!(wider.left(NOON + 10), 1500);
        assert_eq!(wider.recent.len(), 1);
        assert_eq!(wider.since, NOON + 10);
        assert_eq!(p.with_limits(0, 2000, 30, NOON), Err(Refusal::Limits));
        // Narrower than what was taken already: nothing is left.
        let narrower = p.with_limits(100, 300, 30, NOON + 10).unwrap();
        assert_eq!(narrower.left(NOON + 10), 0);
    }

    #[test]
    fn it_is_stored_and_read_back() {
        let mut p = store();
        p.record(250, "coffee", NOON);
        let bytes = psio::to_pssz(&p);
        assert_eq!(psio::from_pssz::<Permission>(&bytes).unwrap(), p);
        let list = vec![Listed {
            app: "store".into(),
            token_id: 1,
        }];
        assert_eq!(
            psio::from_pssz::<Vec<Listed>>(&psio::to_pssz(&list)).unwrap(),
            list
        );
    }

    #[test]
    fn the_list_holds_each_once_and_is_bounded() {
        let mut list = Vec::new();
        assert!(list_add(&mut list, "store", 1));
        assert!(list_add(&mut list, "store", 1));
        assert!(list_add(&mut list, "store", 2));
        assert_eq!(list.len(), 2);
        list_remove(&mut list, "store", 1);
        assert_eq!(
            list,
            vec![Listed {
                app: "store".into(),
                token_id: 2
            }]
        );
        for i in 0..MAX_PERMISSIONS as u32 {
            list_add(&mut list, "other", i + 10);
        }
        assert_eq!(list.len(), MAX_PERMISSIONS);
        assert!(!list_add(&mut list, "last", 1));
        // One that is there already is not refused for the list being full.
        assert!(list_add(&mut list, "store", 2));
    }

    #[test]
    fn only_the_app_the_user_is_in_takes_a_payment_and_only_from_who_it_showed() {
        assert!(may_ask("store", "store", "alice", "alice"));
        // A plugin called on the way from another app's page.
        assert!(!may_ask("other", "store", "alice", "alice"));
        // The app was switched to another account after the page was drawn.
        assert!(!may_ask("store", "store", "bob", "alice"));
        assert!(!may_ask("store", "store", "", ""));
        assert!(!may_ask("", "", "alice", "alice"));
    }
}
