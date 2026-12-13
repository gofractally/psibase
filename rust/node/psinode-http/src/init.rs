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
//!    /manifest/<sha256>` on `x-packages`) and `POST /postinstall` on
//!    `x-packages`.
//!
//! The host of these requests is `<service>.` followed by a zero byte: the
//! root host an `x-http` without configuration answers to.
//!
//! All of it is one section of the node-local databases, published at the
//! end.

use crate::handle_request::proxy_service;
use crate::node::{Level, Node};
use psibase::{
    AccountNumber, Action, Checksum256, CodeByHashRow, CodeRow, DbId, HttpReply, HttpRequest,
    HttpSocketInfo, LocalEndpoint, MethodNumber, SocketEndpoint, SocketInfo,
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
        if reply.status == 200 {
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
    sha256: Checksum256,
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
        let sha256 = psibase::sha256(&bytes);
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).map_err(text)?;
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
            sha256,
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
) -> Result<()> {
    let bc = &tc.block_context;
    let writer = bc.writer.clone().expect("a write context");
    let x_packages = "x-packages"
        .parse::<AccountNumber>()
        .expect("a valid account name");
    let mut requests: Vec<HttpRequest> = Vec::new();
    let mut servers: Vec<HttpRequest> = Vec::new();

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
        let sha256_hex: String = package.sha256.iter().map(|b| format!("{b:02X}")).collect();
        requests.push(HttpRequest {
            host: format!("{x_packages}.{ROOT_HOST}"),
            method: "PUT".into(),
            target: format!("/manifest/{sha256_hex}").as_str().into(),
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
        member("sha256", false, &mut body);
        body.extend_from_slice(psio::to_ijson(&package.sha256).as_bytes());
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
    let requests = servers;

    let sockets = &node.sockets;
    let socket = Rc::new(TempSocket {
        base: SocketBase::new(),
        okay: Cell::new(false),
    });
    let dyn_socket: Rc<dyn Socket> = socket.clone();
    sockets.add(&writer, &dyn_socket, Some(&tc.owned_sockets), Some(&bc.db))?;
    let result = (|| -> Result<()> {
        for request in requests {
            let action = Action {
                sender: AccountNumber::default(),
                service: proxy_service(),
                method: MethodNumber::default(),
                rawData: psio::to_pssz(&(socket.base.id.get(), request)),
            };
            socket.okay.set(false);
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

/// C++ `initialize_database`: installs the packages of `template` if the
/// database has no node-local service.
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
        let packages = if installed(&bc.db)? {
            None
        } else {
            let packages = resolve(packages_dir, template)?
                .iter()
                .map(|info| {
                    let package = Package::read(&packages_dir.join(&info.file))?;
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
            Some(packages)
        };
        let saved = bc.db.save_subjective();
        let result = (|| -> Result<()> {
            bc.db.checkout_subjective()?;
            // (Looked at again as the root's writer: only this thread
            // installs, and it does so before the node serves.)
            if let (Some(packages), false) = (&packages, installed(&bc.db)?) {
                load_local_packages(node, &tc, packages)?;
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
