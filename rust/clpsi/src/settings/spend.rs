//! What a typed limit must be, and how a limit is said: Home's rules
//! (`packages/user/Home/ui/src/settings/spend-core.ts`, `limits.ts`), the
//! same faults in the same words, so that the terminal refuses exactly
//! what the web refuses. Pure.

use super::hooks::Limit;

pub const HOUR: u64 = 3600;
pub const DAY: u64 = 86400;
pub const WEEK: u64 = 604800;
pub const PERIODS: [(u64, &str); 3] = [(HOUR, "hour"), (DAY, "day"), (WEEK, "week")];
/// The most transactions a minute a limit names.
pub const MAX_RATE: u32 = 600;

pub fn period_name(per: u64) -> String {
    PERIODS
        .iter()
        .find(|(seconds, _)| *seconds == per)
        .map_or_else(|| format!("{per} seconds"), |(_, name)| name.to_string())
}

/// "hour", "day" or "week", as typed.
pub fn period_of(word: &str) -> Option<u64> {
    PERIODS
        .iter()
        .find(|(_, name)| *name == word)
        .map(|(seconds, _)| *seconds)
}

/// PSI as decimal text: one to nine digits, and at most four after the point.
pub fn is_amount(text: &str) -> bool {
    let (whole, places) = match text.split_once('.') {
        Some((whole, places)) => (whole, Some(places)),
        None => (text, None),
    };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    digits(whole) && whole.len() <= 9 && places.is_none_or(|p| digits(p) && p.len() <= 4)
}

/// An amount as a number, for comparing and for a bar. Not for arithmetic that is shown.
pub fn number(amount: &str) -> f64 {
    amount.parse().unwrap_or(0.0)
}

/// Why a limit the person typed is not taken; None: it is well made.
pub fn limit_fault(budget: &str, per: u64, rate: Option<i64>) -> Option<String> {
    if !is_amount(budget) {
        Some("Type the budget as a number of PSI, with at most four places after the point.".into())
    } else if number(budget) <= 0.0 {
        Some("Type a budget above zero.".into())
    } else if !PERIODS.iter().any(|(seconds, _)| *seconds == per) {
        Some("Choose an hour, a day or a week.".into())
    } else if rate.is_some_and(|rate| rate < 1 || rate > MAX_RATE as i64) {
        Some(format!("Type a whole number of transactions a minute, from 1 to {MAX_RATE}, or leave it empty."))
    } else {
        None
    }
}

pub fn amount_fault(amount: &str) -> Option<String> {
    (!(is_amount(amount) && number(amount) > 0.0)).then(|| {
        "Type a number of PSI above zero, with at most four places after the point.".to_string()
    })
}

/// Whether days and entries are ones the log can be kept for.
pub fn keep_fault(days: i64, entries: i64) -> Option<String> {
    (!((1..=3650).contains(&days) && (100..=100_000).contains(&entries)))
        .then(|| "Choose a number of days and a number of entries.".to_string())
}

/// "5,000".
pub fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// "5 min", "3 h", "4 days": how long until `ms`, from `now`.
pub fn until(ms: i64, now: i64) -> String {
    let minutes = (((ms - now) as f64) / 60000.0).round().max(1.0) as i64;
    if minutes < 60 {
        format!("{minutes} min")
    } else if minutes < 2880 {
        format!("{} h", (minutes as f64 / 60.0).round() as i64)
    } else {
        format!("{} days", (minutes as f64 / 1440.0).round() as i64)
    }
}

/// An app is named by its ACCOUNT first, then by what its listing calls it.
pub fn app_name(app: &str, name: &str) -> String {
    if !name.is_empty() && name != app {
        format!("@{app} (\"{name}\")")
    } else {
        format!("@{app}")
    }
}

/// A limit in a line: "1 PSI each day · 10 a minute", or with what was used.
pub fn limit_line(
    limit: &Limit,
    spent: Option<&str>,
    period_ends: Option<i64>,
    now: i64,
) -> String {
    if limit.ask {
        return "Always ask: every transaction is shown to you first".into();
    }
    let used = match spent {
        Some(spent) => format!(
            "{spent} of {} PSI this {}",
            limit.budget,
            period_name(limit.per)
        ),
        None => format!("{} PSI each {}", limit.budget, period_name(limit.per)),
    };
    let ends = period_ends.map_or(String::new(), |ends| {
        format!(" · ends in {}", until(ends, now))
    });
    let rate = limit
        .rate
        .map_or(String::new(), |rate| format!(" · {rate} a minute"));
    format!("{used}{ends}{rate}")
}

/// Whether an app with this limit has used all of it.
pub fn reached(limit: &Limit, spent: Option<&str>) -> bool {
    !limit.ask && spent.is_some_and(|spent| number(spent) >= number(&limit.budget))
}

#[cfg(test)]
mod tests {
    use super::*;

    // FAULT CAUGHT: an amount check that takes what Home refuses (five
    // places, no digits before the point, a sign, an exponent), so that the
    // terminal writes a limit into the shared record that the web then
    // throws away whole (`cleanLimit`: "taken whole, or not at all").
    // Shown failing: with `p.len() <= 4` made `p.len() <= 5`, "0.12345" is taken.
    #[test]
    fn an_amount_is_what_home_takes_and_nothing_else() {
        for good in ["1", "0.1", "5.0000", "123456789", "0.0001"] {
            assert!(is_amount(good), "{good}");
        }
        for bad in [
            "",
            ".5",
            "5.",
            "0.12345",
            "1234567890",
            "-1",
            "1e3",
            "1,5",
            " 1",
            "١",
        ] {
            assert!(!is_amount(bad), "{bad:?}");
        }
    }

    // FAULT CAUGHT: a budget of zero taken (Home: "an app that is to send
    // nothing without asking is Always ask, not a budget of nothing"), a
    // period that is not one of the three, a rate outside 1..=600.
    // Shown failing: with `<= 0.0` made `< 0.0`, the zero budget is taken.
    #[test]
    fn a_limit_is_refused_in_homes_words() {
        assert_eq!(limit_fault("1", DAY, Some(10)), None);
        assert_eq!(limit_fault("1", DAY, None), None);
        assert_eq!(
            limit_fault("0", DAY, None).unwrap(),
            "Type a budget above zero."
        );
        assert_eq!(
            limit_fault("0.0000", DAY, None).unwrap(),
            "Type a budget above zero."
        );
        assert!(limit_fault("one", DAY, None)
            .unwrap()
            .starts_with("Type the budget"));
        assert_eq!(
            limit_fault("1", 60, None).unwrap(),
            "Choose an hour, a day or a week."
        );
        assert!(limit_fault("1", DAY, Some(0))
            .unwrap()
            .contains("from 1 to 600"));
        assert!(limit_fault("1", DAY, Some(601))
            .unwrap()
            .contains("from 1 to 600"));
        assert_eq!(limit_fault("1", DAY, Some(600)), None);
        assert!(amount_fault("0").is_some());
        assert_eq!(amount_fault("0.1"), None);
    }

    // FAULT CAUGHT: the keeping bounds off by one against Home's `cleanKeep`
    // (1..=3650 days, 100..=100000 entries): a value Home drops on read.
    #[test]
    fn keeping_has_homes_bounds() {
        assert_eq!(keep_fault(1, 100), None);
        assert_eq!(keep_fault(3650, 100_000), None);
        for (days, entries) in [(0, 5000), (3651, 5000), (90, 99), (90, 100_001)] {
            assert!(keep_fault(days, entries).is_some(), "{days} {entries}");
        }
    }

    // FAULT CAUGHT: "Limit reached" said of an app that always asks, or not
    // said at exactly the budget; a used figure shown where nothing counts.
    #[test]
    fn a_limit_is_said_with_use_only_where_use_is_counted() {
        let limit = Limit {
            budget: "2.00".into(),
            per: WEEK,
            rate: Some(30),
            ask: false,
        };
        assert_eq!(
            limit_line(&limit, None, None, 0),
            "2.00 PSI each week · 30 a minute"
        );
        assert_eq!(
            limit_line(&limit, Some("1.10"), Some(76 * 3_600_000), 0),
            "1.10 of 2.00 PSI this week · ends in 3 days · 30 a minute"
        );
        assert!(
            reached(&limit, Some("2.00"))
                && !reached(&limit, Some("1.99"))
                && !reached(&limit, None)
        );
        let asks = Limit { ask: true, ..limit };
        assert!(!reached(&asks, Some("9")));
        assert!(limit_line(&asks, Some("9"), None, 0).starts_with("Always ask"));
    }

    // FAULT CAUGHT: the rounding of "ends in" (59.6 minutes is an hour, not "60 min").
    #[test]
    fn until_is_minutes_hours_days() {
        let m = 60_000;
        assert_eq!(until(0, 0), "1 min");
        assert_eq!(until(59 * m, 0), "59 min");
        assert_eq!(until(60 * m, 0), "1 h");
        assert_eq!(until(5 * 60 * m, 0), "5 h");
        assert_eq!(until(48 * 60 * m, 0), "2 days");
        assert_eq!(thousands(5000), "5,000");
        assert_eq!(thousands(100000), "100,000");
        assert_eq!(thousands(999), "999");
    }
}
