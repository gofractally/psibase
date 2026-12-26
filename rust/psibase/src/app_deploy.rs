//! An app's upload and deploy, as actions: what `psibase files upload`
//! and `psibase files deploy` send, for every client that does the same
//! (the Files app's client plugin, `clpsi`, the `psibase` tool).
//!
//! NOTHING HERE READS A FILE, ASKS A NODE OR SIGNS. The caller gives the
//! folder's files and what the chain says now, and is given the actions
//! in the order they are sent; it signs and sends them its own way. So
//! this builds for a client plugin (wasm) as it does for a terminal.
//!
//! In order:
//! 1. [read_folder]: the folder's files become a [LocalApp] (its
//!    `psibase.json` read and held to the folder, the plan of its upload).
//! 2. [upload]: the transactions that store it, given what the chain has
//!    already ([crate::SitePlan::handles] asked of `r-ipfs`).
//! 3. [AppFolder::of_files] (or one read from the chain, for a folder
//!    that is in the account's files already), then [deploy]: THE ONE
//!    TRANSACTION that makes the folder the account's code and site, and
//!    keeps its place in the app store.

use crate::app_folder::{deploy_actions, AppManifest, CodeState, APP_MANIFEST, NODE_LOCAL_FILE};
use crate::app_profile::{AppProfile, APP_PROFILE};
use crate::files_format::{self, Cid, Digest};
use crate::services::{appstore, ipfs};
use crate::{AccountNumber, Action, ServiceWrapper, SitePlan};
use std::collections::HashSet;

/// The most file trees and folders one transaction of an upload stores,
/// and the most bytes their actions have together.
pub const MAX_STRUCTURE_ACTIONS: usize = 32;
pub const MAX_STRUCTURE_BYTES: usize = 256 * 1024;

/// A folder of the user's, as it will be in an account's files.
#[derive(Debug, Clone)]
pub struct LocalApp {
    /// What its `psibase.json` says. None: it has none (a folder of files
    /// that is not an app folder: it can be uploaded, not deployed).
    pub manifest: Option<AppManifest>,
    /// Everything the folder is stored as, and its id.
    pub plan: SitePlan,
}

/// The folder's files (`files`: path within the folder with the leading
/// `/`, as `/site/index.html`, and bytes), read as `account` would store
/// them: its `psibase.json`, if it has one, is held to the folder and to
/// the account, and the code files it names are stored where a
/// transaction can read them. `objective`: more files to store there
/// (paths with the leading `/`).
pub fn read_folder(
    account: AccountNumber,
    files: Vec<(String, Vec<u8>)>,
    objective: &[String],
) -> Result<LocalApp, anyhow::Error> {
    let manifest = match file_of(&files, APP_MANIFEST) {
        Some(bytes) => Some(AppManifest::parse(
            std::str::from_utf8(bytes)
                .map_err(|_| anyhow::anyhow!("{APP_MANIFEST} is not text"))?,
        )?),
        None => None,
    };
    let mut objective: Vec<String> = objective.to_vec();
    if let Some(manifest) = &manifest {
        manifest.check_folder(account, &files)?;
        objective.extend(
            manifest
                .code_files()
                .into_iter()
                .map(|(_, name)| format!("/{name}")),
        );
    }
    for name in &objective {
        if !files.iter().any(|(path, _)| path == name) {
            return Err(anyhow::anyhow!(
                "there is no file {} in the folder",
                name.trim_start_matches('/')
            ));
        }
    }
    let plan = SitePlan::with_tiers(account, files, |path| {
        objective.iter().any(|name| name == path)
    })?;
    Ok(LocalApp { manifest, plan })
}

/// The transactions of an upload, in the order they are sent.
#[derive(Debug, Clone)]
pub struct Upload {
    /// The chunks the chain lacks: EACH ACTION A TRANSACTION OF ITS OWN,
    /// in any order (they may be sent side by side).
    pub chunks: Vec<Action>,
    /// Then the file trees and folders, each naming what is stored before
    /// it: each entry one transaction, in this order.
    pub structure: Vec<Vec<Action>>,
    /// Last, the one write that gives the folder its name in the
    /// account's files. None: the account's files have this folder at
    /// that name already.
    pub name: Option<Action>,
}

impl Upload {
    /// How many transactions it is.
    pub fn transactions(&self) -> usize {
        self.chunks.len() + self.structure.len() + self.name.iter().count()
    }
}

/// What stores `plan` in `account`'s files at `path` (`/my-app`).
/// `have`: what the chain holds already, in the tier it must be in
/// ([SitePlan::stored_in_tier]). `at_path`: the id of the folder that is
/// at `path` now, if there is one.
pub fn upload(
    plan: &SitePlan,
    account: AccountNumber,
    have: &HashSet<Cid>,
    path: &str,
    at_path: Option<&str>,
) -> Upload {
    let mut rest = plan.structure_actions(account, have);
    let mut structure = Vec::new();
    while !rest.is_empty() {
        let mut n = 0;
        let mut bytes = 0;
        while n < rest.len() && n < MAX_STRUCTURE_ACTIONS && bytes < MAX_STRUCTURE_BYTES {
            bytes += rest[n].rawData.len();
            n += 1;
        }
        structure.push(rest.drain(..n).collect());
    }
    let id = plan.id.to_string();
    Upload {
        chunks: plan.chunk_actions(account, have),
        structure,
        name: (at_path != Some(id.as_str()))
            .then(|| ipfs::Wrapper::pack_from(account).setPath(path.to_string(), id)),
    }
}

/// What a deploy works from: the folder's place in the account's files,
/// its id, what its `psibase.json` says, each code file's hash.
#[derive(Debug, Clone)]
pub struct AppFolder {
    /// Where it is in the account's files: `/forum-1`.
    pub path: String,
    /// The folder's content id, as text.
    pub id: String,
    pub manifest: AppManifest,
    /// (sub, path in the folder, [deployed_code_hash] of the module)
    pub code: Vec<(u8, String, Digest)>,
    /// The folder carries `server/nodelocal.wasm`.
    pub node_local: bool,
    /// The folder has a `terms-of-service.md`.
    pub terms: bool,
    /// The folder's `profile.json`, as the store lists the app. None: it
    /// has none. `Err`: it has one the store would not take, and why.
    pub profile: Option<Result<AppProfile, String>>,
}

impl AppFolder {
    /// From the folder's own files (as [read_folder] takes them), for a
    /// folder that is at `path` of the account's files as it is here.
    /// `id`: its content id ([SitePlan::id]).
    pub fn of_files(
        path: &str,
        id: &str,
        manifest: AppManifest,
        files: &[(String, Vec<u8>)],
    ) -> Result<AppFolder, anyhow::Error> {
        let mut code = Vec::new();
        for (sub, name) in manifest.code_files() {
            let Some(bytes) = file_of(files, &name) else {
                return Err(anyhow::anyhow!(
                    "{APP_MANIFEST} names the code file {name}, and the folder has none"
                ));
            };
            code.push((sub, name, deployed_code_hash(bytes)));
        }
        Ok(AppFolder {
            path: path.to_string(),
            id: id.to_string(),
            manifest,
            code,
            node_local: file_of(files, NODE_LOCAL_FILE).is_some(),
            terms: file_of(files, files_format::APP_TERMS).is_some(),
            profile: file_of(files, APP_PROFILE).map(|bytes| profile_of(bytes)),
        })
    }
}

/// The hash `ipfs.deploy` sets a folder's code file under, and so the one
/// the account consents to with `authCode` and the one its account then
/// runs: of the module `module` as the file store hands it to `setCode`,
/// one Brotli stream that holds it NOT compressed
/// ([`crate::code_not_compressed`]; doc/consensus/claims.md, section 5).
/// (A folder that holds its code compressed is the app half of
/// gofractally/psibase#2480: the hash is then of the file as it is.)
pub fn deployed_code_hash(module: &[u8]) -> Digest {
    files_format::sha256(&crate::code_not_compressed(module))
}

fn file_of<'a>(files: &'a [(String, Vec<u8>)], name: &str) -> Option<&'a Vec<u8>> {
    files
        .iter()
        .find(|(path, _)| path.strip_prefix('/') == Some(name))
        .map(|(_, bytes)| bytes)
}

/// A folder's `profile.json`, read.
pub fn profile_of(bytes: &[u8]) -> Result<AppProfile, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| format!("{APP_PROFILE} is not text"))?;
    AppProfile::parse(text).map_err(|e| e.to_string())
}

/// What a deploy does about the app's place in the store.
#[derive(Debug, Clone, PartialEq)]
pub enum Relist {
    /// Nothing: the store does not show the app from its site, or the
    /// site stays the folder it is.
    No,
    /// The listing is sent again in the deploy's own transaction, with
    /// these words: the store shows the app from the new site.
    With(AppProfile),
    /// The app leaves the store with this deploy, and why.
    Leaves(String),
}

/// A store row of an app folder names the site by its id, and the store
/// shows the app only while the site still is that folder. So a deploy
/// that makes another folder the site takes the app out of the store
/// unless the same transaction lists it again.
///
/// `listed`: the id of the folder the store shows the app from now (None:
/// it does not show it). `site_before`: the id of the account's `/site`
/// now. `deployed`: the id of the folder being deployed.
pub fn relist(
    listed: Option<&str>,
    site_before: Option<&str>,
    deployed: &str,
    profile: &Option<Result<AppProfile, String>>,
) -> Relist {
    let from_site = listed.is_some() && listed == site_before;
    if !from_site || site_before == Some(deployed) {
        return Relist::No;
    }
    match profile {
        Some(Ok(profile)) => Relist::With(profile.clone()),
        Some(Err(why)) => Relist::Leaves(format!(
            "the folder's {APP_PROFILE} is not one the store takes ({why})"
        )),
        None => Relist::Leaves(format!("the folder has no {APP_PROFILE}")),
    }
}

/// A deploy, ready to send.
#[derive(Debug, Clone)]
pub struct Deploy {
    /// THE ONE TRANSACTION, sent by the app's account: all of it happens
    /// or none ([deploy_actions], and the store's listing where the app
    /// is in the store).
    pub actions: Vec<Action>,
    /// What it does about the app's place in the store.
    pub relist: Relist,
    /// The account's `/site` becomes another folder than it is.
    pub site_changes: bool,
}

/// The deploy of `folder` by `account`. What the chain says now: `code`,
/// each code file of the folder with the hash of what its account runs
/// ([CodeState::runs]); `site_before`, the id of the account's `/site`;
/// `listed`, the id of the folder the app store shows the app from.
pub fn deploy(
    account: AccountNumber,
    folder: &AppFolder,
    code: &[CodeState],
    site_before: Option<&str>,
    listed: Option<&str>,
) -> Deploy {
    let relist = relist(listed, site_before, &folder.id, &folder.profile);
    let mut actions = deploy_actions(account, &folder.path, &folder.manifest, code);
    if let Relist::With(profile) = &relist {
        // In the deploy's own transaction: the store never shows the app
        // from a site it no longer has, and never stops showing it.
        actions.push(appstore::Wrapper::pack_from(account).list(
            crate::site_files::SITE_PATH.to_string(),
            profile.name.clone(),
            profile.summary.clone(),
            profile.category.clone(),
        ));
    }
    Deploy {
        actions,
        relist,
        site_changes: site_before != Some(folder.id.as_str()),
    }
}

impl Deploy {
    /// What became of the app's place in the store, in words, once the
    /// transaction is in. `listed_before`: the store showed the app
    /// before the deploy. `listed_after`: it shows it now (asked again
    /// after the deploy: a roll-back to the folder the store's row names
    /// makes that row true again). `profile_ok`: the folder has a
    /// `profile.json` the store would take. None: nothing to say.
    ///
    /// Where the answer is `NotListed`, the caller says how its user
    /// lists a release (a deploy lists nothing by itself: an app that
    /// left the store with an earlier release looks the same from here
    /// as one that was never listed).
    pub fn store_outcome(
        &self,
        listed_before: bool,
        listed_after: bool,
        profile_ok: bool,
    ) -> Option<StoreOutcome> {
        match &self.relist {
            Relist::No if listed_before => None,
            Relist::No if listed_after => Some(StoreOutcome::Again),
            Relist::No if profile_ok => Some(StoreOutcome::NotListed),
            Relist::No => None,
            Relist::With(profile) => Some(StoreOutcome::Listed(profile.clone())),
            Relist::Leaves(why) => Some(StoreOutcome::Left(why.clone())),
        }
    }
}

/// See [Deploy::store_outcome].
#[derive(Debug, Clone, PartialEq)]
pub enum StoreOutcome {
    /// The app is in the store again: this folder is the one its listing
    /// names.
    Again,
    /// The app is not in the store, and this release could be listed.
    NotListed,
    /// The app is listed from its new site, with this release.
    Listed(AppProfile),
    /// The app has left the store with this release, and why.
    Left(String),
}

impl StoreOutcome {
    /// The outcome as a sentence about `account`.
    pub fn said(&self, account: AccountNumber) -> String {
        match self {
            StoreOutcome::Again => format!(
                "{account} is in the app store again: this folder is the one its listing names"
            ),
            StoreOutcome::NotListed => format!("{account} is not in the app store"),
            StoreOutcome::Listed(profile) => format!(
                "{}: {account} is listed in the app store from {account}/site ({}), with this release",
                profile.name, profile.category
            ),
            StoreOutcome::Left(why) => format!(
                "{account} HAS LEFT THE APP STORE with this release: it was listed from the site it had, and {why}"
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate as psibase;
    use crate::{account, MethodNumber};

    const PROFILE: &str = r#"{"name":"Notes","summary":"Notes you keep","category":"tools"}"#;

    fn folder(account: &str, profile: Option<&str>) -> (Vec<(String, Vec<u8>)>, LocalApp) {
        let mut files = vec![
            (
                "/psibase.json".to_string(),
                format!(r#"{{"account":"{account}","code":{{"server/service.wasm":""}}}}"#)
                    .into_bytes(),
            ),
            ("/server/service.wasm".to_string(), b"\0asm-one".to_vec()),
            ("/server/service.schema.json".to_string(), b"{}".to_vec()),
            ("/site/index.html".to_string(), b"<p>hello</p>".to_vec()),
        ];
        if let Some(profile) = profile {
            files.push(("/profile.json".to_string(), profile.as_bytes().to_vec()));
        }
        let app = read_folder(account.parse().unwrap(), files.clone(), &[]).unwrap();
        (files, app)
    }

    fn methods(actions: &[Action]) -> Vec<(AccountNumber, MethodNumber)> {
        actions.iter().map(|a| (a.service, a.method)).collect()
    }

    #[test]
    fn an_upload_is_chunks_then_structure_then_the_name() {
        let (_, app) = folder("rdnotes", None);
        let me = account!("rdnotes");
        let all = upload(&app.plan, me, &HashSet::new(), "/notes-1", None);
        assert!(!all.chunks.is_empty());
        assert!(!all.structure.is_empty());
        for batch in &all.structure {
            assert!(batch.len() <= MAX_STRUCTURE_ACTIONS);
        }
        assert_eq!(
            all.name.as_ref().map(|a| (a.service, a.method)),
            Some((ipfs::SERVICE, MethodNumber::from("setPath")))
        );
        assert_eq!(
            all.transactions(),
            all.chunks.len() + all.structure.len() + 1
        );

        // What the chain has is not sent again, and a folder that is at
        // its name already gets no write.
        let have: HashSet<Cid> = app.plan.handles().into_iter().collect();
        let id = app.plan.id.to_string();
        let none = upload(&app.plan, me, &have, "/notes-1", Some(&id));
        assert!(none.chunks.is_empty());
        assert!(none.structure.is_empty());
        assert!(none.name.is_none());
        assert_eq!(none.transactions(), 0);
    }

    #[test]
    fn a_folder_whose_manifest_is_for_another_account_is_refused() {
        let (files, _) = folder("rdnotes", None);
        assert!(read_folder(account!("somebody"), files, &[]).is_err());
    }

    #[test]
    fn a_deploy_is_one_transaction_that_keeps_the_apps_place_in_the_store() {
        let (files, app) = folder("rdnotes", Some(PROFILE));
        let me = account!("rdnotes");
        let id = app.plan.id.to_string();
        let folder = AppFolder::of_files("/notes-2", &id, app.manifest.unwrap(), &files).unwrap();
        assert_eq!(folder.code.len(), 1);
        // The hash is of the module as the file store hands it to
        // setCode: a Brotli stream that holds its 8 bytes not compressed
        // (written out here: 3 bytes that say so, the module, the end).
        assert_eq!(
            folder.code[0].2,
            files_format::sha256(&[&[0x70, 0x00, 0x10][..], b"\0asm-one", &[0x03]].concat())
        );
        let code: Vec<CodeState> = folder
            .code
            .iter()
            .cloned()
            .map(|(sub, name, hash)| CodeState {
                sub,
                name,
                hash,
                runs: None,
            })
            .collect();

        // Listed from the site it has, and the site becomes this folder:
        // the listing goes in the same transaction, last.
        let listed = deploy(me, &folder, &code, Some("old"), Some("old"));
        assert!(matches!(listed.relist, Relist::With(_)));
        assert!(listed.site_changes);
        let sent = methods(&listed.actions);
        assert_eq!(
            sent.last(),
            Some(&(appstore::SERVICE, MethodNumber::from("list")))
        );
        assert_eq!(
            sent[sent.len() - 2],
            (ipfs::SERVICE, MethodNumber::from("deploy"))
        );
        assert_eq!(
            listed.store_outcome(true, true, true).unwrap().said(me),
            "Notes: rdnotes is listed in the app store from rdnotes/site (tools), with this release"
        );

        // Not in the store: nothing is listed by a deploy.
        let unlisted = deploy(me, &folder, &code, Some("old"), None);
        assert_eq!(unlisted.relist, Relist::No);
        assert_eq!(
            methods(&unlisted.actions).last(),
            Some(&(ipfs::SERVICE, MethodNumber::from("deploy")))
        );
        assert_eq!(
            unlisted.store_outcome(false, false, true),
            Some(StoreOutcome::NotListed)
        );
        // (a roll-back to the folder the store's row names)
        assert_eq!(
            unlisted.store_outcome(false, true, true),
            Some(StoreOutcome::Again)
        );
        assert_eq!(unlisted.store_outcome(false, false, false), None);

        // The same folder again: the site does not change.
        let again = deploy(me, &folder, &code, Some(&id), Some(&id));
        assert_eq!(again.relist, Relist::No);
        assert!(!again.site_changes);
        assert_eq!(again.store_outcome(true, true, true), None);
    }

    #[test]
    fn a_listed_app_deployed_without_a_profile_leaves_the_store_and_says_so() {
        let (files, app) = folder("rdnotes", None);
        let me = account!("rdnotes");
        let id = app.plan.id.to_string();
        let folder = AppFolder::of_files("/notes-3", &id, app.manifest.unwrap(), &files).unwrap();
        let out = deploy(me, &folder, &[], Some("old"), Some("old"));
        assert!(matches!(out.relist, Relist::Leaves(_)));
        assert!(methods(&out.actions)
            .iter()
            .all(|(service, _)| *service != appstore::SERVICE));
        assert!(out
            .store_outcome(true, false, false)
            .unwrap()
            .said(me)
            .starts_with("rdnotes HAS LEFT THE APP STORE with this release"));
    }
}

#[cfg(test)]
mod relist_tests {
    use super::{relist, Relist};
    use crate::app_profile::AppProfile;

    fn profile() -> AppProfile {
        AppProfile::parse(r#"{"name":"Notes","summary":"Keep notes","category":"tools"}"#).unwrap()
    }

    #[test]
    fn a_deploy_that_changes_the_site_of_a_listed_app_lists_it_again() {
        let good = Some(Ok(profile()));
        // Listed from its site, and the site becomes another folder
        assert_eq!(
            relist(Some("old"), Some("old"), "new", &good),
            Relist::With(profile())
        );
        // The same folder again: the listing stays true by itself
        assert_eq!(relist(Some("old"), Some("old"), "old", &good), Relist::No);
        // Not shown by the store: a deploy lists nothing on its own
        assert_eq!(relist(None, Some("old"), "new", &good), Relist::No);
        assert_eq!(relist(None, None, "new", &good), Relist::No);
        // Listed from a folder of its own (an app installed as a
        // package): the site's change does not touch the listing
        assert_eq!(
            relist(Some("listing"), Some("old"), "new", &good),
            Relist::No
        );
    }

    #[test]
    fn without_a_profile_the_app_leaves_the_store_and_the_deploy_says_so() {
        assert_eq!(
            relist(Some("old"), Some("old"), "new", &None),
            Relist::Leaves("the folder has no profile.json".to_string())
        );
        let Relist::Leaves(why) = relist(
            Some("old"),
            Some("old"),
            "new",
            &Some(Err("no such category".to_string())),
        ) else {
            panic!()
        };
        assert_eq!(
            why,
            "the folder's profile.json is not one the store takes (no such category)"
        );
    }
}
