//! `clpsi settings`: HOME'S SETTINGS, FROM A COMMAND LINE. The first piece:
//! the appearance.
//!
//! What a person chooses in Home's Settings is kept for the account in ONE
//! FILE of the account's own files, `apps/home/preferences`, which the
//! account's vault sealed: the document of
//! [`psibase_client_plugin::settings`]. Home's page reads and writes the
//! file through Home's client plugin (`settings_read`, `settings_write`)
//! and has the vault seal and open it as the app `home`. This command does
//! the same from a terminal, as the host's own shell: it asks Home's plugin
//! as Home's own view, and has the vault seal and open through the one
//! door a shell has ([`AppSealCall::of_the_shell`]: the dock's app, and no
//! other's).
//!
//! THE RULES:
//!   - `clpsi settings` WRITES NOTHING. Only the person's own
//!     `clpsi settings appearance <word>` writes, and then one member of
//!     the document and its `at`: every other byte is put back as it was
//!     found ([`Document::with`]), the members this build does not know
//!     among them.
//!   - NO DEFAULT IS SHOWN AS IF IT WERE THE PERSON'S. Where nothing was
//!     chosen, that is said. Where the file cannot be read (the vault is
//!     locked, or was never handed this account's secret), THAT is said,
//!     and no appearance is.
//!   - WHAT IS THERE IS NOT WRITTEN OVER UNREAD. A file that does not open,
//!     or that is not the document Home writes, is said so and left.

use crate::appkeys;
use crate::driver::{Driver, NO_LIMIT};
use crate::vaultd::VaultClient;
use psibase_broker::broker::{AppSealCall, DOCK_APP};
use psibase_client_plugin::envelope::{view_address, ERROR};
use psibase_client_plugin::failure_parts;
use psibase_client_plugin::settings::Document;
use psibase_vault::sealing::fault;

/// Home: the app whose plugin keeps the file, and the app the shell has
/// data sealed as.
const HOME: &str = DOCK_APP;
// (Home's plugin's own names, `home_client_api::{SETTINGS_FILE, NO_FOLDER}` and its two methods:
// that crate is in the packages' workspace, which this one does not depend on.)
/// The file's name in Home's folder, and the name its bytes are sealed under.
const FILE: &str = "preferences";
const READ: &str = "settings_read";
const WRITE: &str = "settings_write";
/// How Home's plugin begins its refusal of a write for an account that
/// lets Home keep no files.
const NO_FOLDER: &str = "no-folder: ";

/// The member of the document.
const APPEARANCE: &str = "appearance";
/// What it is, as Home writes it.
pub const APPEARANCES: [&str; 3] = ["dark", "auto", "light"];

// WHAT A PERSON READS.
/// A command of nobody's (as `clpsi outside` and `clpsi background` say it).
pub const NOBODY: &str = "sign in first: the settings are an account's on a network";
const KEPT: &str = "kept in your Files, readable only by you";
const NOT_CHOSEN: &str = "appearance: not chosen yet";
const NOT_KEPT_YET: &str = "once chosen, it is kept in your Files, readable only by you";
const DOES_NOT_OPEN: &str = "what your Files keep as Home's settings does not open for this account: it was changed, or it is another account's. It is left as it is: nothing is shown and nothing is written";
const NOT_THE_FORM: &str = "what your Files keep as Home's settings is not what Home writes. It is left as it is: nothing is shown and nothing is written";
const NO_PLACE: &str = "not changed: Home has no folder in your Files to keep it in. Allow Home its folder again in Files, under Apps, then choose again";

/// Who is signed in, and where.
pub struct Who {
    /// The account; empty: nobody is signed in.
    pub user: String,
    /// The node's address, as it was given.
    pub api: String,
    /// The network's id.
    pub chain: String,
}

impl Who {
    /// As `clpsi login` says it.
    fn line(&self) -> String {
        format!(
            "signed in as {} on {} (network {}…)",
            self.user,
            self.api,
            &self.chain[..self.chain.len().min(16)]
        )
    }
}

/// What the command says: the lines it prints, and, where it could not do
/// what was asked, why (the command fails with that, after the lines).
#[derive(Debug, PartialEq, Eq)]
pub struct Said {
    pub lines: Vec<String>,
    pub failed: Option<String>,
}

/// WHAT IS REFUSED BEFORE ANYTHING IS OPENED OR ASKED: a word that is no
/// appearance, and a command of nobody's. Else the appearance to choose,
/// as Home writes it (none: the command only shows).
pub fn accepted(user: &str, word: Option<&str>) -> Result<Option<&'static str>, String> {
    let change = match word {
        None => None,
        Some(word) => Some(
            APPEARANCES
                .into_iter()
                .find(|known| known.eq_ignore_ascii_case(word))
                .ok_or_else(|| format!("`{word}` is not an appearance: dark, auto or light"))?,
        ),
    };
    if user.is_empty() {
        return Err(NOBODY.to_string());
    }
    Ok(change)
}

/// THE COMMAND: who is signed in, the appearance the account's file says
/// (chosen now, where `word` is given), and where it is kept. `now_ms`:
/// the clock, for a change's `at`.
pub async fn run(
    driver: &mut Driver,
    vault: &VaultClient,
    who: &Who,
    word: Option<&str>,
    now_ms: u64,
) -> Said {
    let change = match accepted(&who.user, word) {
        Ok(change) => change,
        Err(why) => {
            return Said {
                lines: Vec::new(),
                failed: Some(why),
            }
        }
    };
    let mut lines = vec![who.line()];
    let failed = match appearance(driver, vault, &who.user, change, now_ms).await {
        Ok(more) => {
            lines.extend(more);
            None
        }
        Err(why) => Some(why),
    };
    Said { lines, failed }
}

/// The lines about the appearance, or why there are none.
async fn appearance(
    driver: &mut Driver,
    vault: &VaultClient,
    user: &str,
    change: Option<&'static str>,
    now_ms: u64,
) -> Result<Vec<String>, String> {
    join(driver).map_err(|error| format!("{error:#}"))?;
    let kept: Option<Vec<u8>> = psio::from_pssz(&asked(driver, READ, psio::to_pssz(&())).await?)
        .map_err(|e| format!("Home's plugin answered what is no file: {e}"))?;
    let document = match kept {
        None => None,
        Some(sealed) => {
            let plain = vaulted(vault, user, true, sealed)?;
            Some(Document::read(&plain).map_err(|why| not_the_form(&why.to_string()))?)
        }
    };
    let was = match &document {
        None => None,
        Some(document) => match (document.value(APPEARANCE), document.string(APPEARANCE)) {
            (None, _) => None,
            (Some(_), Some(word)) => Some(word),
            (Some(_), None) => return Err(not_the_form("its `appearance` is no string")),
        },
    };
    let to = match change {
        // (Chosen already: nothing is written, as the page writes nothing for a change that
        // changes nothing.)
        Some(to) if was.as_deref() != Some(to) => to,
        _ => return Ok(shown(was.as_deref())),
    };
    let next = document
        .unwrap_or_default()
        .with(APPEARANCE, &Document::json_string(to), now_ms)
        .map_err(|why| why.to_string())?;
    let sealed = vaulted(vault, user, false, next.bytes().to_vec())?;
    asked(driver, WRITE, psio::to_pssz(&(sealed,))).await?;
    Ok(shown(Some(to)))
}

/// The appearance and where it is kept.
fn shown(appearance: Option<&str>) -> Vec<String> {
    match appearance {
        None => vec![NOT_CHOSEN.to_string(), NOT_KEPT_YET.to_string()],
        Some(word) => vec![format!("appearance: {}", named(word)), KEPT.to_string()],
    }
}

/// An appearance as Home's Settings names it: Dark, Auto, Light. What the
/// file says that is none of the three (a later Home's, perhaps) is shown
/// as it is kept.
fn named(word: &str) -> String {
    match word.chars().next() {
        Some(first) if APPEARANCES.contains(&word) => {
            format!("{}{}", first.to_ascii_uppercase(), &word[1..])
        }
        _ => format!("{word} (as it is kept: none of Dark, Auto and Light)"),
    }
}

/// The file is there and is not Home's document: said to the person, and
/// what is wrong with it to whoever reads the log.
fn not_the_form(why: &str) -> String {
    crate::dev_log(&format!("settings: {why}"));
    NOT_THE_FORM.to_string()
}

/// Home's client plugin under the driver's broker (started now, unless
/// another module's call started it), with this run standing in for Home's
/// view: the requests below are the ones that view makes.
fn join(driver: &mut Driver) -> anyhow::Result<()> {
    if !driver.broker.has(HOME) {
        let running = driver.apps.plugin(HOME)?.start()?;
        driver.broker.add_plugin(HOME, Box::new(running));
    }
    driver.stand_in(HOME);
    driver.settle();
    Ok(())
}

/// One request to Home's plugin, AS HOME'S OWN VIEW (the plugin answers
/// its settings to no other caller), and its answer: the packed result, or
/// the refusal in a person's words.
async fn asked(driver: &mut Driver, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
    let id = driver
        .broker
        .request_as(&view_address(HOME), HOME, method, body);
    loop {
        driver.settle();
        for message in driver.broker.take_outside() {
            if message.in_reply_to != Some(id) {
                continue;
            }
            if message.method != ERROR {
                return Ok(message.body);
            }
            let refusal = psio::from_pssz::<String>(&message.body)
                .unwrap_or_else(|_| "Home's plugin failed".to_string());
            return Err(match refusal.strip_prefix(NO_FOLDER) {
                Some(_) => NO_PLACE.to_string(),
                // (A refusal of one of the contract's kinds, as a transaction's that found no
                // fuel: the sentence without its kind.)
                None => failure_parts(&refusal).1.to_string(),
            });
        }
        // (Until something comes, or a time somebody set: the wait has no clock of its own.)
        driver.step(NO_LIMIT).await;
    }
}

/// THE VAULT, THROUGH THE SHELL'S ONE DOOR: `data` sealed, or what was
/// sealed opened, as the dock's app and under the name of its settings.
/// A vault that cannot says why in the sentences clpsi has for it.
fn vaulted(vault: &VaultClient, user: &str, open: bool, data: Vec<u8>) -> Result<Vec<u8>, String> {
    let call = AppSealCall::of_the_shell(user, HOME, open, FILE, data)
        .map_err(|why| failure_parts(&why).1.to_string())?;
    vault.app_sealed(&call).map_err(|error| {
        let error = format!("{error:#}");
        if open && (error.starts_with(fault::NOT_THIS) || error.starts_with(fault::BAD)) {
            return DOES_NOT_OPEN.to_string();
        }
        failure_parts(&appkeys::refusal(user, &error)).1.to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Home;
    use crate::driver::tests::{a_driver_at, OwnHome};
    use psibase_broker::broker::ModuleIo;
    use psibase_client_plugin::envelope::{Envelope, OK};
    use std::cell::RefCell;
    use std::rc::Rc;

    /// HOME'S CLIENT PLUGIN, PLAYED: the two methods of its settings, as
    /// packages/user/Home/client-plugin answers them. It holds the file's
    /// bytes, answers Home's own view and nobody else (as that plugin
    /// does), and writes down every request it is delivered.
    #[derive(Clone, Default)]
    struct PlayedHome {
        file: Rc<RefCell<Option<Vec<u8>>>>,
        /// Each request: who asked, and what.
        asked: Rc<RefCell<Vec<String>>>,
        /// What a write is answered with, where it is not done.
        refuses: Rc<RefCell<Option<String>>>,
    }

    impl PlayedHome {
        fn keeps(&self, bytes: Vec<u8>) {
            *self.file.borrow_mut() = Some(bytes);
        }
        fn file(&self) -> Option<Vec<u8>> {
            self.file.borrow().clone()
        }
        fn asked(&self) -> Vec<String> {
            self.asked.borrow().clone()
        }
        fn refuses_a_write(&self, why: &str) {
            *self.refuses.borrow_mut() = Some(why.to_string());
        }
    }

    impl ModuleIo for PlayedHome {
        fn deliver(&mut self, envelope: &Envelope) -> anyhow::Result<Vec<Envelope>> {
            let method = envelope.method.as_str();
            if envelope.in_reply_to.is_some() || ![READ, WRITE].contains(&method) {
                return Ok(Vec::new());
            }
            self.asked
                .borrow_mut()
                .push(format!("{} {method}", envelope.from));
            let answer = |method: &str, body: Vec<u8>| Envelope {
                instance: envelope.instance,
                in_reply_to: Some(envelope.request),
                method: method.to_string(),
                body,
                ..Envelope::default()
            };
            let refused = |why: &str| answer(ERROR, psio::to_pssz(&why.to_string()));
            if envelope.from != view_address(HOME) {
                return Ok(vec![refused("this is for the dock's own page")]);
            }
            if method == READ {
                return Ok(vec![answer(OK, psio::to_pssz(&self.file()))]);
            }
            if let Some(why) = self.refuses.borrow().as_deref() {
                return Ok(vec![refused(why)]);
            }
            let (bytes,): (Vec<u8>,) = psio::from_pssz(&envelope.body)?;
            self.keeps(bytes);
            Ok(vec![answer(OK, psio::to_pssz(&()))])
        }
    }

    /// A terminal of `user` (empty: nobody's) with Home's plugin played,
    /// and a vault of the test's own: unlocked, and holding nothing of the
    /// account yet.
    struct Scene {
        driver: Driver,
        vault: VaultClient,
        home: PlayedHome,
        user: String,
        _dir: OwnHome,
    }

    fn scene(name: &str, user: &str) -> Scene {
        let dir =
            std::env::temp_dir().join(format!("clpsi-settings-test-{}-{name}", std::process::id()));
        let (mut driver, _shop, own) = a_driver_at(dir.clone(), false, user, "shop");
        let home = PlayedHome::default();
        assert!(driver.broker.add_plugin(HOME, Box::new(home.clone())));
        driver.settle();
        Scene {
            driver,
            vault: VaultClient::of_a_test(&Home(dir)),
            home,
            user: user.to_string(),
            _dir: own,
        }
    }

    /// Alice's terminal, whose vault was handed her secret at a sign-in
    /// through the browser: it seals and opens what is hers.
    fn alices(name: &str) -> Scene {
        use p256::pkcs8::EncodePrivateKey;
        let scene = scene(name, "alice");
        let key = p256::SecretKey::from_slice(&[7; 32])
            .unwrap()
            .to_pkcs8_pem(p256::pkcs8::LineEnding::LF)
            .unwrap()
            .to_string();
        let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let handed = format!(
            r#"{{"chain":"{}","account":"{}","secret":"{}"}}"#,
            hex(&[0xc4; 32]),
            psibase::AccountNumber::from_exact("alice").unwrap().value,
            hex(&[1; 32])
        );
        scene
            .vault
            .take_in("alice", &key, "a passphrase", &handed)
            .unwrap();
        scene
    }

    impl Scene {
        /// The command, with `word` after `clpsi settings appearance`
        /// (none: `clpsi settings`). It ends without a network: the played
        /// plugin answers at once.
        async fn says(&mut self, word: Option<&str>, now_ms: u64) -> Said {
            let who = Who {
                user: self.user.clone(),
                api: "https://node.example/".to_string(),
                chain: "0123456789abcdef".repeat(4),
            };
            let limit = std::time::Duration::from_secs(60);
            tokio::time::timeout(
                limit,
                run(&mut self.driver, &self.vault, &who, word, now_ms),
            )
            .await
            .expect("the command ends")
        }
        /// `data` as the vault seals it for the dock's app under `name`.
        fn sealed_as(&self, name: &str, data: &str) -> Vec<u8> {
            let call = AppSealCall::of_the_shell("alice", "home", false, name, data.into());
            self.vault.app_sealed(&call.unwrap()).unwrap()
        }
        /// Home's plugin keeps `document`, sealed as the dock's settings.
        fn keeps(&self, document: &str) {
            self.home.keeps(self.sealed_as("preferences", document));
        }
        /// What the file Home's plugin keeps opens to, as the dock's settings.
        fn kept(&self) -> Result<String, String> {
            let sealed = self.home.file().ok_or("no file")?;
            let call = AppSealCall::of_the_shell("alice", "home", true, "preferences", sealed)?;
            let plain = self.vault.app_sealed(&call).map_err(|e| format!("{e:#}"))?;
            String::from_utf8(plain).map_err(|e| e.to_string())
        }
    }

    const WHO: &str = "signed in as alice on https://node.example/ (network 0123456789abcdef…)";
    /// What Home's plugin was asked, and by whom: one read, as Home's own view, a number of times.
    fn read(times: usize) -> Vec<String> {
        vec!["home/view settings_read".to_string(); times]
    }
    /// One read and then one write, each as Home's own view.
    fn read_then_written() -> Vec<String> {
        vec![
            "home/view settings_read".to_string(),
            "home/view settings_write".to_string(),
        ]
    }
    const CLOCK: u64 = 1_766_361_600_000;
    const LATER: u64 = 1_766_361_660_000;
    /// A document as a page wrote it at CLOCK, with a member no reader here knows.
    const DARK: &str =
        r#"{"v":1,"at":1766361600000,"values":{"appearance":"dark","x-later":{"n":[1,2]}}}"#;

    fn said(lines: &[&str], failed: Option<&str>) -> Said {
        Said {
            lines: lines.iter().map(|line| line.to_string()).collect(),
            failed: failed.map(str::to_string),
        }
    }

    #[tokio::test]
    async fn the_appearance_shown_is_the_one_kept_and_nothing_is_written() {
        let mut alice = alices("shown");
        alice.keeps(DARK);
        assert_eq!(
            alice.says(None, LATER).await,
            said(&[WHO, "appearance: Dark", KEPT], None)
        );
        assert_eq!(alice.home.asked(), read(1));
    }

    #[tokio::test]
    async fn where_nothing_was_chosen_that_is_said_and_no_default_is_shown() {
        // No file yet.
        let mut alice = alices("none");
        assert_eq!(
            alice.says(None, LATER).await,
            said(&[WHO, NOT_CHOSEN, NOT_KEPT_YET], None)
        );
        // A file in which other things were chosen, and no appearance.
        alice.keeps(r#"{"v":1,"at":1766361600000,"values":{"favourites":["tokens"]}}"#);
        assert_eq!(
            alice.says(None, LATER).await,
            said(&[WHO, NOT_CHOSEN, NOT_KEPT_YET], None)
        );
    }

    #[tokio::test]
    async fn a_change_writes_the_one_member_and_the_moment_and_nothing_else() {
        let mut alice = alices("change");
        alice.keeps(DARK);
        let light = alice.says(Some("LIGHT"), LATER).await;
        // One read and one write, each as Home's own view.
        assert_eq!(alice.home.asked(), read_then_written());
        // What was written opens as the dock's settings, and is the document that was there with the one
        // member in lower case and the moment: the member nobody here knows is as it was.
        assert_eq!(
            alice.kept().as_deref(),
            Ok(
                r#"{"v":1,"at":1766361660000,"values":{"appearance":"light","x-later":{"n":[1,2]}}}"#
            )
        );
        assert_eq!(light, said(&[WHO, "appearance: Light", KEPT], None));
    }

    #[tokio::test]
    async fn the_first_choice_of_an_account_with_no_file_makes_the_document() {
        let mut alice = alices("first");
        alice.says(Some("dark"), CLOCK).await;
        // (As `openSettings` writes a first choice.)
        assert_eq!(
            alice.kept().as_deref(),
            Ok(r#"{"v":1,"at":1766361600000,"values":{"appearance":"dark"}}"#)
        );
    }

    #[tokio::test]
    async fn the_appearance_that_is_kept_already_is_not_written_again() {
        let mut alice = alices("again");
        alice.keeps(DARK);
        let again = alice.says(Some("Dark"), LATER).await;
        assert_eq!((again.failed, alice.home.asked()), (None, read(1)));
    }

    #[tokio::test]
    async fn a_word_that_is_no_appearance_and_a_command_of_nobodys_ask_nothing() {
        let mut alice = alices("word");
        alice.keeps(DARK);
        let purple = alice.says(Some("purple"), LATER).await;
        assert_eq!(
            (purple, alice.home.asked()),
            (
                said(
                    &[],
                    Some("`purple` is not an appearance: dark, auto or light")
                ),
                Vec::<String>::new()
            )
        );
        let mut nobody = scene("nobody", "");
        let refused = nobody.says(Some("dark"), LATER).await;
        assert_eq!(
            (refused, nobody.home.asked()),
            (said(&[], Some(NOBODY)), Vec::<String>::new())
        );
    }

    #[tokio::test]
    async fn a_vault_that_cannot_open_the_settings_says_which_and_no_appearance_is_shown_or_written(
    ) {
        // Locked: `clpsi settings` shows no appearance, and a choice is not written.
        let mut alice = alices("locked");
        alice.keeps(DARK);
        alice.vault.lock_now().unwrap();
        assert_eq!(
            (alice.says(None, LATER).await, alice.home.asked()),
            (said(&[WHO], Some(crate::lock::LOCKED)), read(1))
        );
        assert_eq!(
            (alice.says(Some("light"), LATER).await, alice.home.asked()),
            (said(&[WHO], Some(crate::lock::LOCKED)), read(2))
        );
        // A vault that was never handed the account's secret (the sign-in was with a key's file).
        let mut by_file = scene("by-file", "alice");
        by_file.home.keeps(b"sealed where the secret is".to_vec());
        let not_held = "this terminal's vault does not hold the key roots of alice: they are kept in its memory only, from a sign-in through the browser until the vault stops. Sign in through the browser again (`clpsi`, then Sign in with the browser)";
        assert_eq!(
            (
                by_file.says(Some("light"), LATER).await,
                by_file.home.asked()
            ),
            (said(&[WHO], Some(not_held)), read(1))
        );
    }

    #[tokio::test]
    async fn settings_that_do_not_open_or_are_not_homes_document_are_said_so_and_left() {
        let mut alice = alices("left");
        // What Home's plugin was asked since the test began, and whether the file is still what it was.
        let left =
            |alice: &Scene, was: &Option<Vec<u8>>| (alice.home.asked(), alice.home.file() == *was);
        let only_read = |times: usize| (read(times), true);
        // Sealed for the dock under another name: it does not open as its settings.
        alice.home.keeps(alice.sealed_as("another", DARK));
        let was = alice.home.file();
        assert_eq!(
            (alice.says(Some("light"), LATER).await, left(&alice, &was)),
            (said(&[WHO], Some(DOES_NOT_OPEN)), only_read(1))
        );
        // Not sealed data at all.
        alice.home.keeps(b"not sealed".to_vec());
        let was = alice.home.file();
        assert_eq!(
            (alice.says(Some("light"), LATER).await, left(&alice, &was)),
            (said(&[WHO], Some(DOES_NOT_OPEN)), only_read(2))
        );
        // It opens, and is a later version's document.
        alice.keeps(r#"{"v":2,"at":1766361600000,"values":{"appearance":"dark"}}"#);
        let was = alice.home.file();
        assert_eq!(
            (alice.says(Some("light"), LATER).await, left(&alice, &was)),
            (said(&[WHO], Some(NOT_THE_FORM)), only_read(3))
        );
        // It is the document, and its appearance is no word.
        alice.keeps(r#"{"v":1,"at":1766361600000,"values":{"appearance":3}}"#);
        let was = alice.home.file();
        assert_eq!(
            (alice.says(Some("light"), LATER).await, left(&alice, &was)),
            (said(&[WHO], Some(NOT_THE_FORM)), only_read(4))
        );
    }

    #[tokio::test]
    async fn what_homes_plugin_refuses_is_said_in_a_persons_words() {
        // The account lets Home keep no files (Home's plugin's own refusal of the write).
        let mut alice = alices("refused");
        alice.keeps(DARK);
        alice.home.refuses_a_write(
            "no-folder: the dock keeps no files for this account: its settings stay on this device",
        );
        assert_eq!(
            alice.says(Some("light"), LATER).await,
            said(&[WHO], Some(NO_PLACE))
        );
        // No fuel for the write's transaction (the terminal's own sentence for it, as the plugin is told it).
        alice.home.refuses_a_write("out-of-fuel: alice is out of fuel: the network bills every transaction, and nothing is left to pay for this one");
        assert_eq!(
            alice.says(Some("light"), LATER).await,
            said(&[WHO], Some("alice is out of fuel: the network bills every transaction, and nothing is left to pay for this one"))
        );
    }

    #[tokio::test]
    async fn an_appearance_kept_that_is_none_of_the_three_is_shown_as_it_is_kept() {
        let mut alice = alices("sepia");
        alice.keeps(r#"{"v":1,"at":1766361600000,"values":{"appearance":"sepia"}}"#);
        assert_eq!(
            alice.says(None, LATER).await,
            said(
                &[
                    WHO,
                    "appearance: sepia (as it is kept: none of Dark, Auto and Light)",
                    KEPT
                ],
                None
            )
        );
    }
}
