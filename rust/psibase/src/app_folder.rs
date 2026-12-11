//! An app as a folder of its account's files, and its deploy in one
//! transaction (gofractally/psibase#2482; `packages/user/Ipfs/APP.md`).
//!
//! The folder holds `app.json` ([`AppManifest`]): which of its files is
//! the code of which account, and which of its sub-folders is the site.
//! The CLIENT reads it; the chain is told what it says as the arguments
//! of the Files action `deploy`, and parses no JSON.
//!
//! A deploy is one transaction ([`deploy_actions`]): for each code file
//! the account does not already run, the account's consent to exactly
//! that code (`setcode.authCode`), then `ipfs.deploy`, which reads the
//! files, calls `setCode` and points the account's `/site` at the
//! folder's site.

use crate::files_format::Digest;
use crate::services::{ipfs, setcode};
use crate::{new_account_owned_action, preapprove_action, reg_server, AccountNumber, Action, ServiceWrapper, Subaccount};
use std::collections::BTreeMap;

/// The name of the file of an app folder that says what the folder is.
pub const APP_MANIFEST: &str = "app.json";

/// The names a site serves an app's client plugin and its terminal view
/// by: what the supervisor and `clpsi` fetch from the app's address.
pub const CLIENT_PLUGIN_FILE: &str = "client-plugin.wasm";
pub const CLI_VIEW_FILE: &str = "cli.view.wasm";
/// The files of a site folder that are its settings (SITES.md).
pub const SPA_FILE: &str = "_spa";
pub const CSP_FILE: &str = "_csp";

/// A service an app was built against. Checked by clients before a
/// deploy; a mismatch is a warning, not a failure. (Nothing checks it
/// yet.)
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppDependency {
    /// Why the app needs it, for people.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The schema of that service the app was built against: the sha-256,
    /// in hex, of the schema's JSON as the build extracted it. Not
    /// settled: nothing writes or reads it yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
}

/// The app's site: a sub-folder of the app's folder, and what its
/// settings are. The settings THEMSELVES are files of that folder (`_spa`,
/// `_csp`: they are served from there and switch with it); what is said
/// here must be what those files say, and is checked where the folder is
/// read.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppSite {
    /// The sub-folder that becomes the account's `/site`.
    pub folder: String,
    /// Single-page mode: the site folder holds a file `_spa`.
    #[serde(rename = "single-page", default)]
    pub single_page: bool,
    /// The site's Content-Security-Policy: the text of the site folder's
    /// file `_csp`. None: it has none, and the default policy applies.
    #[serde(rename = "content-policy", default, skip_serializing_if = "Option::is_none")]
    pub content_policy: Option<String>,
}

/// `app.json`: what an app folder is.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppManifest {
    /// The account the app was built for. A service reads and writes its
    /// tables under the name compiled into it, so its code runs only as
    /// that account: a deploy by another account is refused where this is
    /// read. Left out (an app of pages only): any account may deploy it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// The app's name, as people are shown it.
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// The code files: each file of the folder, and the account it is the
    /// code of: `""` the app's account, `"+1"` its query service, `"+2"`
    /// and up its index services.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub code: BTreeMap<String, String>,
    /// The client plugin, by its path in the folder. It is served by the
    /// site, so it is `<site folder>/client-plugin.wasm`.
    #[serde(rename = "client-plugin", default, skip_serializing_if = "Option::is_none")]
    pub client_plugin: Option<String>,
    /// The terminal view, by its path in the folder: `<site folder>/cli.view.wasm`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cli: Option<String>,
    /// None: the account's site is left as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<AppSite>,
    /// The services the app was built against, by account.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub dependencies: BTreeMap<String, AppDependency>,
}

fn sub_of(text: &str) -> Option<u8> {
    if text.is_empty() {
        return Some(0);
    }
    let digits = text.strip_prefix('+')?;
    if digits.is_empty() || digits.starts_with('0') || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse::<u8>().ok().filter(|n| *n > 0)
}

impl AppManifest {
    /// Reads and checks an `app.json`.
    pub fn parse(text: &str) -> Result<AppManifest, anyhow::Error> {
        let manifest: AppManifest = serde_json::from_str(text).map_err(|e| anyhow::anyhow!("{APP_MANIFEST}: {e}"))?;
        if manifest.name.trim().is_empty() {
            return Err(anyhow::anyhow!("{APP_MANIFEST}: the app has no name"));
        }
        if let Some(account) = &manifest.account {
            let number = AccountNumber::from_exact(account).map_err(|_| anyhow::anyhow!("{APP_MANIFEST}: account: {account:?} is not an account name"))?;
            if number.is_subaccount() {
                return Err(anyhow::anyhow!("{APP_MANIFEST}: the app's account is a primary account, not {account}"));
            }
        }
        let mut subs = Vec::new();
        for (name, target) in &manifest.code {
            if name.is_empty() || name.contains('/') {
                return Err(anyhow::anyhow!("{APP_MANIFEST}: a code file is a file of the app's folder itself, by its name: {name:?}"));
            }
            if name.ends_with(".wasm.br") {
                return Err(anyhow::anyhow!(
                    "{APP_MANIFEST}: {name} is compressed code, which cannot be deployed yet (gofractally/psibase#2480): the folder must hold the module as compiled, {}",
                    name.trim_end_matches(".br")
                ));
            }
            if !name.ends_with(".wasm") {
                return Err(anyhow::anyhow!("{APP_MANIFEST}: {name}: a code file is a .wasm"));
            }
            let Some(sub) = sub_of(target) else {
                return Err(anyhow::anyhow!("{APP_MANIFEST}: {name} is the code of {target:?}: say \"\" for the app's account, \"+1\" for its query service, \"+2\" to \"+255\" for an index service"));
            };
            if subs.contains(&sub) {
                return Err(anyhow::anyhow!("{APP_MANIFEST}: two files are named as the code of one account ({target:?})"));
            }
            subs.push(sub);
        }
        if manifest.account.is_none() && !manifest.code.is_empty() {
            return Err(anyhow::anyhow!("{APP_MANIFEST}: an app with code says which account it was built for (\"account\")"));
        }
        if let Some(site) = &manifest.site {
            if site.folder.split('/').any(|part| part.is_empty() || part == "." || part == "..") {
                return Err(anyhow::anyhow!("{APP_MANIFEST}: the site is a sub-folder of the app's folder (\"site\"): {:?}", site.folder));
            }
        }
        for (what, path, name) in [("client plugin", &manifest.client_plugin, CLIENT_PLUGIN_FILE), ("terminal view", &manifest.cli, CLI_VIEW_FILE)] {
            let Some(path) = path else { continue };
            let served = manifest.site.as_ref().map(|site| format!("{}/{name}", site.folder));
            if served.as_deref() != Some(path.as_str()) {
                return Err(anyhow::anyhow!(
                    "{APP_MANIFEST}: the {what} is fetched from the app's site as /{name}, so it is the file {} of the folder, not {path}",
                    served.unwrap_or_else(|| format!("<site folder>/{name}"))
                ));
            }
        }
        for (account, dependency) in &manifest.dependencies {
            AccountNumber::from_exact(account).map_err(|_| anyhow::anyhow!("{APP_MANIFEST}: dependencies: {account:?} is not an account name"))?;
            if dependency.schema.as_ref().is_some_and(|schema| crate::files_format::digest_of_hex(schema).is_none()) {
                return Err(anyhow::anyhow!("{APP_MANIFEST}: the schema of {account} is a sha-256 in hex"));
            }
        }
        Ok(manifest)
    }

    /// The code files: the sub-account number (0: the account itself; 1:
    /// its query service; 2 and up: its index services) and the file, in
    /// the order of the numbers.
    pub fn code_files(&self) -> Vec<(u8, String)> {
        let mut out: Vec<(u8, String)> = self.code.iter().filter_map(|(name, target)| Some((sub_of(target)?, name.clone()))).collect();
        out.sort();
        out
    }

    /// The sub-folder that becomes the account's `/site`.
    pub fn site_folder(&self) -> Option<&str> {
        self.site.as_ref().map(|site| site.folder.as_str())
    }

    /// The app is deployed by the account it was built for.
    pub fn check_account(&self, account: AccountNumber) -> Result<(), anyhow::Error> {
        if let Some(built_for) = &self.account {
            if *built_for != account.to_string() {
                return Err(anyhow::anyhow!(
                    "{APP_MANIFEST} says this app was built for the account {built_for}, not {account}: a service's code runs only as the account whose name is compiled into it"
                ));
            }
        }
        Ok(())
    }

    /// Holds what `app.json` says to the folder it is in (`files`: path
    /// within the folder, as `/site/index.html`, and bytes) and to the
    /// account that deploys it. The fault, in words.
    pub fn check_folder(&self, account: AccountNumber, files: &[(String, Vec<u8>)]) -> Result<(), anyhow::Error> {
        self.check_account(account)?;
        let file = |path: &str| files.iter().find(|(name, _)| name.strip_prefix('/') == Some(path)).map(|(_, bytes)| bytes);
        for (_, name) in self.code_files() {
            match file(&name) {
                None => return Err(anyhow::anyhow!("{APP_MANIFEST} names the code file {name}, and the folder has none")),
                Some(bytes) if !bytes.starts_with(b"\0asm") => return Err(anyhow::anyhow!("the code file {name} is not a WebAssembly module as compiled (it does not begin with \\0asm)")),
                Some(_) => {}
            }
        }
        for path in [&self.client_plugin, &self.cli].into_iter().flatten() {
            if file(path).is_none() {
                return Err(anyhow::anyhow!("{APP_MANIFEST} names the file {path}, and the folder has none"));
            }
        }
        if let Some(site) = &self.site {
            let folder = &site.folder;
            if !files.iter().any(|(name, _)| name.strip_prefix('/').and_then(|name| name.strip_prefix(folder.as_str())).is_some_and(|rest| rest.starts_with('/'))) {
                return Err(anyhow::anyhow!("{APP_MANIFEST} names the site folder {folder}, and the folder has no files in one"));
            }
            let spa = file(&format!("{folder}/{SPA_FILE}")).is_some();
            if spa != site.single_page {
                return Err(anyhow::anyhow!(
                    "{APP_MANIFEST} says single-page is {}, and the site folder has {} file {SPA_FILE}: the file is the setting (SITES.md)",
                    site.single_page,
                    if spa { "a" } else { "no" }
                ));
            }
            let csp = file(&format!("{folder}/{CSP_FILE}")).map(|bytes| String::from_utf8_lossy(bytes).trim().to_string());
            if csp.as_deref() != site.content_policy.as_deref().map(str::trim) {
                return Err(anyhow::anyhow!(
                    "{APP_MANIFEST}'s content-policy is not the text of the site folder's file {CSP_FILE} ({}): the file is the setting (SITES.md)",
                    if csp.is_some() { "they differ" } else { "there is no such file" }
                ));
            }
        }
        Ok(())
    }
}

/// The account a code file is for.
pub fn code_account(account: AccountNumber, sub: u8) -> AccountNumber {
    if sub == 0 {
        account
    } else {
        account.with_subaccount(Subaccount(sub))
    }
}

/// One code file of a deploy: what the folder holds, and what runs now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeState {
    pub sub: u8,
    pub name: String,
    /// The sha-256 of the file's bytes: the hash `setCode` records.
    pub hash: Digest,
    /// The hash of the code the account runs; None: it has none.
    pub runs: Option<Digest>,
}

impl CodeState {
    pub fn changed(&self) -> bool {
        self.runs != Some(self.hash)
    }
}

/// THE ONE TRANSACTION of a deploy, sent by the app's account: the folder
/// at `folder` of its files becomes its app.
///
/// For each code file the account does not run already: `authCode`, the
/// account's consent to that code for itself or its sub-account. Where
/// the sub-account has no code yet, it is made first (owned by the
/// account, by `accounts.preapproveAcc` and `auth-delegate.newAccount`;
/// nothing if it exists), and the query service (`+1`) is
/// registered as the account's server. Then `ipfs.deploy`. Code that did
/// not change gets no action at all, and the chain skips it too.
pub fn deploy_actions(account: AccountNumber, folder: &str, manifest: &AppManifest, code: &[CodeState]) -> Vec<Action> {
    let mut actions = Vec::new();
    for file in code.iter().filter(|file| file.changed()) {
        let target = code_account(account, file.sub);
        if file.sub != 0 && file.runs.is_none() {
            // (auth-delegate makes the account, so `accounts` is told first
            // that its primary wants it: as a package install does.)
            actions.extend(preapprove_action(account, target));
            actions.push(new_account_owned_action(account, target, account));
            if file.sub == 1 {
                actions.push(reg_server(account, target));
            }
        }
        actions.push(setcode::Wrapper::pack_from(account).authCode(target, file.hash));
    }
    let files = manifest.code_files().into_iter().map(|(sub, name)| ipfs::CodeFile { sub, name }).collect();
    actions.push(ipfs::Wrapper::pack_from(account).deploy(folder.to_string(), files, manifest.site_folder().map(str::to_string)));
    actions
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate as psibase;
    use crate::{account, MethodNumber};

    const FULL: &str = r#"{
        "account": "forum",
        "name": "Forum",
        "description": "Threads and replies",
        "code": { "service.wasm": "", "query.wasm": "+1", "index-3.wasm": "+3", "index-2.wasm": "+2" },
        "client-plugin": "site/client-plugin.wasm",
        "cli": "site/cli.view.wasm",
        "site": { "folder": "site", "single-page": true, "content-policy": "default-src 'self';frame-ancestors 'self' home.{{root}};" },
        "dependencies": { "tokens": { "reason": "it moves tokens" }, "ipfs": {} }
    }"#;

    #[test]
    fn an_app_json_names_the_code_of_the_account_and_of_its_numbered_sub_accounts() {
        let manifest = AppManifest::parse(FULL).unwrap();
        assert_eq!(manifest.code_files(), vec![(0, "service.wasm".to_string()), (1, "query.wasm".to_string()), (2, "index-2.wasm".to_string()), (3, "index-3.wasm".to_string())]);
        assert_eq!(code_account(account!("forum"), 0).to_string(), "forum");
        assert_eq!(code_account(account!("forum"), 1).to_string(), "forum+1");
        assert_eq!(code_account(account!("forum"), 3).to_string(), "forum+3");
        // Pages only: a name and a site.
        let pages = AppManifest::parse(r#"{"name":"Notes","site":{"folder":"site"}}"#).unwrap();
        assert_eq!((pages.code_files(), pages.site_folder()), (vec![], Some("site")));
        // Written again, it reads as it was.
        assert_eq!(AppManifest::parse(&serde_json::to_string(&manifest).unwrap()).unwrap(), manifest);
    }

    #[test]
    fn an_app_json_that_is_not_one_is_refused_in_words() {
        let fault = |text: &str| AppManifest::parse(text).unwrap_err().to_string();
        assert!(fault("{").starts_with("app.json: "));
        assert!(fault(r#"{"name":""}"#).contains("has no name"));
        assert!(fault(r#"{"name":"A","acount":"a"}"#).contains("unknown field"), "a mistyped member is not passed over");
        assert!(fault(r#"{"name":"A","account":"a","code":{"bin/a.wasm":""}}"#).contains("of the app's folder itself"));
        let compressed = fault(r#"{"name":"A","account":"a","code":{"service.wasm.br":""}}"#);
        assert!(compressed.contains("is compressed code, which cannot be deployed yet") && compressed.contains("as compiled, service.wasm"), "{compressed}");
        assert!(fault(r#"{"name":"A","account":"a","code":{"a.js":""}}"#).contains("a code file is a .wasm"));
        assert!(fault(r#"{"name":"A","account":"a","code":{"a.wasm":"+1","b.wasm":"+1"}}"#).contains("the code of one account"));
        for target in ["1", "+0", "+256", "+01", "query", "a+1"] {
            assert!(fault(&format!(r#"{{"name":"A","account":"a","code":{{"a.wasm":"{target}"}}}}"#)).contains("for its query service"), "{target}");
        }
        assert!(fault(r#"{"name":"A","code":{"a.wasm":""}}"#).contains("which account it was built for"));
        assert!(fault(r#"{"name":"A","account":"a+1"}"#).contains("a primary account"));
        assert!(fault(r#"{"name":"A","site":{"folder":"/site"}}"#).contains("sub-folder"));
        assert!(fault(r#"{"name":"A","site":{"folder":"../site"}}"#).contains("sub-folder"));
        assert!(fault(r#"{"name":"A","site":"site"}"#).starts_with("app.json: "));
        assert!(fault(r#"{"name":"A","site":{"folder":"site"},"cli":"cli.wasm"}"#).contains("it is the file site/cli.view.wasm of the folder, not cli.wasm"));
        assert!(fault(r#"{"name":"A","site":{"folder":"site"},"client-plugin":"client-plugin.wasm"}"#).contains("it is the file site/client-plugin.wasm"));
        assert_eq!(fault(r#"{"name":"A","dependencies":{"http-server":{}}}"#), "app.json: dependencies: \"http-server\" is not an account name");
        assert_eq!(fault(r#"{"name":"A","account":"To Do"}"#), "app.json: account: \"To Do\" is not an account name");
        assert!(fault(r#"{"name":"A","dependencies":{"tokens":"it moves tokens"}}"#).starts_with("app.json: "));
        assert!(fault(r#"{"name":"A","dependencies":{"tokens":{"schema":"xyz"}}}"#).contains("sha-256 in hex"));
    }

    #[test]
    fn what_app_json_says_is_held_to_the_folder_and_to_the_account_that_deploys_it() {
        let manifest = AppManifest::parse(FULL).unwrap();
        let wasm = b"\0asm\x01\0\0\0".to_vec();
        let csp = b"default-src 'self';frame-ancestors 'self' home.{{root}};\n".to_vec();
        let folder = || -> Vec<(String, Vec<u8>)> {
            [
                ("/app.json", FULL.as_bytes().to_vec()),
                ("/service.wasm", wasm.clone()),
                ("/query.wasm", wasm.clone()),
                ("/index-2.wasm", wasm.clone()),
                ("/index-3.wasm", wasm.clone()),
                ("/site/index.html", b"<p>forum</p>".to_vec()),
                ("/site/client-plugin.wasm", wasm.clone()),
                ("/site/cli.view.wasm", wasm.clone()),
                ("/site/_spa", Vec::new()),
                ("/site/_csp", csp.clone()),
            ]
            .into_iter()
            .map(|(name, bytes)| (name.to_string(), bytes))
            .collect()
        };
        let forum = account!("forum");
        manifest.check_folder(forum, &folder()).unwrap();
        let fault = |account: AccountNumber, change: &dyn Fn(&mut Vec<(String, Vec<u8>)>)| {
            let mut files = folder();
            change(&mut files);
            manifest.check_folder(account, &files).unwrap_err().to_string()
        };
        let without = |name: &'static str| move |files: &mut Vec<(String, Vec<u8>)>| files.retain(|(path, _)| path != name);
        // Code built for one account does not run as another.
        assert!(fault(account!("mytasks"), &|_| {}).contains("was built for the account forum, not mytasks"));
        assert!(fault(forum, &without("/query.wasm")).contains("names the code file query.wasm, and the folder has none"));
        // A compressed module under a .wasm name is not a module.
        assert!(fault(forum, &|files| files[1].1 = b"\x1b\x00brotli".to_vec()).contains("the code file service.wasm is not a WebAssembly module as compiled"));
        assert!(fault(forum, &without("/site/cli.view.wasm")).contains("names the file site/cli.view.wasm, and the folder has none"));
        // The settings are the files.
        assert!(fault(forum, &without("/site/_spa")).contains("says single-page is true, and the site folder has no file _spa"));
        assert!(fault(forum, &without("/site/_csp")).contains("content-policy is not the text of the site folder's file _csp (there is no such file)"));
        assert!(fault(forum, &|files| files[9].1 = b"default-src 'none';".to_vec()).contains("(they differ)"));
        let pages = AppManifest::parse(r#"{"name":"Notes","site":{"folder":"site"}}"#).unwrap();
        assert!(pages.check_folder(account!("anyone"), &[("/site/index.html".to_string(), b"x".to_vec())]).is_ok());
        assert!(pages.check_folder(account!("anyone"), &[("/site/index.html".to_string(), b"x".to_vec()), ("/site/_spa".to_string(), Vec::new())]).unwrap_err().to_string().contains("says single-page is false, and the site folder has a file _spa"));
        assert!(pages.check_folder(account!("anyone"), &[("/pages/index.html".to_string(), b"x".to_vec())]).unwrap_err().to_string().contains("has no files in one"));
    }

    fn method(name: &str) -> MethodNumber {
        MethodNumber::from(name)
    }

    fn names(actions: &[Action]) -> Vec<(String, String)> {
        actions.iter().map(|action| (action.sender.to_string(), action.method.to_string())).collect()
    }

    #[test]
    fn a_deploy_is_one_transaction_of_a_consent_for_each_changed_code_file_and_the_deploy() {
        let manifest = AppManifest::parse(FULL).unwrap();
        let app = account!("forum");
        let state = |runs: [Option<Digest>; 4]| -> Vec<CodeState> {
            manifest.code_files().into_iter().zip(runs).map(|((sub, name), runs)| CodeState { sub, name, hash: [sub + 1; 32], runs }).collect()
        };

        // THE FIRST DEPLOY: nothing runs. The sub-accounts are made, the query service is registered, everything is consented to.
        let first = deploy_actions(app, "/forum-1", &manifest, &state([None, None, None, None]));
        let m = |sender: &str, name: &str| (sender.to_string(), method(name).to_string());
        assert_eq!(
            names(&first),
            vec![
                m("forum", "authCode"),
                m("forum", "preapproveAcc"),
                m("forum", "newAccount"),
                m("forum", "registerServer"),
                m("forum", "authCode"),
                m("forum", "preapproveAcc"),
                m("forum", "newAccount"),
                m("forum", "authCode"),
                m("forum", "preapproveAcc"),
                m("forum", "newAccount"),
                m("forum", "authCode"),
                m("forum", "deploy")
            ]
        );
        let consents: Vec<(AccountNumber, Digest)> = first.iter().filter(|action| action.method == method("authCode")).map(|action| psio::from_pssz(&action.rawData).unwrap()).collect();
        assert_eq!(consents, vec![(app, [1; 32]), (account!("forum+1"), [2; 32]), (account!("forum+2"), [3; 32]), (account!("forum+3"), [4; 32])]);
        let (folder, code, site): (String, Vec<ipfs::CodeFile>, Option<String>) = psio::from_pssz(&first.last().unwrap().rawData).unwrap();
        assert_eq!((folder.as_str(), site.as_deref()), ("/forum-1", Some("site")));
        assert_eq!(code.iter().map(|file| (file.sub, file.name.as_str())).collect::<Vec<_>>(), vec![(0, "service.wasm"), (1, "query.wasm"), (2, "index-2.wasm"), (3, "index-3.wasm")]);

        // ONLY THE SERVICE CHANGED: one consent. The deploy still names every code file: the chain skips what runs.
        let second = deploy_actions(app, "/forum-2", &manifest, &state([Some([9; 32]), Some([2; 32]), Some([3; 32]), Some([4; 32])]));
        assert_eq!(names(&second), vec![m("forum", "authCode"), m("forum", "deploy")]);

        // ONLY PAGES CHANGED: the deploy alone.
        let third = deploy_actions(app, "/forum-3", &manifest, &state([Some([1; 32]), Some([2; 32]), Some([3; 32]), Some([4; 32])]));
        assert_eq!(names(&third), vec![m("forum", "deploy")]);
        assert!(third.iter().all(|action| action.sender == app));
    }
}
