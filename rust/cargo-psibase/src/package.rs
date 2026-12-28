use crate::{build, build_plugins, Args, AsyncJobServer, PackageArtifact};
use anyhow::anyhow;
use cargo_metadata::{Metadata, Node, Package, PackageId};
use psibase::{
    AccountNumber, Meta, PackageExport, PackageIndexEntry, PackageRef, PackagedService,
    PrettyAction, ServiceInfo, ServiceSchema,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::fs::{File, OpenOptions};
use std::io::{BufReader, Seek, Write};
use std::path::{Path, PathBuf};
use zip::write::{SimpleFileOptions, ZipWriter};

#[derive(Serialize, Deserialize, Default)]
struct DataFiles {
    src: String,
    dst: String,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct PsibaseMetadata {
    #[serde(rename = "package-name")]
    package_name: Option<String>,
    scope: Option<String>,
    server: Option<String>,
    plugins: Vec<String>,
    flags: Vec<String>,
    dependencies: HashMap<String, String>,
    services: Option<Vec<String>>,
    /// Accounts the package has besides its services' own: plain accounts
    /// with no code, made when the package is installed (by a boot, or by
    /// `psibase install`), owned as the package's service accounts are.
    /// Read from the package's root crate.
    accounts: Vec<String>,
    postinstall: Option<Vec<PrettyAction>>,
    /// Actions run once, at the very end of a boot that includes the package:
    /// after every package is installed and the system accounts exist.
    postboot: Option<Vec<PrettyAction>>,
    data: Vec<DataFiles>,
    /// Where this service's `data` (its site) is kept on chain: `"sites"`
    /// (the `sites` service; what a package gets that says nothing) or
    /// `"files"` (the Files app, `ipfs`: the folder `site` of the
    /// service account's files, switched in the transaction that sets the
    /// package's code). A package that says `"files"` depends on `Ipfs`.
    #[serde(rename = "site-store")]
    site_store: Option<String>,
    /// The size of the service's stack in its linear memory, in bytes
    /// (`stack-size = 16384`): what the linker of the service's module is
    /// told, and nothing else of the build. A service that says nothing
    /// gets the linker's default ([`PsibaseMetadata::stack_size`]). It is
    /// read from the manifest, so the module is the same from whatever
    /// directory it is built; a cargo configuration file's `rustflags`
    /// are found from the working directory, and are not.
    #[serde(rename = "stack-size")]
    stack_size: Option<u64>,
}

/// A package's accounts: its services' accounts, then the plain accounts
/// its root crate names (`accounts = [...]`), each an account's exact
/// name and none twice.
///
/// A hashed account's number does not give its name back, so the name of
/// each hashed plain account is kept in `names`, where the names of the
/// hashed services are: `meta.json` lists a hashed account by its name
/// ([`write_meta`]), and whoever installs the package registers the account
/// under the name read there.
fn with_extra_accounts(
    services: &[AccountNumber],
    extra: &[String],
    names: &mut HashMap<AccountNumber, psibase::AccountName>,
) -> Result<Vec<AccountNumber>, anyhow::Error> {
    let mut accounts = services.to_vec();
    for name in extra {
        let named: psibase::AccountName = name
            .parse()
            .map_err(|_| anyhow!("accounts: {name:?} is not an account name"))?;
        let account = named.number();
        if accounts.contains(&account) {
            return Err(anyhow!(
                "accounts: {name} is named twice, or is one of the package's services"
            ));
        }
        if account.is_hashed() {
            names.insert(account, named);
        }
        accounts.push(account);
    }
    Ok(accounts)
}

/// A package's `meta.json`. Where the package has a hashed account, its
/// accounts and services are listed by NAME (`names`): the loader refuses
/// the `#...` of a number for one (rust/psibase/src/package.rs, "meta.json
/// requires the full account name").
fn write_meta(
    out: &mut impl Write,
    meta: &Meta,
    names: &HashMap<AccountNumber, psibase::AccountName>,
) -> Result<(), anyhow::Error> {
    if names.is_empty() {
        write!(out, "{}", psio::to_ijson(meta))?;
    } else {
        let name = |id: AccountNumber| names.get(&id).copied().unwrap_or_else(|| id.into());
        let mut document = serde_json::to_value(meta)?;
        let full_names = |ids: &[AccountNumber]| {
            ids.iter()
                .map(|&id| name(id).to_string())
                .collect::<Vec<_>>()
        };
        document["accounts"] = json!(full_names(&meta.accounts));
        document["services"] = json!(full_names(&meta.services));
        serde_json::to_writer(out, &document)?;
    }
    Ok(())
}

impl PsibaseMetadata {
    pub fn is_package(&self) -> bool {
        self.package_name.is_some()
    }
    /// The stack the service's module is linked with, in bytes, where
    /// the service names one (`stack-size`). Two values are refused: 0,
    /// and a number that is no multiple of 16 (the stack pointer is kept
    /// aligned to 16 bytes). Whether the stack is large enough is the
    /// service's own matter.
    ///
    /// A SERVICE FLAGGED `isVerify` NAMES ITS STACK. Linked with the
    /// linker's own stack of 1 MiB its module declares 17 pages of
    /// memory, and a claim's code is admitted under the limits for
    /// proofs: 8 pages where a chain wrote none. Such a module builds,
    /// packs and installs, and is refused only where a transaction first
    /// carries a claim for it. So the silence is refused here; a service
    /// that wants the linker's size writes it.
    pub fn stack_size(&self) -> Result<Option<u64>, anyhow::Error> {
        match self.stack_size {
            None if self.flags.iter().any(|flag| flag == "isVerify") => Err(anyhow!(
                "flags name isVerify and there is no stack-size: with the linker's \
                 own stack of 1 MiB the module declares 17 pages of memory, and a \
                 claim's code is admitted under 8 where a chain wrote no limits for \
                 proofs. Name the stack in bytes (stack-size = 65536 is one page)"
            )),
            Some(0) => Err(anyhow!(
                "stack-size is 0: a stack has a size (a service that names none \
                 gets the linker's default)"
            )),
            Some(bytes) if bytes % 16 != 0 => Err(anyhow!(
                "stack-size is {bytes}, which is no multiple of 16: the stack \
                 pointer is kept aligned to 16 bytes"
            )),
            named => Ok(named),
        }
    }
    /// Whether the service's site is kept in Files.
    fn site_in_files(&self) -> Result<bool, anyhow::Error> {
        match self.site_store.as_deref() {
            None | Some("sites") => Ok(false),
            Some("files") => Ok(true),
            Some(other) => Err(anyhow!(
                "site-store is \"sites\" or \"files\", not \"{other}\""
            )),
        }
    }
}

/// Whether a package that keeps a site in Files is without the file store:
/// it must depend on the package Ipfs, through whose service the installer
/// puts the site there. The one package that needs no such line is the one
/// that carries the file store itself (the account `ipfs`): its own site is
/// stored after its own service is set, as every site is stored after
/// every package's code (rust/psibase/src/package.rs, `order_services`).
fn lacks_the_file_store(
    keeps_a_site_in_files: bool,
    mut accounts: impl Iterator<Item = AccountNumber>,
    depends_on_ipfs: bool,
) -> bool {
    keeps_a_site_in_files && !depends_on_ipfs && !accounts.any(|a| a == psibase::account!("ipfs"))
}

fn find_dep<'a>(
    packages: &HashMap<&str, &'a Package>,
    ids: &[PackageId],
    name: &str,
) -> Option<&'a Package> {
    for id in ids {
        let p = packages.get(&id.repr.as_str()).unwrap();
        if &p.name == name {
            return Some(p);
        }
    }
    None
}

pub fn get_metadata(package: &Package) -> Result<PsibaseMetadata, anyhow::Error> {
    Ok(serde_json::from_value(
        package
            .metadata
            .as_object()
            .and_then(|m| m.get("psibase"))
            .unwrap_or(&json!({}))
            .clone(),
    )?)
}

fn get_dep_type<'a, F>(f: F) -> F
where
    F: Fn(&'a Package, &str) -> Result<&'a PackageId, anyhow::Error> + 'a,
{
    f
}

pub struct MetadataIndex<'a> {
    pub metadata: &'a Metadata,
    pub packages: HashMap<&'a str, &'a Package>,
    pub resolved: HashMap<&'a str, &'a Node>,
}

impl<'a> MetadataIndex<'a> {
    pub fn new(metadata: &'a Metadata) -> MetadataIndex<'a> {
        let mut packages: HashMap<&str, &Package> = HashMap::new();
        let mut resolved: HashMap<&str, &Node> = HashMap::new();
        for package in &metadata.packages {
            packages.insert(&package.id.repr, &package);
        }

        if let Some(resolve) = &metadata.resolve {
            for package in &resolve.nodes {
                resolved.insert(&package.id.repr, &package);
            }
        }
        MetadataIndex {
            metadata,
            packages,
            resolved,
        }
    }
}

pub fn get_package_dir(args: &Args, metadata: &MetadataIndex) -> PathBuf {
    let target_dir = args.target_dir.as_ref().map_or_else(
        || metadata.metadata.target_directory.as_std_path(),
        |p| p.as_path(),
    );
    target_dir.join("wasm32-wasip1/release/packages")
}

fn should_build_package(
    filename: &Path,
    meta: &Meta,
    services: &[(AccountNumber, ServiceInfo, PathBuf)],
    data: &[(AccountNumber, String, PathBuf)],
    in_files: &HashSet<AccountNumber>,
    postinstall: &[PrettyAction],
    postboot: &[PrettyAction],
) -> Result<bool, anyhow::Error> {
    let timestamp = if let Ok(metadata) = filename.metadata() {
        metadata.modified()?
    } else {
        return Ok(true);
    };
    // A package written by another build of this tool may not be what
    // this one would write from the same files (which of a site's files
    // it carries compressed, say): it is written again.
    if let Ok(tool) = std::env::current_exe().and_then(|path| path.metadata()) {
        if tool.modified()? > timestamp {
            return Ok(true);
        }
    }
    let mut existing = PackagedService::new(BufReader::new(File::open(filename)?))?;
    if existing.meta() != meta {
        return Ok(true);
    }
    let manifest = existing.manifest();
    // Check services
    if manifest.services.len() != services.len() {
        return Ok(true);
    }
    for (account, info, path) in services {
        if path.metadata()?.modified()? > timestamp {
            return Ok(true);
        }
        if let Some(existing_info) = manifest.services.get(&account) {
            if info != existing_info {
                return Ok(true);
            }
        } else {
            return Ok(true);
        }
    }
    // check data: each file, and whether it is for `sites` or for Files
    let mut existing_data = Vec::new();
    for data in &manifest.data {
        existing_data.push((false, data.account.value, data.filename.as_str()));
    }
    for data in manifest.files.iter().flatten() {
        existing_data.push((true, data.account.value, data.filename.as_str()));
    }
    if existing_data.len() != data.len() {
        return Ok(true);
    }
    let mut new_data = Vec::new();
    for (account, dest, src) in data {
        if src.metadata()?.modified()? > timestamp {
            return Ok(true);
        }
        // (A site in Files: the manifest names a file by the name it is
        // served under, whether or not the package carries it compressed.)
        let in_files = in_files.contains(account);
        let dest = match in_files {
            true => dest
                .strip_suffix(psibase::files_format::BR_ENDING)
                .unwrap_or(dest),
            false => dest.as_str(),
        };
        new_data.push((in_files, account.value, dest));
    }
    existing_data.sort();
    new_data.sort();
    if existing_data != new_data {
        return Ok(true);
    }
    // check postinstall
    let existing_postinstall = existing.read_postinstall()?;
    if &existing_postinstall[..] != postinstall {
        return Ok(true);
    }
    if &existing.read_postboot()?[..] != postboot {
        return Ok(true);
    }
    Ok(false)
}

fn add_files<'a>(
    service: AccountNumber,
    src: &Path,
    dest: &str,
    out: &mut Vec<(AccountNumber, String, PathBuf)>,
) -> Result<(), anyhow::Error> {
    if !src.exists() {
        // A declared source that is not there is a UI that was not built (or
        // a declaration left behind); a package without it installs and then
        // fails in the browser.
        return Err(anyhow!(
            "package data source does not exist: {}",
            src.display()
        ));
    }
    if src.is_file() {
        out.push((service, dest.to_string(), src.to_path_buf()));
    } else if src.is_dir() {
        // In the order of the names, not the order the file system gives
        // them in: the archive's bytes, and so the package's handle, must
        // not depend on where it was built.
        let mut entries = src.read_dir()?.collect::<Result<Vec<_>, _>>()?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            add_files(
                service,
                &entry.path(),
                &(dest.to_string()
                    + "/"
                    + entry.file_name().to_str().ok_or_else(|| {
                        anyhow!(
                            "non-unicode file name: {}",
                            entry.file_name().to_string_lossy()
                        )
                    })?),
                out,
            )?;
        }
    }
    Ok(())
}

fn normalize_data_dest(dst: &str) -> String {
    let mut dest = if dst.starts_with('/') {
        dst.to_string()
    } else {
        format!("/{dst}")
    };
    if dest.ends_with('/') {
        dest.pop();
    }
    dest
}

fn component_package_id(package: &Package) -> Result<&str, anyhow::Error> {
    package
        .metadata
        .get("component")
        .and_then(|component| component.get("package"))
        .and_then(|package_id| package_id.as_str())
        .filter(|package_id| !package_id.is_empty())
        .ok_or_else(|| anyhow!("{} has no component package name", package.name))
}

fn plugin_serve_path(plugin_crate: &str, component_package: &str) -> Result<String, anyhow::Error> {
    match component_package.split_once(':') {
        Some((namespace, name))
            if !namespace.is_empty() && !name.is_empty() && !name.contains([':', '/', '@']) =>
        {
            Ok(format!("/{name}.wasm"))
        }
        _ => Err(anyhow!(
            "{plugin_crate} component package `{component_package}` must be <namespace>:<name>"
        )),
    }
}

fn claim_plugin_path(
    service: &str,
    plugin_crate: &str,
    path: &str,
    plugin_paths: &mut HashMap<String, String>,
) -> Result<(), anyhow::Error> {
    if let Some(other) = plugin_paths.get(path) {
        return Err(anyhow!(
            "{service} plugins {other} and {plugin_crate} both serve {path}"
        ));
    }
    plugin_paths.insert(path.to_string(), plugin_crate.to_string());
    Ok(())
}

/// A policy for a path that is no file of the site (`_csp-paths`), found
/// WHERE THE PACKAGE IS BUILT: such a package is not produced. The install
/// refuses it too (psibase `site_plans`), but by then it stops every boot
/// that includes it, and the first to learn of a renamed page is whoever
/// boots a chain.
fn reject_csp_paths_naming_nothing(
    files: &[(AccountNumber, String, PathBuf)],
    in_files: &HashSet<AccountNumber>,
) -> Result<(), anyhow::Error> {
    let plain = |dest: &str| format!("/{}", dest.trim_start_matches('/'));
    for account in in_files {
        let own: Vec<_> = files.iter().filter(|(a, _, _)| a == account).collect();
        let Some((_, _, src)) = own.iter().find(|(_, dest, _)| plain(dest) == "/_csp-paths") else {
            continue;
        };
        let names: Vec<String> = own.iter().map(|(_, dest, _)| plain(dest)).collect();
        let names: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
        if let Some(key) = psibase::csp_path_naming_nothing(&std::fs::read(src)?, &names) {
            return Err(anyhow!(
                "the site of {account} gives a policy to {key} (in {}), which is no file of the site. A page that was renamed would be served under the site's general policy instead of its own.",
                src.display()
            ));
        }
    }
    Ok(())
}

/// A `_routes` the node would not use (the paths of a single-page site
/// that are its app's to route whatever their ending; the file is used
/// whole or not at all: packages/user/Ipfs/SITES.md), found WHERE THE
/// PACKAGE IS BUILT: such a package is not produced. The verdict is the
/// node's own reader's (`psibase::routes_not_used`), so what is packed is
/// what the node uses. The install refuses it too (psibase `site_plans`).
fn reject_routes_not_used(
    files: &[(AccountNumber, String, PathBuf)],
    in_files: &HashSet<AccountNumber>,
) -> Result<(), anyhow::Error> {
    for (account, dest, src) in files {
        if !in_files.contains(account) || dest.trim_start_matches('/') != "_routes" {
            continue;
        }
        if let Some(why) = psibase::routes_not_used(&std::fs::read(src)?) {
            return Err(anyhow!(
                "the _routes of the site of {account} ({}) would give it no routes at all (the node uses the file whole or not at all): {why}.",
                src.display()
            ));
        }
    }
    Ok(())
}

fn reject_duplicate_data_paths(
    files: &[(AccountNumber, String, PathBuf)],
) -> Result<(), anyhow::Error> {
    let mut seen: HashMap<(AccountNumber, &str), &Path> = HashMap::new();
    for (account, dest, src) in files {
        if let Some(other) = seen.insert((*account, dest.as_str()), src.as_path()) {
            return Err(anyhow!(
                "duplicate data path {dest} for {account} ({} and {})",
                other.display(),
                src.display()
            ));
        }
    }
    Ok(())
}

pub struct PackageBuilder<'a> {
    service_crates: Vec<&'a Package>,
    plugin_crates: Vec<&'a Package>,
    plugin_targets: Vec<(&'a str, String)>,
    postinstall: Vec<PrettyAction>,
    postboot: Vec<PrettyAction>,
    // (service-crate, src, dest)
    data_sources: Vec<(&'a str, PathBuf, String)>,
    depends: Vec<PackageRef>,
}

impl<'a> PackageBuilder<'a> {
    pub fn new(
        metadata: &'a MetadataIndex<'a>,
        root: &PackageId,
    ) -> Result<PackageBuilder<'a>, anyhow::Error> {
        let mut depends_set = HashSet::new();
        let mut visited = HashSet::new();
        let mut queue = Vec::new();
        let mut service_crates = Vec::new();
        let mut plugin_crates = Vec::new();
        let mut plugin_targets = Vec::new();
        let mut postinstall = Vec::new();
        let mut postboot = Vec::new();
        let mut data_sources = Vec::new();

        let get_dep = get_dep_type(|service, dep| {
            let r = metadata.resolved.get(&service.id.repr.as_str()).unwrap();
            if dep == &service.name {
                Ok(&service.id)
            } else if let Some(p) = find_dep(&metadata.packages, &r.dependencies, dep) {
                Ok(&p.id)
            } else if let Some(p) = find_dep(
                &metadata.packages,
                &metadata.metadata.workspace_members,
                dep,
            ) {
                Ok(&p.id)
            } else if let Some(p) = {
                // A service of ANOTHER workspace (an app this one's package
                // depends on, by path): the crate it names is a member of
                // that workspace, not of this one, and is in the build
                // because that app's package crate depends on it. It is
                // taken only if exactly one crate of the build has the name.
                let mut named = metadata.packages.values().filter(|p| &p.name == dep);
                match (named.next(), named.next()) {
                    (Some(p), None) => Some(*p),
                    _ => None,
                }
            } {
                Ok(&p.id)
            } else {
                Err(anyhow!("{} is not a dependency of {}", dep, service.name))
            }
        });

        {
            let package = metadata.packages.get(root.repr.as_str()).unwrap();
            let meta = get_metadata(package)?;
            if !meta.is_package() {
                Err(anyhow!("{} is not a psibase package because it does not define package.metadata.psibase.package_name", package.name))?
            }
            if let Some(services) = &meta.services {
                for s in services {
                    let id: &str = &get_dep(package, &s)?.repr;
                    if visited.insert(id) {
                        queue.push(id);
                    }
                }
            } else {
                visited.insert(root.repr.as_str());
                queue.push(root.repr.as_str());
            }
            // Add postinstall and dependencies from the root whether it is a service or not
            if !visited.contains(root.repr.as_str()) {
                if let Some(actions) = &meta.postinstall {
                    postinstall.extend_from_slice(actions.as_slice());
                }
                if let Some(actions) = &meta.postboot {
                    postboot.extend_from_slice(actions.as_slice());
                }
                for (k, v) in meta.dependencies {
                    depends_set.insert(PackageRef {
                        name: k,
                        version: v,
                    });
                }
            }
        }

        while !queue.is_empty() {
            for service in std::mem::take(&mut queue) {
                let Some(package) = metadata.packages.get(service) else {
                    Err(anyhow!("Cannot find crate for service {}", service))?
                };
                let pmeta: PsibaseMetadata = get_metadata(package)?;
                for (k, v) in pmeta.dependencies {
                    depends_set.insert(PackageRef {
                        name: k,
                        version: v,
                    });
                }
                if let Some(server) = pmeta.server {
                    let server_package = &get_dep(package, &server)?.repr;
                    if visited.insert(server_package) {
                        queue.push(&server_package);
                    }
                }
                for data in &pmeta.data {
                    let src = package.manifest_path.parent().unwrap().join(&data.src);
                    let dest = normalize_data_dest(&data.dst);
                    data_sources.push((package.name.as_str(), src.into_std_path_buf(), dest));
                }
                let mut served_plugins = HashMap::new();
                for plugin in &pmeta.plugins {
                    let Some(p) = find_dep(
                        &metadata.packages,
                        &metadata.metadata.workspace_members,
                        plugin,
                    ) else {
                        return Err(anyhow!("{} is not a workspace member", plugin));
                    };
                    let path = plugin_serve_path(&p.name, component_package_id(p)?)?;
                    claim_plugin_path(&package.name, &p.name, &path, &mut served_plugins)?;
                    plugin_crates.push(p);
                    plugin_targets.push((package.name.as_str(), path));
                }
                service_crates.push(*package);
                if let Some(actions) = &pmeta.postinstall {
                    postinstall.extend_from_slice(actions.as_slice());
                }
                if let Some(actions) = &pmeta.postboot {
                    postboot.extend_from_slice(actions.as_slice());
                }
            }
        }

        let mut depends: Vec<PackageRef> = depends_set.into_iter().collect();
        depends.sort_by(|a, b| a.name.cmp(&b.name));

        Ok(PackageBuilder {
            service_crates,
            plugin_crates,
            plugin_targets,
            postinstall,
            postboot,
            data_sources,
            depends,
        })
    }

    fn finish(
        self,
        service_wasms: Vec<(AccountNumber, ServiceSchema, PathBuf)>,
        mut names: HashMap<AccountNumber, psibase::AccountName>,
        // The UI-events document of each service that declares UI events.
        ui_events: Vec<(AccountNumber, PathBuf)>,
        // The schema of the GraphQL queries of each service that declares
        // a query root.
        queries: Vec<(AccountNumber, PathBuf)>,
        args: &Args,
        metadata: &MetadataIndex<'_>,
        root: &PackageId,
    ) -> Result<PackageIndexEntry, anyhow::Error> {
        let PackageBuilder {
            service_crates,
            plugin_crates: _,
            plugin_targets: _,
            postinstall,
            postboot,
            data_sources,
            depends,
        } = self;

        let (package_name, package_version, package_description, package_scope, extra_accounts) = {
            let root = metadata.packages.get(root.repr.as_str()).unwrap();
            let root_meta: PsibaseMetadata = get_metadata(root)?;
            let name = root_meta.package_name.unwrap_or_else(|| root.name.clone());
            let scope = root_meta.scope.unwrap_or_else(|| "network".to_string());
            (
                name,
                root.version.to_string(),
                root.description.clone(),
                scope,
                root_meta.accounts,
            )
        };

        let services: Vec<_> = service_wasms.iter().map(|p| p.0).collect();
        let accounts = with_extra_accounts(&services, &extra_accounts, &mut names)?;

        let crate_to_account: HashMap<&str, AccountNumber> = service_crates
            .iter()
            .zip(service_wasms.iter())
            .map(|(p, (service, _, _))| (p.name.as_str(), *service))
            .collect();

        let exports: Vec<_> = service_crates
            .iter()
            .map(|p| PackageExport {
                name: p.name.clone(),
                service: crate_to_account[p.name.as_str()],
            })
            .collect();

        let service_wasms: Vec<_> = service_crates
            .iter()
            .zip(service_wasms.into_iter())
            .map(|(p, (service, schema, path))| {
                let pmeta = get_metadata(p).unwrap();
                (
                    service,
                    ServiceInfo {
                        flags: pmeta.flags,
                        server: pmeta.server.map(|s| crate_to_account[&s.as_str()]),
                        schema: Some(schema),
                    },
                    path,
                )
            })
            .collect();

        for act in postinstall.iter().chain(&postboot) {
            if AccountNumber::from(act.service) == AccountNumber::new(0) {
                return Err(anyhow!(
                    "Invalid postinstall service account '{}'",
                    act.service
                ));
            }
        }

        let mut data_files = Vec::new();
        for (service, src, dest) in data_sources {
            add_files(crate_to_account[service], &src, &dest, &mut data_files)?;
        }
        reject_duplicate_data_paths(&data_files)?;

        // The accounts whose site is kept in Files (`site-store = "files"`).
        let mut in_files = HashSet::new();
        for p in &service_crates {
            if get_metadata(p)?.site_in_files()? {
                in_files.insert(crate_to_account[p.name.as_str()]);
            }
        }
        if lacks_the_file_store(
            !in_files.is_empty(),
            crate_to_account.values().copied(),
            depends.iter().any(|dep| dep.name == "Ipfs"),
        ) {
            return Err(anyhow!(
                "{package_name} keeps a site in Files (site-store = \"files\") and must depend on the package Ipfs: add it to [package.metadata.psibase.dependencies]"
            ));
        }

        reject_csp_paths_naming_nothing(&data_files, &in_files)?;
        reject_routes_not_used(&data_files, &in_files)?;

        let meta = Meta {
            name: package_name.to_string(),
            version: package_version.to_string(),
            scope: package_scope,
            description: package_description.unwrap_or_else(|| package_name.to_string()),
            depends,
            accounts,
            services,
            exports,
        };

        let out_dir = get_package_dir(args, metadata);
        let out_path = out_dir.join(package_name.clone() + ".psi");
        let mut file = if should_build_package(
            &out_path,
            &meta,
            &service_wasms,
            &data_files,
            &in_files,
            &postinstall,
            &postboot,
        )
        .unwrap_or(true)
        {
            std::fs::create_dir_all(&out_dir)?;
            let mut out = ZipWriter::new(
                OpenOptions::new()
                    .read(true)
                    .write(true)
                    .create(true)
                    .truncate(true)
                    .open(&out_path)?,
            );
            let options = SimpleFileOptions::DEFAULT;
            out.start_file("meta.json", options)?;
            let name = |id: AccountNumber| names.get(&id).copied().unwrap_or_else(|| id.into());
            write_meta(&mut out, &meta, &names)?;
            for (service, info, path) in service_wasms {
                let service = name(service);
                out.start_file(
                    format!("service/{}.wasm", service).replace("+", "/"),
                    options,
                )?;
                std::io::copy(&mut File::open(path)?, &mut out)?;
                out.start_file(
                    format!("service/{}.json", service).replace("+", "/"),
                    options,
                )?;
                write!(out, "{}", psio::to_ijson(&info))?;
            }
            // Beside each service's schema, the document of its UI events
            // (`psibase::UiEventsSchema`): what a client plugin decodes by.
            for (service, path) in ui_events {
                let service = name(service);
                out.start_file(
                    format!("service/{}.ui-events.json", service).replace("+", "/"),
                    options,
                )?;
                std::io::copy(&mut File::open(path)?, &mut out)?;
            }
            // And the schema of its GraphQL queries, as text.
            for (service, path) in queries {
                let service = name(service);
                out.start_file(
                    format!("service/{}.query.graphql", service).replace("+", "/"),
                    options,
                )?;
                std::io::copy(&mut File::open(path)?, &mut out)?;
            }
            for (service, dest, src) in data_files {
                let full_name = name(service);
                // `site/`: an account's site, kept in Files. `data/`: in `sites`.
                if in_files.contains(&service) {
                    // A site in Files is stored compressed where that
                    // saves 5% (gofractally/psibase#2430): compressed
                    // HERE, once, at Brotli's best quality, and carried
                    // as `<name>.br`. An install stores those bytes as
                    // they are, so the same package gives the same ids
                    // wherever it is installed.
                    use psibase::files_format::{compress, BR_ENDING};
                    let bytes = std::fs::read(&src)?;
                    match compress::stored_form(&dest, &bytes, compress::BEST) {
                        Some(compressed) => {
                            out.start_file(
                                format!("site/{}{}{}", full_name, dest, BR_ENDING),
                                options,
                            )?;
                            out.write_all(&compressed)?;
                        }
                        None => {
                            out.start_file(format!("site/{}{}", full_name, dest), options)?;
                            out.write_all(&bytes)?;
                        }
                    }
                } else {
                    out.start_file(format!("data/{}{}", full_name, dest), options)?;
                    std::io::copy(&mut File::open(src)?, &mut out)?;
                }
            }
            if !postinstall.is_empty() {
                out.start_file("script/postinstall.json", options)?;
                write!(out, "{}", psio::to_ijson(&postinstall))?;
            }
            if !postboot.is_empty() {
                out.start_file("script/postboot.json", options)?;
                write!(out, "{}", psio::to_ijson(&postboot))?;
            }
            let mut file = out.finish()?;
            file.rewind()?;
            file
        } else {
            File::open(out_path)?
        };
        // The entry of a package index for the file: its IPFS handle (what
        // names it) and its SHA-256 (the check of a download).
        Ok(PackageIndexEntry::of_file(
            &meta,
            package_name.clone() + ".psi",
            &mut file,
        )?)
    }
}

#[derive(Default)]
struct FlattenServices<'a> {
    packages: Vec<&'a Package>,
    uses: HashMap<*const Package, Vec<usize>>,
    sizes: Vec<usize>,
}

impl<'a> FlattenServices<'a> {
    fn new<I: IntoIterator<Item = &'a Vec<&'a Package>>>(packages: I) -> Self {
        let mut result = FlattenServices::default();
        let mut i = 0;
        for group in packages {
            result.sizes.push(group.len());
            for package in group {
                let v = result.uses.entry(*package as *const Package).or_default();
                if v.is_empty() {
                    result.packages.push(*package);
                }
                v.push(i);
                i += 1;
            }
        }
        result
    }
    fn split<T: Clone>(
        mut self,
        files: Vec<PackageArtifact<T>>,
    ) -> Result<Vec<Vec<T>>, anyhow::Error> {
        // Duplicate items as needed
        let mut expanded = Vec::new();
        for mut file in files {
            let Some(uses) = self
                .uses
                .remove(&(self.packages[file.package_index] as *const Package))
            else {
                Err(anyhow!(
                    "Service {} should not produce more than one wasm target",
                    self.packages[file.package_index].name
                ))?
            };
            for i in &uses[0..(uses.len() - 1)] {
                file.package_index = *i;
                expanded.push(file.clone());
            }
            file.package_index = *uses.last().unwrap();
            expanded.push(file);
        }
        // Verify that all packages are present
        for package in &self.packages {
            if self.uses.contains_key(&(*package as *const Package)) {
                Err(anyhow!(
                    "Service {} is expected to produce a wasm target",
                    package.name
                ))?
            }
        }
        // Sort by package_index
        for i in 0..expanded.len() {
            while i != expanded[i].package_index {
                let j = expanded[i].package_index;
                expanded.swap(i, j);
            }
        }
        // Split into groups matching the original builders
        let mut result = Vec::new();
        let mut iter = expanded.into_iter();
        for n in &self.sizes {
            let mut group = Vec::with_capacity(*n);
            for _ in 0..*n {
                group.push(iter.next().unwrap().value)
            }
            result.push(group);
        }
        Ok(result)
    }
}

/// Builds the packages `roots`, EACH IN ITS OWN CARGO INVOCATIONS (one
/// for its plugins, one for its services): the bytes of a package are the
/// same whether it is built alone (`package`) or among others (`test`,
/// `install`, `package` of several).
///
/// Cargo resolves the features of a dependency from the crates one
/// invocation is told to build. Built together, the crates of two
/// packages share each dependency with the union of the features either
/// asks for, so a crate's code depended on which other packages were
/// built with it: a service whose dependency gained a feature from
/// another package's service was a different service.
pub async fn build_packages(
    jobs: &AsyncJobServer,
    args: &Args,
    metadata: &MetadataIndex<'_>,
    roots: &[&PackageId],
) -> Result<Vec<PackageIndexEntry>, anyhow::Error> {
    let mut result = Vec::new();
    for root in roots {
        result.extend(
            build_packages_together(jobs, args, metadata, std::slice::from_ref(root)).await?,
        );
    }
    Ok(result)
}

/// Builds `roots` in one invocation for their plugins and one for their
/// services (see [`build_packages`], which gives one root at a time).
async fn build_packages_together(
    jobs: &AsyncJobServer,
    args: &Args,
    metadata: &MetadataIndex<'_>,
    roots: &[&PackageId],
) -> Result<Vec<PackageIndexEntry>, anyhow::Error> {
    let mut builders = Vec::new();
    let mut all_crates = HashSet::new();

    for root in roots {
        builders.push(PackageBuilder::new(metadata, root)?);
    }

    for builder in &builders {
        for service in &builder.service_crates {
            all_crates.insert(&service.id);
        }
        for plugin in &builder.plugin_crates {
            all_crates.insert(&plugin.id);
        }
    }

    // Run cargo build at the root to pick up any build scripts
    let mut extra_roots = Vec::new();
    for root in roots {
        if !all_crates.insert(*root) {
            extra_roots.push(*root);
        }
    }
    // A package whose services are crates of ANOTHER workspace (an app this
    // one depends on, by path) is in the build only through the package
    // crates. Cargo resolves features from the packages it is told to
    // build, and does not find such a service unless the package crates
    // are among them (it panics in its feature resolver instead of saying
    // so). So WHERE A PACKAGE OF ANOTHER WORKSPACE IS BEING BUILT, the
    // package crates that have a library are built too. Where every
    // package is of this workspace nothing changes: building a package
    // crate beside its services changes which features their dependencies
    // are built with, and so the services' code.
    let crosses_workspaces = roots
        .iter()
        .any(|root| !metadata.metadata.workspace_members.contains(root));
    if crosses_workspaces {
        for root in roots {
            let package = metadata.packages.get(root.repr.as_str()).unwrap();
            let has_lib = package.targets.iter().any(|t| {
                t.kind
                    .iter()
                    .any(|k| k.to_string() == "lib" || k.to_string() == "rlib")
            });
            if has_lib && !extra_roots.contains(root) {
                extra_roots.push(*root);
            }
        }
    }

    let flat_plugins = FlattenServices::new(builders.iter().map(|b| &b.plugin_crates));
    let plugin_paths = build_plugins(args, &flat_plugins.packages).await?;
    let plugin_paths = flat_plugins.split(plugin_paths)?;
    for (builder, plugins) in builders.iter_mut().zip(plugin_paths) {
        for (plugin, (service, path)) in plugins
            .into_iter()
            .zip(std::mem::take(&mut builder.plugin_targets))
        {
            builder.data_sources.push((service, plugin, path));
        }
    }

    let flattened = FlattenServices::new(builders.iter().map(|b| &b.service_crates));
    let paths = build(&jobs, args, &flattened.packages, &extra_roots).await?;
    let paths = flattened.split(paths)?;

    let mut result = Vec::new();
    for ((builder, paths), root) in builders.into_iter().zip(paths).zip(roots) {
        let mut service_wasms = Vec::new();
        let mut names = HashMap::new();
        let mut ui_events = Vec::new();
        let mut queries = Vec::new();
        for paths in paths {
            let text = std::fs::read_to_string(&paths.schema)?;
            let schema: ServiceSchema = psio::from_ijson(&text)?;
            let service = schema.service;
            if service.is_hashed() {
                #[derive(Deserialize)]
                struct Declared {
                    service: String,
                }
                let declared: Declared = serde_json::from_str(&text)?;
                let name = declared.service.parse::<psibase::AccountName>()?;
                if name.number() != service
                    || names.insert(service, name).is_some_and(|old| old != name)
                {
                    return Err(anyhow!("conflicting service spellings for {service}"));
                }
            }
            if std::fs::metadata(&paths.ui_events)?.len() != 0 {
                ui_events.push((service, paths.ui_events));
            }
            if std::fs::metadata(&paths.query)?.len() != 0 {
                queries.push((service, paths.query));
            }
            service_wasms.push((service, schema, paths.service));
        }
        result.push(builder.finish(
            service_wasms,
            names,
            ui_events,
            queries,
            args,
            metadata,
            root,
        )?)
    }
    Ok(result)
}

#[cfg(test)]
mod tests {

    // A package's plain accounts come after its services', by their exact
    // names; a name that is none, and one that is there already, are
    // refused (an account made twice would be a second owner's).
    #[test]
    fn a_packages_plain_accounts_follow_its_services() {
        use psibase::account;
        let services = [account!("genesis")];
        let named = |names: &[&str]| {
            super::with_extra_accounts(
                &services,
                &names.iter().map(|n| n.to_string()).collect::<Vec<_>>(),
                &mut std::collections::HashMap::new(),
            )
        };
        assert_eq!(named(&[]).unwrap(), vec![account!("genesis")]);
        assert_eq!(
            named(&["psi"]).unwrap(),
            vec![account!("genesis"), account!("psi")]
        );
        for refused in [
            &["PSI"][..],
            &["not an account"],
            &["genesis"],
            &["psi", "psi"],
            // No name at all, and a number's text, which is no name.
            &[""],
            &["#lahl5g6q6hxia"],
        ] {
            assert!(named(refused).is_err(), "{refused:?}");
        }
    }

    // A plain account whose name is hashed (`tkbznonku`; every name of 24
    // characters) is in the package BY ITS NAME: what is written here is
    // what the installer loads (`psibase::PackagedService`), and it makes
    // the account under the name it reads. Its number's text there
    // (`#lahl5g6q6hxia`) is refused by the loader: no package at all.
    #[test]
    fn a_hashed_plain_account_is_in_the_package_by_its_name() {
        use psibase::{account, AccountNumber};
        let services = [account!("genesis")];
        let long = "abcdefghijklmnopqrstuvwx";
        let plain = ["tkaghnhqw", "tkbznonku", long, "tkbznonku+3"];
        let number = |name: &str| AccountNumber::from_exact(name).unwrap();
        assert!(!number("tkaghnhqw").is_hashed());
        assert_eq!(number("tkbznonku").to_string(), "#lahl5g6q6hxia");
        assert!(long.len() == 24 && number(long).is_hashed());

        let mut names = std::collections::HashMap::new();
        let accounts = super::with_extra_accounts(
            &services,
            &plain.iter().map(|n| n.to_string()).collect::<Vec<_>>(),
            &mut names,
        )
        .unwrap();
        let meta = psibase::Meta {
            name: "Plain".to_string(),
            version: "1.0.0".to_string(),
            scope: "network".to_string(),
            description: "A package with plain accounts".to_string(),
            depends: Vec::new(),
            accounts: accounts.clone(),
            services: services.to_vec(),
            exports: Vec::new(),
        };
        let mut package = zip::write::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        package
            .start_file("meta.json", zip::write::SimpleFileOptions::DEFAULT)
            .unwrap();
        super::write_meta(&mut package, &meta, &names).unwrap();
        let mut package = package.finish().unwrap();
        package.set_position(0);

        let loaded = psibase::PackagedService::new(package).unwrap();
        assert_eq!(loaded.get_accounts(), accounts);
        assert_eq!(
            accounts
                .iter()
                .map(|account| loaded.account_name(*account).to_string())
                .collect::<Vec<_>>(),
            ["genesis", "tkaghnhqw", "tkbznonku", long, "tkbznonku+3"]
        );
    }

    // A folder's files are listed in the order of their names at every
    // depth, whatever order they were made in.
    #[test]
    fn data_files_are_listed_in_the_order_of_their_names() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("site");
        for name in ["z.txt", "b/2", "a.txt", "b/10", "Q", "b/1", "c/x/y", "aa"] {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, name).unwrap();
        }
        let mut out = Vec::new();
        super::add_files(psibase::AccountNumber::new(0), &root, "", &mut out).unwrap();
        let names: Vec<&str> = out.iter().map(|(_, dest, _)| dest.as_str()).collect();
        assert_eq!(
            names,
            ["/Q", "/a.txt", "/aa", "/b/1", "/b/10", "/b/2", "/c/x/y", "/z.txt"]
        );
    }

    // A `_csp-paths` key that names no file of the site stops the package
    // being built; one that names a file, a folder or a compressed file does not.
    #[test]
    fn a_policy_for_a_path_that_is_no_file_of_the_site_stops_the_build() {
        let dir =
            std::env::temp_dir().join(format!("cargo-psibase-csp-paths-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let paths = dir.join("_csp-paths");
        let app = psibase::account!("app");
        let other = psibase::account!("other");
        let files = |names: &[&str]| -> Vec<(AccountNumber, String, PathBuf)> {
            let mut out: Vec<_> = names
                .iter()
                .map(|n| (app, n.to_string(), dir.join("unread")))
                .collect();
            out.push((app, "/_csp-paths".to_string(), paths.clone()));
            out
        };
        let in_files: HashSet<AccountNumber> = [app].into_iter().collect();
        std::fs::write(
            &paths,
            r#"{"/approve.html":"default-src 'none'","/docs/":"default-src 'self'"}"#,
        )
        .unwrap();
        reject_csp_paths_naming_nothing(
            &files(&["/approve.html.br", "/docs/a.html", "/index.html"]),
            &in_files,
        )
        .unwrap();
        // The page was renamed: the key names nothing.
        let err =
            reject_csp_paths_naming_nothing(&files(&["/approval.html", "/docs/a.html"]), &in_files)
                .unwrap_err()
                .to_string();
        assert!(
            err.contains("/approve.html") && err.contains("no file of the site"),
            "{err}"
        );
        // A site kept in `sites` (not in Files) is not looked at, nor another account's.
        reject_csp_paths_naming_nothing(
            &files(&["/approval.html"]),
            &[other].into_iter().collect(),
        )
        .unwrap();
        std::fs::remove_file(&paths).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }

    // A `_routes` the node would not use (over a cap, or with a line that is
    // no prefix) stops the package being built, and the refusal says the
    // file, the line and why; one the node uses does not.
    #[test]
    fn a_routes_file_the_node_would_not_use_stops_the_build() {
        // (A folder that goes when the test ends, however it ends.)
        let top = tempfile::tempdir().unwrap();
        let dir = top.path();
        let routes = dir.join("_routes");
        let app = psibase::account!("app");
        let other = psibase::account!("other");
        let files = vec![
            (app, "/index.html".to_string(), dir.join("unread")),
            (app, "/_routes".to_string(), routes.clone()),
        ];
        let in_files: HashSet<AccountNumber> = [app].into_iter().collect();
        for good in ["/@\n", "/@\r\n\n/docs/v1.2/\n", ""] {
            std::fs::write(&routes, good).unwrap();
            reject_routes_not_used(&files, &in_files).unwrap();
        }
        for (bad, why) in [
            (
                "/@\nassets\n".to_string(),
                "line 2 is no prefix: it does not begin with /",
            ),
            (
                format!("/@\n{}", "/f\n".repeat(32)),
                "line 33 is one prefix more than the 32 it may list",
            ),
            (
                format!("/@\n{}", "/f\n".repeat(31)).repeat(43),
                "it is 4128 bytes, and at most 4096 are read",
            ),
        ] {
            std::fs::write(&routes, &bad).unwrap();
            let err = reject_routes_not_used(&files, &in_files)
                .unwrap_err()
                .to_string();
            assert_eq!(
                err,
                format!(
                    "the _routes of the site of app ({}) would give it no routes at all (the node uses the file whole or not at all): {why}.",
                    routes.display()
                )
            );
        }
        // A site kept in `sites` (not in Files) is not looked at, nor another account's.
        reject_routes_not_used(&files, &[other].into_iter().collect()).unwrap();
    }
    use super::*;

    #[test]
    fn a_service_says_where_its_site_is_kept_and_sites_is_what_it_gets_by_saying_nothing() {
        let meta = |value| serde_json::from_value::<PsibaseMetadata>(value).unwrap();
        assert!(!meta(json!({})).site_in_files().unwrap());
        assert!(!meta(json!({"site-store": "sites"}))
            .site_in_files()
            .unwrap());
        assert!(meta(json!({"site-store": "files"}))
            .site_in_files()
            .unwrap());
        let err = meta(json!({"site-store": "ipfs"}))
            .site_in_files()
            .unwrap_err()
            .to_string();
        assert!(err.contains("\"sites\" or \"files\""), "{err}");
    }

    /// `stack-size` is the size of a service's stack in bytes. Two values
    /// are refused, and nothing else is judged: 0, and a number that is no
    /// multiple of 16 (the stack pointer is kept aligned to 16 bytes).
    #[test]
    fn a_service_names_the_size_of_its_stack_and_two_kinds_of_value_are_refused() {
        let meta = |value| serde_json::from_value::<PsibaseMetadata>(value).unwrap();
        assert_eq!(meta(json!({})).stack_size().unwrap(), None);
        for bytes in [16u64, 16_384, 32_768, 262_144, 1 << 32] {
            assert_eq!(
                meta(json!({ "stack-size": bytes })).stack_size().unwrap(),
                Some(bytes)
            );
        }
        let refused = |value| meta(value).stack_size().unwrap_err().to_string();
        assert_eq!(
            refused(json!({"stack-size": 0})),
            "stack-size is 0: a stack has a size (a service that names none \
             gets the linker's default)"
        );
        for bytes in [1u64, 8, 16_385, 16_392, 32_767] {
            assert_eq!(
                refused(json!({ "stack-size": bytes })),
                format!(
                    "stack-size is {bytes}, which is no multiple of 16: the stack \
                     pointer is kept aligned to 16 bytes"
                )
            );
        }
        // (a value that is no number of bytes is no metadata at all)
        for value in [json!("16384"), json!(-16), json!(16.5)] {
            assert!(
                serde_json::from_value::<PsibaseMetadata>(json!({ "stack-size": value })).is_err()
            );
        }
    }

    /// A service flagged `isVerify` that names no stack is refused in
    /// words; with a stack named, and for a service without the flag,
    /// nothing changes (gofractally/psibase#3546).
    #[test]
    fn a_service_flagged_as_verify_code_names_its_stack() {
        let meta = |value| serde_json::from_value::<PsibaseMetadata>(value).unwrap();
        assert_eq!(
            meta(json!({"flags": ["isVerify"]}))
                .stack_size()
                .unwrap_err()
                .to_string(),
            "flags name isVerify and there is no stack-size: with the linker's \
             own stack of 1 MiB the module declares 17 pages of memory, and a \
             claim's code is admitted under 8 where a chain wrote no limits for \
             proofs. Name the stack in bytes (stack-size = 65536 is one page)"
        );
        // The flag among others, in any place.
        assert!(meta(json!({"flags": ["isPrivileged", "isVerify"]}))
            .stack_size()
            .is_err());
        // Named: taken as it is, the linker's own size too.
        for bytes in [16_384u64, 65_536, 1 << 20] {
            assert_eq!(
                meta(json!({"flags": ["isVerify"], "stack-size": bytes}))
                    .stack_size()
                    .unwrap(),
                Some(bytes)
            );
        }
        // No such flag: silence stays the linker's default.
        assert_eq!(
            meta(json!({"flags": ["isPrivileged"]}))
                .stack_size()
                .unwrap(),
            None
        );
        assert_eq!(meta(json!({})).stack_size().unwrap(), None);
    }

    #[test]
    fn plugin_field_is_rejected() {
        let Err(err) =
            serde_json::from_value::<PsibaseMetadata>(json!({"plugin": "tokens-plugin"}))
        else {
            panic!("plugin field was accepted");
        };
        let err = err.to_string();
        assert!(
            err.contains("plugin") && err.contains("unknown field"),
            "{err}"
        );
        serde_json::from_value::<PsibaseMetadata>(json!({"plugins": ["tokens-plugin"]})).unwrap();
    }

    #[test]
    fn serve_path_uses_component_package_name() {
        let cases = [
            ("transact", "transact:plugin", "/plugin.wasm"),
            ("transact-admin", "transact:admin", "/admin.wasm"),
            ("web-crypto", "webcrypto:plugin", "/plugin.wasm"),
            ("login-prompt", "host:login-prompt", "/login-prompt.wasm"),
        ];
        for (crate_name, component_package, served) in cases {
            let path = plugin_serve_path(crate_name, component_package).unwrap();
            assert_eq!(path, served, "{crate_name} ({component_package})");
        }
    }

    #[test]
    fn component_package_must_be_namespace_and_name() {
        let rejected = [
            "plugin",
            ":plugin",
            "transact:",
            "transact:admin:extra",
            "host:login/prompt",
            "foo:bar@1.0.0",
            "",
        ];
        for component_package in rejected {
            assert!(
                plugin_serve_path("example", component_package).is_err(),
                "{component_package}"
            );
        }
    }

    #[test]
    fn two_plugins_cannot_serve_the_same_path() {
        let mut plugin_paths = HashMap::new();
        claim_plugin_path("transact", "transact", "/plugin.wasm", &mut plugin_paths).unwrap();
        let error = claim_plugin_path(
            "transact",
            "other-plugin",
            "/plugin.wasm",
            &mut plugin_paths,
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains("transact"));
        assert!(error.contains("other-plugin"));
        assert!(error.contains("/plugin.wasm"));
    }

    #[test]
    fn duplicate_data_paths_include_directory_contents() {
        let root = tempfile::tempdir().unwrap();
        let ui = root.path().join("ui");
        std::fs::create_dir(&ui).unwrap();
        std::fs::write(ui.join("plugin.wasm"), b"from-dir").unwrap();
        std::fs::write(ui.join("index.html"), b"html").unwrap();
        let plugin = root.path().join("plugin.wasm");
        std::fs::write(&plugin, b"plugin").unwrap();

        let service = AccountNumber::new(1);
        let mut files = Vec::new();
        add_files(service, &ui, &normalize_data_dest("/"), &mut files).unwrap();
        add_files(service, &plugin, "/plugin.wasm", &mut files).unwrap();
        let error = reject_duplicate_data_paths(&files).unwrap_err().to_string();
        assert!(error.contains("/plugin.wasm"), "{error}");

        let admin = root.path().join("admin");
        std::fs::create_dir(&admin).unwrap();
        std::fs::write(admin.join("index.html"), b"html").unwrap();
        let admin_wasm = root.path().join("admin.wasm");
        std::fs::write(&admin_wasm, b"wasm").unwrap();
        let mut nested = Vec::new();
        add_files(
            service,
            &admin,
            &normalize_data_dest("/admin.wasm/"),
            &mut nested,
        )
        .unwrap();
        add_files(service, &admin_wasm, "/admin.wasm", &mut nested).unwrap();
        reject_duplicate_data_paths(&nested).unwrap();
    }
}
