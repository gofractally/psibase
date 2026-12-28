//! An app's upload and deploy, as actions: what `psibase files upload`
//! and `psibase files deploy` send, for every client that does the same
//! (the Files app's client plugin, `psicl`, the `psibase` tool).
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
//! 3. [AppFolder::of_files] (or [AppFolder::of_stored], for a folder
//!    that is in the account's files already: the same checks and the
//!    same hash of each code file), then [deploy]: THE ONE
//!    TRANSACTION that makes the folder the account's code and site,
//!    publishes it (the account's code entry of its pages, and the file
//!    store's follow: [crate::publish_actions]) and keeps its place in
//!    the app store.

use crate::app_folder::{
    code_account, deploy_actions, AppManifest, CodeState, APP_MANIFEST, NODE_LOCAL_FILE,
    VALIDATOR_SUB,
};
use crate::app_profile::{AppProfile, APP_PROFILE};
use crate::files_format::{self, Cid, Digest};
use crate::services::{appstore, ipfs};
use crate::site_files::SITE_PATH;
use crate::{publish_actions, AccountNumber, Action, ServiceWrapper, SitePlan};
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

/// THE CHECKS OF AN APP FOLDER, for a folder of a directory and for one
/// that is in an account's files already: what the `psibase.json` among
/// `files` says (path within the folder with the leading `/`, and the
/// bytes as they are stored), read by the one reader
/// ([AppManifest::parse]) and held to the folder and to `account`, which
/// deploys it ([AppManifest::check_folder]). None: the folder has no
/// `psibase.json`, and is no app folder.
pub fn checked_manifest(
    account: AccountNumber,
    files: &[(String, Vec<u8>)],
) -> Result<Option<AppManifest>, anyhow::Error> {
    let Some(bytes) = file_of(files, APP_MANIFEST) else {
        return Ok(None);
    };
    let manifest = AppManifest::parse(
        std::str::from_utf8(bytes).map_err(|_| anyhow::anyhow!("{APP_MANIFEST} is not text"))?,
    )?;
    manifest.check_folder(account, files)?;
    Ok(Some(manifest))
}

/// The folder's files (`files`: path within the folder with the leading
/// `/`, as `/site/index.html`, and bytes), read as `account` would store
/// them: its `psibase.json`, if it has one, is held to the folder and to
/// the account ([checked_manifest]), and the code files it names are
/// stored where a transaction can read them. `objective`: more files to
/// store there (paths with the leading `/`).
pub fn read_folder(
    account: AccountNumber,
    files: Vec<(String, Vec<u8>)>,
    objective: &[String],
) -> Result<LocalApp, anyhow::Error> {
    let manifest = checked_manifest(account, &files)?;
    let mut objective: Vec<String> = objective.to_vec();
    if let Some(manifest) = &manifest {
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
    /// Last, ONE TRANSACTION: the write that gives the folder its name
    /// in the account's files (`names`) and, where that name is `/site`,
    /// what publishes the folder as the account's pages (`publishes`).
    /// Empty: nothing is left to send.
    pub last: Vec<Action>,
    /// `last` gives the folder its name. False: the account's files have
    /// this folder at that name already.
    pub names: bool,
    /// `last` publishes the folder as the account's pages
    /// ([crate::publish_actions]: the account's own code entry, then the
    /// file store's follow). So an upload to `/site` always has a last
    /// transaction: where the entry names the folder already and the
    /// store holds it, the two change nothing.
    pub publishes: bool,
    /// `last` changes the folder kept at `/site` and publishes nothing:
    /// the upload is to a path BELOW `/site` (`/site/img`), and the write
    /// that names the folder there makes the folder at `/site` anew. What
    /// the account's address serves is what its code entry names, so the
    /// pages are as they were ([Upload::not_published] is what a tool
    /// says then).
    pub below_site: bool,
}

impl Upload {
    /// How many transactions it is.
    pub fn transactions(&self) -> usize {
        self.chunks.len() + self.structure.len() + usize::from(!self.last.is_empty())
    }

    /// The one line a tool prints after an upload that changed the folder
    /// kept at `/site` and published nothing (`below_site`), with the
    /// command that publishes. None: there is nothing of the kind to say.
    pub fn not_published(&self, account: AccountNumber) -> Option<String> {
        self.below_site.then(|| {
            format!(
                "The folder kept at {account}{SITE_PATH} changed and is NOT published: what the \
                 address of {account} serves is as it was. To publish it: psibase files upload \
                 <the directory of the whole site> --to site -S {account}"
            )
        })
    }
}

/// What a listing of an account's files says of an app folder beside its
/// name: that it is one, and, where its id is the id of the folder kept
/// at `/site`, that it is kept there too (the same folder under another
/// name). `path`: the folder's own path; `id`: its id; `site`: the id of
/// the folder kept at `/site`, if one is. Of `/site` itself no more is
/// said: it is that folder. The note is of the path alone and says
/// nothing of what the account's address serves, which is what its code
/// entry names and the file store holds as published: a listing reads
/// neither.
pub fn app_folder_notes(path: &str, id: &str, site: Option<&str>) -> Vec<&'static str> {
    let mut notes = vec!["app folder"];
    if path != SITE_PATH && site == Some(id) {
        notes.push("kept at /site");
    }
    notes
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
    let names = at_path != Some(id.as_str());
    // A folder named `/site` is the account's pages only once the
    // account's code entry names it and the file store holds what the
    // entry names: the name alone publishes nothing.
    let publishes = path == SITE_PATH;
    // A path below `/site` is a place inside the folder kept there: the
    // write that names it changes that folder, and nothing is published.
    let below_site = names
        && path
            .strip_prefix(SITE_PATH)
            .is_some_and(|below| below.starts_with('/'));
    let mut last = Vec::new();
    if names {
        last.push(ipfs::Wrapper::pack_from(account).setPath(path.to_string(), id));
    }
    if publishes {
        last.extend(publish_actions(account, &plan.id));
    }
    Upload {
        chunks: plan.chunk_actions(account, have),
        structure,
        last,
        names,
        publishes,
        below_site,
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
    /// (sub, path in the folder, the hash the chain sets the file's code
    /// under: [deployed_code_hash], which is not the hash of the file)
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

    /// From a folder that is in `account`'s files already, at `path` and
    /// with the content id `id`, for a deploy of what is stored (a
    /// roll-back). `files`: every file of that folder as the store holds
    /// it, in the form [read_folder] takes a directory's (a file stored
    /// compressed under its name with `.br`, as its stored bytes).
    ///
    /// THE STORED FOLDER GOES THE ROAD OF A DIRECTORY: the same checks
    /// ([checked_manifest]) and then [AppFolder::of_files], so each code
    /// file's hash is formed by the one function that forms it
    /// ([deployed_code_hash]). It has no check and no hash of its own.
    /// What it does not pass through is the plan of an upload
    /// ([read_folder]): the folder is stored already, and nothing of it is
    /// sent.
    pub fn of_stored(
        account: AccountNumber,
        path: &str,
        id: &str,
        files: &[(String, Vec<u8>)],
    ) -> Result<AppFolder, anyhow::Error> {
        let Some(manifest) = checked_manifest(account, files)? else {
            return Err(anyhow::anyhow!(
                "the folder {path} of {account}'s files has no {APP_MANIFEST}: it is not an app folder"
            ));
        };
        AppFolder::of_files(path, id, manifest, files)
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
    /// or none ([deploy_actions]; what publishes the folder as the
    /// account's pages, [crate::publish_actions]; and the store's listing
    /// where the app is in the store).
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
///
/// Refused where `folder.id` is not the content id of a folder.
pub fn deploy(
    account: AccountNumber,
    folder: &AppFolder,
    code: &[CodeState],
    site_before: Option<&str>,
    listed: Option<&str>,
) -> Result<Deploy, anyhow::Error> {
    let Some(id) = Cid::parse(&folder.id).filter(|id| !id.is_raw()) else {
        return Err(anyhow::anyhow!(
            "{} is not the content id of a folder: nothing can be deployed from it",
            folder.id
        ));
    };
    let relist = relist(listed, site_before, &folder.id, &folder.profile);
    let mut actions = deploy_actions(account, &folder.path, &folder.manifest, code);
    // THE PAGES ARE PUBLISHED in the deploy's own transaction, once the
    // store's `deploy` has made the folder the account's `/site`: the
    // account's own code entry names the folder, then the file store
    // follows the entry. The store's `deploy` does neither, and the pages
    // are served only while what the store holds is what the entry names.
    actions.extend(publish_actions(account, &id));
    if let Relist::With(profile) = &relist {
        // In the deploy's own transaction: the store never shows the app
        // from a site it no longer has, and never stops showing it.
        actions.push(appstore::Wrapper::pack_from(account).list(
            SITE_PATH.to_string(),
            profile.name.clone(),
            profile.summary.clone(),
            profile.category.clone(),
        ));
    }
    Ok(Deploy {
        actions,
        relist,
        site_changes: site_before != Some(folder.id.as_str()),
    })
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

/// What a deploy says of the folder's validator, once the transaction is
/// in. The validator is the code file that `psibase.json` gives `"+255"`
/// ([VALIDATOR_SUB]); `code` is the folder's code files, as [deploy] is
/// given them. None: the folder has no validator, and nothing is said.
///
/// A claim names the code that checks it by the hash of that code, and
/// any stored code may be named: no flag, and nothing more for a deploy
/// to do (doc/consensus/claims.md, section 5 and "Uploading verify
/// code"). So the note says the hash, which is what a claim's `verifier`
/// holds: the one the chain keeps the file's code under
/// ([deployed_code_hash]), as a code's hash is written everywhere, its
/// 32 bytes as 64 hex digits in lower case.
pub fn validator_note(account: AccountNumber, code: &[CodeState]) -> Option<String> {
    let validator = code.iter().find(|file| file.sub == VALIDATOR_SUB)?;
    Some(format!(
        "{} is now the code of {}. A claim names it by the hash of its code (the claim's verifier): {}",
        validator.name,
        code_account(account, VALIDATOR_SUB),
        files_format::hex(&validator.hash)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate as psibase;
    use crate::services::setcode;
    use crate::{account, MethodNumber, SITE_KIND};

    const PROFILE: &str = r#"{"name":"Notes","summary":"Notes you keep","category":"tools"}"#;

    fn folder(account: &str, profile: Option<&str>) -> (Vec<(String, Vec<u8>)>, LocalApp) {
        let mut files = vec![
            (
                "/psibase.json".to_string(),
                format!(r#"{{"account":"{account}","code":{{"server/{account}.wasm":""}}}}"#)
                    .into_bytes(),
            ),
            (format!("/server/{account}.wasm"), b"\0asm-one".to_vec()),
            (format!("/server/{account}.schema.json"), b"{}".to_vec()),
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

    /// The two actions that publish `id` as `me`'s pages, held to what
    /// they must say: the account's OWN code entry of its pages, whose
    /// hash read as a content id is the folder's id, then the file
    /// store's follow of that account.
    fn assert_publishes(pair: &[Action], me: AccountNumber, id: &str) {
        assert_eq!(
            pair.iter()
                .map(|a| (a.sender, a.service, a.method))
                .collect::<Vec<_>>(),
            [
                (me, setcode::SERVICE, MethodNumber::from("setEntry")),
                (me, ipfs::SERVICE, MethodNumber::from("followEntry")),
            ]
        );
        let (of, kind, hash) =
            psio::from_pssz::<(AccountNumber, u8, [u8; 32])>(&pair[0].rawData).unwrap();
        assert_eq!((of, kind), (me, SITE_KIND));
        assert_eq!(Cid::node(hash).to_string(), id);
        assert_eq!(
            psio::from_pssz::<(AccountNumber,)>(&pair[1].rawData).unwrap(),
            (me,)
        );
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
            methods(&all.last),
            [(ipfs::SERVICE, MethodNumber::from("setPath"))]
        );
        assert!(all.names && !all.publishes);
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
        assert!(none.last.is_empty());
        assert!(!none.names && !none.publishes);
        assert_eq!(none.transactions(), 0);
    }

    /// A FOLDER NAMED `/site` IS THE ACCOUNT'S PAGES ONLY ONCE IT IS
    /// PUBLISHED: the account's code entry names it and the file store
    /// follows the entry. An upload to `/site` sends the name and the two
    /// that publish in its LAST transaction, all three together; it sends
    /// the two where the name is in place already; and an upload to any
    /// other name publishes nothing.
    #[test]
    fn an_upload_to_the_site_folder_publishes_it_in_its_last_transaction() {
        let (_, app) = folder("rdnotes", None);
        let me = account!("rdnotes");
        let id = app.plan.id.to_string();

        let first = upload(&app.plan, me, &HashSet::new(), "/site", None);
        assert!(first.names && first.publishes);
        assert_eq!(first.last.len(), 3);
        assert_eq!(
            (
                first.last[0].sender,
                first.last[0].service,
                first.last[0].method
            ),
            (me, ipfs::SERVICE, MethodNumber::from("setPath"))
        );
        assert_eq!(
            psio::from_pssz::<(String, String)>(&first.last[0].rawData).unwrap(),
            ("/site".to_string(), id.clone())
        );
        assert_publishes(&first.last[1..], me, &id);
        assert_eq!(
            first.transactions(),
            first.chunks.len() + first.structure.len() + 1
        );

        // The name is in place: what publishes is sent all the same (a
        // folder at `/site` may be one no entry names).
        let have: HashSet<Cid> = app.plan.handles().into_iter().collect();
        let again = upload(&app.plan, me, &have, "/site", Some(&id));
        assert!(!again.names && again.publishes);
        assert_publishes(&again.last, me, &id);
        assert_eq!(again.transactions(), 1);

        // Another name, even one that begins like it: only the name.
        let other = upload(&app.plan, me, &HashSet::new(), "/site-2", None);
        assert_eq!(
            methods(&other.last),
            [(ipfs::SERVICE, MethodNumber::from("setPath"))]
        );
        assert!(!other.publishes);
    }

    /// AN UPLOAD BELOW `/site` PUBLISHES NOTHING, AND THE TOOL SAYS SO. The
    /// write that names `/site/img` changes the folder kept at `/site`,
    /// and what the account's address serves is what its code entry names:
    /// the pages are as they were. The tool says that in one line, with
    /// the command that publishes. It says nothing of the kind after an
    /// upload that published (`/site` itself), one to another name, or one
    /// that changed nothing.
    // FAULT: the line is left out below `/site`, so a person takes the
    // changed folder for what is served; or it is said where the upload
    // published, where the name only begins like `/site`, or where
    // nothing changed.
    #[test]
    fn an_upload_below_the_site_folder_says_it_is_not_published_and_how_to_publish() {
        let (_, app) = folder("rdnotes", None);
        let me = account!("rdnotes");
        let nothing = HashSet::new();
        const LINE: &str =
            "The folder kept at rdnotes/site changed and is NOT published: what the \
            address of rdnotes serves is as it was. To publish it: psibase files upload <the \
            directory of the whole site> --to site -S rdnotes";

        for path in ["/site/img", "/site/a/b"] {
            let below = upload(&app.plan, me, &nothing, path, None);
            // The name, and nothing that publishes.
            assert_eq!(
                methods(&below.last),
                [(ipfs::SERVICE, MethodNumber::from("setPath"))],
                "{path}"
            );
            assert!(below.names && !below.publishes, "{path}");
            assert_eq!(below.not_published(me).as_deref(), Some(LINE), "{path}");
        }

        // `/site` itself: published, in the same transaction.
        let site = upload(&app.plan, me, &nothing, "/site", None);
        assert!(site.publishes);
        assert_eq!(site.not_published(me), None);
        // Another name, one that begins like it, one that has it further in.
        for path in ["/notes-1", "/site-2", "/sites/img", "/kept/site/img"] {
            let other = upload(&app.plan, me, &nothing, path, None);
            assert_eq!(other.not_published(me), None, "{path}");
        }
        // Below `/site`, and the folder is there already: nothing is
        // written, so the kept folder did not change.
        let have: HashSet<Cid> = app.plan.handles().into_iter().collect();
        let id = app.plan.id.to_string();
        let same = upload(&app.plan, me, &have, "/site/img", Some(&id));
        assert!(same.last.is_empty());
        assert_eq!(same.not_published(me), None);
    }

    /// A LISTING SAYS WHERE A FOLDER IS KEPT, NOT WHAT IS SERVED. An app
    /// folder whose id is the id of the folder kept at `/site` is noted as
    /// kept there, under whatever other name it is listed; a folder of
    /// another id is not, nor is `/site` itself, nor any folder where
    /// nothing is kept at `/site`. The word is of the path: the listing
    /// reads neither the account's code entry nor what the file store
    /// holds as published.
    // FAULT: the note is given whatever the folder's id, or to `/site`
    // itself; or its word says the folder is what the address serves.
    #[test]
    fn a_listing_notes_an_app_folder_kept_at_site_by_its_id() {
        let (kept, other) = ("bafy-kept", "bafy-other");
        const KEPT: [&str; 2] = ["app folder", "kept at /site"];
        const PLAIN: [&str; 1] = ["app folder"];

        // The same folder under another name, at the top or further in.
        for path in ["/todo-2", "/releases/site"] {
            assert_eq!(app_folder_notes(path, kept, Some(kept)), KEPT, "{path}");
        }
        // A folder of another id.
        assert_eq!(app_folder_notes("/todo-1", other, Some(kept)), PLAIN);
        // `/site` itself.
        assert_eq!(app_folder_notes("/site", kept, Some(kept)), PLAIN);
        // Nothing is kept at `/site`.
        assert_eq!(app_folder_notes("/todo-2", kept, None), PLAIN);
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
        // the listing goes in the same transaction, last. Before it the
        // folder is PUBLISHED, right after the store's `deploy` made it
        // the account's `/site`: the account's own code entry, then the
        // store's follow.
        let listed = deploy(me, &folder, &code, Some("old"), Some("old")).unwrap();
        assert!(matches!(listed.relist, Relist::With(_)));
        assert!(listed.site_changes);
        let sent = methods(&listed.actions);
        let n = sent.len();
        assert_eq!(
            sent.last(),
            Some(&(appstore::SERVICE, MethodNumber::from("list")))
        );
        assert_eq!(sent[n - 4], (ipfs::SERVICE, MethodNumber::from("deploy")));
        assert_publishes(&listed.actions[n - 3..n - 1], me, &id);
        assert_eq!(
            listed.store_outcome(true, true, true).unwrap().said(me),
            "Notes: rdnotes is listed in the app store from rdnotes/site (tools), with this release"
        );

        // Not in the store: nothing is listed by a deploy. It ends with
        // the store's `deploy` and the two that publish.
        let unlisted = deploy(me, &folder, &code, Some("old"), None).unwrap();
        assert_eq!(unlisted.relist, Relist::No);
        let n = unlisted.actions.len();
        assert_eq!(
            methods(&unlisted.actions)[n - 3],
            (ipfs::SERVICE, MethodNumber::from("deploy"))
        );
        assert_publishes(&unlisted.actions[n - 2..], me, &id);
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

        // The same folder again: the site does not change. What
        // publishes is sent all the same: the path says nothing of what
        // the entry names.
        let again = deploy(me, &folder, &code, Some(&id), Some(&id)).unwrap();
        assert_eq!(again.relist, Relist::No);
        assert!(!again.site_changes);
        assert_eq!(again.store_outcome(true, true, true), None);
        let n = again.actions.len();
        assert_publishes(&again.actions[n - 2..], me, &id);

        // What is no folder's id is refused, in words: an id that is not
        // one, and the id of a file.
        let of = |id: String| AppFolder {
            id,
            ..folder.clone()
        };
        assert_eq!(
            deploy(me, &of("old".to_string()), &code, None, None)
                .unwrap_err()
                .to_string(),
            "old is not the content id of a folder: nothing can be deployed from it"
        );
        let file = Cid::of_chunk(b"a file").to_string();
        assert_eq!(
            deploy(me, &of(file.clone()), &code, None, None)
                .unwrap_err()
                .to_string(),
            format!("{file} is not the content id of a folder: nothing can be deployed from it")
        );
    }

    /// The files of an app folder of `rdnotes` that holds a service and
    /// its query service, as either road of a deploy is given them.
    fn two_code_files() -> Vec<(String, Vec<u8>)> {
        let file = |path: &str, bytes: &[u8]| (path.to_string(), bytes.to_vec());
        vec![
            file(
                "/psibase.json",
                br#"{"account":"rdnotes","code":{"server/rdnotes.wasm":"","server/rdnotes-query.wasm":"+1"}}"#,
            ),
            file("/server/rdnotes.wasm", b"\0asm-one"),
            file("/server/rdnotes.schema.json", b"{}"),
            file("/server/rdnotes-query.wasm", b"\0asm-two"),
            file("/server/rdnotes-query.schema.json", b"{}"),
            file("/site/index.html", b"<p>hello</p>"),
        ]
    }

    /// What `me` consents to in the deploy of `folder`: the account and
    /// the hash of each `setcode.authCode` of its one transaction, in
    /// order. `running`: the hash of the code each sub-account runs now
    /// (one that is not named runs none).
    fn consents(
        me: AccountNumber,
        folder: &AppFolder,
        running: &[(u8, Digest)],
    ) -> Vec<(AccountNumber, Digest)> {
        let code: Vec<CodeState> = folder
            .code
            .iter()
            .cloned()
            .map(|(sub, name, hash)| CodeState {
                sub,
                name,
                hash,
                runs: running
                    .iter()
                    .find(|(of, _)| *of == sub)
                    .map(|(_, hash)| *hash),
            })
            .collect();
        deploy(me, folder, &code, None, None)
            .unwrap()
            .actions
            .iter()
            .filter(|action| {
                (action.service, action.method)
                    == (setcode::SERVICE, MethodNumber::from("authCode"))
            })
            .map(|action| {
                let (account, hash, _, _) =
                    psio::from_pssz::<(AccountNumber, Digest, u8, u8)>(&action.rawData).unwrap();
                (account, hash)
            })
            .collect()
    }

    /// A DEPLOY OF A STORED FOLDER CONSENTS TO THE HASH THE CHAIN SETS ITS
    /// CODE UNDER (gofractally/psibase#3525). `ipfs.deploy` hands `setCode`
    /// each code file as one Brotli stream that holds the module not
    /// compressed, and `setCode` wants the account's consent to the hash
    /// of that stream. A folder read from the account's files is
    /// consented to with that hash, which is the one a folder read from a
    /// directory is consented to with; and a code file whose account runs
    /// it already gets no consent at all.
    // FAULT: the road of a stored folder hashes the file's own bytes. Its
    // `authCode` then names a hash `setCode` never forms, so the deploy is
    // refused wherever the code changed, and every code file looks
    // changed, since no account's code has that hash.
    #[test]
    fn a_deploy_of_a_stored_folder_consents_to_the_hash_the_chain_sets_its_code_under() {
        let files = two_code_files();
        let me = account!("rdnotes");
        let app = read_folder(me, files.clone(), &[]).unwrap();
        let id = app.plan.id.to_string();
        let stored = AppFolder::of_stored(me, "/notes-1", &id, &files).unwrap();

        // The stream of each module, written out: 3 bytes that say 8
        // bytes follow not compressed, the module, the end.
        let stream = |module: &[u8; 8]| [&[0x70, 0x00, 0x10][..], module, &[0x03]].concat();
        let set_under = [
            (me, files_format::sha256(&stream(b"\0asm-one"))),
            (
                account!("rdnotes+1"),
                files_format::sha256(&stream(b"\0asm-two")),
            ),
        ];
        assert_eq!(consents(me, &stored, &[]), set_under);
        // (which is not the hash of the file as the folder holds it)
        assert_ne!(set_under[0].1, files_format::sha256(b"\0asm-one"));

        // The road from a directory consents to the same.
        let local = AppFolder::of_files("/notes-1", &id, app.manifest.unwrap(), &files).unwrap();
        assert_eq!(consents(me, &local, &[]), set_under);
        assert_eq!(stored.code, local.code);

        // The accounts run that code already (the hashes the chain
        // recorded when it set it): nothing is consented to. And with
        // the service's code another: its consent alone.
        let runs_all = [(0, set_under[0].1), (1, set_under[1].1)];
        assert_eq!(consents(me, &stored, &runs_all), []);
        let runs_other = [(0, [9u8; 32]), (1, set_under[1].1)];
        assert_eq!(consents(me, &stored, &runs_other), [set_under[0]]);
    }

    /// A STORED FOLDER IS REFUSED FOR WHAT A FOLDER OF A DIRECTORY IS
    /// REFUSED FOR, IN THE SAME WORDS (gofractally/psibase#3525): its
    /// `psibase.json` is read by the one reader, and it is held to the
    /// folder and to the account by the one check.
    // FAULT: the road of a stored folder has checks of its own, and fewer:
    // it deploys a folder whose code file is no module, one that carries a
    // `.wasm` under `server/` that `psibase.json` does not name, one whose
    // site settings are not what `psibase.json` says, or one whose
    // `psibase.json` has a member that is none.
    #[test]
    fn a_stored_folder_is_refused_for_what_a_folder_of_a_directory_is_refused_for() {
        let me = account!("rdnotes");
        let good = two_code_files();
        let with = |name: &str, bytes: &[u8]| {
            let mut files = good.clone();
            files.retain(|(path, _)| path != name);
            files.push((name.to_string(), bytes.to_vec()));
            files
        };
        let without = |name: &str| {
            let mut files = good.clone();
            files.retain(|(path, _)| path != name);
            files
        };
        // The folder as it is: both roads take it.
        read_folder(me, good.clone(), &[]).unwrap();
        AppFolder::of_stored(me, "/notes-1", "an id", &good).unwrap();

        let cases = [
            (
                with("/server/rdnotes.wasm", b"\x1b\x00brotli"),
                "the code file server/rdnotes.wasm is not a WebAssembly module as compiled",
            ),
            (
                with("/server/other.wasm", b"\0asm"),
                "the folder holds the code file server/other.wasm, and psibase.json does not name it",
            ),
            (
                with("/server/rdnotes-index1.wasm.br", b"x"),
                "server/rdnotes-index1.wasm.br is compressed code, which cannot be deployed yet",
            ),
            (
                without("/server/rdnotes-query.wasm"),
                "psibase.json names the code file server/rdnotes-query.wasm, and the folder has none",
            ),
            (
                without("/server/rdnotes-query.schema.json"),
                "the code file server/rdnotes-query.wasm has no schema beside it",
            ),
            (
                with("/site/_spa", b""),
                "psibase.json says single-page is false, and the folder has a file site/_spa",
            ),
            (
                with("/site/_csp", b"default-src 'none';"),
                "psibase.json's content-policy is not the text of the folder's file site/_csp",
            ),
            (
                with("/psibase.json", br#"{"account":"rdnotes","name":"Notes"}"#),
                "psibase.json: unknown field `name`",
            ),
            (
                with("/psibase.json", b"\xff"),
                "psibase.json is not text",
            ),
        ];
        for (files, words) in cases {
            let directory = read_folder(me, files.clone(), &[]).unwrap_err().to_string();
            assert!(directory.starts_with(words), "{words}: {directory}");
            let stored = match AppFolder::of_stored(me, "/notes-1", "an id", &files) {
                Err(refused) => refused.to_string(),
                Ok(_) => panic!("the stored folder was taken, and a directory is refused: {words}"),
            };
            assert_eq!(stored, directory);
        }

        // Built for another account: the same words too.
        let other = account!("somebody");
        assert_eq!(
            AppFolder::of_stored(other, "/notes-1", "an id", &good)
                .unwrap_err()
                .to_string(),
            read_folder(other, good.clone(), &[])
                .unwrap_err()
                .to_string()
        );

        // A folder with no `psibase.json` can be stored, and is no app
        // folder: nothing is deployed from it.
        let plain = without("/psibase.json");
        assert!(read_folder(me, plain.clone(), &[])
            .unwrap()
            .manifest
            .is_none());
        assert_eq!(
            AppFolder::of_stored(me, "/notes-1", "an id", &plain)
                .unwrap_err()
                .to_string(),
            "the folder /notes-1 of rdnotes's files has no psibase.json: it is not an app folder"
        );
    }

    /// WHAT A DEPLOY SAYS OF A VALIDATOR (gofractally/psibase#3538): that
    /// the file is now the code of the account's sub-account 255, and the
    /// hash of that code, which is what a claim names it by: the claim's
    /// `verifier` (doc/consensus/claims.md, sections 2 and 5). The hash is
    /// the one the chain keeps the code under, and is written as a code's
    /// hash is written everywhere: its 32 bytes as 64 hex digits, in lower
    /// case. A folder with no validator gets no such note.
    // FAULT: the note says the code "is not a validator yet", and that a
    // claim is checked only by a service that has the verify flag: the
    // rule from before a claim named its code by the hash.
    #[test]
    fn a_deploy_says_the_hash_a_claim_names_the_validator_by() {
        let file = |path: &str, bytes: &[u8]| (path.to_string(), bytes.to_vec());
        let files = vec![
            file(
                "/psibase.json",
                br#"{"account":"rdnotes","code":{"server/rdnotes.wasm":"","server/rdnotes-validate.wasm":"+255"}}"#,
            ),
            file("/server/rdnotes.wasm", b"\0asm-one"),
            file("/server/rdnotes.schema.json", b"{}"),
            file("/server/rdnotes-validate.wasm", b"\0asm-val"),
            file("/server/rdnotes-validate.schema.json", b"{}"),
            file("/site/index.html", b"<p>hello</p>"),
        ];
        let me = account!("rdnotes");
        let app = read_folder(me, files.clone(), &[]).unwrap();
        let id = app.plan.id.to_string();
        let folder = AppFolder::of_files("/notes-1", &id, app.manifest.unwrap(), &files).unwrap();
        // What the chain says of each code file before the deploy: none
        // of the accounts runs code (`set`: false), or each runs the
        // folder's already.
        let code = |folder: &AppFolder, set: bool| -> Vec<CodeState> {
            folder
                .code
                .iter()
                .cloned()
                .map(|(sub, name, hash)| CodeState {
                    sub,
                    name,
                    hash,
                    runs: set.then_some(hash),
                })
                .collect()
        };

        // The hash of the validator's code as `setCode` is given it: the
        // stream of the module, written out (3 bytes that say 8 bytes
        // follow not compressed, the module, the end). Not the hash of
        // the file, and not the hash of the service's code.
        const HASH: &str = "ad2cc93c5d6e89daa56b335771c0d8f57f77b4164e4eb87f6ec8b7f2481f06ef";
        let stream = [&[0x70, 0x00, 0x10][..], b"\0asm-val", &[0x03]].concat();
        assert_eq!(
            files_format::unhex(HASH),
            Some(files_format::sha256(&stream).to_vec())
        );

        let said = format!(
            "server/rdnotes-validate.wasm is now the code of rdnotes+255. A claim names it by the hash of its code (the claim's verifier): {HASH}"
        );
        assert_eq!(
            validator_note(me, &code(&folder, false)).as_deref(),
            Some(said.as_str())
        );
        // The same where the deploy found that code there and set
        // nothing: it is the code of `+255` either way.
        assert_eq!(
            validator_note(me, &code(&folder, true)).as_deref(),
            Some(said.as_str())
        );

        // A folder with no validator: no note.
        let files = two_code_files();
        let app = read_folder(me, files.clone(), &[]).unwrap();
        let id = app.plan.id.to_string();
        let folder = AppFolder::of_files("/notes-1", &id, app.manifest.unwrap(), &files).unwrap();
        assert_eq!(folder.code.len(), 2);
        assert_eq!(validator_note(me, &code(&folder, false)), None);
        assert_eq!(validator_note(me, &[]), None);
    }

    #[test]
    fn a_listed_app_deployed_without_a_profile_leaves_the_store_and_says_so() {
        let (files, app) = folder("rdnotes", None);
        let me = account!("rdnotes");
        let id = app.plan.id.to_string();
        let folder = AppFolder::of_files("/notes-3", &id, app.manifest.unwrap(), &files).unwrap();
        let out = deploy(me, &folder, &[], Some("old"), Some("old")).unwrap();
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
