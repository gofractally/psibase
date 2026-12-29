//! What each app is called: the account, the name a person reads, one line
//! saying what it is. ONE LIST (`apps.txt` beside this crate's sources),
//! read by everything that shows an app by name: the App Store's client
//! plugin, psicl, and the dock's page (which reads the same file). A
//! person reads the same name everywhere, and never an account's name
//! where a name exists.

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

/// THE ORDER APPS ARE SHOWN IN, wherever a list of them is numbered (the
/// landing page on a terminal, psicl's own home): the one list's, then the
/// accounts it does not name, by name. It does not depend on the order
/// they come in, so it is the same in every run.
pub fn in_order<T>(mut apps: Vec<T>, account: impl Fn(&T) -> &str) -> Vec<T> {
    let key = |app: &T| {
        let account = account(app);
        (
            all()
                .position(|listed| listed.account == account)
                .unwrap_or(usize::MAX),
            account.to_string(),
        )
    };
    apps.sort_by_key(key);
    apps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_are_ordered_as_the_one_list_then_by_name_whatever_order_they_come_in() {
        let expected = ["tokens", "relay", "ipfs", "profiles", "future", "shop"];
        for given in [
            ["shop", "profiles", "tokens", "future", "relay", "ipfs"],
            ["future", "ipfs", "relay", "shop", "profiles", "tokens"],
        ] {
            assert_eq!(in_order(given.to_vec(), |app| app), expected);
        }
        // The list's own order, not the alphabet's.
        let listed: Vec<&str> = all().map(|app| app.account).collect();
        let mut reversed = listed.clone();
        reversed.reverse();
        assert_eq!(in_order(reversed, |app| app), listed);
    }

    #[test]
    fn the_names_a_person_reads() {
        assert_eq!(name_of("tokens"), "Wallet");
        assert_eq!(name_of("ipfs"), "Files");
        assert_eq!(name_of("relay"), "Networks");
        assert_eq!(name_of("vserver"), "Resources");
        assert_eq!(name_of("profiles"), "Profile");
        // The two that the smallest set gives everybody: each by the title
        // its own terminal view has (packages/system/Accounts/cli-view,
        // packages/system/AuthSig/cli-view), not by its account's name.
        assert_eq!(name_of("accounts"), "Accounts");
        assert_eq!(name_of("auth-sig"), "Sign-in & security");
    }

    /// THE INVITE APP IS OF THIS TREE (packages/user/Invite), so it has its
    /// line: the name a person reads, and its place in the order apps are
    /// shown in, which is the place it had: after the profile, before the
    /// billing app. The fault this catches: the app back in the tree and
    /// shown by its account's name, last of all.
    #[test]
    fn the_invite_app_has_its_line_at_its_place() {
        assert_eq!(name_of("invite"), "Invite");
        let listed: Vec<&str> = all().map(|app| app.account).collect();
        let at = |account: &str| listed.iter().position(|listed| *listed == account);
        assert_eq!(
            (at("profiles"), at("invite"), at("vserver")),
            (Some(4), Some(5), Some(6)),
            "{listed:?}"
        );
    }

    #[test]
    fn an_account_without_a_name_is_shown_as_it_is() {
        assert_eq!(name_of("someapp"), "someapp");
        assert_eq!(of("someapp"), None);
    }

    /// The list names the apps of this tree. An app that is kept in a
    /// repository of its own has no line here: its listing in the app store
    /// says what it is called, and where it has none it is shown by its
    /// account's name. The fault this catches: a line for such an app (back)
    /// in the list, which would name it here whatever its own listing says.
    #[test]
    fn an_app_kept_in_a_repository_of_its_own_has_no_line() {
        let elsewhere = [
            "favor", "mining", "contacts", "forum", "cli", "chat", "teams", "mail",
        ];
        let listed: Vec<&str> = elsewhere
            .into_iter()
            .filter(|account| of(account).is_some())
            .collect();
        assert!(listed.is_empty(), "still in the list: {listed:?}");
        assert_eq!(name_of("cli"), "cli");
    }

    #[test]
    fn every_line_is_an_account_a_name_and_one_line_and_none_is_there_twice() {
        let apps: Vec<App> = all().collect();
        assert!(apps.len() >= 6);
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
