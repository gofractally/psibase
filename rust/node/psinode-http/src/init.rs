//! `programs/psinode/init.cpp`: the node-local services of a new database.
//!
//! A database that has no code row in `nativeSubjective` gets the packages
//! of the database template (`--database-template`, `XDefault`) and
//! everything they depend on, from the node's package directory, in
//! dependency order (`DirectoryRegistry::resolve`):
//!
//! 1. each service's code is admitted as local code and its `CodeRow` and
//!    `CodeByHashRow` are written to `nativeSubjective`;
//! 2. then, through `x-http::serve` itself, on a socket that takes the
//!    reply synchronously ([`TempSocket`]): the servers `x-packages`
//!    needs are registered first (`POST /register_server` on `x-http`),
//!    then for every package its other servers, its data files (`PUT
//!    <path>` on the account's host), its manifest (`PUT
//!    /manifest/<handle>` on `x-packages`: the IPFS handle of the package
//!    file, as text) and `POST /postinstall` on `x-packages`.
//!
//! What names a package file here is its IPFS handle
//! (`psibase::package_handle`, the rule of the Files app), as on the
//! chain: the node's record of what it installed holds it, and a package
//! is installed again when the build's file has another.
//!
//! The host of these requests is `<service>.` followed by a zero byte: the
//! root host an `x-http` without configuration answers to.
//!
//! All of it is one section of the node-local databases, published at the
//! end.

use crate::handle_request::proxy_service;
use crate::node::{Level, Node};
use psibase::{
    AccountNumber, Action, CodeByHashRow, CodeRow, DbId, HttpReply, HttpRequest, HttpSocketInfo,
    LocalEndpoint, MethodNumber, PackageHandle, SocketEndpoint, SocketInfo,
};
use psinode_native::block_context::BlockContext;
use psinode_native::db::Writer;
use psinode_native::db_mode::DbMode;
use psinode_native::socket::{Socket, SocketBase};
use psinode_native::transaction_context::TransactionContext;
use psinode_native::{Error, Result};
use std::cell::Cell;
use std::io::Read;
use std::path::Path;
use std::rc::Rc;

/// C++ `TempSocket`: used synchronously, so instead of posting remove to
/// an executor in `on_close`, the creator is responsible for calling
/// remove.
struct TempSocket {
    base: SocketBase,
    okay: Cell<bool>,
    /// The request removes a file: one that is not there is removed.
    missing_ok: Cell<bool>,
}

impl Socket for TempSocket {
    fn base(&self) -> &SocketBase {
        &self.base
    }
    fn can_auto_close(&self) -> bool {
        true
    }
    fn send(self: Rc<Self>, _writer: &Writer, data: &[u8], flags: u32) -> Result<()> {
        if flags != 0 {
            return Err(Error::msg(format!("Invalid flags for HttpSocket: {flags}")));
        }
        let reply: HttpReply =
            psio::from_pssz(data).map_err(|e| Error::msg(format!("HttpReply: {e}")))?;
        if reply.status == 200 || (reply.status == 404 && self.missing_ok.get()) {
            self.okay.set(true);
            Ok(())
        } else if reply.contentType.starts_with("text/") {
            Err(Error::msg(
                String::from_utf8_lossy(&reply.body).into_owned(),
            ))
        } else {
            Err(Error::msg(format!(
                "{}::serve returned {}",
                proxy_service(),
                reply.status
            )))
        }
    }
    fn info(&self) -> SocketInfo {
        SocketInfo::HttpSocketInfo(HttpSocketInfo {
            endpoint: Some(SocketEndpoint::LocalEndpoint(LocalEndpoint {
                path: Vec::new().into(),
            })),
            tls: None,
        })
    }
}

/// C++ `fileTypes` / `guessMimeType` (`package.cpp`).
fn guess_mime_type(filename: &str) -> Result<&'static str> {
    const FILE_TYPES: [(&str, &str); 15] = [
        (".cpp", "text/plain"),
        (".css", "text/css"),
        (".eot", "application/vnd.ms-fontobject"),
        (".hpp", "text/plain"),
        (".html", "text/html"),
        (".js", "text/javascript"),
        (".json", "application/json"),
        (".mjs", "text/javascript"),
        (".png", "image/png"),
        (".svg", "image/svg+xml"),
        (".ttf", "font/ttf"),
        (".txt", "text/plain"),
        (".wasm", "application/wasm"),
        (".woff", "font/woff"),
        (".woff2", "font/woff2"),
    ];
    if let Some(pos) = filename.rfind('.') {
        let extension = &filename[pos..];
        if let Some((_, mime)) = FILE_TYPES.iter().find(|(ext, _)| *ext == extension) {
            return Ok(mime);
        }
    }
    Err(Error::msg(format!(
        "Cannot determine Mime-Type for {filename}"
    )))
}

/// One entry of the package index (`index.json`), as far as it is used.
struct PackageInfo {
    name: String,
    version: String,
    file: String,
    depends: Vec<(String, String)>,
}

/// One package (C++ `PackagedService`), read whole.
struct Package {
    meta: psibase::Meta,
    /// The IPFS handle of the package file.
    handle: PackageHandle,
    /// account, code, info: in the order of the archive's directory
    services: Vec<(AccountNumber, Vec<u8>, psibase::ServiceInfo)>,
    /// account, path below the account, content
    data: Vec<(AccountNumber, String, Vec<u8>)>,
}

fn text(e: impl std::fmt::Display) -> Error {
    Error::msg(e.to_string())
}

fn account_with_separator(name: &str) -> Result<AccountNumber> {
    name.replace('/', "+")
        .parse()
        .map_err(|_| Error::msg(format!("invalid account name: {name}")))
}

impl Package {
    fn read(path: &Path) -> Result<Package> {
        let bytes =
            std::fs::read(path).map_err(|e| Error::msg(format!("{}: {e}", path.display())))?;
        Package::parse(&bytes)
    }

    fn parse(bytes: &[u8]) -> Result<Package> {
        let handle = psibase::package_handle(bytes).to_bytes();
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(text)?;
        let mut meta = None;
        let mut service_files = Vec::new();
        let mut info_files = std::collections::BTreeMap::new();
        let mut data_files = Vec::new();
        for index in 0..archive.len() {
            let entry = archive.by_index_raw(index).map_err(text)?;
            let filename = entry.name().map_err(text)?.to_string();
            let is_file = entry.is_file();
            drop(entry);
            if filename == "meta.json" {
                meta = Some(index);
            } else if let Some(name) = filename.strip_prefix("service/") {
                if let Some(name) = name.strip_suffix(".wasm") {
                    service_files.push((account_with_separator(name)?, index));
                } else if let Some(name) = name.strip_suffix(".json") {
                    info_files.insert(account_with_separator(name)?, index);
                }
            } else if let Some(name) = filename.strip_prefix("data/") {
                if is_file {
                    if let Some(pos) = name.find('/') {
                        let account: AccountNumber = name[..pos]
                            .parse()
                            .map_err(|_| Error::msg(format!("invalid account name: {name}")))?;
                        data_files.push((account, name[pos..].to_string(), index));
                    }
                }
            }
        }
        let mut read = |index: usize| -> Result<Vec<u8>> {
            let mut entry = archive.by_index(index).map_err(text)?;
            let mut out = Vec::with_capacity(entry.size() as usize);
            entry.read_to_end(&mut out).map_err(text)?;
            Ok(out)
        };
        let Some(meta) = meta else {
            return Err(Error::msg("Service does not contain meta.json"));
        };
        let meta: psibase::Meta =
            psio::from_ijson(read(meta)?).map_err(|e| Error::msg(format!("meta.json: {e}")))?;
        let mut services = Vec::new();
        for (account, index) in service_files {
            if !meta.accounts.contains(&account) {
                return Err(Error::msg(format!(
                    "Account {account} not defined in meta.json"
                )));
            }
            let info = match info_files.get(&account) {
                Some(index) => psio::from_ijson(read(*index)?)
                    .map_err(|e| Error::msg(format!("service/{account}.json: {e}")))?,
                None => psibase::ServiceInfo::default(),
            };
            services.push((account, read(index)?, info));
        }
        let mut data = Vec::new();
        for (account, path, index) in data_files {
            if !meta.accounts.contains(&account) {
                return Err(Error::msg(format!(
                    "Account {account} not defined in meta.json"
                )));
            }
            data.push((account, path, read(index)?));
        }
        Ok(Package {
            meta,
            handle,
            services,
            data,
        })
    }

    /// C++ `PackagedService::manifest`:
    /// `{"services":{<account>:ServiceInfo},"data":[{"account","filename"}]}`
    fn manifest(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(br#"{"services":{"#);
        for (i, (account, _, info)) in self.services.iter().enumerate() {
            if i != 0 {
                out.push(b',');
            }
            out.extend_from_slice(psio::to_ijson(account).as_bytes());
            out.push(b':');
            out.extend_from_slice(psio::to_ijson(info).as_bytes());
        }
        out.extend_from_slice(br#"},"data":["#);
        for (i, (account, path, _)) in self.data.iter().enumerate() {
            if i != 0 {
                out.push(b',');
            }
            out.extend_from_slice(br#"{"account":"#);
            out.extend_from_slice(psio::to_ijson(account).as_bytes());
            out.extend_from_slice(br#","filename":"#);
            out.extend_from_slice(psio::to_ijson(path).as_bytes());
            out.push(b'}');
        }
        out.extend_from_slice(b"]}");
        out
    }
}

/// C++ `versionCompare`-free subset of `DirectoryRegistry::resolveInfo`:
/// the template and everything it depends on, each after what it depends
/// on. A dependency's version requirement other than `*` is not
/// evaluated: the newest entry of that name is taken (the node's package
/// directory holds one version of each local package).
fn resolve(packages_dir: &Path, template: &str) -> Result<Vec<PackageInfo>> {
    let path = packages_dir.join("index.json");
    let index = std::fs::read_to_string(&path)
        .map_err(|e| Error::msg(format!("{}: {e}", path.display())))?;
    let index: serde_json::Value =
        serde_json::from_str(&index).map_err(|e| Error::msg(format!("{}: {e}", path.display())))?;
    let entries: Vec<PackageInfo> = index
        .as_array()
        .ok_or_else(|| Error::msg(format!("{}: not a list", path.display())))?
        .iter()
        .map(|p| PackageInfo {
            name: p["name"].as_str().unwrap_or("").to_string(),
            version: p["version"].as_str().unwrap_or("").to_string(),
            file: p["file"].as_str().unwrap_or("").to_string(),
            depends: p["depends"]
                .as_array()
                .map(|d| {
                    d.iter()
                        .map(|r| {
                            (
                                r["name"].as_str().unwrap_or("").to_string(),
                                r["version"].as_str().unwrap_or("").to_string(),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default(),
        })
        .collect();
    fn dfs(
        entries: &[PackageInfo],
        names: &[(String, String)],
        found: &mut std::collections::BTreeSet<String>,
        result: &mut Vec<usize>,
    ) -> Result<()> {
        for (name, version) in names {
            if found.insert(name.clone()) {
                let Some(pos) = entries.iter().position(|p| p.name == *name) else {
                    return Err(Error::msg(format!("No package matches {name}({version})")));
                };
                if entries.iter().filter(|p| p.name == *name).count() > 1 {
                    return Err(Error::msg(format!(
                        "{name}: more than one version in the package directory; \
                         version selection is not ported"
                    )));
                }
                dfs(entries, &entries[pos].depends, found, result)?;
                result.push(pos);
            }
        }
        Ok(())
    }
    let mut selected = Vec::new();
    dfs(
        &entries,
        &[(template.to_string(), "*".to_string())],
        &mut Default::default(),
        &mut selected,
    )?;
    let mut by_pos: Vec<Option<PackageInfo>> = entries.into_iter().map(Some).collect();
    Ok(selected
        .into_iter()
        .map(|pos| by_pos[pos].take().expect("each once"))
        .collect())
}

/// The root host of a node without configuration: a zero byte.
const ROOT_HOST: &str = "\0";

fn register_server(service: AccountNumber, server: AccountNumber) -> HttpRequest {
    // C++ `RegisteredServiceRow{service, server}` as JSON
    let mut body = Vec::new();
    body.extend_from_slice(br#"{"service":"#);
    body.extend_from_slice(psio::to_ijson(&service).as_bytes());
    body.extend_from_slice(br#","server":"#);
    body.extend_from_slice(psio::to_ijson(&server).as_bytes());
    body.push(b'}');
    HttpRequest {
        host: format!("x-http.{ROOT_HOST}"),
        method: "POST".into(),
        target: "/register_server".into(),
        contentType: "application/json".into(),
        headers: Vec::new(),
        body,
    }
}

/// C++ `load_local_packages`.
fn load_local_packages(
    node: &Rc<Node>,
    tc: &Rc<TransactionContext>,
    packages: &[Package],
    gone: &[(AccountNumber, String)],
) -> Result<()> {
    let bc = &tc.block_context;
    let writer = bc.writer.clone().expect("a write context");
    let x_packages = "x-packages"
        .parse::<AccountNumber>()
        .expect("a valid account name");
    let mut requests: Vec<HttpRequest> = Vec::new();
    let mut servers: Vec<HttpRequest> = Vec::new();

    // Files of the versions that are replaced which the new ones do not
    // have: removed after everything is installed.
    let removals: Vec<HttpRequest> = gone
        .iter()
        .map(|(account, path)| HttpRequest {
            host: format!("{account}.{ROOT_HOST}"),
            method: "DELETE".into(),
            target: path.as_str().into(),
            contentType: String::new(),
            headers: Vec::new(),
            body: Vec::new(),
        })
        .collect();

    for package in packages {
        node.log(Level::Info, &format!("Loading {}", package.meta.name));
        for (account, code, info) in &package.services {
            let code_hash = psibase::sha256(code);
            let code_row = CodeRow {
                codeNum: *account,
                flags: info.parse_flags(),
                codeHash: code_hash,
                vmType: 0,
                vmVersion: 0,
            };
            // A local service is admitted like any other stored code; one
            // that is not admissible stops the load with the reason. Code
            // of a node-local service may import the host functions of
            // local services.
            tc.admit_code(&code_hash, code, 0, true)?;
            bc.db
                .kv_put(DbId::NativeSubjective, &code_row.key(), &code_row)?;
            let code_by_hash = CodeByHashRow {
                codeHash: code_hash,
                vmType: 0,
                vmVersion: 0,
                code: code.clone(),
            };
            bc.db
                .kv_put(DbId::NativeSubjective, &code_by_hash.key(), &code_by_hash)?;
            if let Some(server) = info.server {
                let request = register_server(*account, server);
                if *account == x_packages {
                    servers.push(request);
                } else {
                    requests.push(request);
                }
            }
        }
        for (account, path, content) in &package.data {
            requests.push(HttpRequest {
                host: format!("{account}.{ROOT_HOST}"),
                method: "PUT".into(),
                target: path.as_str().into(),
                contentType: guess_mime_type(path)?.into(),
                headers: Vec::new(),
                body: content.clone(),
            });
        }
        requests.push(HttpRequest {
            host: format!("{x_packages}.{ROOT_HOST}"),
            method: "PUT".into(),
            target: psibase::local_manifest_path(&package.handle)
                .as_str()
                .into(),
            contentType: "application/json".into(),
            headers: Vec::new(),
            body: package.manifest(),
        });
        // C++ `LocalPackage` as JSON (`exports` is not set there).
        let mut body = Vec::new();
        let member = |name: &str, first: bool, body: &mut Vec<u8>| {
            body.extend_from_slice(if first { b"{\"" } else { b",\"" });
            body.extend_from_slice(name.as_bytes());
            body.extend_from_slice(b"\":");
        };
        member("name", true, &mut body);
        body.extend_from_slice(psio::to_ijson(&package.meta.name).as_bytes());
        member("version", false, &mut body);
        body.extend_from_slice(psio::to_ijson(&package.meta.version).as_bytes());
        member("description", false, &mut body);
        body.extend_from_slice(psio::to_ijson(&package.meta.description).as_bytes());
        member("depends", false, &mut body);
        body.extend_from_slice(psio::to_ijson(&package.meta.depends).as_bytes());
        member("accounts", false, &mut body);
        body.extend_from_slice(psio::to_ijson(&package.meta.accounts).as_bytes());
        member("services", false, &mut body);
        body.extend_from_slice(psio::to_ijson(&package.meta.services).as_bytes());
        member("exports", false, &mut body);
        body.extend_from_slice(b"[]");
        member("handle", false, &mut body);
        body.extend_from_slice(psio::to_ijson(&package.handle).as_bytes());
        body.push(b'}');
        requests.push(HttpRequest {
            host: format!("{x_packages}.{ROOT_HOST}"),
            method: "POST".into(),
            target: "/postinstall".into(),
            contentType: "application/json".into(),
            headers: Vec::new(),
            body,
        });
    }

    // Set up HTTP servers that we use directly, first
    servers.append(&mut requests);
    servers.extend(removals);
    let requests = servers;

    let sockets = &node.sockets;
    let socket = Rc::new(TempSocket {
        base: SocketBase::new(),
        okay: Cell::new(false),
        missing_ok: Cell::new(false),
    });
    let dyn_socket: Rc<dyn Socket> = socket.clone();
    sockets.add(&writer, &dyn_socket, Some(&tc.owned_sockets), Some(&bc.db))?;
    let result = (|| -> Result<()> {
        for request in requests {
            let request_is_delete = request.method == "DELETE";
            let action = Action {
                sender: AccountNumber::default(),
                service: proxy_service(),
                method: MethodNumber::default(),
                rawData: psio::to_pssz(&(socket.base.id.get(), request)),
            };
            socket.okay.set(false);
            socket.missing_ok.set(request_is_delete);
            let result = tc.exec_serve(action);
            tc.take_trace();
            result?;
            if !socket.okay.get() {
                return Err(Error::msg(format!(
                    "{}::serve did not return a synchronous response",
                    proxy_service()
                )));
            }
            tc.owned_sockets.close(&writer, sockets, None);
            if !socket.base.closed.get() {
                return Err(Error::msg("Socket was not closed"));
            }
            if socket.base.notify_close.get() {
                return Err(Error::msg(
                    "Not implemented: socket notifyClose during initial service load",
                ));
            }
            // Mark the socket as open again, so we can re-use it in the
            // next iteration of the loop.
            socket.base.closed.set(false);
            tc.owned_sockets
                .sockets
                .borrow_mut()
                .insert(socket.base.id.get());
            socket.base.close_locks.set(1);
            socket.base.auto_closing.set(true);
        }
        Ok(())
    })();
    socket.base.force_close.set(true);
    tc.owned_sockets.close(&writer, sockets, None);
    sockets.remove(&writer, &dyn_socket, Some(&bc.db))?;
    result
}

/// Set (to anything): a build whose node-local packages are OLDER than the
/// ones in the database installs them over the newer ones. Without it the
/// node refuses to start on such a database.
pub const GO_BACK: &str = "PSINODE_RS_LOCAL_PACKAGES_GO_BACK";

/// What a start does about the node-local packages.
#[derive(Debug, PartialEq, Eq)]
pub struct LocalPlan {
    /// The names of the build's packages to install, over what is there.
    pub install: Vec<String>,
}

/// `a.b.c` as numbers; `None`: not such a version.
fn version_numbers(version: &str) -> Option<Vec<u64>> {
    version.split('.').map(|part| part.parse().ok()).collect()
}

/// Which of the build's packages (`name`, `version`, handle of the file)
/// are installed at this start, given what the node installed before. A
/// package whose file is the one installed stays. Any other is installed
/// over what is there, unless what is there has a HIGHER version: then
/// the build is older than the database and the start is refused, unless
/// `go_back`. A package with the same version and another file is a
/// build of that version, and which is the newer cannot be told: the
/// build's is taken.
pub fn plan_local_packages(
    before: &psibase::LocalBuildRow,
    build: &[(&str, &str, PackageHandle)],
    go_back: bool,
) -> Result<LocalPlan> {
    let mut install = Vec::new();
    let mut older = Vec::new();
    for (name, version, handle) in build {
        let Some(was) = before.packages.iter().find(|p| p.name == *name) else {
            install.push(name.to_string());
            continue;
        };
        if was.handle == *handle {
            continue;
        }
        if let (Some(was_version), Some(build_version)) =
            (version_numbers(&was.version), version_numbers(version))
        {
            if was_version > build_version {
                older.push(format!(
                    "{name} {version} (the database has {})",
                    was.version
                ));
            }
        }
        install.push(name.to_string());
    }
    if !older.is_empty() && !go_back {
        return Err(Error::msg(format!(
            "this build is older than the database: its node-local packages are {}. \
             Start the build the database was last run with, or a newer one. \
             To install this build's packages over the newer ones all the same, \
             set {GO_BACK}=1: what the newer services wrote in their tables is \
             then read by the older ones",
            older.join(", ")
        )));
    }
    Ok(LocalPlan { install })
}

/// C++ `initialize_database`, and more: the node-local packages of
/// `template` are the node's own, and every start brings them to the ones
/// of this build's package directory. A database with no node-local
/// service gets them all; one that has them gets each package whose file
/// is not the one installed ([`plan_local_packages`]), over what is there:
/// code rows, registrations, files (a file the new version does not have
/// is removed), manifest, `x-packages`' row. The services' own tables are
/// not touched. All of it is one section, with the node's record
/// (`LocalBuildRow`): either the database is at this build's packages or
/// it is as it was, and then the start fails and the node does not serve.
/// A package an administrator installed beside these is not looked at.
///
/// A database whose record was written by a build from before the handle
/// (a row at `earlier_local_build_key`) is refused, in words, and nothing
/// is written to it.
/// What the node says, and ends with, on a database whose record of the
/// node-local packages is an earlier build's.
const EARLIER_BUILDS_RECORD: &str = "the record of this node's local packages was written by an earlier build and cannot be read by this one: start this build on a new database (nothing was installed or removed in this one)";

pub fn initialize_database(
    node: &Rc<Node>,
    packages_dir: &Path,
    template: &str,
) -> std::result::Result<(), String> {
    let system = &node.system;
    let result = (|| -> Result<()> {
        let bc = BlockContext::new(
            system,
            system.shared_database.get_head(),
            node.writer.clone(),
            true,
        )?;
        let tc = TransactionContext::new(
            &bc,
            Rc::new(psibase::SignedTransaction::default()),
            DbMode::rpc(),
        );
        // Nothing slow runs while this thread is the writer of the
        // node-local root (gofractally/psibase#2277): the packages are read
        // from the disk and their services' modules compiled (or loaded
        // from the artifact cache) before the section opens. Measured
        // before this was so: one hold of the root of 410 to 490 ms at the
        // first start of a new database, 370 ms of it loading the seven
        // modules of the node-local services.
        let key = psio::to_key(&psibase::code_prefix());
        let installed = |db: &psinode_native::db::Database| -> Result<bool> {
            Ok(db
                .kv_greater_equal_raw(DbId::NativeSubjective, &key, key.len())?
                .is_some())
        };
        let fresh = !installed(&bc.db)?;
        // The packages of the build, each with the handle of its file.
        let build: Vec<(PackageInfo, Vec<u8>, PackageHandle)> = resolve(packages_dir, template)?
            .into_iter()
            .map(|info| {
                let path = packages_dir.join(&info.file);
                let bytes = std::fs::read(&path)
                    .map_err(|e| Error::msg(format!("{}: {e}", path.display())))?;
                let handle = psibase::package_handle(&bytes).to_bytes();
                Ok((info, bytes, handle))
            })
            .collect::<Result<Vec<_>>>()?;
        // What the node installed at an earlier start. A database from
        // before the row was kept has services and no row: everything of
        // the build is then installed over what is there.
        //
        // A row at the key of the builds from before the handle is one of
        // theirs (this build keeps its row elsewhere and writes nothing
        // there). It is not read: the start is refused here, before
        // anything is written. Installing over such a database would
        // leave the files its packages put on their hosts with no owner
        // (the row's list of them is how they are removed).
        if bc
            .db
            .kv_get_raw(
                DbId::NativeSubjective,
                &psio::to_key(&psibase::earlier_local_build_key()),
            )?
            .is_some()
        {
            return Err(Error::msg(EARLIER_BUILDS_RECORD));
        }
        let before: psibase::LocalBuildRow = if fresh {
            Default::default()
        } else {
            bc.db
                .kv_get(DbId::NativeSubjective, &psibase::local_build_key())?
                .unwrap_or_default()
        };
        let plan = plan_local_packages(
            &before,
            &build
                .iter()
                .map(|(info, _, handle)| (info.name.as_str(), info.version.as_str(), *handle))
                .collect::<Vec<_>>(),
            std::env::var_os(GO_BACK).is_some(),
        )?;
        let packages = if plan.install.is_empty() {
            None
        } else {
            let packages = build
                .iter()
                .filter(|(info, _, _)| plan.install.contains(&info.name))
                .map(|(info, bytes, _)| {
                    let package = Package::parse(bytes)?;
                    if package.meta.version != info.version {
                        return Err(Error::msg(format!(
                            "{}: the index says version {} and the package {}",
                            info.file, info.version, package.meta.version
                        )));
                    }
                    Ok(package)
                })
                .collect::<Result<Vec<_>>>()?;
            bc.start(None, AccountNumber::default(), 0, 0)?;
            for package in &packages {
                for (_, code, _) in &package.services {
                    // (Code that is not admissible stops the load with the
                    // reason, where it is stored: `load_local_packages`.)
                    let code_hash = psibase::sha256(code);
                    if tc.admit_code(&code_hash, code, 0, true).is_ok() {
                        tc.precompile_for_serve(&code_hash, 0, code)?;
                    }
                }
            }
            if !fresh {
                for package in &packages {
                    let was = before.packages.iter().find(|p| p.name == package.meta.name);
                    node.log(
                        Level::Info,
                        &match was {
                            Some(was) => format!(
                                "The node-local package {} is brought to this build: version {} was installed (file {}), {} is the build's (file {})",
                                package.meta.name,
                                was.version,
                                psibase::package_handle_text(&was.handle),
                                package.meta.version,
                                psibase::package_handle_text(&package.handle)
                            ),
                            None => format!(
                                "The node-local package {} is installed from this build ({}, file {}): the node has no record of having installed it",
                                package.meta.name,
                                package.meta.version,
                                psibase::package_handle_text(&package.handle)
                            ),
                        },
                    );
                }
            }
            Some(packages)
        };
        // The row as it will be: every package of the build, with the
        // files of the ones installed now and the kept list of the others.
        let mut gone: Vec<(AccountNumber, String)> = Vec::new();
        let after = psibase::LocalBuildRow {
            packages: build
                .iter()
                .map(|(info, _, handle)| {
                    let was = before.packages.iter().find(|p| p.name == info.name);
                    let installed_now = packages
                        .as_ref()
                        .and_then(|list| list.iter().find(|p| p.meta.name == info.name));
                    let files = match installed_now {
                        Some(package) => {
                            let files: Vec<(AccountNumber, String)> = package
                                .data
                                .iter()
                                .map(|(account, path, _)| (*account, path.clone()))
                                .collect();
                            if let Some(was) = was {
                                gone.extend(
                                    was.files.iter().filter(|f| !files.contains(f)).cloned(),
                                );
                            }
                            files
                        }
                        None => was.map(|was| was.files.clone()).unwrap_or_default(),
                    };
                    psibase::LocalBuildPackage {
                        name: info.name.clone(),
                        version: info.version.clone(),
                        handle: *handle,
                        files,
                    }
                })
                .collect(),
        };
        let saved = bc.db.save_subjective();
        let result = (|| -> Result<()> {
            bc.db.checkout_subjective()?;
            if let Some(packages) = &packages {
                // (Looked at again as the root's writer: only this thread
                // installs, and it does so before the node serves.)
                if fresh == !installed(&bc.db)? {
                    load_local_packages(node, &tc, packages, &gone)?;
                    bc.db.kv_put(DbId::NativeSubjective, &after.key(), &after)?;
                }
            }
            if !bc
                .db
                .commit_subjective_sockets(&node.sockets, &tc.owned_sockets)?
            {
                return Err(Error::msg("Failed to initialize database"));
            }
            Ok(())
        })();
        if result.is_err() {
            tc.set_failed();
        }
        let _ = bc.db.restore_subjective(saved);
        result
    })();
    node.drain_local();
    result.map_err(|e| format!("initializing the node-local services: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(packages: &[(&str, &str, u8)]) -> psibase::LocalBuildRow {
        psibase::LocalBuildRow {
            packages: packages
                .iter()
                .map(|(name, version, file)| psibase::LocalBuildPackage {
                    name: name.to_string(),
                    version: version.to_string(),
                    handle: [*file; 36],
                    files: Vec::new(),
                })
                .collect(),
        }
    }

    fn plan(
        before: &[(&str, &str, u8)],
        build: &[(&str, &str, u8)],
        go_back: bool,
    ) -> std::result::Result<Vec<String>, String> {
        let build: Vec<(&str, &str, PackageHandle)> = build
            .iter()
            .map(|(name, version, file)| (*name, *version, [*file; 36]))
            .collect();
        plan_local_packages(&row(before), &build, go_back)
            .map(|plan| plan.install)
            .map_err(|e| e.to_string())
    }

    #[test]
    fn a_start_installs_the_packages_whose_file_is_not_the_one_installed() {
        // No record (a new database, or one from before the record was
        // kept): everything
        assert_eq!(
            plan(&[], &[("A", "1.0.0", 1), ("B", "1.0.0", 2)], false),
            Ok(vec!["A".to_string(), "B".to_string()])
        );
        // The same files: nothing
        let was = [("A", "1.0.0", 1), ("B", "1.0.0", 2)];
        assert_eq!(plan(&was, &was, false), Ok(vec![]));
        // A newer B, a new C, and a B of the same version with another file
        assert_eq!(
            plan(
                &was,
                &[("A", "1.0.0", 1), ("B", "1.0.1", 3), ("C", "0.1.0", 4)],
                false
            ),
            Ok(vec!["B".to_string(), "C".to_string()])
        );
        assert_eq!(
            plan(&was, &[("A", "1.0.0", 1), ("B", "1.0.0", 3)], false),
            Ok(vec!["B".to_string()])
        );
        // Numbers, not text: 1.10.0 is newer than 1.9.0
        assert_eq!(
            plan(&[("A", "1.9.0", 1)], &[("A", "1.10.0", 2)], false),
            Ok(vec!["A".to_string()])
        );
    }

    #[test]
    fn a_build_older_than_the_database_is_refused_unless_told_to_go_back() {
        let was = [("A", "1.0.0", 1), ("B", "1.10.0", 2)];
        let older = [("A", "1.0.0", 1), ("B", "1.9.0", 3)];
        let refused = plan(&was, &older, false).unwrap_err();
        assert!(
            refused.starts_with(
                "this build is older than the database: its node-local packages are B 1.9.0 (the database has 1.10.0). "
            ),
            "{refused}"
        );
        assert!(
            refused.contains("PSINODE_RS_LOCAL_PACKAGES_GO_BACK=1"),
            "{refused}"
        );
        assert_eq!(plan(&was, &older, true), Ok(vec!["B".to_string()]));
    }
}
