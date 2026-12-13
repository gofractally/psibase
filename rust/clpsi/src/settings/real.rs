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
//! vault, vault_lock, sign_out         real    the vault process (`vaultd.rs`) through [`VaultPort`], which
//!                                             has the five functions of the vault's lock (claude/app-keys,
//!                                             APP-KEYS-DESIGN.md 3A item 9). Until the lock lands the port
//!                                             is answered by [`Today`], a stand-in over today's process.
//! vault_unlock, set_vault_password,   not yet the lock: [`Today`] refuses all three. (The idle time today
//!   set_vault_idle                            is `$CLPSI_VAULT_IDLE`, read when the vault starts.)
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

/// WHAT THE VAULT SCREEN ASKS OF THE VAULT PROCESS: the five functions
/// of `packages/user/KeyRoots/APP-KEYS-DESIGN.md`, section 3A, item 9
/// ("for a settings view"), under its names. The vault's lock is being
/// built on claude/app-keys; when it lands, `VaultClient` answers this
/// trait itself, [`Today`] goes, and [`Real::here`] says `gated: true`.
/// Nothing else of the screen changes.
pub trait VaultPort {
    fn status(&self) -> Answer<VaultStatus>;
    fn lock_now(&self) -> Answer<()>;
    fn unlock_vault(&self, password: &str) -> Answer<()>;
    /// `old` is empty where the vault has no password yet.
    fn set_password(&self, old: &str, new: &str) -> Answer<()>;
    fn set_idle(&self, seconds: u64) -> Answer<()>;
}

/// What [`Today`] asks of the vault process as it is on this base.
pub trait Process {
    /// Whether a vault process runs. Asking starts none.
    fn runs(&self) -> bool;
    /// Whether it holds this key open. A connect: asked only where one runs.
    fn holds_open(&self, key: &str) -> bool;
    /// Ends it: every key is locked. false: none ran.
    fn stop(&self) -> bool;
}

impl Process for crate::vaultd::VaultClient {
    fn runs(&self) -> bool {
        self.is_running()
    }
    fn holds_open(&self, key: &str) -> bool {
        self.is_unlocked(key)
    }
    fn stop(&self) -> bool {
        crate::vaultd::VaultClient::stop(self)
    }
}

/// THE PORT AS THE VAULT ON THIS BASE CAN ANSWER IT: no password, "locked"
/// meaning the process does not run or does not hold the signing key
/// open, the idle time from `$CLPSI_VAULT_IDLE`. A STAND-IN for the
/// gate's functions, in the one place they will take.
pub struct Today<P: Process> {
    pub process: P,
    /// The signing key of who is signed in.
    pub key: Option<String>,
    /// `$CLPSI_VAULT_IDLE`, as this shell has it.
    pub idle_env: Option<String>,
}

impl<P: Process> Today<P> {
    fn idle_of_env(&self) -> Option<u64> {
        self.idle_env.as_deref().and_then(|s| s.parse().ok())
    }
}

impl<P: Process> VaultPort for Today<P> {
    fn status(&self) -> Answer<VaultStatus> {
        // (A STOPPED VAULT IS ASKED NOTHING: asking connects, and a connect starts one.)
        let open = self.process.runs()
            && self
                .key
                .as_deref()
                .is_some_and(|key| self.process.holds_open(key));
        Ok(VaultStatus {
            has_password: false,
            locked: !open,
            // (What the vault itself does with a value that is no number: 900. `vaultd.rs`.)
            idle_seconds: self.idle_of_env().unwrap_or(900),
            seconds_left: None,
            wrong_tries: 0,
        })
    }
    fn lock_now(&self) -> Answer<()> {
        self.process.stop();
        Ok(())
    }
    fn unlock_vault(&self, _password: &str) -> Answer<()> {
        not_yet(super::NO_LOCK)
    }
    fn set_password(&self, _old: &str, _new: &str) -> Answer<()> {
        not_yet(super::NO_LOCK)
    }
    fn set_idle(&self, _seconds: u64) -> Answer<()> {
        not_yet("choosing this here. How long the vault stays open is $CLPSI_VAULT_IDLE (seconds), read when the vault starts")
    }
}

pub struct Real<V: VaultPort> {
    pub home: Home,
    pub kept: Kept,
    pub vault: V,
    /// Whether `vault` is the vault with its lock (3A). false: [`Today`].
    pub gated: bool,
    /// Where the idle time comes from, where it is not the person's setting.
    pub idle_from: Option<String>,
    /// Signs this terminal out, as `clpsi logout` does.
    pub sign_out: fn(&Home) -> anyhow::Result<()>,
    pub now: (i64, i32),
}

/// This terminal's hooks, as they are today.
pub type Here = Real<Today<crate::vaultd::VaultClient>>;

impl Here {
    /// This terminal's hooks, for a home.
    pub fn here(home: &Home) -> Self {
        let kept = Kept::load(home);
        let idle_env = std::env::var("CLPSI_VAULT_IDLE").ok();
        let from_env = idle_env
            .as_deref()
            .is_some_and(|s| s.parse::<u64>().is_ok());
        let now = chrono::Local::now();
        Real {
            vault: Today {
                process: crate::vaultd::VaultClient::new(home),
                key: kept.key.clone(),
                idle_env,
            },
            gated: false,
            idle_from: Some(if from_env {
                "$CLPSI_VAULT_IDLE".into()
            } else {
                "clpsi's own choice (15 min)".into()
            }),
            sign_out: crate::sign_out_here,
            now: (now.timestamp_millis(), now.offset().local_minus_utc() / 60),
            kept,
            home: home.clone(),
        }
    }
}

const RECORD: &str = "your account's settings here. This terminal has not been given the key to your settings: change them in Home, in a browser";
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
        Ok(Vault {
            key: self.kept.key.clone(),
            status: self.vault.status()?,
            gated: self.gated,
            idle_from: self.idle_from.clone(),
        })
    }
    fn vault_lock(&mut self) -> Answer<String> {
        let was_locked = self.vault.status()?.locked;
        self.vault.lock_now()?;
        Ok(if was_locked {
            "It was locked already.".into()
        } else {
            "Locked.".into()
        })
    }
    fn vault_unlock(&mut self, password: &str) -> Answer<()> {
        self.vault.unlock_vault(password)
    }
    fn set_vault_password(&mut self, old: &str, new: &str) -> Answer<()> {
        self.vault.set_password(old, new)
    }
    fn set_vault_idle(&mut self, seconds: u64) -> Answer<()> {
        self.vault.set_idle(seconds)
    }
    fn sign_out(&mut self) -> Answer<()> {
        (self.sign_out)(&self.home).map_err(|e| Fault::Said(format!("{e:#}")))?;
        // (Signing out may have asked the vault about the key it forgets: locked after, not before.)
        self.vault.lock_now()?;
        self.kept = Kept::load(&self.home);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// The vault process as it is on this base, played.
    #[derive(Default)]
    struct Played {
        runs: Cell<bool>,
        open: bool,
        asked_while_stopped: Cell<bool>,
    }
    impl Process for &Played {
        fn runs(&self) -> bool {
            self.runs.get()
        }
        fn holds_open(&self, _key: &str) -> bool {
            if !self.runs.get() {
                self.asked_while_stopped.set(true);
            }
            self.open
        }
        fn stop(&self) -> bool {
            self.runs.replace(false)
        }
    }
    fn today<'a>(played: &'a Played, idle_env: Option<&str>) -> Today<&'a Played> {
        Today {
            process: played,
            key: Some("alice".into()),
            idle_env: idle_env.map(str::to_string),
        }
    }

    /// The vault with its lock (3A), played: what the gate's functions will answer.
    struct Gate {
        status: RefCell<VaultStatus>,
        calls: RefCell<Vec<String>>,
    }
    impl VaultPort for &Gate {
        fn status(&self) -> Answer<VaultStatus> {
            Ok(self.status.borrow().clone())
        }
        fn lock_now(&self) -> Answer<()> {
            self.calls.borrow_mut().push("lock_now".into());
            self.status.borrow_mut().locked = true;
            Ok(())
        }
        fn unlock_vault(&self, password: &str) -> Answer<()> {
            self.calls
                .borrow_mut()
                .push(format!("unlock_vault {password}"));
            Ok(())
        }
        fn set_password(&self, old: &str, new: &str) -> Answer<()> {
            self.calls
                .borrow_mut()
                .push(format!("set_password {old:?} {new:?}"));
            Ok(())
        }
        fn set_idle(&self, seconds: u64) -> Answer<()> {
            self.calls.borrow_mut().push(format!("set_idle {seconds}"));
            Ok(())
        }
    }

    fn scratch(name: &str) -> Home {
        // (Not made here: only the test that writes a list makes it.)
        Home(std::env::temp_dir().join(format!("clpsi-settings-{name}-{}", std::process::id())))
    }
    fn real<V: VaultPort>(home: &Home, vault: V) -> Real<V> {
        Real {
            home: home.clone(),
            kept: Kept {
                api: Some("https://psinet.example:8443".into()),
                chain: Some("AB12".into()),
                user: Some("alice".into()),
                key: Some("alice".into()),
                ..Kept::default()
            },
            vault,
            gated: false,
            idle_from: None,
            sign_out: |_| Ok(()),
            now: (1_000, 0),
        }
    }

    // FAULT CAUGHT: LOOKING AT THE VAULT SCREEN STARTS A VAULT PROCESS.
    // `VaultClient::is_unlocked` connects, and a connect to a vault that
    // does not run starts one: a screen that only reports would leave a
    // process behind each time. A stopped vault is asked nothing, and
    // what it "would say" is not reported: it is locked.
    // Shown failing: with `self.process.runs() &&` dropped in `Today::status`.
    #[test]
    fn the_vault_screen_asks_a_stopped_vault_nothing() {
        let played = Played {
            open: true,
            ..Played::default()
        };
        let status = today(&played, None).status().unwrap();
        assert!(
            !played.asked_while_stopped.get(),
            "a stopped vault was asked, which starts it"
        );
        assert!(status.locked);
        played.runs.set(true);
        assert!(!today(&played, None).status().unwrap().locked);
    }

    // FAULT CAUGHT: "Lock now" saying it locked where it was locked
    // already, or the screen after it still saying unlocked.
    // Shown failing: with `if was_locked` made `if !was_locked`.
    #[test]
    fn lock_locks_and_says_which_it_was() {
        let played = Played {
            open: true,
            ..Played::default()
        };
        played.runs.set(true);
        let mut hooks = real(&scratch("lock"), today(&played, None));
        assert_eq!(hooks.vault_lock().unwrap(), "Locked.");
        assert!(hooks.vault().unwrap().status.locked);
        assert_eq!(hooks.vault_lock().unwrap(), "It was locked already.");
    }

    // FAULT CAUGHT: TODAY'S STAND-IN PRETENDING TO BE THE LOCK: a password
    // "set" or an unlock "done" that went nowhere, a password said to
    // exist, or a value of $CLPSI_VAULT_IDLE that is no number shown as if
    // the vault would take it (it falls to 900: `vaultd.rs`).
    // Shown failing: with `Today::unlock_vault` answering `Ok(())`.
    #[test]
    fn todays_vault_has_no_password_and_says_so() {
        let played = Played::default();
        let port = today(&played, Some("120"));
        let status = port.status().unwrap();
        assert_eq!(
            (
                status.has_password,
                status.idle_seconds,
                status.seconds_left,
                status.wrong_tries
            ),
            (false, 120, None, 0)
        );
        assert_eq!(
            today(&played, Some("soon")).status().unwrap().idle_seconds,
            900
        );
        assert_eq!(today(&played, None).status().unwrap().idle_seconds, 900);
        for refused in [
            port.unlock_vault("x").err(),
            port.set_password("", "x").err(),
            port.set_idle(60).err(),
        ] {
            assert!(refused.is_some_and(|fault| fault.is_not_yet()));
        }
    }

    // FAULT CAUGHT: THE HOOKS NOT REACHING THE GATE'S FUNCTIONS, or
    // reaching the wrong one, when they land: the old and the new
    // password crossed, the status rewritten on the way, a sign-out that
    // leaves the vault unlocked. Against a played port of 3A's shape.
    // Shown failing: with `set_password(new, old)` in `set_vault_password`.
    #[test]
    fn the_hooks_are_the_ports_five_functions() {
        let gate = Gate {
            status: RefCell::new(VaultStatus {
                has_password: true,
                locked: false,
                idle_seconds: 300,
                seconds_left: Some(71),
                wrong_tries: 2,
            }),
            calls: RefCell::new(Vec::new()),
        };
        let mut hooks = real(&scratch("gate"), &gate);
        hooks.gated = true;
        let vault = hooks.vault().unwrap();
        assert_eq!(vault.status, gate.status.borrow().clone());
        assert!(vault.gated && vault.idle_from.is_none());
        hooks.vault_unlock("pw").unwrap();
        hooks.set_vault_password("old one", "new one").unwrap();
        hooks.set_vault_idle(600).unwrap();
        hooks.sign_out().unwrap();
        assert_eq!(
            *gate.calls.borrow(),
            [
                "unlock_vault pw",
                "set_password \"old one\" \"new one\"",
                "set_idle 600",
                "lock_now"
            ]
        );
        assert!(hooks.vault().unwrap().status.locked);
    }

    // FAULT CAUGHT: the screen's list being another list than the one
    // clpsi enforces (`outside::List`, which `driver.rs` asks before a
    // request): a host removed here that an app may still contact, or the
    // wrong line removed where two differ only in `via`. Shown failing:
    // with `via` given as `app` to `list.set` in `outside_remove`.
    #[test]
    fn the_outside_list_is_the_one_clpsi_enforces() {
        let home = scratch("outside");
        let played = Played::default();
        let mut hooks = real(&home, today(&played, None));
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
        let played = Played::default();
        let mut hooks = real(&home, today(&played, None));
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
