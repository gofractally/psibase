//! PsiDE has no service. Files owns staging, and App Store owns publication.
use ipfs_client_api::apps as files;
use ipfs_core::Cid;
use psibase_client_plugin::command::Progress;
use psibase_client_plugin::{envelope, host, interface, kind, table, Error, Remote, Result, Table};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

mod templates;
mod testing;

interface! {
    pub trait Api = "pside" {
        fn login(user: String, service: String, chain: String);
        /// List templates available without a network request.
        fn cmd_templates() -> Progress;
        /// Generate the source folder as one ZIP in a user-selected location.
        fn cmd_new(name: String, template: Option<String>) -> Progress;
        /// Run the pinned Tickets tests, or a JSON test file supplied by the caller.
        fn cmd_test(suite: String, report: Option<String>) -> Progress;
        /// Verification runs only in a local host with an explicit trusted SDK.
        fn cmd_verify(sdk: Option<String>, report: Option<String>) -> Progress;
        fn cmd_help() -> Progress;
        /// Store one assembled file, relative to the release root. Total is
        /// the byte count for the complete build. Stage the files in sequence.
        fn stage(account: String, name: String, path: String, bytes: Vec<u8>, total: u64);
        /// Ask App Store to activate this exact build. Answer its CID on receipt.
        fn publish(account: String, name: String) -> String;
    }
}

struct PsiDE;

fn files() -> files::api::Proxy<Remote> {
    files::api::Proxy(Remote::new(ipfs_client_api::SERVICE))
}

fn own_view() -> Result<()> {
    if host::service() != "pside" || host::origin() != "pside" || host::sender() != "pside/view" {
        return Err(Error::of(kind::REFUSED, "Open PsiDE to continue."));
    }
    Ok(())
}

fn check_target(account: &str, name: &str) -> Result<()> {
    own_view()?;
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "Sign in to publish."));
    }
    if account != user {
        return Err(Error::of(
            kind::REFUSED,
            "Sign in as the target app account.",
        ));
    }
    if psibase::services::ipfs::release_path(&format!("/apps/pside/{name}")).is_none()
        || name.ends_with(ipfs_core::BR_ENDING)
    {
        return Err(Error::new("Choose a single release folder name."));
    }
    Ok(())
}

fn check_file(account: &str, path: &str, bytes: &[u8], total: u64) -> Result<()> {
    if bytes.len() > files::MAX_FILE || total == 0 || total < bytes.len() as u64 {
        return Err(Error::new(
            "Check the release size. Each file must fit in 1 MiB.",
        ));
    }
    // Include the three names of /apps/pside/<release> in the Files depth.
    if path.len() > 512
        || path.split('/').count() + 3 > ipfs_core::MAX_DEPTH
        || path.split('/').any(|part| {
            ipfs_core::name_fault(part).is_some()
                || part.starts_with('.')
                || part.ends_with(ipfs_core::BR_ENDING)
                || part.trim() != part
                || part.contains(['\\', ':'])
                || matches!(part, "__proto__" | "node_modules" | "target")
        })
    {
        return Err(Error::new(
            "Choose a safe file path relative to the release folder.",
        ));
    }
    if path == "server" || path.starts_with("server/") {
        return Err(Error::new("App Store publishes sites only."));
    }
    if path == ipfs_core::APP_MANIFEST {
        let manifest: serde_json::Value =
            serde_json::from_slice(bytes).map_err(|_| Error::new("Invalid psibase.json."))?;
        if manifest["account"].as_str() != Some(account) {
            return Err(Error::new("Check the target account in psibase.json."));
        }
        if let Some(code) = manifest.get("code") {
            if !matches!(code.as_object(), Some(map) if map.is_empty()) {
                return Err(Error::new("App Store publishes sites only."));
            }
        }
    }
    Ok(())
}

// Keep one build's file digests per account. A reload for an approval
// must not turn the live contents of a mutable folder into the expected ID.
#[derive(Clone, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
struct File {
    path: String,
    size: u64,
    digest: [u8; 32],
}

#[derive(Clone, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Build {
    account: String,
    name: String,
    total: u64,
    files: Vec<File>,
}
table!(Build, persistent, String, |row| row.account.clone());

impl Build {
    fn record(&mut self, path: String, bytes: &[u8]) -> Result<()> {
        let digest = ipfs_core::sha256(bytes);
        if let Some(staged) = self.files.iter().find(|file| file.path == path) {
            if staged.digest != digest {
                return Err(Error::new(
                    "Use a new release folder for a different build.",
                ));
            }
            return Ok(());
        }
        self.files.push(File {
            path,
            size: bytes.len() as u64,
            digest,
        });
        if self.size() > self.total {
            return Err(Error::new("Files exceed the release size."));
        }
        Ok(())
    }

    fn size(&self) -> u64 {
        self.files.iter().map(|file| file.size).sum()
    }

    fn cid(&self) -> Result<Cid> {
        if self.size() != self.total {
            return Err(Error::new("Finish staging the release first."));
        }
        let files = self
            .files
            .iter()
            .map(|file| (file.path.clone(), Cid::raw(file.digest), file.size))
            .collect::<Vec<_>>();
        ipfs_core::build_folders(&files, &[])
            .map_err(Error::new)?
            .last()
            .map(|top| top.cid)
            .ok_or_else(|| Error::new("No staged files."))
    }
}

impl ApiHandler for PsiDE {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        if host::sender() != envelope::HOST {
            return Err(Error::of(kind::REFUSED, "Only the broker can sign you in."));
        }
        Ok(())
    }

    async fn cmd_templates(&self) -> Result<Progress> {
        Ok(Progress::done(vec![
            "react    React and TypeScript, CSS, tests and App Store listing".into(),
            "rust     Freestanding Rust Wasm module with a React interface".into(),
            "cpp      Freestanding C++ Wasm module with a React interface".into(),
        ]))
    }

    async fn cmd_new(&self, name: String, template: Option<String>) -> Result<Progress> {
        own_view()?;
        templates::create(name, template).await
    }

    async fn cmd_test(&self, suite: String, report: Option<String>) -> Result<Progress> {
        own_view()?;
        testing::test(suite, report).await
    }

    async fn cmd_verify(&self, _sdk: Option<String>, _report: Option<String>) -> Result<Progress> {
        own_view()?;
        // A plugin cannot invoke a compiler or attest to its own package.
        // An older host must never pass an archive through as verified.
        Err(Error::new("Use a clpsi with local PsiDE verification and run clpsi pside verify BUNDLE --sdk /path/to/trusted/PsiDE, or use Verify in the local PsiDE editor."))
    }

    async fn cmd_help(&self) -> Result<Progress> {
        Ok(Progress::done(vec![
            "clpsi pside templates".into(),
            "clpsi pside verify BUNDLE --sdk /path/to/trusted/PsiDE [--report json]".into(),
            "clpsi pside test tickets [--report json]".into(),
            "clpsi pside test file test/chain.json [--report json]".into(),
            "clpsi pside new myapp [--template react|rust|cpp] -o myapp.zip".into(),
            "Extract the ZIP and open the new folder in PsiDE.".into(),
        ]))
    }

    async fn stage(
        &self,
        account: String,
        name: String,
        path: String,
        bytes: Vec<u8>,
        total: u64,
    ) -> Result<()> {
        check_target(&account, &name)?;
        check_file(&account, &path, &bytes, total)?;
        let table = Table::<Build>::new();
        let previous = table.get(&account).await?;
        let mut next = match previous.as_ref().filter(|build| build.name == name) {
            Some(build) if build.total != total => {
                return Err(Error::new("The release size changed."))
            }
            Some(build) => build.clone(),
            None => Build {
                account,
                name,
                total,
                files: Vec::new(),
            },
        };
        let destination = format!("{}/{path}", next.name);
        next.record(path, &bytes)?;
        let files = files();
        // The grant covers the encoded folder tree as well as its files.
        // Suggest 64 KiB for names and CID links. The user chooses the quota
        // and can raise it in Files if keeping more than one release.
        let usage = files
            .app_request(files::tier::FILES, total.saturating_add(64 * 1024))
            .await?;
        if !usage.granted {
            return Err(Error::of(kind::DECLINED, "Files access was declined."));
        }
        files.app_write(destination, bytes).await?;
        if !table.put_if(&next, previous.as_ref()).await? {
            return Err(Error::new(
                "Another staging operation changed this build. Stage the files again.",
            ));
        }
        Ok(())
    }

    async fn publish(&self, account: String, name: String) -> Result<String> {
        check_target(&account, &name)?;
        let build = Table::<Build>::new()
            .get(&account)
            .await?
            .filter(|build| build.name == name)
            .ok_or_else(|| Error::new("Stage the release on this device first."))?;
        let expected = build.cid()?;
        let staged = files()
            .app_folder(name.clone())
            .await?
            .ok_or_else(|| Error::new("The release folder is missing from Files."))?;
        if staged.id != expected.to_bytes() {
            return Err(Error::new(
                "The staged folder differs from this build. Check Files before publishing.",
            ));
        }

        let cid = expected.to_string();
        let tx = host::open_transaction().await?;
        let store = appstore_client_api::api::Proxy(Remote::new("appstore"));
        if let Err(error) = store.request_release(tx.handle(), name, cid.clone()).await {
            let _ = tx.drop().await;
            return Err(error);
        }
        tx.submit().await?;
        Ok(cid)
    }
}

psibase_client_plugin::export! {
    interfaces: [api::Tag],
    tables: [Build],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api_dispatch(&PsiDE, &m.method, &m.body).await
    },
}
