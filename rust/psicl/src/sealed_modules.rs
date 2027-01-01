//! A plugin's `sealed_run` and `sealed_run_shared`, answered by psicl:
//! what the browser's Supervisor does in
//! packages/user/Supervisor/ui/src/host/sealed-run.ts, here. The words a
//! plugin is told are that file's, word for word.
//!
//! Safety: a plugin's sealed module is a file of the plugin's own app's
//! site, by the broker's stamp for the app, or a file of another
//! package's site that the plugin names by the hash of its bytes: such a
//! file is handed on only if what was fetched has that hash. The vault
//! process is told the asking app and the hash of the bytes: the app is
//! in the key, so one app's plugin opens nothing another app sealed, and
//! the vault process checks the hash against the bytes itself
//! ([`crate::sealed_run`]). A library the module calls is fetched from
//! the package the module's import names, and handed on by the same rule.

use crate::apps::Apps;
use crate::sealed_run::{library_named, reason, Asked, Library, Said};
use crate::vaultd::VaultClient;
use psibase_broker::broker::{HostCall, SEALED_RUN_SHARED};
use psibase_client_plugin::host::{api::args, SealedAnswer};
use psibase_client_plugin::{failure, kind};
use psibase_vault::sealed_run::{MAX_LIBRARIES, MAX_MODULE};
use sha2::{Digest, Sha256};

/// MIRRORED: sealed-run.ts `sealedModulePath`.
pub fn sealed_module_path(module: &str) -> String {
    format!("client/sealed/{module}.wasm")
}

struct Named {
    call: String,
    module: String,
    package: Option<String>,
}

impl Named {
    fn module(&self) -> String {
        match &self.package {
            Some(package) => format!("{package}'s {}", self.module),
            None => self.module.clone(),
        }
    }
}

struct Fetched {
    hash: [u8; 32],
    bytes: Vec<u8>,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn not_there(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<crate::node::FileRefused>()
        .is_some_and(crate::node::FileRefused::not_there)
        || error
            .downcast_ref::<std::io::Error>()
            .is_some_and(|error| error.kind() == std::io::ErrorKind::NotFound)
}

fn of(apps: &Apps, site: &str, module: &str) -> Result<Fetched, String> {
    let path = sealed_module_path(module);
    let bytes = apps.bytes(site, &path).map_err(|error| {
        failure(
            kind::HOST,
            match not_there(&error) {
                true => format!(
                    "sealed_run: {site} has no sealed module {module} on its site (/{path})"
                ),
                false => format!(
                    "sealed_run: {site}'s sealed module {module} could not be fetched: {error:#}"
                ),
            },
        )
    })?;
    if bytes.len() > MAX_MODULE {
        return Err(failure(
            kind::HOST,
            format!("sealed_run: a sealed module is at most {MAX_MODULE} bytes"),
        ));
    }
    Ok(Fetched {
        hash: Sha256::digest(&bytes).into(),
        bytes,
    })
}

/// Safety: the file of `site` is answered only if its bytes have `hash`.
fn named(apps: &Apps, site: &str, module: &str, hash: &str) -> Result<Fetched, String> {
    let got = of(apps, site, module)?;
    if hex(&got.hash) != hash {
        return Err(failure(kind::HOST, format!("sealed_run: {site}'s sealed module {module} is not the build that is named: its site has {}, and {hash} is named", hex(&got.hash))));
    }
    Ok(got)
}

/// Safety: a library is fetched only where the vault names it as a
/// module's import can: an app's name, a module's name, a whole hash.
fn library_needed(said: &Said) -> Option<Library> {
    library_named(&format!(
        "lib:{}/{}@{}",
        said.package, said.module, said.hash
    ))
}

/// MIRRORED: sealed-run.ts `sealedRunAnswer`, word for word. Change both together.
fn answer(asked: &Named, said: Said) -> Result<Vec<u8>, String> {
    let (call, module) = (&asked.call, asked.module());
    let host = |words: String| Err(failure(kind::HOST, words));
    let about: String = said.message.chars().take(200).collect();
    match said.reason.as_str() {
        "" => Ok(psio::to_pssz(&SealedAnswer {
            declined: 0,
            result: said.result,
            sealed: said.sealed,
        })),
        reason::MODULE_DECLINED if said.code != 0 => Ok(psio::to_pssz(&SealedAnswer {
            declined: said.code,
            result: Vec::new(),
            sealed: Vec::new(),
        })),
        reason::MODULE_DECLINED => host(format!(
            "{call}: the module refused without a code of its own"
        )),
        reason::NOT_SEALED_HERE => host(format!(
            "{call}: record {} was not sealed by {module} for this app and account, or was changed",
            said.index
        )),
        reason::LIBRARY_NEEDED => match library_needed(&said) {
            Some(library) => host(format!(
                "{call}: {module} calls the library {} of {}, which the vault did not take",
                library.module, library.package
            )),
            None => host("the vault's answer was not understood".to_string()),
        },
        reason::MODULE_REFUSED => host(format!("{call}: {module} is not a sealed module: {about}")),
        reason::MODULE_FAILED => host(format!("{call}: {module} failed: {about}")),
        _ => host("the vault refused the request as malformed".to_string()),
    }
}

/// Safety: the vault process of `user` runs the module for `call.app`,
/// which is the broker's stamp of whose plugin asked. No argument of the
/// call names an app or an account.
pub fn run(
    apps: &Apps,
    vault: &VaultClient,
    user: &str,
    call: &HostCall,
) -> Result<Vec<u8>, String> {
    let ask = |request: &Asked| {
        vault
            .sealed_run(user, request)
            .map_err(|error| crate::appkeys::refusal(user, &format!("{error:#}")))
    };
    run_with(apps, ask, call)
}

/// MIRRORED: sealed-run.ts `SealedModules.run`. The vault process is
/// handed the module's bytes, and each library's, only where it says it
/// does not hold them: one a round, and none a second time.
fn run_with(
    apps: &Apps,
    mut ask: impl FnMut(&Asked) -> Result<Said, String>,
    call: &HostCall,
) -> Result<Vec<u8>, String> {
    let bad = |e: psio::pssz::PsszError| {
        failure(kind::HOST, format!("{}: bad arguments: {e}", call.method))
    };
    let (shared, module, method, records, args) = if call.method == SEALED_RUN_SHARED {
        let a: args::sealed_run_shared = psio::from_pssz(&call.body).map_err(bad)?;
        (
            Some((a.package, a.hash)),
            a.module,
            a.method,
            a.records,
            a.args,
        )
    } else {
        let a: args::sealed_run = psio::from_pssz(&call.body).map_err(bad)?;
        (None, a.module, a.method, a.records, a.args)
    };
    let fetched = match &shared {
        Some((package, hash)) => named(apps, package, &module, hash)?,
        None => of(apps, &call.app, &module)?,
    };
    let request = Asked {
        app: call.app.clone(),
        hash: fetched.hash.to_vec(),
        method,
        records,
        args,
        ..Asked::default()
    };
    let asked = Named {
        call: call.method.clone(),
        module,
        package: shared.map(|(package, _)| package),
    };
    let mut handed: Vec<[u8; 32]> = Vec::new();
    let mut said = ask(&request)?;
    loop {
        let library = match said.reason.as_str() {
            reason::LIBRARY_NEEDED => library_needed(&said),
            _ => None,
        };
        let lacked = match (&library, said.reason.as_str()) {
            (Some(library), _) => crate::sealed_run::hash_of(&library.hash),
            (None, reason::MODULE_NEEDED) => Some(fetched.hash),
            _ => None,
        };
        let Some(lacked) = lacked else { break };
        if handed.contains(&lacked) || handed.len() > MAX_LIBRARIES {
            break;
        }
        handed.push(lacked);
        said = match library {
            Some(library) => ask(&Asked {
                libraries: vec![
                    named(apps, &library.package, &library.module, &library.hash)?.bytes,
                ],
                ..request.clone()
            })?,
            None => ask(&Asked {
                module: fetched.bytes.clone(),
                ..request.clone()
            })?,
        };
    }
    answer(&asked, said)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Home;
    use crate::sealed_run::kit::{calls, library_name, run as runs, sealed_module, Import, Shape};
    use crate::sealed_run::tests::{handed, marked, named as bytes_of, texts};
    use crate::views::tests::Fake;
    use psibase_broker::broker::{Broker, SEALED_RUN};
    use psibase_client_plugin::envelope::Envelope;
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::rc::Rc;

    const CHAIN: [u8; 32] = [7; 32];

    /// What the broker hands psicl when the plugin of `app` asks its host
    /// for `envelope`, with `user` signed in: the call, with the broker's
    /// stamp of whose plugin asked.
    fn handed_out(user: &str, app: &str, envelope: Envelope) -> HostCall {
        let mut broker = Broker::new(user, &hex(&CHAIN));
        let plugin = Fake::default();
        assert!(broker.add_plugin(app, Box::new(plugin.clone())));
        assert!(broker.pump().is_empty());
        plugin.will_say(Envelope {
            instance: plugin.instance(),
            ..envelope
        });
        broker.notify(app, "poke", vec![]);
        let mut calls = broker.pump();
        assert_eq!(calls.len(), 1, "{:?}", plugin.replies(1));
        calls.remove(0)
    }

    /// A plugin's `sealed_run` of its own app's module.
    fn own(module: &str, method: &str, records: &[Vec<u8>], args: &[u8]) -> Envelope {
        Envelope {
            to: "host".into(),
            method: SEALED_RUN.into(),
            request: 1,
            body: psio::to_pssz(&(
                module.to_string(),
                method.to_string(),
                records.to_vec(),
                args.to_vec(),
            )),
            ..Envelope::default()
        }
    }

    /// A plugin's `sealed_run_shared` of the module `prove` of tools, named by `hash`.
    fn shared(hash: &[u8; 32], method: &str, records: &[Vec<u8>], args: &[u8]) -> Envelope {
        Envelope {
            to: "host".into(),
            method: SEALED_RUN_SHARED.into(),
            request: 1,
            body: psio::to_pssz(&(
                "tools".to_string(),
                "prove".to_string(),
                hex(hash),
                method.to_string(),
                records.to_vec(),
                args.to_vec(),
            )),
            ..Envelope::default()
        }
    }

    const SITES: [&str; 3] = ["notes", "chat", "tools"];

    /// A home of a test's own, the sites of notes, chat and tools as
    /// `--dev` directories beside it, and a vault of the test's own. ALL
    /// OF IT LIES IN ONE FOLDER OF THE STAGE'S MAKING: a folder that is
    /// already there is refused in words and left as it is
    /// (`vaultd::tests::made`), and the stage is not set in it.
    struct Stage {
        dir: PathBuf,
        apps: Apps,
        vault: VaultClient,
        published: Vec<PathBuf>,
        /// The accounts whose key its vault was handed ([`Stage::takes`]):
        /// each is a file `keys/<account>.key` in the stage's home.
        held: Vec<String>,
    }

    impl Stage {
        fn new(name: &str) -> Stage {
            let dir = crate::vaultd::tests::made(
                std::env::temp_dir().join(format!("psicl-sealed-{}-{name}", std::process::id())),
            );
            let home = Home(crate::vaultd::tests::made(dir.join("home")));
            let dev = SITES
                .into_iter()
                .map(|site| {
                    let at = dir.join(site);
                    std::fs::create_dir_all(at.join("client/sealed")).unwrap();
                    (site.to_string(), at)
                })
                .collect();
            let node = crate::apps::NodeArgs {
                api: "http://psibase.localhost:1/".to_string(),
                proxy: None,
                ca: None,
                local: false,
                token: Default::default(),
            };
            Stage {
                apps: Apps::at(crate::wasm::engine().unwrap(), dev, node, home.clone()),
                vault: VaultClient::of_a_test(&home),
                dir,
                published: Vec::new(),
                held: Vec::new(),
            }
        }

        /// The stage's vault takes in `account`'s key with what a sign-in
        /// hands it (`roots`). THE ONE ROAD BY WHICH A STAGE'S VAULT IS
        /// HANDED A KEY: the account is noted before the vault is asked,
        /// so the stage's end removes that key's file whatever account
        /// it is.
        fn takes(&mut self, account: &str, key: &str, roots: &str) {
            self.held.push(account.to_string());
            self.vault
                .take_in(account, key, "a passphrase", roots)
                .unwrap();
        }

        /// The vault process is handed `account`'s vault secret, `[p; 32]`, as a sign-in hands it.
        fn holds(mut self, account: &str, p: u8) -> Stage {
            let key = crate::vaultd::tests::signing_key(p);
            self.takes(account, &key, &handed(account, p, &CHAIN));
            self
        }

        fn file(&self, site: &str, module: &str) -> PathBuf {
            self.dir.join(site).join(sealed_module_path(module))
        }

        /// `site` has `bytes` as its sealed module `module` from now on.
        fn publish(&mut self, site: &str, module: &str, bytes: &[u8]) {
            let file = self.file(site, module);
            std::fs::write(&file, bytes).unwrap();
            if !self.published.contains(&file) {
                self.published.push(file);
            }
        }

        fn unpublish(&mut self, site: &str, module: &str) {
            std::fs::remove_file(self.file(site, module)).unwrap();
        }

        /// What the plugin of `app` is answered, with `user` signed in.
        fn asks(&self, user: &str, app: &str, envelope: Envelope) -> Result<SealedAnswer, String> {
            let call = handed_out(user, app, envelope);
            run(&self.apps, &self.vault, user, &call)
                .map(|packed| psio::from_pssz(&packed).expect("a packed answer"))
        }

        /// What alice's plugin of `app` is answered.
        fn alice(&self, app: &str, envelope: Envelope) -> Result<SealedAnswer, String> {
            self.asks("alice", app, envelope)
        }

        /// The same with `ask` in the vault process's place.
        fn with(
            &self,
            ask: impl FnMut(&Asked) -> Result<Said, String>,
            envelope: Envelope,
        ) -> Result<SealedAnswer, String> {
            let call = handed_out("alice", "notes", envelope);
            run_with(&self.apps, ask, &call)
                .map(|packed| psio::from_pssz(&packed).expect("a packed answer"))
        }
    }

    impl Drop for Stage {
        /// WHAT THE STAGE MADE, EACH BY ITS NAME, and then the folders it
        /// made, innermost first: the modules it published, the key files
        /// of the accounts its vault holds, the vault's lock. All of it
        /// lies in the folder the stage made. Nothing is looked for and
        /// nothing is removed by a tree: a folder that holds anything
        /// else stays, with that in it.
        fn drop(&mut self) {
            for file in &self.published {
                let _ = std::fs::remove_file(file);
            }
            let home = self.dir.join("home");
            for account in &self.held {
                let _ = std::fs::remove_file(home.join(format!("keys/{account}.key")));
            }
            let _ = std::fs::remove_file(home.join("vault.lock"));
            for made in ["keys", ""] {
                let _ = std::fs::remove_dir(home.join(made));
            }
            for site in SITES {
                for made in ["client/sealed", "client", ""] {
                    let _ = std::fs::remove_dir(self.dir.join(site).join(made));
                }
            }
            let _ = std::fs::remove_dir(&self.dir);
        }
    }

    fn answered(result: &[u8], sealed: Vec<Vec<u8>>) -> SealedAnswer {
        SealedAnswer {
            declined: 0,
            result: result.to_vec(),
            sealed,
        }
    }

    fn not_sealed(by: &str) -> Result<SealedAnswer, String> {
        Err(format!(
            "host: {by} for this app and account, or was changed"
        ))
    }

    /// A STAGE'S FOLDER THAT IS ALREADY THERE IS NOT OF THE STAGE'S MAKING:
    /// it is refused in words that name it, and left with what is in it.
    /// (The folder here is this test's own: made a line before, and
    /// removed by this test, its one file by name.)
    /// FAULT CAUGHT: a folder that is already there taken for the stage's
    /// (the stage is then set in it, and what a stage removes when it ends
    /// is removed there).
    #[test]
    fn a_stages_folder_that_is_already_there_is_refused_in_words_and_left_as_it_is() {
        let dir = std::env::temp_dir().join(format!("psicl-sealed-{}-there", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("kept"), "as it is").unwrap();
        let refused = std::panic::catch_unwind(|| drop(Stage::new("there")));
        let said = refused
            .err()
            .and_then(|why| why.downcast_ref::<String>().cloned());
        let left = std::fs::read_to_string(dir.join("kept")).ok();
        let _ = std::fs::remove_file(dir.join("kept"));
        let _ = std::fs::remove_dir(&dir);
        assert_eq!(
            (said, left.as_deref()),
            (
                Some(format!(
                    "{} is already there: a folder this test did not make is not its home, and is left as it is",
                    dir.display()
                )),
                Some("as it is")
            )
        );
    }

    /// WHAT A STAGE TAKES AWAY WHEN IT ENDS IS WHAT IT MADE, EACH BY ITS
    /// NAME: the module it published, the key files of the accounts its
    /// vault holds, the vault's lock, and its folders where they are
    /// empty. A file it did not make stays, with the folders it lies in,
    /// and nothing else does. (That file is this test's own: written into
    /// the stage's home, and removed by this test, by name.)
    /// FAULT CAUGHT: a home taken away by whatever is found in it.
    #[test]
    fn a_stage_that_ends_removes_what_it_made_by_name_and_nothing_else() {
        let mut stage = Stage::new("ends").holds("alice", 0x2a).holds("bob", 0x2b);
        let (amounts, _) = bytes_of(&marked(0));
        stage.publish("notes", "amounts", &amounts);
        let wrapped = stage.alice("notes", own("amounts", "wrap", &[], b"amount 250"));
        let dir = stage.dir.clone();
        std::fs::write(dir.join("home/kept"), "as it is").unwrap();
        drop(stage);
        let names = |at: &std::path::Path| -> Vec<String> {
            let mut names: Vec<String> = std::fs::read_dir(at)
                .map(|entries| {
                    entries
                        .flatten()
                        .map(|entry| entry.file_name().to_string_lossy().into_owned())
                        .collect()
                })
                .unwrap_or_default();
            names.sort();
            names
        };
        let left = (
            names(&dir),
            names(&dir.join("home")),
            std::fs::read_to_string(dir.join("home/kept")).ok(),
        );
        // (Taken away by name before the stage is judged, with what a stage that did not end as it should
        // leaves of its two keys: a failure here leaves no folder.)
        for file in ["home/kept", "home/keys/alice.key", "home/keys/bob.key"] {
            let _ = std::fs::remove_file(dir.join(file));
        }
        for made in ["home/keys", "home", ""] {
            let _ = std::fs::remove_dir(dir.join(made));
        }
        assert_eq!(
            (wrapped.map(|answer| answer.sealed.len()), left),
            (
                Ok(1),
                (
                    vec!["home".to_string()],
                    vec!["kept".to_string()],
                    Some("as it is".to_string())
                )
            )
        );
    }

    /// THE WHOLE ROAD OF A TERMINAL: the broker's stamp, the module's
    /// file from its site, the vault process, the runner, the vault's
    /// code. What alice's plugin of notes had sealed by its module opens
    /// for that app, that account and those bytes, and for no other.
    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out):
    /// the vault process told another app than the broker's stamp; told
    /// another account than the one signed in; the module's hash taken
    /// from anything but the bytes that were fetched.
    #[test]
    fn what_a_plugins_sealed_module_sealed_opens_for_that_app_account_and_module_and_for_no_other()
    {
        let mut stage = Stage::new("own").holds("alice", 0x2a).holds("bob", 0x2b);
        let (amounts, _) = bytes_of(&marked(0));
        stage.publish("notes", "amounts", &amounts);
        stage.publish("chat", "amounts", &amounts);

        let wrapped = stage
            .alice("notes", own("amounts", "wrap", &[], b"amount 250"))
            .unwrap();
        assert_eq!(wrapped, answered(b"", wrapped.sealed.clone()));
        assert_eq!(wrapped.sealed.len(), 1);
        let reveal = || own("amounts", "reveal", &wrapped.sealed, b"");
        assert_eq!(
            texts(&stage.alice("notes", reveal()).unwrap().result),
            ["amount 250"]
        );
        let refused = || not_sealed("sealed_run: record 0 was not sealed by amounts");

        // THE WRONG APP: chat's plugin, whose site has the very same bytes under the same name.
        assert_eq!(stage.alice("chat", reveal()), refused());
        // THE WRONG ACCOUNT: bob, whose secret the vault process holds too; and carol, whose it does not.
        assert_eq!(stage.asks("bob", "notes", reveal()), refused());
        let carol = stage.asks("carol", "notes", reveal()).unwrap_err();
        assert!(
            carol.starts_with(
                "vault-locked: this terminal's vault does not hold the key roots of carol"
            ),
            "{carol}"
        );
        // THE WRONG MODULE: the app's site now has bytes that differ in one byte.
        let (changed, _) = bytes_of(&marked(1));
        assert_eq!(
            (
                amounts.len(),
                amounts.iter().zip(&changed).filter(|(a, b)| a != b).count()
            ),
            (changed.len(), 1)
        );
        stage.publish("notes", "amounts", &changed);
        assert_eq!(stage.alice("notes", reveal()), refused());
        // And what the changed module seals, the first does not open.
        let theirs = stage
            .alice("notes", own("amounts", "wrap", &[], b"another build's"))
            .unwrap()
            .sealed;
        stage.publish("notes", "amounts", &amounts);
        assert_eq!(
            stage.alice("notes", own("amounts", "reveal", &theirs, b"")),
            refused()
        );
        assert_eq!(
            texts(&stage.alice("notes", reveal()).unwrap().result),
            ["amount 250"]
        );
    }

    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out):
    /// the file of another package run though it is not the bytes of the
    /// hash that is named; the vault process told another app than the
    /// broker's stamp of who asked.
    #[test]
    fn a_shared_module_runs_for_the_asking_app_only_where_its_bytes_are_the_hash_that_is_named() {
        let mut stage = Stage::new("shared").holds("alice", 0x2a);
        let (prove, hash) = bytes_of(&marked(5));
        let (other_build, other_hash) = bytes_of(&marked(6));
        stage.publish("tools", "prove", &prove);

        let wrapped = stage
            .alice("notes", shared(&hash, "wrap", &[], b"amount 250"))
            .unwrap();
        assert_eq!(wrapped, answered(b"", wrapped.sealed.clone()));
        assert_eq!(
            texts(
                &stage
                    .alice("notes", shared(&hash, "reveal", &wrapped.sealed, b""))
                    .unwrap()
                    .result
            ),
            ["amount 250"]
        );
        // The key is the asking app's and the bytes': the same bytes as a module of notes' own site open it,
        stage.publish("notes", "own-copy", &prove);
        assert_eq!(
            texts(
                &stage
                    .alice("notes", own("own-copy", "reveal", &wrapped.sealed, b""))
                    .unwrap()
                    .result
            ),
            ["amount 250"]
        );
        // and the publisher's own plugin, or another app that names the same module, opens nothing of it.
        assert_eq!(
            stage.alice("tools", own("prove", "reveal", &wrapped.sealed, b"")),
            not_sealed("sealed_run: record 0 was not sealed by prove")
        );
        assert_eq!(
            stage.alice("chat", shared(&hash, "reveal", &wrapped.sealed, b"")),
            not_sealed("sealed_run_shared: record 0 was not sealed by tools's prove")
        );

        // THE PACKAGE'S SITE HAS ANOTHER BUILD THAN THE ONE NAMED: nothing runs, and the vault process is
        // not asked.
        stage.publish("tools", "prove", &other_build);
        let another_build = Err(format!("host: sealed_run: tools's sealed module prove is not the build that is named: its site has {}, and {} is named", hex(&other_hash), hex(&hash)));
        assert_eq!(
            stage.alice("notes", shared(&hash, "reveal", &wrapped.sealed, b"")),
            another_build
        );
        let never = |_: &Asked| -> Result<Said, String> { panic!("the vault process was asked") };
        assert_eq!(
            stage.with(never, shared(&hash, "wrap", &[], b"x")),
            another_build
        );
        // Named by its own hash, that build runs, and opens nothing the first sealed.
        assert_eq!(
            stage.alice("notes", shared(&other_hash, "reveal", &wrapped.sealed, b"")),
            not_sealed("sealed_run_shared: record 0 was not sealed by tools's prove")
        );
    }

    /// A module of notes that calls `prove` of tools, which is `library`.
    fn caller_of(library: &[u8; 32]) -> Vec<u8> {
        sealed_module(&Shape {
            imports: vec![Import::Library(library_name(
                &hex(library),
                "tools",
                "prove",
            ))],
            run: Some(calls::and_answers_what_it_said(0)),
            ..Shape::default()
        })
    }

    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out): a
    /// library handed to the vault process though its package's site has
    /// another build than the module's import names.
    #[test]
    fn a_library_a_module_calls_is_fetched_from_the_package_its_import_names_and_handed_on_only_as_those_bytes(
    ) {
        let (prove, hash) = bytes_of(&marked(77));
        let (other_build, other_hash) = bytes_of(&marked(78));
        let caller = caller_of(&hash);
        let mut stage = Stage::new("library").holds("alice", 0x2a);
        stage.publish("notes", "amounts", &caller);
        stage.publish("tools", "prove", &prove);
        let wrapped = stage
            .alice("notes", own("amounts", "wrap", &[], b"amount 250"))
            .unwrap();
        assert_eq!(wrapped, answered(b"", wrapped.sealed.clone()));
        assert_eq!(
            texts(
                &stage
                    .alice("notes", own("amounts", "reveal", &wrapped.sealed, b""))
                    .unwrap()
                    .result
            ),
            ["amount 250"]
        );
        // The key is the module's that was run, not the library's.
        assert_eq!(
            stage.alice("tools", own("prove", "reveal", &wrapped.sealed, b"")),
            not_sealed("sealed_run: record 0 was not sealed by prove")
        );

        // (A vault process that holds no library yet.)
        let mut stage = Stage::new("library-other").holds("alice", 0x2a);
        stage.publish("notes", "amounts", &caller);
        stage.publish("tools", "prove", &other_build);
        assert_eq!(
            stage.alice("notes", own("amounts", "wrap", &[], b"x")),
            Err(format!("host: sealed_run: tools's sealed module prove is not the build that is named: its site has {}, and {} is named", hex(&other_hash), hex(&hash)))
        );
        stage.unpublish("tools", "prove");
        assert_eq!(
            stage.alice("notes", own("amounts", "wrap", &[], b"x")),
            Err("host: sealed_run: tools has no sealed module prove on its site (/client/sealed/prove.wasm)".to_string())
        );
        stage.publish("tools", "prove", &prove);
        assert_eq!(
            stage
                .alice("notes", own("amounts", "wrap", &[], b"x"))
                .map(|said| said.sealed.len()),
            Ok(1)
        );
    }

    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out): a
    /// module's refusal told as a failure; the vault process's refusal
    /// not told by its kind; a file that is not there said as one that
    /// could not be fetched.
    #[test]
    fn a_modules_own_refusal_is_an_answer_and_what_the_vault_process_refuses_is_a_failure_in_its_words(
    ) {
        let mut stage = Stage::new("refusals").holds("alice", 0x2a);
        let publish = |stage: &mut Stage, name: &str, shape: Shape| {
            stage.publish("notes", name, &sealed_module(&shape))
        };
        let running = |run: Vec<u8>| Shape {
            run: Some(run),
            ..Shape::default()
        };
        publish(&mut stage, "declines", running(runs::declines(7)));
        publish(&mut stage, "traps", running(runs::traps()));
        publish(&mut stage, "no-list", running(runs::answers_no_list()));
        publish(
            &mut stage,
            "with-a-clock",
            Shape {
                imports: vec![Import::Clock],
                ..Shape::default()
            },
        );
        let ask = |stage: &Stage, module: &str| stage.alice("notes", own(module, "sum", &[], b""));
        assert_eq!(
            ask(&stage, "declines"),
            Ok(SealedAnswer {
                declined: 7,
                result: vec![],
                sealed: vec![]
            })
        );
        let failure = |words: &str| Err(format!("host: sealed_run: {words}"));
        assert_eq!(
            ask(&stage, "traps"),
            failure("traps failed: the module stopped before it answered")
        );
        assert_eq!(
            ask(&stage, "no-list"),
            failure("no-list failed: the module's answer is not records to seal and a result")
        );
        assert_eq!(
            ask(&stage, "with-a-clock"),
            failure("with-a-clock is not a sealed module: a sealed module imports nothing but sealed.random and the `run` of a library (lib:<package>/<module>@<hash>), and this one imports env.now")
        );
        assert_eq!(
            ask(&stage, "none"),
            failure("notes has no sealed module none on its site (/client/sealed/none.wasm)")
        );

        // A LOCKED VAULT runs nothing, and says how it is unlocked.
        stage.vault.lock_now().unwrap();
        assert_eq!(
            ask(&stage, "declines"),
            Err(format!("host: {}", crate::lock::LOCKED))
        );
    }

    type Asks = Rc<RefCell<Vec<Asked>>>;

    /// In the vault process's place: it holds what it is sent, and runs
    /// once it holds the module and every one of `libraries` (each a
    /// module `name` of tools): it answers the arguments.
    fn a_vault_that_calls(
        libraries: Vec<(String, [u8; 32])>,
    ) -> (Asks, impl FnMut(&Asked) -> Result<Said, String>) {
        let asks = Asks::default();
        let (seen, mut holds) = (asks.clone(), Vec::<Vec<u8>>::new());
        let ask = move |asked: &Asked| {
            seen.borrow_mut().push(asked.clone());
            assert!(seen.borrow().len() <= 20, "asked without end");
            let hash = |bytes: &Vec<u8>| Sha256::digest(bytes).to_vec();
            if !asked.module.is_empty() {
                holds.push(hash(&asked.module));
            }
            holds.extend(asked.libraries.iter().map(hash));
            if !holds.contains(&asked.hash) {
                return Ok(Said {
                    reason: reason::MODULE_NEEDED.into(),
                    ..Said::default()
                });
            }
            Ok(
                match libraries
                    .iter()
                    .find(|(_, hash)| !holds.contains(&hash.to_vec()))
                {
                    Some((name, hash)) => Said {
                        reason: reason::LIBRARY_NEEDED.into(),
                        package: "tools".into(),
                        module: name.clone(),
                        hash: hex(hash),
                        ..Said::default()
                    },
                    None => Said {
                        result: asked.args.clone(),
                        ..Said::default()
                    },
                },
            )
        };
        (asks, ask)
    }

    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out):
    /// the module's bytes sent before the vault process asks for them;
    /// the hash not taken from the bytes that were fetched.
    #[test]
    fn the_vault_process_is_named_the_module_by_the_hash_of_the_bytes_fetched_and_sent_bytes_only_when_it_asks(
    ) {
        let mut stage = Stage::new("rounds");
        let (amounts, hash) = bytes_of(&marked(0));
        let libraries: Vec<(String, Vec<u8>, [u8; 32])> = (1..=2)
            .map(|mark| {
                let (bytes, hash) = bytes_of(&marked(mark));
                (format!("part{mark}"), bytes, hash)
            })
            .collect();
        stage.publish("notes", "amounts", &amounts);
        for (name, bytes, _) in &libraries {
            stage.publish("tools", name, bytes);
        }
        let named: Vec<(String, [u8; 32])> = libraries
            .iter()
            .map(|(name, _, hash)| (name.clone(), *hash))
            .collect();
        let (asks, vault) = a_vault_that_calls(named);
        let record = vec![9u8; 40];
        assert_eq!(
            stage.with(vault, own("amounts", "sum", &[record.clone()], b"args")),
            Ok(answered(b"args", vec![]))
        );
        let request = Asked {
            app: "notes".into(),
            hash: hash.to_vec(),
            method: "sum".into(),
            records: vec![record],
            args: b"args".to_vec(),
            ..Asked::default()
        };
        let expected = vec![
            request.clone(),
            Asked {
                module: amounts.clone(),
                ..request.clone()
            },
            Asked {
                libraries: vec![libraries[0].1.clone()],
                ..request.clone()
            },
            Asked {
                libraries: vec![libraries[1].1.clone()],
                ..request.clone()
            },
        ];
        assert!(*asks.borrow() == expected, "{} asks", asks.borrow().len());
    }

    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out):
    /// the same bytes handed over again without end; a sixth round of
    /// bytes; a library fetched where the vault process names it by what
    /// is no app's name, no module's name or no whole hash.
    #[test]
    fn the_rounds_end_where_the_vault_process_lacks_what_it_was_handed_or_a_fifth_library_or_names_none(
    ) {
        let mut stage = Stage::new("rounds-end");
        let (amounts, _) = bytes_of(&marked(0));
        let (prove, prove_hash) = bytes_of(&marked(1));
        stage.publish("notes", "amounts", &amounts);
        stage.publish("tools", "prove", &prove);
        let sum = || own("amounts", "sum", &[], b"");
        let lacks = |package: &str, module: &str, hash: &str| Said {
            reason: reason::LIBRARY_NEEDED.into(),
            package: package.into(),
            module: module.into(),
            hash: hash.into(),
            ..Said::default()
        };
        let needs_the_module = || Said {
            reason: reason::MODULE_NEEDED.into(),
            ..Said::default()
        };
        let counted = |says: &dyn Fn(&Asked) -> Said| {
            let rounds = RefCell::new(0);
            let said = stage.with(
                |asked| {
                    *rounds.borrow_mut() += 1;
                    assert!(*rounds.borrow() <= 20, "asked without end");
                    Ok(says(asked))
                },
                sum(),
            );
            (said, rounds.into_inner())
        };
        let hash = hex(&prove_hash);

        // It lacks the library whatever it is handed.
        let never = counted(
            &|asked| match asked.module.is_empty() && asked.libraries.is_empty() {
                true => needs_the_module(),
                false => lacks("tools", "prove", &hash),
            },
        );
        assert_eq!(
            never,
            (
                Err("host: sealed_run: amounts calls the library prove of tools, which the vault did not take".to_string()),
                3
            )
        );
        // It lacks the module whatever it is handed.
        assert_eq!(
            counted(&|_| needs_the_module()),
            (
                Err("host: the vault refused the request as malformed".to_string()),
                2
            )
        );
        // It names a library as no import can: nothing is fetched for it.
        let none: [(&str, &str, &str); 5] = [
            ("tools", "../prove", &hash),
            ("Tools", "prove", &hash),
            ("tools", "prove", &hash[2..]),
            ("", "prove", &hash),
            ("tools/more", "prove", &hash),
        ];
        for (package, module, hash) in none {
            let said = counted(&|asked| match asked.module.is_empty() {
                true => needs_the_module(),
                false => lacks(package, module, hash),
            });
            assert_eq!(
                said,
                (
                    Err("host: the vault's answer was not understood".to_string()),
                    2
                ),
                "{package} {module} {hash}"
            );
        }

        // FIVE LIBRARIES: the fifth is not fetched.
        let mut stage = Stage::new("rounds-five");
        stage.publish("notes", "amounts", &amounts);
        let five: Vec<(String, [u8; 32])> = (0..5)
            .map(|i| {
                let (bytes, hash) = bytes_of(&marked(10 + i));
                stage.publish("tools", &format!("part{i}"), &bytes);
                (format!("part{i}"), hash)
            })
            .collect();
        let (asks, vault) = a_vault_that_calls(five);
        assert_eq!(
            stage.with(vault, sum()),
            Err("host: sealed_run: amounts calls the library part4 of tools, which the vault did not take".to_string())
        );
        assert_eq!(asks.borrow().len(), 6);
    }

    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out): a
    /// file of more bytes than a module is handed to the vault process,
    /// and one of the most refused; a file that is not there said as one
    /// that could not be fetched.
    #[test]
    fn a_site_without_the_module_or_with_a_file_too_large_is_said_and_the_vault_process_is_not_asked(
    ) {
        let mut stage = Stage::new("files");
        let never = |_: &Asked| -> Result<Said, String> { panic!("the vault process was asked") };
        assert_eq!(
            stage.with(never, own("amounts", "sum", &[], b"")),
            Err("host: sealed_run: notes has no sealed module amounts on its site (/client/sealed/amounts.wasm)".to_string())
        );
        let (module, _) = bytes_of(&Shape::default());
        let mut large = vec![0u8; MAX_MODULE + 1];
        large[..module.len()].copy_from_slice(&module);
        stage.publish("notes", "amounts", &large);
        assert_eq!(
            stage.with(never, own("amounts", "sum", &[], b"")),
            Err("host: sealed_run: a sealed module is at most 8388608 bytes".to_string())
        );
        // The most bytes a module is: the vault process is asked.
        stage.publish("notes", "amounts", &large[..MAX_MODULE]);
        let (asks, vault) = a_vault_that_calls(vec![]);
        assert_eq!(
            stage.with(vault, own("amounts", "sum", &[], b"args")),
            Ok(answered(b"args", vec![]))
        );
        assert_eq!(asks.borrow()[1].module.len(), MAX_MODULE);
        // What the vault process refuses is told as it said it.
        let refuses = |_: &Asked| Err("vault-locked: its words".to_string());
        assert_eq!(
            stage.with(refuses, own("amounts", "sum", &[], b"")),
            Err("vault-locked: its words".to_string())
        );
    }

    /// A SEALED MODULE THAT IS NOT THERE: its site's own 404, or no such
    /// file in a `--dev` directory. Any other refusal is a fetch that
    /// failed, and is told as that: a 404 that says the sign-in is not
    /// taken, another status, a directory that may not be read.
    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out): a
    /// 404 that says the sign-in is not taken said as a file that is not
    /// there; any refusal of a site said as that; a site's 404 not said
    /// as that; any failure to read a `--dev` file said as that.
    #[test]
    fn a_sealed_module_is_not_there_by_its_sites_own_404_or_a_dev_directory_without_the_file() {
        use crate::node::FileRefused;
        let of_a_site = |status: u16, not_taken: bool| {
            not_there(&anyhow::Error::new(FileRefused::of_a_test(
                status, not_taken,
            )))
        };
        assert!(of_a_site(404, false));
        assert!(!of_a_site(404, true));
        for status in [401, 403, 410, 500] {
            assert!(!of_a_site(status, false), "{status}");
        }
        let of_a_directory =
            |kind: std::io::ErrorKind| not_there(&anyhow::Error::new(std::io::Error::from(kind)));
        assert!(of_a_directory(std::io::ErrorKind::NotFound));
        assert!(!of_a_directory(std::io::ErrorKind::PermissionDenied));
        assert!(!not_there(&anyhow::anyhow!("404 Not Found")));
    }

    /// The words are the browser's host's
    /// (packages/user/Supervisor/ui/src/host/sealed-run.ts `sealedRunAnswer`).
    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out): a
    /// refusal with the code 0 told as an answer; the vault's words about
    /// a module passed on at any length; a reason nobody knows told as a
    /// run that happened.
    #[test]
    fn what_the_vault_process_said_of_a_run_is_told_the_plugin_in_the_browsers_words() {
        let own = Named {
            call: "sealed_run".into(),
            module: "amounts".into(),
            package: None,
        };
        let shared = Named {
            call: "sealed_run_shared".into(),
            module: "prove".into(),
            package: Some("tools".into()),
        };
        let said = |reason: &str, message: &str| Said {
            reason: reason.into(),
            message: message.into(),
            ..Said::default()
        };
        let told = |asked: &Named, said: Said| answer(asked, said).unwrap_err();
        let unpacked = |packed: Vec<u8>| psio::from_pssz::<SealedAnswer>(&packed).unwrap();

        let ran = Said {
            result: b"public".to_vec(),
            sealed: vec![vec![1, 2], vec![3]],
            ..Said::default()
        };
        assert_eq!(
            unpacked(answer(&own, ran).unwrap()),
            answered(b"public", vec![vec![1, 2], vec![3]])
        );
        let declined = |code: u32| Said {
            code,
            result: b"not this".to_vec(),
            ..said(reason::MODULE_DECLINED, "")
        };
        assert_eq!(
            unpacked(answer(&own, declined(u32::MAX)).unwrap()),
            SealedAnswer {
                declined: u32::MAX,
                result: vec![],
                sealed: vec![]
            }
        );
        assert_eq!(
            told(&own, declined(0)),
            "host: sealed_run: the module refused without a code of its own"
        );
        let third = Said {
            index: 3,
            ..said(reason::NOT_SEALED_HERE, "")
        };
        assert_eq!(
            told(&own, third.clone()),
            "host: sealed_run: record 3 was not sealed by amounts for this app and account, or was changed"
        );
        assert_eq!(
            told(&shared, third),
            "host: sealed_run_shared: record 3 was not sealed by tools's prove for this app and account, or was changed"
        );
        let long = "x".repeat(300);
        assert_eq!(
            told(&shared, said(reason::MODULE_REFUSED, &long)),
            format!(
                "host: sealed_run_shared: tools's prove is not a sealed module: {}",
                "x".repeat(200)
            )
        );
        assert_eq!(
            told(&own, said(reason::MODULE_FAILED, &long)),
            format!("host: sealed_run: amounts failed: {}", "x".repeat(200))
        );
        for reason in [
            reason::MALFORMED,
            reason::NOT_THIS_MODULE,
            reason::MODULE_NEEDED,
            "a reason nobody knows",
        ] {
            assert_eq!(
                told(&own, said(reason, "its words")),
                "host: the vault refused the request as malformed",
                "{reason}"
            );
        }
    }

    /// THE TERMINAL'S HALF OF THE WALK OF BOTH VAULTS
    /// (packages/user/Vault/e2e/sealed-run.mjs, which runs this test
    /// with the folder where the two meet in `PSICL_SEALED_EXCHANGE`).
    /// The browser's vault left there what it sealed, the module's bytes,
    /// and for each account the record a sign-in through the browser
    /// hands a terminal. Here that record is read by the sign-in's own
    /// reader and its vault secret taken in by the vault process, and then
    /// everything is psicl's own road from a plugin's call: the broker's
    /// stamp, the module's file from its app's site, the vault process,
    /// the runner, the vault's code. What this vault seals it leaves in
    /// the folder for the browser's to open.
    #[test]
    #[ignore = "run by packages/user/Vault/e2e/sealed-run.mjs, which names the folder of the exchange"]
    fn the_terminals_vault_opens_what_the_browsers_vault_sealed_and_seals_what_the_browsers_opens()
    {
        let dir = PathBuf::from(
            std::env::var("PSICL_SEALED_EXCHANGE").expect("the folder of the exchange is named"),
        );
        let read = |name: &str| std::fs::read(dir.join(name)).unwrap_or_else(|_| panic!("{name}"));
        let text = |name: &str| String::from_utf8(read(name)).unwrap();
        let unhex = |text: &str| -> Vec<u8> {
            let text = text.trim();
            (0..text.len() / 2)
                .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
                .collect()
        };
        let done = |what: &str| println!("terminal: ok   {what}");

        // The browser's test modules are this crate's, byte for byte.
        let (module, hash) = bytes_of(&Shape::default());
        let (other, _) = bytes_of(&marked(1));
        assert!(read("module.wasm") == module && read("other.wasm") == other);
        done("the browser's test modules and this crate's are the same bytes");

        let mut stage = Stage::new("both");
        for (account, seed) in [("alice", 7), ("bob", 8)] {
            let record = crate::handoff::read(&read(&format!("record-{account}.json"))).unwrap();
            assert_eq!(record.account, account);
            let roots = record.roots_for_the_vault().unwrap();
            let key = crate::vaultd::tests::signing_key(seed);
            stage.takes(account, &key, roots.as_str());
        }
        done("the vault process took in the vault secrets of alice and bob from the records a sign-in through the browser hands a terminal");
        stage.publish("notes", "amounts", &module);
        stage.publish("chat", "amounts", &module);
        stage.publish("notes", "another", &other);
        stage.publish("tools", "prove", &module);

        // THE BROWSER'S RECORD, HERE.
        let from_browser = vec![unhex(&text("from-browser.hex"))];
        let reveal = |module: &str| own(module, "reveal", &from_browser, b"");
        assert_eq!(
            texts(&stage.alice("notes", reveal("amounts")).unwrap().result),
            ["sealed in the browser"]
        );
        done("opened what the browser's vault sealed with the same module for the same app and account");
        assert_eq!(
            texts(
                &stage
                    .alice("notes", shared(&hash, "reveal", &from_browser, b""))
                    .unwrap()
                    .result
            ),
            ["sealed in the browser"]
        );
        done("opened it too in a run of the same bytes as another package's module, named by their hash (sealed_run_shared)");
        let refused =
            |by: &str| not_sealed(&format!("sealed_run: record 0 was not sealed by {by}"));
        assert_eq!(
            stage.asks("bob", "notes", reveal("amounts")),
            refused("amounts")
        );
        done("the browser's record: another account's vault here opens nothing of it");
        assert_eq!(stage.alice("chat", reveal("amounts")), refused("amounts"));
        done("the browser's record: another app that runs the same bytes here opens nothing of it");
        assert_eq!(stage.alice("notes", reveal("another")), refused("another"));
        done("the browser's record: a module whose bytes differ in one byte opens nothing of it");

        // THIS VAULT'S RECORDS, FOR THE BROWSER.
        let wrap = |what: &[u8]| own("amounts", "wrap", &[], what);
        let sealed = stage
            .alice("notes", wrap(b"sealed in the terminal"))
            .unwrap()
            .sealed;
        std::fs::write(dir.join("from-terminal.hex"), hex(&sealed[0])).unwrap();
        let by_shared = stage
            .alice(
                "notes",
                shared(
                    &hash,
                    "wrap",
                    &[],
                    b"sealed in the terminal by a shared module",
                ),
            )
            .unwrap()
            .sealed;
        std::fs::write(dir.join("from-terminal-shared.hex"), hex(&by_shared[0])).unwrap();
        done("sealed two records for the browser's vault to open: by the app's own module, and by a shared module's run");

        // THE EXAMPLE MODULE (examples/sealed-sum, Rust), where the browser's walk had it built.
        if dir.join("sum.wasm").exists() {
            stage.publish("notes", "sum", &read("sum.wasm"));
            let theirs: Vec<String> = serde_json::from_str(&text("sum-from-browser.json")).unwrap();
            let amounts: Vec<Vec<u8>> = theirs.iter().map(|record| unhex(record)).collect();
            let total = stage
                .alice("notes", own("sum", "sum", &amounts, b""))
                .unwrap();
            assert_eq!(
                (total.declined, total.result),
                (0, 300u64.to_le_bytes().to_vec())
            );
            done("the example module: the three amounts the browser's vault sealed are summed here: 300");
            let ours: Vec<String> = [7u64, 8]
                .iter()
                .map(|amount| {
                    let put = stage.alice("notes", own("sum", "put", &[], &amount.to_le_bytes()));
                    hex(&put.unwrap().sealed[0])
                })
                .collect();
            let json = serde_json::to_string(&ours).unwrap();
            std::fs::write(dir.join("sum-from-terminal.json"), json).unwrap();
            let declined = stage.alice("notes", own("sum", "take", &[], b"")).unwrap();
            assert_ne!(declined.declined, 0);
            done("the example module: sealed the amounts 7 and 8 for the browser's vault, and its own refusal is an answer with its code");
        }
    }
}
