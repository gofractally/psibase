//! Commands belong to the requesting app. Only handles explicitly granted
//! by the host cross this interface. No host paths, programs or credentials.
use super::{
    host, interface, own_view, testing, ApiHandler as PsiDEHandler, Error, Progress, PsiDE, Result,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;

mod compare;
mod locate;
mod project;
mod publish;

interface! {
    pub trait Api = "pside.terminal" {
        /// Show the SDK pins embedded in this version of the app.
        fn cmd_sdk() -> Progress;
        /// Export the matching pin to a user-selected file.
        fn cmd_lock() -> Progress;
        /// Check a chosen source folder's entry, manifest and pinned inputs.
        fn cmd_audit() -> Progress;
        /// Inspect locally pinned interfaces and libraries.
        fn cmd_deps() -> Progress;
        /// Preview the exact release folder. Supply its CID to request publication.
        fn cmd_deploy(account: String, publish: Option<String>) -> Progress;
        fn cmd_next() -> Progress;
        /// Run a Tickets test script and report its measured data traffic.
        fn cmd_efficiency(suite: String, report: Option<String>) -> Progress;
        /// Ask one model already shared with PsiDE. Only the prompt goes to AI.
        fn cmd_ask(model: String, prompt: String) -> Progress;
        /// Compare two already built release folders without compiling either.
        fn cmd_compare() -> Progress;
        fn cmd_build() -> Progress;
        fn cmd_debug() -> Progress;
        /// Resolve a trap's absolute Wasm byte offset using embedded DWARF.
        fn cmd_locate(module: String, offset: String) -> Progress;
        fn cmd_agent() -> Progress;
        fn cmd_test_ui() -> Progress;
    }
}

pub(super) fn help() -> Progress {
    Progress::done(vec![
        "clpsi pside templates".into(),
        "clpsi pside new myapp [--template react|rust|cpp] -o myapp.zip".into(),
        "clpsi pside sdk                         Show SDK pins".into(),
        "clpsi pside lock PROJECT -o pside.lock  Export a matching pin".into(),
        "clpsi pside audit PROJECT               Check source layout and pins".into(),
        "clpsi pside build PROJECT               Preflight only. Compile with psidk.".into(),
        "clpsi pside compare ORIGINAL REBUILT    Compare two release folders".into(),
        "clpsi pside deps PROJECT                Check local dependency hashes".into(),
        "clpsi pside test tickets [--report json]".into(),
        "clpsi pside test file test/chain.json [--report json]".into(),
        "clpsi pside efficiency tickets [--report json]".into(),
        "clpsi pside deploy RELEASE --account NAME [--publish CID]".into(),
        "clpsi pside ask PROVIDER/MODEL \"prompt\"  One request, may incur charges".into(),
        "Build or verify in the PsiDE editor, or run psidk build / psidk verify.".into(),
        "clpsi pside locate DIR --module site/app.wasm --offset 0x123".into(),
        "Use psidk for debug, agent, test-ui and full project checks.".into(),
    ])
}

pub(super) fn companion(command: &str) -> Error {
    let task = match command {
        "verify" => "Rebuilding and comparing a release requires the SDK.",
        "build" => "Compiling a project requires the SDK.",
        "debug" => "Source debugging requires the SDK.",
        "test-ui" => "UI tests need a browser.",
        _ => "The coding assistant needs a project workspace.",
    };
    Error::new(format!("{task} Use PsiDE or run psidk {command} --help."))
}

type Folder = BTreeMap<String, host::Picked>;

async fn choose(title: &str) -> Result<Folder> {
    own_view()?;
    let selected = host::pick_files(host::PickOptions {
        title: title.into(),
        folders: true,
        ..Default::default()
    })
    .await?;
    if selected.is_empty() || selected.len() > 16_384 {
        return Err(Error::new("Choose one folder with 1 to 16,384 files."));
    }
    let mut files = Folder::new();
    let mut root = None;
    for file in selected {
        let (folder, path) = file
            .path
            .split_once('/')
            .ok_or_else(|| Error::new("Choose a folder."))?;
        if folder.is_empty()
            || root.get_or_insert_with(|| folder.to_owned()) != folder
            || path.split('/').any(|part| {
                matches!(part, "" | "." | "..")
                    || part.contains('\\')
                    || part.chars().any(char::is_control)
            })
            || path.rsplit('/').next() != Some(&file.name)
            || files.insert(path.to_owned(), file).is_some()
        {
            return Err(Error::new("Choose one folder with unique relative paths."));
        }
    }
    Ok(files)
}

pub(super) async fn read(file: &host::Picked) -> Result<Vec<u8>> {
    if file.size > u64::from(host::MAX_READ) {
        return Err(Error::new("Input too large for this command. Use psidk."));
    }
    // Check for growth as well as truncation, including a previously empty
    // file. At the host chunk limit a second one-byte read checks EOF.
    let expected = file.size as u32;
    let take = (expected + 1).min(host::MAX_READ);
    let bytes = host::read_file(file.handle, 0, take).await?;
    if bytes.len() as u64 != file.size
        || (expected == host::MAX_READ
            && !host::read_file(file.handle, file.size, 1).await?.is_empty())
    {
        return Err(Error::new("A file changed size. Select the folder again."));
    }
    Ok(bytes)
}

impl ApiHandler for PsiDE {
    async fn cmd_sdk(&self) -> Result<Progress> {
        own_view()?;
        project::sdk()
    }
    async fn cmd_lock(&self) -> Result<Progress> {
        project::export_pin(&choose("Choose a PsiDE source folder").await?).await
    }
    async fn cmd_audit(&self) -> Result<Progress> {
        project::inspect(&choose("Choose a PsiDE source folder").await?, true).await
    }
    async fn cmd_deps(&self) -> Result<Progress> {
        project::inspect(&choose("Choose a PsiDE source folder").await?, false).await
    }
    async fn cmd_deploy(&self, account: String, publish: Option<String>) -> Result<Progress> {
        publish::begin(account, publish).await
    }
    async fn cmd_next(&self) -> Result<Progress> {
        publish::next().await
    }
    async fn cmd_efficiency(&self, suite: String, report: Option<String>) -> Result<Progress> {
        own_view()?;
        testing::test(suite, report).await
    }
    async fn cmd_ask(&self, model: String, prompt: String) -> Result<Progress> {
        own_view()?;
        if prompt.trim().is_empty() {
            return Err(Error::new("Provide a prompt."));
        }
        let catalog: Value = serde_json::from_str(&self.ai_status().await?)
            .map_err(|_| Error::new("Invalid AI model list."))?;
        let mut choices = catalog["models"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|m| {
                let (Some(provider), Some(name)) = (m["provider"].as_str(), m["model"].as_str())
                else {
                    return false;
                };
                m["ready"] == true
                    && m["connection"].is_string()
                    && model == format!("{provider}/{name}")
            });
        let choice = choices.next().ok_or_else(|| {
            Error::new("Share a ready model with PsiDE in AI and use PROVIDER/MODEL.")
        })?;
        if choices.next().is_some() {
            return Err(Error::new("Choose one model using PROVIDER/MODEL."));
        }
        let request = json!({"connection":choice["connection"], "provider":choice["provider"],
            "model":choice["model"], "purpose":"Answer one terminal prompt", "format":"chat",
            "input":{"messages":[{"role":"user","content":prompt}]}});
        let reply = self.ai(request.to_string()).await.map_err(|error| {
            if let Some((app, id)) = error.needed() {
                Error::needs_user(app, id, "Review this request in an interactive AI view. A terminal --yes cannot grant model access.")
            } else {
                error
            }
        })?;
        let response: Value =
            serde_json::from_str(&reply).map_err(|_| Error::new("Invalid AI response."))?;
        let text = response["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| Error::new("The model returned no chat message."))?;
        let lines = text.lines().map(|line| {
            line.chars().filter(|c| !c.is_control() && !matches!(c,
                '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
            )).collect()
        }).collect();
        Ok(Progress::done(lines))
    }
    async fn cmd_compare(&self) -> Result<Progress> {
        compare::run().await
    }
    async fn cmd_build(&self) -> Result<Progress> {
        let files = choose("Choose a PsiDE source folder for a build preflight").await?;
        let digest = project::preflight(files).await?;
        Err(Error::new(format!(
            "Build preflight only. Source fingerprint {digest}. No compilation ran. Use PsiDE or psidk build PROJECT --out DIRECTORY."
        )))
    }
    async fn cmd_debug(&self) -> Result<Progress> {
        Err(companion("debug"))
    }
    async fn cmd_locate(&self, module: String, offset: String) -> Result<Progress> {
        locate::run(module, offset).await
    }
    async fn cmd_agent(&self) -> Result<Progress> {
        Err(companion("agent"))
    }
    async fn cmd_test_ui(&self) -> Result<Progress> {
        Err(companion("test-ui"))
    }
}
