//! THE HOOKS THAT ARE REAL IN A TERMINAL TODAY, and, in the same file so
//! that the boundary is in one place, the ones nothing answers yet: each
//! of those refuses with `Fault::NotYet` and what it would have answered.
//! No hook here answers made-up data (that is `dummy.rs`, the review).
//!
//! ```text
//! hook                                real?   from
//! ----------------------------------  ------  ----------------------------------------------------------
//! session                             real    `session.json` (who is signed in, on which network)
//! outside_list, outside_remove        real    `<home>/<chain>/<user>/outside.json` (`outside.rs`): the
//!                                             list clpsi itself keeps and enforces. (On the web this one
//!                                             is a stub: Home cannot read the supervisor's list. Here the
//!                                             terminal client IS that supervisor.)
//! vault, vault_lock, sign_out         real    the vault process (`vaultd.rs`) through [`VaultPort`], and
//!                                             what `clpsi logout` does. TO BE REPLACED by the functions
//!                                             of the vault's gate (claude/app-keys): only the port's four
//!                                             methods change.
//! set_vault_idle                      not yet the idle time is `$CLPSI_VAULT_IDLE`, read by the vault
//!                                             process when it starts; nothing keeps a chosen one.
//! appearance, kept, favourites,       not yet THE ACCOUNT'S SETTINGS RECORD, `@<user>/apps/home/preferences`
//!   grants, spends, spend_all,                in the account's files: real on the web (Home `real.ts`).
//!   spend_default, activity_keeping,          A terminal cannot open it: it is sealed under Home's
//!   describe_first and their setters          settings key, which comes from the passkey's vault secret
//!                                             (Vault `derive.ts settingsKey`), and a terminal is handed
//!                                             the signing key and the app-key roots, not that. See
//!                                             SETTINGS.md, "What a terminal needs to open the record".
//! limits_enforced                     real    false: nothing counts what an app uses.
//! activity, activity_entry,           not yet the log of what this terminal signed: clpsi keeps none.
//!   clear_activity
//! staged, staged_one, answer_staged   not yet the StagedTx query (as on the web)
//! published_keys, remove_key,         not yet claude/app-keys (as on the web)
//!   publish_again
//! connections, set_relays,            not yet calls and direct connections are not part of clpsi
//!   add_relay, test_relay
//! ```

use super::hooks::*;
use crate::config::{Home, Session as Kept};
use crate::outside;

/// What the vault screen asks of the vault process. `VaultClient` answers
/// it today; the gate's functions answer it when they land.
pub trait VaultPort {
    /// Whether a vault process runs. Asking starts none.
    fn runs(&self) -> bool;
    /// Whether it holds this key open. Asked only where one runs.
    fn holds_open(&self, key: &str) -> bool;
    /// Whether it holds the app keys of this account. Asked only where one runs.
    fn holds_app_keys(&self, account: &str) -> bool;
    /// Locks every key. false: no vault process ran.
    fn lock(&self) -> bool;
}

impl VaultPort for crate::vaultd::VaultClient {
    fn runs(&self) -> bool {
        self.is_running()
    }
    fn holds_open(&self, key: &str) -> bool {
        self.is_unlocked(key)
    }
    fn holds_app_keys(&self, account: &str) -> bool {
        self.has_roots(account)
    }
    fn lock(&self) -> bool {
        self.stop()
    }
}

pub struct Real<V: VaultPort> {
    pub home: Home,
    pub kept: Kept,
    pub vault: V,
    /// `$CLPSI_VAULT_IDLE`, as this shell has it.
    pub idle_env: Option<String>,
    /// Signs this terminal out, as `clpsi logout` does.
    pub sign_out: fn(&Home) -> anyhow::Result<()>,
    pub now: (i64, i32),
}

const RECORD: &str = "your account's settings in a terminal. They are one sealed file in your files, and the key that opens it comes from your passkey: a terminal is not handed it. Change them in Home, in a browser";
const LOG: &str = "the list of what this terminal signed";

fn record<T>() -> Answer<T> {
    Err(Fault::not_yet(RECORD))
}
fn not_yet<T>(what: &str) -> Answer<T> {
    Err(Fault::not_yet(what))
}

impl<V: VaultPort> Real<V> {
    fn list(&self) -> Answer<outside::List> {
        match (&self.kept.chain, &self.kept.user) {
            (Some(chain), Some(user)) => Ok(outside::List::of(&self.home, chain, user)),
            _ => Err(Fault::Said(
                "Sign in first: the list is an account's on a network.".into(),
            )),
        }
    }
}

impl<V: VaultPort> Hooks for Real<V> {
    fn session(&self) -> Session {
        Session {
            account: self.kept.user.clone(),
            network: self
                .kept
                .api
                .as_deref()
                .map(crate::networks::address_of)
                .unwrap_or_default(),
        }
    }
    fn now(&self) -> (i64, i32) {
        self.now
    }

    fn appearance(&self) -> Answer<Look> {
        record()
    }
    fn set_appearance(&mut self, _look: Look) -> Answer<()> {
        record()
    }
    fn kept(&self) -> Answer<bool> {
        record()
    }
    fn favourites(&self) -> Answer<Option<Vec<String>>> {
        record()
    }

    fn grants(&self) -> Answer<Grants> {
        record()
    }
    fn set_grant(&mut self, _kind: GrantKind, _app: &str, _on: bool) -> Answer<()> {
        record()
    }
    fn remove_host(&mut self, _app: &str, _domain: &str) -> Answer<()> {
        record()
    }

    fn spends(&self) -> Answer<Vec<Spend>> {
        record()
    }
    fn spend_all(&self) -> Answer<SpendAll> {
        record()
    }
    fn spend_default(&self) -> Answer<Limit> {
        record()
    }
    fn limits_enforced(&self) -> Answer<bool> {
        Ok(false)
    }
    fn set_spend(&mut self, _app: &str, _limit: Option<Limit>) -> Answer<()> {
        record()
    }
    fn set_spend_all(&mut self, _budget: &str, _per: u64, _ask_above: &str) -> Answer<()> {
        record()
    }
    fn set_spend_default(&mut self, _limit: Limit) -> Answer<()> {
        record()
    }

    fn activity_keeping(&self) -> Answer<Keeping> {
        record()
    }
    fn set_activity_keeping(&mut self, _days: u32, _entries: u32) -> Answer<()> {
        record()
    }
    fn describe_first(&self) -> Answer<bool> {
        record()
    }
    fn set_describe_first(&mut self, _on: bool) -> Answer<()> {
        record()
    }
    fn activity(&self, _first: usize, _app: Option<&str>) -> Answer<Vec<ActivityRow>> {
        not_yet(LOG)
    }
    fn activity_entry(&self, _id: &str) -> Answer<Option<ActivityEntry>> {
        not_yet(LOG)
    }
    fn clear_activity(&mut self) -> Answer<()> {
        not_yet(LOG)
    }
    fn staged(&self) -> Answer<Vec<Staged>> {
        not_yet("staged transactions")
    }
    fn staged_one(&self, _id: u32) -> Answer<Option<Staged>> {
        not_yet("staged transactions")
    }
    fn answer_staged(&mut self, _id: u32, _accept: bool) -> Answer<()> {
        not_yet("staged transactions")
    }

    fn published_keys(&self) -> Answer<Vec<KeyRow>> {
        not_yet("published keys")
    }
    fn remove_key(&mut self, _app: &str) -> Answer<()> {
        not_yet("published keys")
    }
    fn publish_again(&mut self, _app: &str) -> Answer<()> {
        not_yet("published keys")
    }

    fn connections(&self) -> Answer<Connections> {
        not_yet("connections")
    }
    fn set_relays(&mut self, _relays: Relays) -> Answer<()> {
        not_yet("connections")
    }
    fn add_relay(&mut self, _url: &str, _username: &str, _credential: &str) -> Answer<()> {
        not_yet("connections")
    }
    fn test_relay(&mut self, _url: &str) -> Answer<TestVerdict> {
        not_yet("connections")
    }
    fn outside_list(&self) -> Answer<Vec<OutsideLine>> {
        Ok(self
            .list()?
            .list()
            .into_iter()
            .map(|row| OutsideLine {
                app: row.app,
                via: row.via,
                host: row.host,
                at: row.at as i64,
            })
            .collect())
    }
    fn outside_remove(&mut self, app: &str, via: &str, host: &str) -> Answer<()> {
        let list = self.list()?;
        // (Said of a line that is not there, nothing would change and nothing would be said: the person is told.)
        if !list.has(app, via, host) {
            return Err(Fault::Said(format!(
                "{}: that is not on your list.",
                outside::allowance_text(app, via, host, "may contact")
            )));
        }
        list.set(app, via, host, false, self.now.0 as u64)
            .map_err(|e| Fault::Said(format!("{e:#}")))
    }

    fn vault(&self) -> Answer<Vault> {
        let runs = self.vault.runs();
        let key = self.kept.key.clone();
        let open = runs && key.as_deref().is_some_and(|key| self.vault.holds_open(key));
        Ok(Vault {
            open,
            // (A vault that does not run holds nothing: its memory is where they were.)
            app_keys: Some(
                runs && self
                    .kept
                    .user
                    .as_deref()
                    .is_some_and(|account| self.vault.holds_app_keys(account)),
            ),
            key,
            idle_s: self
                .idle_env
                .as_deref()
                .and_then(|s| s.parse().ok())
                .unwrap_or(900),
            idle_from: Some(
                if self
                    .idle_env
                    .as_deref()
                    .is_some_and(|s| s.parse::<u64>().is_ok())
                {
                    "$CLPSI_VAULT_IDLE".into()
                } else {
                    "clpsi's own choice (15 min)".into()
                },
            ),
            locks_in_s: None,
            // (The vault's gate is being built on another branch: until it lands a locked vault is not said to be shut.)
            gated: false,
        })
    }
    fn vault_lock(&mut self) -> Answer<String> {
        Ok(if self.vault.lock() {
            "Locked: the vault process ended, and nothing of your keys is in memory.".into()
        } else {
            "It was locked already: no vault process runs.".into()
        })
    }
    fn set_vault_idle(&mut self, _seconds: u64) -> Answer<()> {
        not_yet("choosing this here. How long the vault stays open is $CLPSI_VAULT_IDLE (seconds), read when the vault starts")
    }
    fn sign_out(&mut self) -> Answer<()> {
        (self.sign_out)(&self.home).map_err(|e| Fault::Said(format!("{e:#}")))?;
        // (Signing out may have asked the vault about the key it forgets: locked after, not before.)
        self.vault.lock();
        self.kept = Kept::load(&self.home);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[derive(Default)]
    struct Port {
        runs: Cell<bool>,
        open: bool,
        app_keys: bool,
        asked_while_stopped: Cell<bool>,
    }
    impl VaultPort for &Port {
        fn runs(&self) -> bool {
            self.runs.get()
        }
        fn holds_open(&self, _key: &str) -> bool {
            if !self.runs.get() {
                self.asked_while_stopped.set(true);
            }
            self.open
        }
        fn holds_app_keys(&self, _account: &str) -> bool {
            if !self.runs.get() {
                self.asked_while_stopped.set(true);
            }
            self.app_keys
        }
        fn lock(&self) -> bool {
            self.runs.replace(false)
        }
    }

    fn scratch(name: &str) -> Home {
        // (Not made here: only the test that writes a list makes it.)
        Home(std::env::temp_dir().join(format!("clpsi-settings-{name}-{}", std::process::id())))
    }
    fn real<'a>(home: &Home, port: &'a Port) -> Real<&'a Port> {
        Real {
            home: home.clone(),
            kept: Kept {
                api: Some("https://psinet.example:8443".into()),
                chain: Some("AB12".into()),
                user: Some("alice".into()),
                key: Some("alice".into()),
                ..Kept::default()
            },
            vault: port,
            idle_env: None,
            sign_out: |_| Ok(()),
            now: (1_000, 0),
        }
    }

    // FAULT CAUGHT: LOOKING AT THE VAULT SCREEN STARTS A VAULT PROCESS.
    // `VaultClient::is_unlocked` and `has_roots` connect, and a connect to
    // a vault that does not run starts one: a screen that only reports
    // would leave a process behind each time. The hook must ask the
    // process nothing unless one runs. Shown failing: with `runs &&`
    // dropped from `open` in `vault()`.
    #[test]
    fn the_vault_screen_asks_a_stopped_vault_nothing() {
        let home = scratch("stopped");
        let port = Port {
            open: true,
            app_keys: true,
            ..Port::default()
        };
        let vault = real(&home, &port).vault().unwrap();
        assert!(
            !port.asked_while_stopped.get(),
            "a stopped vault was asked, which starts it"
        );
        // (And what a stopped vault "would say" is not reported: it holds nothing.)
        assert_eq!((vault.open, vault.app_keys), (false, Some(false)));
        port.runs.set(true);
        let vault = real(&home, &port).vault().unwrap();
        assert_eq!((vault.open, vault.app_keys), (true, Some(true)));
    }

    // FAULT CAUGHT: "Lock now" saying it locked where nothing ran, or the
    // screen after it still saying Open (the state read before the lock).
    #[test]
    fn lock_ends_the_vault_and_says_which_it_was() {
        let home = scratch("lock");
        let port = Port {
            open: true,
            ..Port::default()
        };
        port.runs.set(true);
        let mut hooks = real(&home, &port);
        assert!(hooks.vault_lock().unwrap().starts_with("Locked"));
        assert!(!hooks.vault().unwrap().open);
        assert!(hooks
            .vault_lock()
            .unwrap()
            .starts_with("It was locked already"));
    }

    // FAULT CAUGHT: the idle time shown as the person's setting when it is
    // the environment's or the default; a value that is not a number shown
    // as if the vault would take it (the vault falls to 900: `vaultd.rs`).
    #[test]
    fn the_idle_time_is_said_with_where_it_comes_from() {
        let home = scratch("idle");
        let port = Port::default();
        let mut hooks = real(&home, &port);
        let vault = hooks.vault().unwrap();
        assert_eq!(
            (
                vault.idle_s,
                vault.idle_from.unwrap().contains("own choice")
            ),
            (900, true)
        );
        hooks.idle_env = Some("120".into());
        let vault = hooks.vault().unwrap();
        assert_eq!(
            (vault.idle_s, vault.idle_from.as_deref()),
            (120, Some("$CLPSI_VAULT_IDLE"))
        );
        hooks.idle_env = Some("soon".into());
        let vault = hooks.vault().unwrap();
        assert_eq!(
            (
                vault.idle_s,
                vault.idle_from.unwrap().contains("own choice")
            ),
            (900, true)
        );
        assert!(hooks.set_vault_idle(60).unwrap_err().is_not_yet());
    }

    // FAULT CAUGHT: the screen's list being another list than the one
    // clpsi enforces (`outside::List`, which `driver.rs` asks before a
    // request): a host removed here that an app may still contact, or the
    // wrong line removed where two differ only in `via`. Shown failing:
    // with `via` given as `app` to `list.set` in `outside_remove`.
    #[test]
    fn the_outside_list_is_the_one_clpsi_enforces() {
        let home = scratch("outside");
        let port = Port::default();
        let mut hooks = real(&home, &port);
        let enforced = outside::List::of(&home, "AB12", "alice");
        enforced
            .set("psitube", "psitube", "nordhost.example", true, 5)
            .unwrap();
        enforced
            .set("psitube", "ipfs", "nordhost.example", true, 7)
            .unwrap();
        let lines = hooks.outside_list().unwrap();
        assert_eq!(
            lines
                .iter()
                .map(|l| (l.via.as_str(), l.at))
                .collect::<Vec<_>>(),
            vec![("ipfs", 7), ("psitube", 5)]
        );
        hooks
            .outside_remove("psitube", "ipfs", "nordhost.example")
            .unwrap();
        assert!(enforced.has("psitube", "psitube", "nordhost.example"));
        assert!(!enforced.has("psitube", "ipfs", "nordhost.example"));
        // (A line that is not there: said, not passed over in silence.)
        assert!(matches!(
            hooks.outside_remove("psitube", "ipfs", "nordhost.example"),
            Err(Fault::Said(_))
        ));
        // (Nobody signed in: no list is read from a directory named for nobody.)
        hooks.kept.user = None;
        assert!(matches!(hooks.outside_list(), Err(Fault::Said(_))));
        // (What this test wrote, taken away again: the one file and the three directories it is in.)
        let user = home.0.join("ab12").join("alice");
        let _ = std::fs::remove_file(user.join("outside.json"));
        for dir in [
            user.as_path(),
            home.0.join("ab12").as_path(),
            home.0.as_path(),
        ] {
            let _ = std::fs::remove_dir(dir);
        }
    }

    // FAULT CAUGHT: A STUB THAT ANSWERS. Every hook of the account's record
    // refuses with NotYet (never a default shown as if it were the
    // account's: "Auto", "1 PSI each day"), and a change is refused the
    // same way rather than "saved" to nowhere. Shown failing: with
    // `appearance` answering `Ok(Look::Auto)`.
    #[test]
    fn what_a_terminal_cannot_reach_is_refused_never_made_up() {
        let home = scratch("stubs");
        let port = Port::default();
        let mut hooks = real(&home, &port);
        let reads: Vec<(&str, Option<Fault>)> = vec![
            ("appearance", hooks.appearance().err()),
            ("kept", hooks.kept().err()),
            ("favourites", hooks.favourites().err()),
            ("grants", hooks.grants().err()),
            ("spends", hooks.spends().err()),
            ("spend_all", hooks.spend_all().err()),
            ("spend_default", hooks.spend_default().err()),
            ("activity_keeping", hooks.activity_keeping().err()),
            ("describe_first", hooks.describe_first().err()),
            ("activity", hooks.activity(100, None).err()),
            ("activity_entry", hooks.activity_entry("a").err()),
            ("staged", hooks.staged().err()),
            ("staged_one", hooks.staged_one(1).err()),
            ("published_keys", hooks.published_keys().err()),
            ("connections", hooks.connections().err()),
        ];
        let limit = Limit {
            budget: "1".into(),
            per: 86400,
            rate: None,
            ask: false,
        };
        let writes: Vec<(&str, Option<Fault>)> = vec![
            ("set_appearance", hooks.set_appearance(Look::Dark).err()),
            (
                "set_grant",
                hooks.set_grant(GrantKind::Reach, "chat", true).err(),
            ),
            ("remove_host", hooks.remove_host("chat", "a.example").err()),
            (
                "set_spend",
                hooks.set_spend("chat", Some(limit.clone())).err(),
            ),
            (
                "set_spend_all",
                hooks.set_spend_all("5", 86400, "0.1").err(),
            ),
            ("set_spend_default", hooks.set_spend_default(limit).err()),
            (
                "set_activity_keeping",
                hooks.set_activity_keeping(90, 5000).err(),
            ),
            ("set_describe_first", hooks.set_describe_first(true).err()),
            ("clear_activity", hooks.clear_activity().err()),
            ("answer_staged", hooks.answer_staged(1, true).err()),
            ("remove_key", hooks.remove_key("chat").err()),
            ("publish_again", hooks.publish_again("chat").err()),
            (
                "set_relays",
                hooks
                    .set_relays(Relays {
                        servers: vec![],
                        first: First::Host,
                        relay_only: true,
                    })
                    .err(),
            ),
            ("add_relay", hooks.add_relay("stun:a.example", "", "").err()),
            ("test_relay", hooks.test_relay("stun:a.example").err()),
        ];
        for (name, fault) in reads.into_iter().chain(writes) {
            assert!(
                fault.is_some_and(|fault| fault.is_not_yet()),
                "{name} answered, or failed as if it had been tried"
            );
        }
        assert_eq!(hooks.limits_enforced(), Ok(false));
    }
}
