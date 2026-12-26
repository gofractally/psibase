//! PsiDE has no service. Files owns staging, and App Store owns publication.
#[path = "../../starter_names.rs"]
mod starter_names;

use appstore_client_api::Listing;
use ipfs_client_api::apps as files;
use ipfs_core::Cid;
use psibase_client_plugin::command::Progress;
use psibase_client_plugin::{envelope, host, interface, kind, table, Error, Remote, Result, Table};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub mod live;
mod templates;
mod testing;

// Keep the browser's public publishListing spelling in the generated proxy.
#[allow(non_snake_case)]
mod commands {
    use super::*;
    interface! {
        pub trait Api = "pside" {
            fn login(user: String, service: String, chain: String);
            /// Inspect the models already shared with PsiDE without prompting.
            fn ai_status() -> String;
            /// An explicit refresh may ask the user to share models in @ai.
            fn ai_models() -> String;
            /// Filter only shared models. This never prompts or calls a provider.
            fn ai_find_models(requirements: String) -> String;
            fn ai(request: String) -> String;
            fn ai_submit(request: String) -> String;
            fn ai_poll(id: String) -> String;
            fn ai_cancel(id: String);
            fn git_key() -> String;
            fn git_sign(repository: String, expected: String, payload: Vec<u8>) -> String;
            /// View-only PQL over the repositories Git shares with the active user.
            fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;
            fn git_repo(request: String) -> String;
            /// Ask @github for scoped repository access. PsiDE has no credential.
            fn github_status(repo: String) -> String;
            fn github_authorize(repo: String, write: bool) -> String;
            fn github_poll(id: String) -> String;
            fn github_release(repo: String);
            fn github_execute(repo: String, grant: String, job: String, operation: String) -> String;
            fn github_cancel(repo: String, job: String);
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
            /// Ask App Store to publish a site and create or refresh its public card.
            #[allow(non_snake_case)]
            fn publishListing(account: String, name: String, title: String, summary: String, category: String) -> String;
        }
    }
}
pub use commands::*;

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
        match path {
            "server/service.wasm" | "server/query.wasm"
                if bytes.starts_with(b"\0asm\x01\0\0\0") => {}
            "server/service.schema.json" | "server/query.schema.json" => {
                let schema: psibase::ServiceSchema = serde_json::from_slice(bytes)
                    .map_err(|_| Error::new("Invalid service schema."))?;
                let target = psibase::AccountNumber::from_exact(account)
                    .map_err(|_| Error::new("Invalid account."))?
                    .with_subaccount(psibase::Subaccount(path.contains("query") as u8));
                if schema.service != target {
                    return Err(Error::new("Wrong account in service schema."));
                }
            }
            _ => {
                return Err(Error::new(
                    "Use the service and query Wasm and schema files in server/.",
                ))
            }
        }
    }
    if path == ipfs_core::APP_MANIFEST {
        let manifest: serde_json::Value =
            serde_json::from_slice(bytes).map_err(|_| Error::new("Invalid psibase.json."))?;
        if manifest["account"].as_str() != Some(account) {
            return Err(Error::new("Check the target account in psibase.json."));
        }
        if let Some(code) = manifest.get("code") {
            if code != &serde_json::json!({})
                && code != &serde_json::json!({"server/service.wasm": ""})
                && code
                    != &serde_json::json!({"server/service.wasm": "", "server/query.wasm": "+1"})
            {
                return Err(Error::new(
                    "Only this account’s service and +1 query can be installed.",
                ));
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
    // Files authenticates plain bytes. The chain runs the corresponding
    // Brotli stream. Keep both to avoid downloading Wasm for every approval.
    digest: [u8; 32],
    code_hash: Option<[u8; 32]>,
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
        let code_hash = matches!(path.as_str(), "server/service.wasm" | "server/query.wasm")
            .then(|| psibase::app_deploy::deployed_code_hash(bytes));
        if let Some(staged) = self.files.iter_mut().find(|file| file.path == path) {
            if staged.digest != digest {
                return Err(Error::new(
                    "Use a new release folder for a different build.",
                ));
            }
            staged.code_hash = code_hash;
            return Ok(());
        }
        self.files.push(File {
            path,
            size: bytes.len() as u64,
            digest,
            code_hash,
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

    async fn ai_status(&self) -> Result<String> {
        own_view()?;
        ai_client_api::provider().status().await
    }

    async fn ai_models(&self) -> Result<String> {
        own_view()?;
        ai_client_api::provider().models().await
    }

    async fn ai_find_models(&self, requirements: String) -> Result<String> {
        own_view()?;
        ai_client_api::provider().find_models(requirements).await
    }

    async fn ai(&self, request: String) -> Result<String> {
        own_view()?;
        ai_client_api::provider().infer(request).await
    }

    async fn ai_submit(&self, request: String) -> Result<String> {
        own_view()?;
        ai_client_api::provider().submit(request).await
    }

    async fn ai_poll(&self, id: String) -> Result<String> {
        own_view()?;
        ai_client_api::provider().poll(id).await
    }

    async fn ai_cancel(&self, id: String) -> Result<()> {
        own_view()?;
        ai_client_api::provider().cancel(id).await
    }

    async fn git_key(&self) -> Result<String> {
        own_view()?;
        git_client_api::api::Proxy(Remote::new("git"))
            .public_key()
            .await
    }

    async fn git_sign(
        &self,
        repository: String,
        expected: String,
        payload: Vec<u8>,
    ) -> Result<String> {
        own_view()?;
        git_client_api::api::Proxy(Remote::new("git"))
            .sign_commit(repository, expected, payload)
            .await
    }

    async fn live(&self, query: Vec<u8>) -> Result<psibase_client_plugin::live::Live> {
        live::serve(query).await
    }
    async fn git_repo(&self, request: String) -> Result<String> {
        own_view()?;
        git_client_api::api::Proxy(Remote::new("git"))
            .repository(request)
            .await
    }

    async fn github_status(&self, repo: String) -> Result<String> {
        own_view()?;
        github_client_api::provider().status(repo).await
    }

    async fn github_authorize(&self, repo: String, write: bool) -> Result<String> {
        own_view()?;
        github_client_api::provider().authorize(repo, write).await
    }

    async fn github_poll(&self, id: String) -> Result<String> {
        own_view()?;
        github_client_api::provider().poll(id).await
    }

    async fn github_release(&self, repo: String) -> Result<()> {
        own_view()?;
        github_client_api::provider().release(repo).await
    }

    async fn github_execute(
        &self,
        repo: String,
        grant: String,
        job: String,
        operation: String,
    ) -> Result<String> {
        own_view()?;
        github_client_api::provider()
            .execute(repo, grant, job, operation)
            .await
    }

    async fn github_cancel(&self, repo: String, job: String) -> Result<()> {
        own_view()?;
        github_client_api::provider().cancel(repo, job).await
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
        // Suggest room for the first release and two revisions, including
        // directory links. Only the user may set or change the Files quota.
        let suggested = total.saturating_add(64 * 1024).saturating_mul(3);
        let usage = files.app_request(files::tier::FILES, suggested).await?;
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
        activate(account, name, None).await
    }

    #[allow(non_snake_case)]
    async fn publishListing(
        &self,
        account: String,
        name: String,
        title: String,
        summary: String,
        category: String,
    ) -> Result<String> {
        activate(
            account,
            name,
            Some(Listing {
                title,
                summary,
                category,
            }),
        )
        .await
    }
}

// Each read is bound to this device's reviewed build. A different folder
// during staging, approval or after a retry cannot substitute its contents.
async fn installation(build: &Build) -> Result<Option<appstore_client_api::Modules>> {
    let n = build
        .files
        .iter()
        .filter(|f| f.path.starts_with("server/"))
        .count();
    if n == 0 {
        return Ok(None);
    }
    if n != 2 && n != 4 {
        return Err(Error::new("Incomplete service files."));
    }
    let file = |path: &str| {
        build
            .files
            .iter()
            .find(|f| f.path == path)
            .ok_or_else(|| Error::new("Incomplete service deployment."))
    };
    async fn verified_bytes(build: &Build, f: &File) -> Result<Vec<u8>> {
        files()
            .app_read(format!("{}/{}", build.name, f.path))
            .await?
            .filter(|bytes| ipfs_core::sha256(bytes) == f.digest)
            .ok_or_else(|| Error::new("The staged release changed."))
    }
    async fn read(build: &Build, f: &File) -> Result<String> {
        String::from_utf8(verified_bytes(build, f).await?)
            .map_err(|_| Error::new("Expected UTF-8 deployment metadata."))
    }
    let manifest: serde_json::Value =
        serde_json::from_str(&read(build, file("psibase.json")?).await?)
            .map_err(|_| Error::new("Invalid psibase.json."))?;
    if manifest["code"].as_object().map(|code| code.len()) != Some(n / 2) {
        return Err(Error::new("Service files differ from psibase.json."));
    }
    let mut modules = appstore_client_api::Modules::default();
    for role in ["service", "query"].into_iter().take(n / 2) {
        let path = format!("server/{role}.wasm");
        if manifest["code"][&path].as_str() != Some(if role == "service" { "" } else { "+1" }) {
            return Err(Error::new("Invalid service mapping."));
        }
        let module = file(&path)?;
        modules.hashes.push(match module.code_hash {
            Some(hash) => hash,
            // A browser may have staged the build before this field existed.
            None => psibase::app_deploy::deployed_code_hash(&verified_bytes(build, module).await?),
        });
        modules
            .schemas
            .push(read(build, file(&format!("server/{role}.schema.json"))?).await?);
    }
    Ok(Some(modules))
}

async fn activate(account: String, name: String, listing: Option<Listing>) -> Result<String> {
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

    if let Some(card) = &listing {
        // Do not let a page substitute card text for the profile we staged.
        // The digest also ties this second read to the approved folder.
        let profile = build
            .files
            .iter()
            .find(|file| file.path == "profile.json")
            .ok_or_else(|| Error::new("Add profile.json to the release."))?;
        let bytes = files()
            .app_read(format!("{name}/profile.json"))
            .await?
            .filter(|data| ipfs_core::sha256(data) == profile.digest)
            .ok_or_else(|| Error::new("The staged profile changed. Stage this build again."))?;
        let text = std::str::from_utf8(&bytes).map_err(|_| Error::new("Invalid profile.json."))?;
        let actual =
            psibase::app_profile::AppProfile::parse(text).map_err(|e| Error::new(e.to_string()))?;
        if actual.name != card.title
            || actual.summary != card.summary
            || actual.category != card.category
        {
            return Err(Error::new(
                "Listing details differ from the staged profile.json.",
            ));
        }
    }
    let modules = installation(&build).await?;
    let cid = expected.to_string();
    let tx = host::open_transaction().await?;
    let store = appstore_client_api::api::Proxy(Remote::new("appstore"));
    let decision = if let Some(modules) = modules {
        store
            .request_install(tx.handle(), name, cid.clone(), listing, modules)
            .await
    } else {
        match listing {
            Some(card) => {
                store
                    .request_listing(tx.handle(), name, cid.clone(), card)
                    .await
            }
            None => store.request_release(tx.handle(), name, cid.clone()).await,
        }
    };
    if let Err(error) = decision {
        let _ = tx.drop().await;
        return Err(error);
    }
    tx.submit().await?;
    Ok(cid)
}

psibase_client_plugin::export! {
    contract: 2,
    interfaces: [api::Tag],
    tables: [Build],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api_dispatch(&PsiDE, &m.method, &m.body).await
    },
}

// Build tools read the schema from the compiled client, without invoking
// dispatch or giving the module a connection to Home or to its tables.
#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn pside_live_schema(index: u32) -> u64 {
    let bytes = match index {
        0 => {
            psio::graphql::service::published_schema::<live::Query>()
                .unwrap()
                .0
        }
        1 => {
            psio::graphql::to_sdl(&psio::graphql::schema_of::<live::Query>().unwrap()).into_bytes()
        }
        _ => return 0,
    };
    let bytes = Box::leak(bytes.into_boxed_slice());
    ((bytes.len() as u64) << 32) | (bytes.as_ptr() as u64)
}
