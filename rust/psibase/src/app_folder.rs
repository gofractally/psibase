//! An app as a folder of its account's files, and its deploy in one
//! transaction (gofractally/psibase#2482; `packages/user/Ipfs/APP.md`).
//!
//! The folder is laid out by where each wasm runs (here the folder of a
//! project named `forum`):
//!
//! ```text
//! psibase.json                the manifest ([`AppManifest`])
//! profile.json                the app's profile (not read here)
//! appstore/                   the store's listing (not read here)
//! server/forum.wasm           the account's service  + forum.schema.json
//! server/forum-query.wasm     its query service, +1  + forum-query.schema.json
//! server/forum-index1.wasm …  index services, +2 …   + forum-index1.schema.json
//! server/forum-validate.wasm  a validator, +255      + forum-validate.schema.json
//! server/nodelocal.wasm       runs on a node; never deployed
//! client/client-plugin.wasm[.br]
//! cli/cli.wasm[.br]           the terminal view
//! site/                       pages (and the site's settings, `_spa`, `_csp`)
//! ```
//!
//! A code file is named for the PROJECT it is built from, then its kind.
//! The project's name is the account's, unless the project says another
//! (a second implementation of one account's service does). The names are
//! for people: `psibase.json` alone says which file is the code of which
//! account ([`AppManifest::code`]).
//!
//! The CLIENT reads the manifest; the chain is told what it says as the
//! arguments of the Files action `deploy`, and parses no JSON.
//!
//! A deploy is one transaction ([`deploy_actions`]): for each code file
//! the account does not already run, the account's consent to exactly
//! that code (`setcode.authCode`), then `ipfs.deploy`, which reads the
//! files, calls `setCode` and makes the folder the account's `/site`.

use crate::files_format::Digest;
pub use crate::files_format::{APP_MANIFEST, APP_PAGES};
use crate::services::{ipfs, setcode};
use crate::{
    new_account_owned_action, preapprove_action, reg_server, AccountNumber, Action, ServiceWrapper,
    Subaccount,
};
use std::collections::BTreeMap;

/// Where an app folder's code is: by where it runs, on the chain.
pub const SERVER_FOLDER: &str = "server";
/// The sub-account a validator's code is set on: the last one, so that
/// the index services (`+2` …) never reach it.
pub const VALIDATOR_SUB: u8 = 255;
/// The node-local service: carried by the folder, installed by a node's
/// operator, never by a deploy.
pub const NODE_LOCAL_FILE: &str = "server/nodelocal.wasm";
/// The files of the pages folder that are the site's settings (SITES.md).
pub const SPA_FILE: &str = "_spa";
pub const CSP_FILE: &str = "_csp";

/// How a code file is named, as the words of a refusal say it.
const NAMED: &str = "server/<project>.wasm, server/<project>-query.wasm, server/<project>-index<N>.wasm, server/<project>-validate.wasm";

/// THE RULE OF `server/`: a code file is a `.wasm` file directly in
/// `server/`, and the account it is the code of is said by `psibase.json`
/// alone ([`AppManifest::code`]), never by the file's name.
///
/// The name of the code file at `path` (`forum-query` of
/// `server/forum-query.wasm`). None: the path is not a code file's place.
fn code_name(path: &str) -> Option<&str> {
    let name = path.strip_prefix("server/")?.strip_suffix(".wasm")?;
    (!name.is_empty() && !name.contains('/')).then_some(name)
}

/// A kind alone is no name: `service`, `query`, `validate`, `index<N>`.
/// A file so named does not say which project it was built from, and two
/// projects of one account would both write it.
fn kind_alone(name: &str) -> bool {
    matches!(name, "service" | "query" | "validate")
        || name
            .strip_prefix("index")
            .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

/// The sub-account a value of `code` says: `""` is the app's account (0),
/// `"+N"` its sub-account N, from 1 to 255 and written plainly (`"+1"`,
/// not `"+01"`). None: the value is no account of the app.
fn sub_of(target: &str) -> Option<u8> {
    if target.is_empty() {
        return Some(0);
    }
    let number = target.strip_prefix('+')?;
    if number.starts_with('0') || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    number.parse::<u8>().ok()
}

/// The schema of a wasm is the file beside it: `server/forum.wasm` has
/// `server/forum.schema.json`. (A `.br` after `.wasm` is left out.)
pub fn schema_file(wasm: &str) -> String {
    let stem = wasm.strip_suffix(".br").unwrap_or(wasm);
    format!("{}.schema.json", stem.strip_suffix(".wasm").unwrap_or(stem))
}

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
    /// in hex, of the bytes of that service's schema file (the one beside
    /// its service's code file, in ITS folder).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
}

/// What the site's settings are. The settings THEMSELVES are files of the
/// pages folder (`site/_spa`, `site/_csp`: they are served from there and
/// switch with it); what is said here must be what those files say, and
/// is checked where the folder is read.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppSite {
    /// Single-page mode: the pages folder holds a file `_spa`.
    #[serde(rename = "single-page", default)]
    pub single_page: bool,
    /// The site's Content-Security-Policy: the text of the pages folder's
    /// file `_csp`. None: it has none, and the default policy applies.
    #[serde(
        rename = "content-policy",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub content_policy: Option<String>,
}

/// An install step: an action the app's account sends each time the app
/// is installed, after its code is set. It is written so that doing it
/// again changes nothing.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppInstallStep {
    /// The account the action is sent to.
    pub service: String,
    /// The action's method, by its name.
    pub method: String,
    /// The action's arguments by name.
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub arguments: serde_json::Map<String, serde_json::Value>,
}

/// `psibase.json`: what an app folder is. (The app's name and what is
/// said of it to people are in `profile.json` and `appstore/`.)
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppManifest {
    /// The account the app was built for. A service reads and writes its
    /// tables under the name compiled into it, so its code runs only as
    /// that account: a deploy by another account is refused where this is
    /// read. Left out (an app of pages only): any account may deploy it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// The code files, by their path in the folder, and the account each
    /// is the code of: `""` the app's account, `"+1"` its query service,
    /// `"+2"` and up its index services, `"+255"` a validator. THIS MAP
    /// ALONE says whose code a file is; the file's name does not. It is
    /// the folder's own statement of what a deploy sets, checked against
    /// the folder ([`AppManifest::check_folder`]).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub code: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<AppSite>,
    /// The services the app was built against, by account.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub dependencies: BTreeMap<String, AppDependency>,
    /// The install steps, in the order they are done. A deploy does not
    /// run them yet ([`AppManifest::install_note`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub install: Vec<AppInstallStep>,
}

impl AppManifest {
    /// Reads and checks a `psibase.json`.
    pub fn parse(text: &str) -> Result<AppManifest, anyhow::Error> {
        let manifest: AppManifest =
            serde_json::from_str(text).map_err(|e| anyhow::anyhow!("{APP_MANIFEST}: {e}"))?;
        if let Some(account) = &manifest.account {
            let name = account.parse::<crate::AccountName>().map_err(|_| {
                anyhow::anyhow!("{APP_MANIFEST}: account: {account:?} is not an account name")
            })?;
            if name.number().is_subaccount() {
                return Err(anyhow::anyhow!("{APP_MANIFEST}: account: the app's account is a primary account, not {account}"));
            }
        }
        // (the file that is said to be each account's code, so far)
        let mut said: BTreeMap<u8, &String> = BTreeMap::new();
        for (path, target) in &manifest.code {
            if path.ends_with(".wasm.br") {
                return Err(anyhow::anyhow!(
                    "{APP_MANIFEST}: code: {path} is compressed code, which cannot be deployed yet (gofractally/psibase#2480): the folder must hold the module as compiled, {}",
                    path.trim_end_matches(".br")
                ));
            }
            if path == NODE_LOCAL_FILE {
                return Err(anyhow::anyhow!("{APP_MANIFEST}: code: {path} runs on a node, not on the chain: a node's operator installs it, and a deploy never does. Take it out of \"code\""));
            }
            let Some(name) = code_name(path) else {
                return Err(anyhow::anyhow!(
                    "{APP_MANIFEST}: code: {path:?} is not a code file's place: a code file is a .wasm file directly in server/, named for its project ({NAMED})"
                ));
            };
            if kind_alone(name) {
                return Err(anyhow::anyhow!(
                    "{APP_MANIFEST}: code: {path} is named for its kind alone. A code file is named for its project, then its kind: {NAMED}. Which account each is the code of is said by its value here (\"\", \"+1\", ...), not by its name"
                ));
            }
            let Some(sub) = sub_of(target) else {
                return Err(anyhow::anyhow!(
                    "{APP_MANIFEST}: code: {path} is said to be the code of {target:?}, which is no account of the app: \"\" is the app's own account, \"+N\" its sub-account N (1 to 255, written plainly: \"+1\")"
                ));
            };
            if let Some(other) = said.insert(sub, path) {
                return Err(anyhow::anyhow!(
                    "{APP_MANIFEST}: code: {other} and {path} are both said to be the code of {target:?}: an account runs one"
                ));
            }
        }
        if manifest.account.is_none() && !manifest.code.is_empty() {
            return Err(anyhow::anyhow!("{APP_MANIFEST}: an app with code says which account it was built for (\"account\")"));
        }
        for (account, dependency) in &manifest.dependencies {
            account.parse::<crate::AccountName>().map_err(|_| {
                anyhow::anyhow!("{APP_MANIFEST}: dependencies: {account:?} is not an account name")
            })?;
            if dependency
                .schema
                .as_ref()
                .is_some_and(|schema| crate::files_format::digest_of_hex(schema).is_none())
            {
                return Err(anyhow::anyhow!(
                    "{APP_MANIFEST}: dependencies: the schema of {account} is a sha-256 in hex"
                ));
            }
        }
        if manifest.account.is_none() && !manifest.install.is_empty() {
            return Err(anyhow::anyhow!("{APP_MANIFEST}: an app with install steps says which account sends them (\"account\")"));
        }
        for (before, step) in manifest.install.iter().enumerate() {
            let at = before + 1;
            let AppInstallStep {
                service, method, ..
            } = step;
            service.parse::<crate::AccountName>().map_err(|_| {
                anyhow::anyhow!("{APP_MANIFEST}: install: step {at} is sent to {service:?}, which is not an account name")
            })?;
            if method.is_empty() || method.parse::<crate::MethodNumber>().is_err() {
                return Err(anyhow::anyhow!("{APP_MANIFEST}: install: step {at} sends {method:?}, which is not a method's name"));
            }
        }
        Ok(manifest)
    }

    /// What a deploy says of the install steps, where the app has any.
    pub fn install_note(&self) -> Option<String> {
        (!self.install.is_empty()).then(|| {
            format!(
                "{} install steps are listed in {APP_MANIFEST}; a deploy does not run them yet",
                self.install.len()
            )
        })
    }

    /// The code files: the sub-account number (0: the account itself; 1:
    /// its query service; 2 and up: its index services; 255: a validator)
    /// and the file's path in the folder, in the order of the numbers.
    /// The number is the one the map's VALUE says.
    pub fn code_files(&self) -> Vec<(u8, String)> {
        let mut out: Vec<(u8, String)> = self
            .code
            .iter()
            .filter_map(|(path, target)| Some((sub_of(target)?, path.clone())))
            .collect();
        out.sort();
        out
    }

    /// The app is deployed by the account it was built for.
    pub fn check_account(&self, account: AccountNumber) -> Result<(), anyhow::Error> {
        if let Some(built_for) = &self.account {
            if built_for.parse::<crate::AccountName>()?.number() != account {
                return Err(anyhow::anyhow!(
                    "{APP_MANIFEST} says this app was built for the account {built_for}, not {account}: a service's code runs only as the account whose name is compiled into it"
                ));
            }
        }
        Ok(())
    }

    /// Holds what `psibase.json` says to the folder it is in (`files`:
    /// path within the folder, as `/site/index.html`, and bytes) and to
    /// the account that deploys it. The fault, in words.
    pub fn check_folder(
        &self,
        account: AccountNumber,
        files: &[(String, Vec<u8>)],
    ) -> Result<(), anyhow::Error> {
        self.check_account(account)?;
        let file = |path: &str| {
            files
                .iter()
                .find(|(name, _)| name.strip_prefix('/') == Some(path))
                .map(|(_, bytes)| bytes)
        };
        for (_, path) in self.code_files() {
            match file(&path) {
                None => return Err(anyhow::anyhow!("{APP_MANIFEST} names the code file {path}, and the folder has none")),
                Some(bytes) if !bytes.starts_with(b"\0asm") => return Err(anyhow::anyhow!("the code file {path} is not a WebAssembly module as compiled (it does not begin with \\0asm)")),
                Some(_) => {}
            }
            let schema = schema_file(&path);
            if file(&schema).is_none() {
                return Err(anyhow::anyhow!("the code file {path} has no schema beside it: the folder must hold {schema}, extracted from that wasm when it was built"));
            }
        }
        // What is under server/, could be code, and is not said. (The
        // node-local service is nobody's code: it is carried.)
        for (name, _) in files {
            let Some(path) = name.strip_prefix('/') else {
                continue;
            };
            if !path.starts_with("server/") {
                continue;
            }
            if path.ends_with(".wasm.br") {
                return Err(anyhow::anyhow!(
                    "{path} is compressed code, which cannot be deployed yet (gofractally/psibase#2480): the folder must hold the module as compiled, {}",
                    path.trim_end_matches(".br")
                ));
            }
            if path.ends_with(".wasm") && path != NODE_LOCAL_FILE && !self.code.contains_key(path) {
                return Err(anyhow::anyhow!("the folder holds the code file {path}, and {APP_MANIFEST} does not name it in \"code\""));
            }
        }
        let spa = file(&format!("{APP_PAGES}/{SPA_FILE}")).is_some();
        let csp = file(&format!("{APP_PAGES}/{CSP_FILE}"))
            .map(|bytes| String::from_utf8_lossy(bytes).trim().to_string());
        let said = self.site.clone().unwrap_or_default();
        if spa != said.single_page {
            return Err(anyhow::anyhow!(
                "{APP_MANIFEST} says single-page is {}, and the folder has {} file {APP_PAGES}/{SPA_FILE}: the file is the setting (SITES.md)",
                said.single_page,
                if spa { "a" } else { "no" }
            ));
        }
        if csp.as_deref() != said.content_policy.as_deref().map(str::trim) {
            return Err(anyhow::anyhow!(
                "{APP_MANIFEST}'s content-policy is not the text of the folder's file {APP_PAGES}/{CSP_FILE} ({}): the file is the setting (SITES.md)",
                if csp.is_some() { "they differ" } else { "there is no such file" }
            ));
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
    /// The hash `setCode` records for the file: of the stream the file
    /// store makes of it ([`crate::app_deploy::deployed_code_hash`]).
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
/// account's consent to that code for itself or its sub-account, under VM
/// type 0 and the chain's default execution version (as `ipfs.deploy`
/// sets it). Where
/// the sub-account has no code yet, it is made first (owned by the
/// account, by `accounts.preapproveAcc` and `auth-delegate.newAccount`;
/// nothing if it exists), and the query service (`+1`) is
/// registered as the account's server. Then `ipfs.deploy`. Code that did
/// not change gets no action at all, and the chain skips it too.
pub fn deploy_actions(
    account: AccountNumber,
    folder: &str,
    manifest: &AppManifest,
    code: &[CodeState],
) -> Vec<Action> {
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
        // (VM type 0 and the chain's default version: what `ipfs.deploy` sets the code under.)
        actions.push(setcode::Wrapper::pack_from(account).authCode(target, file.hash.into(), 0, 0));
    }
    let files = manifest
        .code_files()
        .into_iter()
        .map(|(sub, name)| ipfs::CodeFile { sub, name })
        .collect();
    // (The folder itself becomes the account's `/site`.)
    actions.push(ipfs::Wrapper::pack_from(account).deploy(folder.to_string(), files, true));
    actions
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate as psibase;
    use crate::{account, MethodNumber};

    const FULL: &str = r#"{
        "account": "forum",
        "code": { "server/forum.wasm": "", "server/forum-query.wasm": "+1", "server/forum-index1.wasm": "+2", "server/forum-index2.wasm": "+3", "server/forum-validate.wasm": "+255" },
        "site": { "single-page": true, "content-policy": "default-src 'self';frame-ancestors 'self' home.{{root}};" },
        "dependencies": { "tokens": { "reason": "it moves tokens" }, "ipfs": {} }
    }"#;

    #[test]
    fn a_manifest_can_name_a_hashed_service() {
        let app = AppManifest::parse(r#"{"account":"abcdefghijklmnopqrstuvwx"}"#).unwrap();
        let id = account!("abcdefghijklmnopqrstuvwx");
        assert!(id.is_hashed());
        app.check_account(id).unwrap();
        assert!(app.check_account(account!("another")).is_err());
        assert!(AppManifest::parse(r##"{"account":"#ozfpdizuzqoya"}"##).is_err());
    }

    fn files_of(text: &str) -> Vec<(u8, String)> {
        AppManifest::parse(text).unwrap().code_files()
    }

    #[test]
    fn the_manifest_alone_says_which_account_a_file_under_server_is_the_code_of() {
        let manifest = AppManifest::parse(FULL).unwrap();
        assert_eq!(
            manifest.code_files(),
            vec![
                (0, "server/forum.wasm".to_string()),
                (1, "server/forum-query.wasm".to_string()),
                (2, "server/forum-index1.wasm".to_string()),
                (3, "server/forum-index2.wasm".to_string()),
                (255, "server/forum-validate.wasm".to_string())
            ]
        );
        // THE NAME SAYS NOTHING: the account is the one the value says,
        // also where the name ends as another kind's does.
        assert_eq!(
            files_of(r#"{"account":"a","code":{"server/a-query.wasm":"","server/a.wasm":"+1"}}"#),
            vec![
                (0, "server/a-query.wasm".to_string()),
                (1, "server/a.wasm".to_string())
            ]
        );
        // A second project of one account has a name of its own.
        assert_eq!(
            files_of(r#"{"account":"auth-any","code":{"server/auth-any-cpp.wasm":""}}"#),
            vec![(0, "server/auth-any-cpp.wasm".to_string())]
        );
        // Every sub-account can be said, and the files come in the order of the accounts.
        assert_eq!(
            files_of(
                r#"{"account":"a","code":{"server/a-b.wasm":"+254","server/a-c.wasm":"+10","server/a-d.wasm":"+9"}}"#
            ),
            vec![
                (9, "server/a-d.wasm".to_string()),
                (10, "server/a-c.wasm".to_string()),
                (254, "server/a-b.wasm".to_string())
            ]
        );
        assert_eq!(schema_file("server/forum.wasm"), "server/forum.schema.json");
        assert_eq!(
            schema_file("server/forum-query.wasm"),
            "server/forum-query.schema.json"
        );
        assert_eq!(
            schema_file("client/client-plugin.wasm.br"),
            "client/client-plugin.schema.json"
        );
        assert_eq!(code_account(account!("forum"), 1).to_string(), "forum+1");
        assert_eq!(
            code_account(account!("forum"), 255).to_string(),
            "forum+255"
        );
        // Pages only: nothing need be said.
        assert_eq!(AppManifest::parse("{}").unwrap().code_files(), vec![]);
        // Written again, it reads as it was.
        assert_eq!(
            AppManifest::parse(&serde_json::to_string(&manifest).unwrap()).unwrap(),
            manifest
        );
    }

    #[test]
    fn a_manifest_that_is_not_one_is_refused_in_words() {
        let fault = |text: &str| AppManifest::parse(text).unwrap_err().to_string();
        assert!(fault("{").starts_with("psibase.json: "));
        assert!(
            fault(r#"{"acount":"a"}"#).contains("unknown field"),
            "a mistyped member is not passed over"
        );
        assert!(
            fault(r#"{"name":"A"}"#).contains("unknown field"),
            "the name is in profile.json"
        );
        let compressed = fault(r#"{"account":"a","code":{"server/a.wasm.br":""}}"#);
        assert!(
            compressed
                .contains("server/a.wasm.br is compressed code, which cannot be deployed yet")
                && compressed.contains("as compiled, server/a.wasm"),
            "{compressed}"
        );
        // A code file is a .wasm file directly in server/.
        for not_a_place in [
            "a.wasm",
            "server/a.js",
            "server/.wasm",
            "server/sub/a.wasm",
            "client/client-plugin.wasm",
        ] {
            let said = fault(&format!(
                r#"{{"account":"a","code":{{"{not_a_place}":""}}}}"#
            ));
            assert!(
                said.contains("is not a code file's place") && said.contains("directly in server/"),
                "{not_a_place}: {said}"
            );
        }
        assert!(
            fault(r#"{"account":"a","code":{"server/nodelocal.wasm":"+9"}}"#)
                .contains("a node's operator installs it")
        );
        assert!(
            fault(r#"{"code":{"server/a.wasm":""}}"#).contains("which account it was built for")
        );
        assert!(fault(r#"{"account":"a+1"}"#).contains("a primary account"));
        assert_eq!(
            fault(r#"{"account":"To Do"}"#),
            "psibase.json: account: \"To Do\" is not an account name"
        );
        assert_eq!(
            fault(r#"{"dependencies":{"http--server":{}}}"#),
            "psibase.json: dependencies: \"http--server\" is not an account name"
        );
        assert!(
            fault(r#"{"dependencies":{"tokens":"it moves tokens"}}"#).starts_with("psibase.json: ")
        );
        assert!(fault(r#"{"dependencies":{"tokens":{"schema":"xyz"}}}"#).contains("sha-256 in hex"));
    }

    // Mirror: rust/app-reader/tests/install.rs holds the build to writing
    // this text (`the_manifest_says_the_steps_last_and_in_order`).
    const WITH_STEPS: &str = r#"{
    "account": "chat",
    "code": {
        "server/chat.wasm": ""
    },
    "dependencies": {
        "ipfs": {
            "reason": "keeps the app's folder"
        },
        "setcode": {
            "reason": "sets the account's code when the folder is deployed"
        }
    },
    "install": [
        {
            "service": "chat",
            "method": "init"
        },
        {
            "service": "chat+1",
            "method": "say",
            "arguments": {
                "words": [
                    "a \"b\"",
                    "c"
                ],
                "times": 2,
                "loud": false,
                "to": {
                    "room": "everyone"
                },
                "none": []
            }
        }
    ]
}
"#;

    #[test]
    fn install_steps_are_read_in_order_as_the_build_writes_them() {
        let manifest = AppManifest::parse(WITH_STEPS).unwrap();
        let steps: Vec<(&str, &str, String)> = manifest
            .install
            .iter()
            .map(|step| {
                (
                    step.service.as_str(),
                    step.method.as_str(),
                    serde_json::to_string(&step.arguments).unwrap(),
                )
            })
            .collect();
        assert_eq!(
            steps,
            [
                ("chat", "init", "{}".to_string()),
                (
                    "chat+1",
                    "say",
                    r#"{"words":["a \"b\"","c"],"times":2,"loud":false,"to":{"room":"everyone"},"none":[]}"#
                        .to_string()
                ),
            ]
        );
        assert_eq!(
            manifest.install_note().as_deref(),
            Some("2 install steps are listed in psibase.json; a deploy does not run them yet")
        );
        // Written again, it reads as it was.
        assert_eq!(
            AppManifest::parse(&serde_json::to_string(&manifest).unwrap()).unwrap(),
            manifest
        );
        // An app with no step says nothing of them.
        let none = AppManifest::parse(FULL).unwrap();
        assert_eq!(none.install_note(), None);
        assert!(!serde_json::to_string(&none).unwrap().contains("install"));
    }

    #[test]
    fn an_install_step_that_is_not_one_is_refused_in_words() {
        let fault = |text: &str| AppManifest::parse(text).unwrap_err().to_string();
        let steps = |steps: &str| format!(r#"{{"account":"chat","install":[{steps}]}}"#);
        assert_eq!(
            fault(&steps(
                r#"{"service":"chat","method":"init"},{"service":"To Do","method":"init"}"#
            )),
            "psibase.json: install: step 2 is sent to \"To Do\", which is not an account name"
        );
        assert_eq!(
            fault(&steps(r##"{"service":"#ozfpdizuzqoya","method":"init"}"##)),
            "psibase.json: install: step 1 is sent to \"#ozfpdizuzqoya\", which is not an account name"
        );
        for method in ["", "bad name", "init()"] {
            assert_eq!(
                fault(&steps(&format!(
                    r#"{{"service":"chat","method":"{method}"}}"#
                ))),
                format!(
                    "psibase.json: install: step 1 sends {method:?}, which is not a method's name"
                )
            );
        }
        assert!(
            fault(&steps(
                r#"{"service":"chat","method":"init","sender":"alice"}"#
            ))
            .contains("unknown field `sender`"),
            "no step names its sender"
        );
        assert!(fault(&steps(r#"{"service":"chat"}"#)).contains("missing field `method`"));
        assert!(fault(&steps(r#"{"method":"init"}"#)).contains("missing field `service`"));
        assert!(fault(&steps(
            r#"{"service":"chat","method":"init","arguments":["everyone"]}"#
        ))
        .starts_with("psibase.json: "));
        assert!(fault(r#"{"account":"chat","install":{"method":"init"}}"#)
            .starts_with("psibase.json: "));
        assert_eq!(
            fault(r#"{"install":[{"service":"chat","method":"init"}]}"#),
            "psibase.json: an app with install steps says which account sends them (\"account\")"
        );
    }

    #[test]
    fn a_code_file_named_for_its_kind_alone_is_refused_in_words_that_name_the_new_form() {
        let fault = |text: &str| AppManifest::parse(text).unwrap_err().to_string();
        for (path, target) in [
            ("server/service.wasm", ""),
            ("server/query.wasm", "+1"),
            ("server/index1.wasm", "+2"),
            ("server/index252.wasm", "+253"),
            ("server/validate.wasm", "+255"),
        ] {
            let said = fault(&format!(
                r#"{{"account":"forum","code":{{"{path}":"{target}"}}}}"#
            ));
            assert!(
                said.starts_with(&format!(
                    "psibase.json: code: {path} is named for its kind alone"
                )),
                "{said}"
            );
            for new_form in [
                "server/<project>.wasm",
                "server/<project>-query.wasm",
                "server/<project>-index<N>.wasm",
                "server/<project>-validate.wasm",
            ] {
                assert!(said.contains(new_form), "{path}: {new_form}: {said}");
            }
        }
        // One such file among files that are named well is refused as well.
        assert!(fault(
            r#"{"account":"forum","code":{"server/forum.wasm":"","server/query.wasm":"+1"}}"#
        )
        .contains("server/query.wasm is named for its kind alone"));
        // A name that only BEGINS or ENDS as a kind does is a name.
        assert_eq!(
            files_of(
                r#"{"account":"a","code":{"server/services.wasm":"","server/index.wasm":"+1","server/a-service.wasm":"+2","server/indexer1.wasm":"+3"}}"#
            )
            .len(),
            4
        );
    }

    #[test]
    fn a_value_that_is_no_account_of_the_app_is_refused() {
        let fault = |text: &str| AppManifest::parse(text).unwrap_err().to_string();
        for target in [
            "1", "+", "+0", "+01", "+256", "+1x", "a+1", " ", "+-1", "++1",
        ] {
            let said = fault(&format!(
                r#"{{"account":"a","code":{{"server/a.wasm":"{target}"}}}}"#
            ));
            assert!(
                said.contains(&format!(
                    "server/a.wasm is said to be the code of {target:?}, which is no account of the app"
                )),
                "{target:?}: {said}"
            );
        }
        // The first and the last that are.
        assert_eq!(
            files_of(r#"{"account":"a","code":{"server/a.wasm":"+1","server/b.wasm":"+255"}}"#)
                .iter()
                .map(|(sub, _)| *sub)
                .collect::<Vec<_>>(),
            [1, 255]
        );
    }

    #[test]
    fn two_files_said_to_be_the_code_of_one_account_are_refused() {
        let fault = |text: &str| AppManifest::parse(text).unwrap_err().to_string();
        assert!(
            fault(r#"{"account":"a","code":{"server/a.wasm":"","server/b.wasm":""}}"#)
                .contains("server/a.wasm and server/b.wasm are both said to be the code of \"\"")
        );
        assert!(fault(
            r#"{"account":"a","code":{"server/a.wasm":"","server/a-query.wasm":"+1","server/z.wasm":"+1"}}"#
        )
        .contains(
            "server/a-query.wasm and server/z.wasm are both said to be the code of \"+1\""
        ));
    }

    #[test]
    fn what_the_manifest_says_is_held_to_the_folder_and_to_the_account_that_deploys_it() {
        let manifest = AppManifest::parse(FULL).unwrap();
        let wasm = b"\0asm\x01\0\0\0".to_vec();
        let csp = b"default-src 'self';frame-ancestors 'self' home.{{root}};\n".to_vec();
        let folder = || -> Vec<(String, Vec<u8>)> {
            let mut files: Vec<(String, Vec<u8>)> = vec![
                ("/psibase.json".into(), FULL.as_bytes().to_vec()),
                ("/profile.json".into(), b"{}".to_vec()),
                ("/site/index.html".into(), b"<p>forum</p>".to_vec()),
                ("/site/_spa".into(), Vec::new()),
                ("/site/_csp".into(), csp.clone()),
                ("/client/client-plugin.wasm.br".into(), b"brotli".to_vec()),
                ("/cli/cli.wasm.br".into(), b"brotli".to_vec()),
                ("/server/nodelocal.wasm".into(), wasm.clone()),
            ];
            for name in [
                "forum",
                "forum-query",
                "forum-index1",
                "forum-index2",
                "forum-validate",
            ] {
                files.push((format!("/server/{name}.wasm"), wasm.clone()));
                files.push((format!("/server/{name}.schema.json"), b"{}".to_vec()));
            }
            files
        };
        let forum = account!("forum");
        manifest.check_folder(forum, &folder()).unwrap();
        let fault = |account: AccountNumber, change: &dyn Fn(&mut Vec<(String, Vec<u8>)>)| {
            let mut files = folder();
            change(&mut files);
            manifest
                .check_folder(account, &files)
                .unwrap_err()
                .to_string()
        };
        let without = |name: &'static str| {
            move |files: &mut Vec<(String, Vec<u8>)>| files.retain(|(path, _)| path != name)
        };
        let with = |name: &'static str, bytes: &'static [u8]| {
            move |files: &mut Vec<(String, Vec<u8>)>| files.push((name.to_string(), bytes.to_vec()))
        };
        // Code built for one account does not run as another.
        assert!(fault(account!("mytasks"), &|_| {})
            .contains("was built for the account forum, not mytasks"));
        assert!(fault(forum, &without("/server/forum-query.wasm"))
            .contains("names the code file server/forum-query.wasm, and the folder has none"));
        // EACH CODE FILE HAS ITS SCHEMA BESIDE IT.
        assert!(fault(forum, &without("/server/forum-query.schema.json")).contains("the code file server/forum-query.wasm has no schema beside it: the folder must hold server/forum-query.schema.json"));
        // A compressed module under a .wasm name is not a module; one under its own name is refused by name.
        assert!(fault(forum, &|files| files
            .iter_mut()
            .find(|(path, _)| path == "/server/forum.wasm")
            .unwrap()
            .1 = b"\x1b\x00brotli".to_vec())
        .contains("the code file server/forum.wasm is not a WebAssembly module as compiled"));
        assert!(
            fault(forum, &with("/server/forum-index3.wasm.br", b"x")).contains(
                "server/forum-index3.wasm.br is compressed code, which cannot be deployed yet"
            )
        );
        // A .WASM UNDER server/ THE MANIFEST DOES NOT NAME, whatever it is
        // called and however deep: the manifest alone says what is code, so
        // nothing that could be code is carried unsaid.
        for unsaid in [
            "/server/forum-index3.wasm",
            "/server/other.wasm",
            "/server/service.wasm",
            "/server/kept/forum.wasm",
        ] {
            let said = fault(forum, &|files| {
                files.push((unsaid.to_string(), b"\0asm".to_vec()))
            });
            assert!(
                said.contains(&format!(
                    "the folder holds the code file {}, and psibase.json does not name it",
                    &unsaid[1..]
                )),
                "{unsaid}: {said}"
            );
        }
        // What is under server/ and is no .wasm is carried, and so is a
        // .wasm that is not under server/. (The node-local service, which
        // the folder above holds, is carried too: it is nobody's code.)
        let mut carried = folder();
        carried.push(("/server/notes.txt".to_string(), b"x".to_vec()));
        carried.push(("/site/game.wasm".to_string(), b"\0asm".to_vec()));
        manifest.check_folder(forum, &carried).unwrap();
        assert!(carried
            .iter()
            .any(|(path, _)| path == "/server/nodelocal.wasm"));
        // The settings are the files.
        assert!(fault(forum, &without("/site/_spa"))
            .contains("says single-page is true, and the folder has no file site/_spa"));
        assert!(fault(forum, &without("/site/_csp")).contains(
            "content-policy is not the text of the folder's file site/_csp (there is no such file)"
        ));
        assert!(fault(forum, &|files| files
            .iter_mut()
            .find(|(path, _)| path == "/site/_csp")
            .unwrap()
            .1 = b"default-src 'none';".to_vec())
        .contains("(they differ)"));
        let pages = AppManifest::parse("{}").unwrap();
        assert!(pages
            .check_folder(
                account!("anyone"),
                &[("/site/index.html".to_string(), b"x".to_vec())]
            )
            .is_ok());
        assert!(pages
            .check_folder(
                account!("anyone"),
                &[
                    ("/site/index.html".to_string(), b"x".to_vec()),
                    ("/site/_spa".to_string(), Vec::new())
                ]
            )
            .unwrap_err()
            .to_string()
            .contains("says single-page is false, and the folder has a file site/_spa"));
    }

    fn method(name: &str) -> MethodNumber {
        MethodNumber::from(name)
    }

    fn names(actions: &[Action]) -> Vec<(String, String)> {
        actions
            .iter()
            .map(|action| (action.sender.to_string(), action.method.to_string()))
            .collect()
    }

    #[test]
    fn a_deploy_is_one_transaction_of_a_consent_for_each_changed_code_file_and_the_deploy() {
        let manifest = AppManifest::parse(r#"{"account":"forum","code":{"server/forum.wasm":"","server/forum-query.wasm":"+1","server/forum-index1.wasm":"+2","server/forum-validate.wasm":"+255"}}"#).unwrap();
        let app = account!("forum");
        let state = |runs: [Option<Digest>; 4]| -> Vec<CodeState> {
            manifest
                .code_files()
                .into_iter()
                .zip(runs)
                .enumerate()
                .map(|(i, ((sub, name), runs))| CodeState {
                    sub,
                    name,
                    hash: [i as u8 + 1; 32],
                    runs,
                })
                .collect()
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
        let consents: Vec<(AccountNumber, Digest, u8, u8)> = first
            .iter()
            .filter(|action| action.method == method("authCode"))
            .map(|action| psio::from_pssz(&action.rawData).unwrap())
            .collect();
        assert_eq!(
            consents,
            vec![
                (app, [1; 32], 0, 0),
                (account!("forum+1"), [2; 32], 0, 0),
                (account!("forum+2"), [3; 32], 0, 0),
                (account!("forum+255"), [4; 32], 0, 0)
            ]
        );
        let (folder, code, site): (String, Vec<ipfs::CodeFile>, bool) =
            psio::from_pssz(&first.last().unwrap().rawData).unwrap();
        assert_eq!((folder.as_str(), site), ("/forum-1", true));
        assert_eq!(
            code.iter()
                .map(|file| (file.sub, file.name.as_str()))
                .collect::<Vec<_>>(),
            vec![
                (0, "server/forum.wasm"),
                (1, "server/forum-query.wasm"),
                (2, "server/forum-index1.wasm"),
                (255, "server/forum-validate.wasm")
            ]
        );

        // ONLY THE SERVICE CHANGED: one consent. The deploy still names every code file: the chain skips what runs.
        let second = deploy_actions(
            app,
            "/forum-2",
            &manifest,
            &state([Some([9; 32]), Some([2; 32]), Some([3; 32]), Some([4; 32])]),
        );
        assert_eq!(
            names(&second),
            vec![m("forum", "authCode"), m("forum", "deploy")]
        );

        // ONLY PAGES CHANGED: the deploy alone.
        let third = deploy_actions(
            app,
            "/forum-3",
            &manifest,
            &state([Some([1; 32]), Some([2; 32]), Some([3; 32]), Some([4; 32])]),
        );
        assert_eq!(names(&third), vec![m("forum", "deploy")]);
        assert!(third.iter().all(|action| action.sender == app));
    }
}
