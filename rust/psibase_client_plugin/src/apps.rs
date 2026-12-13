//! What each app is called: the account, the name a person reads, one line
//! saying what it is. ONE LIST (`apps.txt` beside this crate's sources),
//! read by everything that shows an app by name: the landing page and its
//! terminal screen, the terminal's own list, clpsi, and the dock's page
//! (which reads the same file). A person reads the same name everywhere,
//! and never an account's name where a name exists.

/// The list as it is written: `<account> | <name> | <one line>` on each line.
pub const SOURCE: &str = include_str!("../apps.txt");

/// An app as a person reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct App {
    pub account: &'static str,
    pub name: &'static str,
    pub about: &'static str,
}

fn parse(source: &'static str) -> impl Iterator<Item = App> {
    source.lines().filter_map(|line| {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            return None;
        }
        let mut parts = line.splitn(3, '|').map(str::trim);
        let (account, name) = (parts.next()?, parts.next()?);
        (!account.is_empty() && !name.is_empty()).then(|| App {
            account,
            name,
            about: parts.next().unwrap_or(""),
        })
    })
}

/// Every app that has a name, in the list's order.
pub fn all() -> impl Iterator<Item = App> {
    parse(SOURCE)
}

/// The app of this account, if it has a name.
pub fn of(account: &str) -> Option<App> {
    all().find(|app| app.account == account)
}

/// What a person reads for this account: the app's name, or, for an
/// account that has none, the account's own.
pub fn name_of(account: &str) -> &str {
    match of(account) {
        Some(app) => app.name,
        None => account,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_a_person_reads() {
        assert_eq!(name_of("tokens"), "Wallet");
        assert_eq!(name_of("ipfs"), "Files");
        assert_eq!(name_of("symbol"), "Symbols");
        assert_eq!(name_of("vserver"), "Resources");
        assert_eq!(name_of("cli"), "Terminal");
    }

    #[test]
    fn an_account_without_a_name_is_shown_as_it_is() {
        assert_eq!(name_of("someapp"), "someapp");
        assert_eq!(of("someapp"), None);
    }

    #[test]
    fn every_line_is_an_account_a_name_and_one_line_and_none_is_there_twice() {
        let apps: Vec<App> = all().collect();
        assert!(apps.len() >= 10);
        for app in &apps {
            assert!(
                app.account
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
                "{}",
                app.account
            );
            assert!(
                !app.name.is_empty() && !app.about.is_empty() && !app.about.contains('|'),
                "{}",
                app.account
            );
            assert_eq!(
                apps.iter()
                    .filter(|other| other.account == app.account)
                    .count(),
                1,
                "{}",
                app.account
            );
            assert_eq!(
                apps.iter().filter(|other| other.name == app.name).count(),
                1,
                "{}",
                app.name
            );
        }
        // Written the same number of times as read: no line was dropped for its form.
        assert_eq!(
            apps.len(),
            SOURCE
                .lines()
                .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
                .count()
        );
    }
}
