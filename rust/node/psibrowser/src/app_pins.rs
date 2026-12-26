//! Local authority to run a release is distinct from proof of publication.
//! The signed head can advance while a pin stays unchanged. No WebKit IPC,
//! response header or package flag can authorize a privileged deployment.
use crate::{
    deployments::{Check, Site, CORE},
    upgrade_dialog::{self, Decision},
};
use psibase::files_format as files;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{mpsc, Mutex, MutexGuard},
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Release {
    // Digest covers the exact site, deployed account code, packaged service
    // accounts (including VM versions) and the local import map.
    pub digest: String,
    eligible: bool,
}
impl Release {
    pub fn new(
        name: &str,
        site: &Site,
        modules: &BTreeMap<String, String>,
        linkage: Option<&serde_json::Value>,
        manifest: Option<&[u8]>,
    ) -> Check<Self> {
        let bytes = serde_json::to_vec(&("pside-release-1", name, &site.id, modules, linkage))
            .map_err(|_| "Cannot encode release")?;
        let eligible = !CORE.contains(&name)
            && !site.files.contains_key("/psibase.json.br")
            && (!site.files.contains_key("/psibase.json")
                || manifest
                    .and_then(|b| std::str::from_utf8(b).ok())
                    .and_then(|s| psibase::app_folder::AppManifest::parse(s).ok())
                    .is_some_and(|m| m.automatic_updates != Some(false)));
        Ok(Self {
            digest: files::hex(&files::sha256(&bytes)),
            eligible,
        })
    }
    fn allows(&self, app: &str) -> bool {
        self.eligible && !CORE.contains(&app)
    }
    fn label(&self) -> String {
        // Line breaks keep full SHA-256 values selectable even in a narrow sheet.
        format!("{}\n{}", &self.digest[..32], &self.digest[32..])
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    release: Release,
    automatic: bool,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Book {
    format: u32,
    scope: String,
    apps: BTreeMap<String, Entry>,
}
struct State {
    book: Book,
    // No prompt storms from page assets after a user defers an update.
    deferred: BTreeSet<String>,
}

pub struct Request {
    app: String,
    before: String,
    after: String,
    automatic: bool,
    reply: mpsc::Sender<Decision>,
}
impl Request {
    pub fn show(self, network: &str) {
        let decision = upgrade_dialog::review(
            network,
            &self.app,
            Some(&self.before),
            &self.after,
            self.automatic,
            false,
        );
        let _ = self.reply.send(decision);
    }
}

pub struct Pins {
    file: PathBuf,
    _guard: fs::File,
    state: Mutex<State>,
    // The WebKit transport can issue concurrent requests. Only one release
    // decision at a time, without holding the feed or settings lock.
    queue: Mutex<()>,
}
fn validate(app: &str) -> Check<()> {
    if !app.starts_with(|c: char| c.is_ascii_lowercase())
        || !psibase::is_account_name(app)
        || psibase::AccountNumber::from_exact(app).is_err()
    {
        return Err("Enter a valid app account name, such as tokens.".into());
    }
    Ok(())
}
fn trace(msg: &str, app: &str) {
    if std::env::var_os("PSIDE_VERIFY_TRACE").is_some() {
        eprintln!("App pins {msg} {app}");
    }
}
impl Pins {
    pub fn open(dir: &Path, authority: &str, chain: &str) -> Check<Self> {
        let scope = files::hex(&files::sha256(
            format!("apps/{authority}/{chain}").as_bytes(),
        ));
        let file = dir.join(format!("app-pins-{scope}.json"));
        let guard = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(file.with_extension("lock"))
            .map_err(|e| e.to_string())?;
        guard
            .try_lock()
            .map_err(|_| "App update settings already open")?;
        let book = match fs::read(&file) {
            Ok(raw) => {
                let data: Book =
                    serde_json::from_slice(&raw).map_err(|_| "Invalid app pin file")?;
                if data.scope != scope
                    || data.format != 1
                    || CORE.iter().any(|&name| !data.apps.contains_key(name))
                {
                    return Err("Incomplete or mismatched app pin file".into());
                }
                for (app, entry) in &data.apps {
                    validate(app)?;
                    if files::digest_of_hex(&entry.release.digest).is_none()
                        || (entry.automatic && !entry.release.allows(app))
                    {
                        return Err("Invalid app update policy".into());
                    }
                }
                data
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Book {
                format: 1,
                scope,
                apps: BTreeMap::new(),
            },
            Err(e) => return Err(e.to_string()),
        };
        Ok(Self {
            file,
            _guard: guard,
            state: Mutex::new(State {
                book,
                deferred: BTreeSet::new(),
            }),
            queue: Mutex::new(()),
        })
    }
    fn lock(&self) -> Check<MutexGuard<'_, State>> {
        self.state
            .lock()
            .map_err(|_| "App settings unavailable".into())
    }
    // Persist before authorizing execution. No in-memory success on I/O error.
    fn save(&self, state: &mut State, next: Book) -> Check<()> {
        let data = serde_json::to_vec(&next).map_err(|_| "Cannot encode app pins")?;
        let temp = self
            .file
            .with_extension(format!("{}.tmp", std::process::id()));
        let result = (|| -> std::io::Result<()> {
            let mut f = fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&temp)?;
            f.write_all(&data)?;
            f.sync_all()?;
            fs::rename(&temp, &self.file)?;
            fs::File::open(self.file.parent().unwrap())?.sync_all()
        })();
        if let Err(e) = result {
            let _ = fs::remove_file(temp);
            return Err(format!("Could not save app pins: {e}"));
        }
        state.book = next;
        Ok(())
    }
    // Runs only on the native event loop, before WebKit receives a profile.
    // A first install or missing pins require an explicit baseline decision.
    pub fn startup(
        &self,
        releases: &BTreeMap<String, Release>,
        mut ask: impl FnMut(&str, Option<&str>, &str, bool) -> Decision,
    ) -> Check<()> {
        let mut state = self.lock()?;
        let mut next = state.book.clone();
        let first = next.apps.is_empty();
        let mut summary = Vec::new();
        for name in CORE {
            let release = releases.get(name).ok_or("Missing protected release")?;
            match next.apps.get(name) {
                Some(old) if old.release == *release => continue,
                Some(old) => {
                    trace("review", name);
                    if ask(name, Some(&old.release.label()), &release.label(), false)
                        != Decision::Approve
                    {
                        trace("blocked", name);
                        return Err(format!("The {name} update was not approved. Saved credentials remain locked. Press ⌘R to review again."));
                    }
                }
                None if first => summary.push(format!("{name}\n{}", release.label())),
                None => return Err("Missing protected pin".into()),
            }
            next.apps.insert(
                name.into(),
                Entry {
                    release: release.clone(),
                    automatic: false,
                },
            );
        }
        if first && ask("Core apps", None, &summary.join("\n\n"), true) != Decision::Approve {
            trace("blocked", "core");
            return Err("Core apps were not approved. Saved credentials remain locked. Press ⌘R to review again.".into());
        }
        if state.book.apps != next.apps {
            self.save(&mut state, next)?;
        }
        trace("approved", "core");
        Ok(())
    }
    pub fn check(&self, app: &str, release: &Release, send: impl FnOnce(Request)) -> Check<bool> {
        validate(app)?;
        // Unchanged apps can continue loading while a different app waits
        // for a native decision. Recheck once inside the serial queue.
        if self
            .lock()?
            .book
            .apps
            .get(app)
            .is_some_and(|e| e.release == *release)
        {
            return Ok(false);
        }
        let _serial = self
            .queue
            .lock()
            .map_err(|_| "App update review unavailable")?;
        let mut state = self.lock()?;
        let old = state.book.apps.get(app).cloned();
        if old.as_ref().is_some_and(|e| e.release == *release) {
            return Ok(false);
        }
        if CORE.contains(&app) || state.book.apps.is_empty() {
            return Err("Protected apps require approval before startup".into());
        }
        if state.deferred.contains(app) {
            return Err(format!("{app} update deferred. Reopen to review."));
        }
        let mut automatic = false;
        let mut unattended = false;
        if let Some(prev) = &old {
            let eligible = release.allows(app);
            if prev.automatic && prev.release.allows(app) && eligible {
                automatic = true;
                unattended = true;
                trace("automatic", app);
            } else {
                drop(state);
                trace("review", app);
                let (reply, rx) = mpsc::channel();
                send(Request {
                    app: app.into(),
                    before: prev.release.label(),
                    after: release.label(),
                    automatic: eligible,
                    reply,
                });
                let choice = rx.recv().unwrap_or(Decision::Later);
                state = self.lock()?;
                if state.book.apps.get(app) != old.as_ref() {
                    return Err("Update setting changed. Retry.".into());
                }
                match choice {
                    Decision::Approve => (),
                    Decision::Automatic if eligible => automatic = true,
                    _ => {
                        state.deferred.insert(app.into());
                        trace("blocked", app);
                        return Err(format!(
                            "The {app} update was not approved. Reopen to review."
                        ));
                    }
                }
            }
        }
        let mut next = state.book.clone();
        next.apps.insert(
            app.into(),
            Entry {
                release: release.clone(),
                automatic,
            },
        );
        self.save(&mut state, next)?;
        trace("recorded", app);
        Ok(unattended)
    }
    pub fn manage(&self, network: &str, lookup: impl FnOnce(&str) -> Check<Release>) -> Check<()> {
        let entries = self
            .lock()?
            .book
            .apps
            .iter()
            .map(|(app, e)| (app.clone(), e.automatic, e.release.allows(app)))
            .collect::<Vec<_>>();
        if let Some((app, automatic)) = upgrade_dialog::manage(network, &entries) {
            self.set(&app, automatic, lookup)?;
        }
        Ok(())
    }
    fn set(
        &self,
        app: &str,
        automatic: bool,
        lookup: impl FnOnce(&str) -> Check<Release>,
    ) -> Check<()> {
        validate(app)?;
        let mut state = self.lock()?;
        if CORE.contains(&app) || state.book.apps.is_empty() {
            return Err("Core apps always require approval.".into());
        }
        let mut next = state.book.clone();
        if let Some(e) = next.apps.get_mut(app) {
            if automatic && (!e.release.allows(app) || state.deferred.contains(app)) {
                return Err("This app requires update approval.".into());
            }
            e.automatic = automatic;
        } else {
            if automatic {
                return Err("Pin this app before enabling automatic updates.".into());
            }
            let release = lookup(app)?;
            next.apps.insert(
                app.into(),
                Entry {
                    release,
                    automatic: false,
                },
            );
        }
        self.save(&mut state, next)
    }
    pub fn deferred(&self) -> bool {
        self.lock().map_or(true, |s| !s.deferred.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    struct Lab(PathBuf);
    impl Lab {
        fn new() -> Self {
            static ID: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "pside-pins-{}-{}",
                std::process::id(),
                ID.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }
        fn open(&self) -> Pins {
            Pins::open(&self.0, "signed.example", "chain").unwrap()
        }
        fn enroll(&self) -> Pins {
            let pins = self.open();
            pins.startup(&core(), |_, old, _, initial| {
                assert!(old.is_none() && initial);
                Decision::Approve
            })
            .unwrap();
            pins
        }
    }
    impl Drop for Lab {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn rev(n: u8) -> Release {
        Release {
            digest: files::hex(&[n; 32]),
            eligible: true,
        }
    }
    fn core() -> BTreeMap<String, Release> {
        CORE.into_iter()
            .map(|name| {
                (
                    name.to_owned(),
                    Release {
                        eligible: false,
                        ..rev(1)
                    },
                )
            })
            .collect()
    }
    fn no_prompt(_: Request) {
        panic!("unexpected native prompt")
    }
    fn reply(choice: Decision) -> impl FnOnce(Request) {
        move |r| {
            r.reply.send(choice).unwrap();
        }
    }

    #[test]
    fn vault_upgrade_never_opens_saved_grants_without_approval_across_restarts() {
        let lab = Lab::new();
        let pins = lab.enroll();
        let before = fs::read(&pins.file).unwrap();
        let mut changed = core();
        changed.get_mut("vault").unwrap().digest = rev(2).digest;
        assert!(pins.check("vault", &changed["vault"], no_prompt).is_err());
        drop(pins);
        // Simulate the two protected capabilities behind the startup gate.
        let opened = AtomicUsize::new(0);
        for choice in [Decision::Later, Decision::Later, Decision::Automatic] {
            let pins = lab.open();
            let outcome = pins
                .startup(&changed, |name, old, new, first| {
                    assert_eq!(name, "vault");
                    assert!(!first);
                    assert_ne!(old.unwrap(), new);
                    choice
                })
                .map(|_| opened.fetch_add(1, Ordering::Relaxed));
            assert!(outcome.is_err());
            assert_eq!(fs::read(&pins.file).unwrap(), before);
        }
        assert_eq!(opened.load(Ordering::Relaxed), 0);
        let pins = lab.open();
        pins.startup(&changed, |_, _, _, _| Decision::Approve)
            .unwrap();
        drop(pins);
        let pins = lab.open();
        pins.startup(&changed, |_, _, _, _| panic!("approval lost"))
            .unwrap();
        assert!(
            pins.startup(&core(), |_, _, _, _| Decision::Later).is_err(),
            "rollback needs approval too"
        );
    }
    #[test]
    fn core_changes_are_atomic_and_cannot_be_made_automatic() {
        let lab = Lab::new();
        let pins = lab.enroll();
        let before = fs::read(&pins.file).unwrap();
        let mut updates = core();
        for app in CORE {
            assert!(pins.set(app, true, |_| unreachable!()).is_err());
            updates.get_mut(app).unwrap().digest = rev(2).digest;
        }
        assert!(pins
            .startup(&updates, |name, _, _, _| if name == "common-api" {
                Decision::Later
            } else {
                Decision::Approve
            })
            .is_err());
        assert_eq!(fs::read(&pins.file).unwrap(), before);
        assert!(Pins::open(&lab.0, "signed.example", "chain").is_err());
        drop(pins);
        let other = Pins::open(&lab.0, "signed.example", "other-chain").unwrap();
        assert!(other
            .startup(&updates, |_, _, _, initial| {
                assert!(initial);
                Decision::Later
            })
            .is_err());
        let pins = lab.open();
        let path = pins.file.clone();
        drop(pins);
        fs::write(path, b"{").unwrap();
        assert!(Pins::open(&lab.0, "signed.example", "chain").is_err());
    }
    #[test]
    fn pinning_is_per_app_and_consent_survives_restart() {
        let lab = Lab::new();
        let pins = lab.enroll();
        pins.set("tokens", false, |_| Ok(rev(1))).unwrap();
        pins.check("tickets", &rev(1), no_prompt).unwrap();
        pins.check("tokens", &rev(2), |r| {
            assert!(r.automatic);
            r.reply.send(Decision::Automatic).unwrap();
        })
        .unwrap();
        drop(pins);
        let pins = lab.open();
        assert!(pins.check("tokens", &rev(3), no_prompt).unwrap());
        assert!(pins
            .check("tickets", &rev(2), reply(Decision::Later))
            .is_err());
        assert!(pins.check("tickets", &rev(2), no_prompt).is_err());
        pins.set("tokens", false, |_| unreachable!()).unwrap();
        assert!(pins
            .check("tokens", &rev(4), reply(Decision::Later))
            .is_err());
        assert!(pins.set("tokens/other", false, |_| unreachable!()).is_err());
    }
    #[test]
    fn metadata_is_a_ceiling_never_consent() {
        let lab = Lab::new();
        let pins = lab.enroll();
        let mut site = Site {
            id: "site".into(),
            files: Default::default(),
            binaries: Default::default(),
            receipt: None,
        };
        site.files.insert("/psibase.json".into(), ("cid".into(), 2));
        let build = |app: &str, value: Option<&[u8]>, code: &str| {
            Release::new(
                app,
                &site,
                &BTreeMap::from([("service".into(), code.into())]),
                None,
                value,
            )
            .unwrap()
        };
        let enabled = br#"{"automatic-updates":true}"#;
        assert!(!build("vault", Some(enabled), "a").eligible);
        assert!(!build("tokens", Some(b"invalid"), "a").eligible);
        assert!(!build("tokens", None, "a").eligible);
        let a = build("tokens", Some(enabled), "a");
        let b = build("tokens", Some(enabled), "b");
        assert_ne!(a.digest, b.digest);
        pins.check("tokens", &a, no_prompt).unwrap();
        pins.check("tokens", &b, reply(Decision::Automatic))
            .unwrap();
        let c = build("tokens", Some(br#"{"automatic-updates":false}"#), "c");
        assert!(!c.eligible);
        pins.check("tokens", &c, |r| {
            assert!(!r.automatic);
            r.reply.send(Decision::Approve).unwrap();
        })
        .unwrap();
        assert!(pins.set("tokens", true, |_| unreachable!()).is_err());
        assert!(pins.check("tokens", &a, reply(Decision::Later)).is_err());
    }
}
