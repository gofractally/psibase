#![cfg_attr(target_family = "wasm", allow(dead_code))]

use crate::services::packages::{Meta, PackageExport, PackageRef};
use crate::services::{
    brotli_svc::brotli_impl, dyn_ld, http_server, ipfs, packages, producers, setcode, sites,
    transact, x_sites,
};
use crate::site_files::{remove_site_actions, SitePlan};
use crate::PackageHandle;
use crate::{
    action_data_from_json, action_handlers_recording, nested_calls, new_account_owned_action,
    preapprove_action, reg_server, remove_code_action, solve_dependencies, version_match,
    AccountName, AccountNumber, Action, AnyPublicKey, Checksum256, CodeRow, GenesisService,
    MethodNumber, NullSchemaFetcher, PackageDisposition, PackageOp, PackagePreference,
    SchemaFetcher, SchemaMap, ServiceSchema, ServiceWrapper, Version,
};
use anyhow::{anyhow, Context};
use async_trait::async_trait;
use custom_error::custom_error;
use flate2::write::GzEncoder;

use regex::Regex;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{hash_map, HashMap, HashSet};
use std::ffi::OsString;
use std::fs::File;
use std::io::{BufReader, Read, Seek};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use zip::ZipArchive;

mod code_store;
use code_store::CodeStore;

#[cfg(not(target_family = "wasm"))]
use crate::services::{x_admin, x_http, x_packages};
#[cfg(not(target_family = "wasm"))]
use crate::ChainUrl;
#[cfg(not(target_family = "wasm"))]
use std::io::Write;
#[cfg(not(target_family = "wasm"))]
use tempfile::tempfile;

custom_error! {
    pub Error
        MissingMeta          = "Service does not contain meta.json",
    InvalidFlags = "Invalid service flags",
    DependencyCycle{package: String} =  "Cycle in install dependencies for {package}",
    UnknownFileType{path:String} = "Cannot determine Mime-Type for {path}",
    UnknownAccount{name:AccountNumber} = "Account {name} not defined in meta.json",
    ServiceConflict{name: AccountNumber, old: String, new: String} = "The service {name} is defined by more than one package: {old}, {new}",
    FileConflict{name: AccountNumber, filename: String, old: String, new: String} = "The file {name}:{filename} is defined by more than one package: {old}, {new}",
    MissingDepAccount{name: AccountNumber, package: String} = "The account {name} required by {package} is not defined by any package",
    MissingDepPackage{name: String, dep: String} = "The package {name} uses {dep} but does not depend on it",
    PackageNotFound{package: String} = "The package {package} was not found",
    DuplicatePackage{package: String} = "The package {package} was declared multiple times in the package index",
    PackageDigestFailure{package: String} = "The package file for {package} does not match the package index",
    PackageMetaMismatch{package: String} = "The package metadata for {package} does not match the package index",
    CrossOriginFile{file: String} = "The package file {file} has a different origin from the package index",
    UnknownAction{service: AccountNumber, method: MethodNumber} = "{service} does not have an action called {method}",
    MissingSchema{service: AccountNumber} = "Cannot find schema for {service}",
    InvalidPackageSource = "Invalid package source",
    InvalidVerifyService = "Invalid verify service",
    LocalSiteInFiles{package: String} = "The package {package} keeps its site in Files (site-store = \"files\"), which a node-local package cannot do",
}

fn should_compress(content_type: &str) -> bool {
    matches!(
        content_type,
        "text/plain"
            | "text/html"
            | "text/css"
            | "application/javascript"
            | "application/json"
            | "application/xml"
            | "application/rss+xml"
            | "application/atom+xml"
            | "image/svg+xml"
            | "font/ttf"
            | "font/otf"
            | "application/wasm"
    )
}

pub fn compress_content(
    content: &[u8],
    content_type: &str,
    compression_level: u32,
) -> (Vec<u8>, Option<String>) {
    if should_compress(content_type) {
        assert!(
            compression_level >= 1 && compression_level <= 11,
            "Compression level must be between 1 and 11"
        );

        let compressed_content = brotli_impl::compress(content.to_vec(), compression_level as u8);

        (compressed_content, Some("br".to_string()))
    } else {
        (content.to_vec(), None)
    }
}

impl Meta {
    pub fn info(&self, handle: PackageHandle, file: String) -> PackageInfo {
        return PackageInfo {
            name: self.name.clone(),
            version: self.version.clone(),
            scope: self.scope.clone(),
            description: self.description.clone(),
            depends: self.depends.clone(),
            accounts: self.accounts.clone(),
            services: self.services.clone(),
            exports: self.exports.clone(),
            handle,
            file,
        };
    }
}

/// A package a source offers: what it is, the handle of its file
/// ([`crate::package_handle`]) and where the source keeps the file. This
/// is also what the chain's list of published packages answers.
#[derive(Debug, Clone, PartialEq, Eq, psio::JsonText, psio::Serde)]
pub struct PackageInfo {
    pub name: String,
    pub version: String,
    pub scope: String,
    pub description: String,
    pub depends: Vec<PackageRef>,
    pub accounts: Vec<AccountNumber>,
    pub services: Vec<AccountNumber>,
    pub exports: Vec<PackageExport>,
    pub handle: PackageHandle,
    pub file: String,
}

/// One entry of a package index (`index.json`): what a package is, its
/// file, the file's IPFS handle as text (`ipfs`: what names the file) and
/// the SHA-256 of the file (`sha256`: a check of a download, and nothing
/// else; no record holds it).
#[derive(Debug, Clone, PartialEq, Eq, psio::JsonText, psio::Serde)]
pub struct PackageIndexEntry {
    pub name: String,
    pub version: String,
    pub scope: String,
    pub description: String,
    pub depends: Vec<PackageRef>,
    pub accounts: Vec<AccountNumber>,
    pub services: Vec<AccountNumber>,
    pub exports: Vec<PackageExport>,
    pub file: String,
    pub sha256: Checksum256,
    pub ipfs: String,
}

impl PackageIndexEntry {
    /// The entry of a package file: `meta` is its meta.json, `file` the
    /// name the index gives it, and `reader` its bytes, read to their end.
    pub fn of_file(
        meta: &Meta,
        file: String,
        reader: &mut impl Read,
    ) -> Result<Self, std::io::Error> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes)?;
        Ok(PackageIndexEntry {
            name: meta.name.clone(),
            version: meta.version.clone(),
            scope: meta.scope.clone(),
            description: meta.description.clone(),
            depends: meta.depends.clone(),
            accounts: meta.accounts.clone(),
            services: meta.services.clone(),
            exports: meta.exports.clone(),
            file,
            sha256: crate::sha256(&bytes),
            ipfs: crate::package_handle(&bytes).to_string(),
        })
    }

    /// The package as a source offers it. The index is refused when what
    /// it states as a handle is not one.
    pub fn info(self) -> Result<PackageInfo, anyhow::Error> {
        let handle = crate::package_handle_from_text(&self.ipfs).ok_or_else(|| {
            anyhow!(
                "the package index states \"{}\" as the IPFS handle of {}: that is not a content id",
                self.ipfs,
                self.file
            )
        })?;
        Ok(PackageInfo {
            name: self.name,
            version: self.version,
            scope: self.scope,
            description: self.description,
            depends: self.depends,
            accounts: self.accounts,
            services: self.services,
            exports: self.exports,
            handle,
            file: self.file,
        })
    }
}

/// The packages of an index, and what the index states as the SHA-256 of
/// each file (by the file's name in the index).
pub fn read_package_index(
    entries: Vec<PackageIndexEntry>,
) -> Result<(Vec<PackageInfo>, HashMap<String, Checksum256>), anyhow::Error> {
    let mut stated = HashMap::new();
    let mut index = Vec::new();
    for entry in entries {
        stated.insert(entry.file.clone(), entry.sha256);
        index.push(entry.info()?);
    }
    Ok((index, stated))
}

impl PackageInfo {
    fn meta(&self) -> Meta {
        Meta {
            name: self.name.clone(),
            version: self.version.clone(),
            scope: self.scope.clone(),
            description: self.description.clone(),
            depends: self.depends.clone(),
            accounts: self.accounts.clone(),
            services: self.services.clone(),
            exports: self.exports.clone(),
        }
    }
    pub fn is_local(&self) -> Option<bool> {
        match self.scope.as_str() {
            "local" => Some(true),
            "network" => Some(false),
            _ => None,
        }
    }
}

pub type InstalledPackageInfo = packages::InstalledPackage;

impl InstalledPackageInfo {
    pub fn meta(&self) -> Meta {
        Meta {
            name: self.name.clone(),
            version: self.version.clone(),
            scope: "network".to_string(),
            description: self.description.clone(),
            depends: self.depends.clone(),
            accounts: self.accounts.clone(),
            services: self.services.clone(),
            exports: self.exports.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, psio::JsonText, psio::Serde)]
pub struct LocalPackageInfo {
    pub name: String,
    pub version: String,
    pub description: String,
    pub depends: Vec<PackageRef>,
    pub accounts: Vec<AccountNumber>,
    pub services: Vec<AccountNumber>,
    pub exports: Vec<PackageExport>,
    /// The handle of the package file that was installed.
    pub handle: PackageHandle,
}

/// What `x-packages` is told about a package (C++ `LocalPackage`): every
/// member is sent.
impl LocalPackageInfo {
    fn new(meta: &Meta, handle: PackageHandle) -> Self {
        LocalPackageInfo {
            name: meta.name.clone(),
            version: meta.version.clone(),
            description: meta.description.clone(),
            depends: meta.depends.clone(),
            accounts: meta.accounts.clone(),
            services: meta.services.clone(),
            exports: meta.exports.clone(),
            handle,
        }
    }
}

impl From<&PackageInfo> for LocalPackageInfo {
    fn from(other: &PackageInfo) -> Self {
        LocalPackageInfo::new(&other.meta(), other.handle)
    }
}

impl<R: Read + Seek> From<&PackagedService<R>> for LocalPackageInfo {
    fn from(other: &PackagedService<R>) -> Self {
        LocalPackageInfo::new(other.meta(), *other.handle())
    }
}

impl From<&(Meta, PackageOrigin)> for LocalPackageInfo {
    fn from(other: &(Meta, PackageOrigin)) -> Self {
        let PackageOrigin::Local { handle } = &other.1 else {
            panic!("Expected a local package")
        };
        LocalPackageInfo::new(&other.0, *handle)
    }
}

impl LocalPackageInfo {
    pub fn meta(&self) -> Meta {
        Meta {
            name: self.name.clone(),
            version: self.version.clone(),
            scope: "local".to_string(),
            description: self.description.clone(),
            depends: self.depends.clone(),
            accounts: self.accounts.clone(),
            services: self.services.clone(),
            exports: self.exports.clone(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, psio::JsonText, psio::Serde)]
pub struct PackageDataFile {
    pub account: AccountNumber,
    pub filename: String,
}

#[derive(Debug, Clone, Default, psio::JsonText, psio::Serde)]
pub struct PackageManifest {
    pub services: HashMap<AccountNumber, ServiceInfo>,
    /// The files the package put in `sites`.
    pub data: Vec<PackageDataFile>,
    /// The files the package put in Files (`ipfs`), in the folder `site`
    /// of each account's files. Absent: none.
    pub files: Option<Vec<PackageDataFile>>,
}

#[derive(Debug, Clone, Default, PartialEq, psio::JsonText, psio::Serde)]
pub struct ServiceInfo {
    pub flags: Vec<String>,
    pub server: Option<AccountNumber>,
    pub schema: Option<ServiceSchema>,
}

impl ServiceInfo {
    pub fn parse_flags(&self) -> u64 {
        translate_flags(&self.flags).unwrap()
    }
}

pub struct PackagedService<R: Read + Seek> {
    archive: zip::read::ZipArchive<R>,
    meta: Meta,
    /// The on-chain package schema uses numbers. Keep the original spelling
    /// of each hashed account until the registration actions are packed.
    names: HashMap<AccountNumber, AccountName>,
    services: Vec<(AccountNumber, usize, ServiceInfo)>,
    data: Vec<(AccountNumber, usize)>,
    /// The files of `site/<account>/`: an account's site, kept in Files.
    site: Vec<(AccountNumber, usize)>,
    /// Which of the site's content ids the chain already has (asked of
    /// it before an install; empty where nothing was asked).
    stored: HashSet<crate::files_format::Cid>,
    postinstall: Vec<PrettyAction>,
    postboot: Vec<PrettyAction>,
    /// The handle of the bytes this was read from.
    handle: PackageHandle,
    /// The code made of this package's modules so far.
    code: CodeOfModules,
}

/// THE CODE OF A PACKAGE'S MODULES, ONE COPY FOR EACH MODULE. A package
/// holds each module as it was built, and every step that stores a
/// module's code needs it compressed: the first block of a boot
/// (`get_genesis`), the boot's step for the packages after it
/// (`install_code`) and an install (`install_accounts`). A module is
/// compressed the first time one of them asks for its code, and every
/// later step is handed the same bytes.
///
/// Compressing at the published setting is what a boot costs, most of all
/// where this library runs as wasm (a boot from a browser): no step pays
/// it a second time for the same module, and two accounts that are given
/// the same module pay it once. The copies are kept by the package's
/// object and go with it, and nothing is shared between packages. A
/// package that was handed a folder
/// ([`PackagedService::keep_code_in`]) takes a module's code from a store
/// there ([`CodeStore`]) and leaves there what it makes; no other package
/// keeps anything between runs or writes anywhere.
struct CodeOfModules {
    /// What makes code of a module: [`crate::compress_code`]. (A field, so
    /// that a test can count the calls.)
    compress: fn(&[u8]) -> Vec<u8>,
    store: Option<CodeStore>,
    /// By the SHA-256 of the module.
    made: HashMap<[u8; 32], Vec<u8>>,
}

impl CodeOfModules {
    fn new() -> Self {
        Self {
            compress: crate::compress_code,
            store: None,
            made: HashMap::new(),
        }
    }

    /// The code of `module`, compressed now if no step asked for it
    /// before and the store does not hold it.
    fn of(&mut self, module: &[u8]) -> &Vec<u8> {
        let hash: [u8; 32] = Sha256::digest(module).into();
        let (compress, store) = (self.compress, &self.store);
        self.made.entry(hash).or_insert_with(|| match store {
            Some(store) => store.code_of(module, &hash, compress),
            None => compress(module),
        })
    }
}

/// `setCode` of `account` with code that is made already: `code` is the
/// module compressed, and the size stated is the module's own. Sent by
/// [`crate::code_sender`].
fn set_code_of(account: AccountNumber, module: &[u8], code: Vec<u8>) -> Action {
    let inflated_size = u32::try_from(module.len()).expect("a module is under 4 GiB");
    setcode::Wrapper::pack_from(crate::code_sender(account)).setCode(
        account,
        0,
        0,
        inflated_size,
        code.into(),
    )
}

/// An action as a person writes it (`postinstall.json`, the CLI): `data`
/// holds the arguments as JSON, packed with the schema of `service`;
/// `rawData` (hex of the PSSZ) is used as it stands and wins when both
/// are given. The text is PSIO's: account names are exact, `method` is
/// spelled as the service declares it.
#[derive(Debug, Clone, Default, PartialEq, psio::JsonText, psio::Serde)]
#[serde(rename_all = "camelCase")]
pub struct PrettyAction {
    /// Account sending the action
    pub sender: AccountNumber,

    /// Service to execute the action
    pub service: AccountNumber,

    /// Service method to execute
    pub method: MethodNumber,

    /// Data for the method
    pub raw_data: Option<Vec<u8>>,
    pub data: Option<psio::JsonValue>,
}

impl PrettyAction {
    /// The PSSZ of the arguments in `data` (an object keyed by parameter
    /// name, or the positional array; no arguments when absent), by the
    /// schema of `service`. An action nested in them is packed by the
    /// schema of the service it calls.
    fn pack_data(
        service: AccountNumber,
        method: MethodNumber,
        data: &Option<psio::JsonValue>,
        schemas: &SchemaMap,
    ) -> Result<Vec<u8>, anyhow::Error> {
        let missing = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        Self::pack_data_recording(service, method, data, schemas, &missing)
    }
    fn pack_data_recording(
        service: AccountNumber,
        method: MethodNumber,
        data: &Option<psio::JsonValue>,
        schemas: &SchemaMap,
        missing: &std::sync::Arc<std::sync::Mutex<Vec<AccountNumber>>>,
    ) -> Result<Vec<u8>, anyhow::Error> {
        let Some(schema) = schemas.get(&service) else {
            missing.lock().unwrap().push(service);
            return Err(anyhow!("Missing schema for {}", service));
        };
        if schema.action(method).is_none() {
            Err(Error::UnknownAction {
                service: service,
                method: method,
            })?
        };
        let handlers =
            action_handlers_recording(std::sync::Arc::new(schemas.clone()), missing.clone());
        let text = match data {
            Some(data) => psio::to_json(data),
            None => "{}".to_string(),
        };
        Ok(action_data_from_json(schemas, &handlers, service, method, &text)?.into())
    }
    pub fn into_action(self, schemas: &SchemaMap) -> Result<Action, anyhow::Error> {
        let service = self.service;
        let raw_data = if let Some(raw_data) = self.raw_data {
            raw_data
        } else {
            PrettyAction::pack_data(service, self.method, &self.data, schemas)?
        };
        Ok(Action {
            sender: self.sender,
            service,
            method: self.method,
            rawData: raw_data,
        })
    }
    pub fn to_action(&self, schemas: &SchemaMap) -> Result<Action, anyhow::Error> {
        let service = self.service;
        let raw_data = if let Some(raw_data) = &self.raw_data {
            raw_data.clone()
        } else {
            PrettyAction::pack_data(service, self.method, &self.data, schemas)?
        };
        Ok(Action {
            sender: self.sender,
            service: service,
            method: self.method,
            rawData: raw_data,
        })
    }
    pub fn parse_data_as<
        T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz> + DeserializeOwned,
    >(
        &self,
    ) -> Result<T, anyhow::Error> {
        if let Some(raw_data) = &self.raw_data {
            Ok(psio::from_pssz::<T>(raw_data)?)
        } else if let Some(data) = &self.data {
            Ok(serde_json::from_str(&psio::to_json(data))?)
        } else {
            Err(anyhow!("Missing action data"))
        }
    }
    /// Loads the schemas needed to pack `data`: the service's own and those
    /// of the services called by actions nested in the arguments, to any
    /// depth.
    pub async fn load_schemas<F: SchemaFetcher>(
        &self,
        fetcher: &F,
        schemas: &mut SchemaMap,
    ) -> Result<(), anyhow::Error> {
        if self.raw_data.is_some() || self.data.is_none() {
            return Ok(());
        }
        loop {
            let missing = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
            let packed = PrettyAction::pack_data_recording(
                self.service,
                self.method,
                &self.data,
                schemas,
                &missing,
            );
            let missing = std::mem::take(&mut *missing.lock().unwrap());
            if missing.is_empty() {
                return packed.map(|_| ());
            }
            for service in missing {
                if !schemas.contains_key(&service) {
                    schemas.insert(service, fetcher.fetch_schema(service).await?.into());
                }
            }
        }
    }
    pub fn get_required_accounts(
        &self,
        accounts: &mut Vec<AccountNumber>,
        services: &mut Vec<AccountNumber>,
        schemas: &SchemaMap,
    ) -> Result<(), anyhow::Error> {
        let service = self.service;
        accounts.push(self.sender);
        services.push(service);
        if self.data.is_some() {
            if !schemas.contains_key(&service) {
                return Err(anyhow!("Missing schema for {}", self.service));
            }
            // The senders and services of the actions nested in the
            // arguments, to any depth.
            let packed = PrettyAction::pack_data(service, self.method, &self.data, schemas)?;
            let mut pending = vec![(service, self.method, packed)];
            while let Some((service, method, raw_data)) = pending.pop() {
                for act in nested_calls(schemas, service, method, &raw_data).actions {
                    // Native callbacks have "" as the sender
                    if act.sender != AccountNumber::new(0) {
                        accounts.push(act.sender);
                    }
                    services.push(act.service);
                    pending.push((act.service, act.method, act.rawData));
                }
            }
        }
        Ok(())
    }
}

fn translate_flags(flags: &[String]) -> Result<u64, Error> {
    let mut result = 0;
    for flag in flags {
        result |= match flag.as_str() {
            "isPrivileged" => CodeRow::IS_PRIVILEGED,
            "isVerify" => CodeRow::IS_VERIFY,
            "allowSubjectiveMode" => CodeRow::ALLOW_SUBJECTIVE_MODE,
            "allowCallbackMode" => CodeRow::ALLOW_CALLBACK_MODE,
            "isReplacement" => CodeRow::IS_REPLACEMENT,
            // An index service that cannot fail: its events are indexed
            // on the index thread of such services, without gas
            // (gofractally/psibase#2405). Like `isPrivileged` it is trust:
            // only `setcode` itself sets it (`setFlags`).
            "indexCannotFail" => CodeRow::INDEX_CANNOT_FAIL,
            _ => Err(Error::InvalidFlags)?,
        };
    }
    Ok(result)
}

fn translate_local_flags(flags: &[String]) -> Result<String, Error> {
    let mut result = String::new();
    for flag in flags {
        match flag.as_str() {
            "isPrivileged" => {}
            "isReplacement" => {}
            _ => Err(Error::InvalidFlags)?,
        };
        if result.is_empty() {
            result += "?";
        } else {
            result += "&";
        }
        result += flag;
        result += "=1";
    }
    Ok(result)
}

fn read<T: Read>(reader: &mut T) -> Result<Vec<u8>, anyhow::Error> {
    let mut result = vec![];
    reader.read_to_end(&mut result)?;
    Ok(result)
}

impl<R: Read + Seek> PackagedService<R> {
    /// This package takes its modules' code from the store in `folder` and
    /// leaves there what it makes. Only a test's chain names one.
    #[cfg(any(target_family = "wasm", test))]
    pub(crate) fn keep_code_in(&mut self, folder: &Path) {
        assert!(self.code.made.is_empty(), "code was made already");
        self.code.store = Some(CodeStore::new(folder.to_path_buf()));
    }

    /// For a test: `compress` makes this package's code in place of
    /// [`crate::compress_code`], so that the test can count its calls and
    /// know code that did not come from the package's one copy.
    #[cfg(test)]
    pub(crate) fn compress_with(&mut self, compress: fn(&[u8]) -> Vec<u8>) {
        assert!(self.code.made.is_empty(), "code was made already");
        self.code.compress = compress;
    }

    pub fn new(mut reader: R) -> Result<Self, anyhow::Error> {
        let handle = crate::package_handle_of(&mut reader)?.to_bytes();
        reader.rewind()?;
        Self::with_handle(reader, handle)
    }
    /// Of a reader whose bytes have the handle `handle`.
    fn with_handle(reader: R, handle: PackageHandle) -> Result<Self, anyhow::Error> {
        let mut archive = ZipArchive::new(reader)?;
        let mut info_files: HashMap<AccountNumber, usize> = HashMap::new();
        let mut service_files: Vec<(AccountNumber, usize)> = vec![];
        let mut data = vec![];
        let mut site = vec![];
        let mut meta_index = None;
        let service_re = Regex::new(r"^service/([-a-zA-Z0-9]*(?:/\d+)?)\.(wasm|json)$")?;
        let data_re = Regex::new(r"^data/([-a-zA-Z0-9]*)/.*$")?;
        let site_re = Regex::new(r"^site/([-a-zA-Z0-9]*)/.*$")?;
        for index in 0..archive.len() {
            let raw_file = archive.by_index_raw(index)?;
            let filename = raw_file.name()?;
            if filename == "meta.json" {
                meta_index = Some(index)
            } else if let Some(captures) = service_re.captures(&filename) {
                match captures.extract() {
                    (_, [name, "wasm"]) => {
                        service_files.push((name.replace("/", "+").parse()?, index));
                    }
                    (_, [name, "json"]) => {
                        info_files.insert(name.replace("/", "+").parse()?, index);
                    }
                    _ => {}
                }
            } else if let Some(captures) = data_re.captures(&filename) {
                if raw_file.is_file() {
                    let (_, [name]) = captures.extract();
                    data.push((AccountNumber::from_str(name)?, index));
                }
            } else if let Some(captures) = site_re.captures(&filename) {
                if raw_file.is_file() {
                    let (_, [name]) = captures.extract();
                    site.push((AccountNumber::from_str(name)?, index));
                }
            }
        }
        let meta_contents =
            std::io::read_to_string(archive.by_index(meta_index.ok_or(Error::MissingMeta)?)?)?;
        let meta: Meta = psio::from_ijson(&meta_contents)?;
        let mut names = HashMap::new();
        if meta.accounts.iter().any(AccountNumber::is_hashed) {
            #[derive(Deserialize)]
            struct Spellings {
                accounts: Vec<String>,
            }
            let spellings: Spellings = serde_json::from_str(&meta_contents)?;
            if spellings.accounts.len() != meta.accounts.len() {
                return Err(anyhow!("inconsistent accounts in meta.json"));
            }
            for (&id, text) in meta.accounts.iter().zip(&spellings.accounts) {
                if id.is_hashed() {
                    let name = text.parse::<AccountName>().with_context(|| {
                        format!("meta.json requires the full account name for {id}")
                    })?;
                    if name.number() != id || names.insert(id, name).is_some_and(|old| old != name)
                    {
                        return Err(anyhow!("conflicting account names for {id} in meta.json"));
                    }
                }
            }
        }
        let mut services = vec![];
        for (account, file) in service_files {
            if !meta.accounts.contains(&account) {
                Err(Error::UnknownAccount { name: account })?
            }
            let info = match info_files.get(&account) {
                Some(info_idx) => {
                    psio::from_ijson(&std::io::read_to_string(archive.by_index(*info_idx)?)?)?
                }
                None => ServiceInfo {
                    flags: vec![],
                    server: None,
                    schema: None,
                },
            };
            services.push((account, file, info));
        }
        for (account, _file) in data.iter().chain(&site) {
            if !meta.accounts.contains(&account) {
                Err(Error::UnknownAccount { name: *account })?
            }
        }

        let postinstall = if let Ok(file) = archive.by_name("script/postinstall.json") {
            psio::from_ijson::<Vec<PrettyAction>>(&std::io::read_to_string(file)?)?
        } else {
            Vec::new()
        };
        let postboot = if let Ok(file) = archive.by_name("script/postboot.json") {
            psio::from_ijson::<Vec<PrettyAction>>(&std::io::read_to_string(file)?)?
        } else {
            Vec::new()
        };

        Ok(PackagedService {
            archive: archive,
            meta: meta,
            names,
            services: services,
            data: data,
            site,
            stored: HashSet::new(),
            postinstall,
            postboot,
            handle,
            code: CodeOfModules::new(),
        })
    }
    pub fn name(&self) -> &str {
        &self.meta.name
    }
    pub fn version(&self) -> &str {
        &self.meta.version
    }
    pub fn meta(&self) -> &Meta {
        &self.meta
    }
    /// The handle of the package file: of the bytes this was read from.
    pub fn handle(&self) -> &PackageHandle {
        &self.handle
    }
    /// The package's services as services of a chain's first block.
    ///
    /// A package holds each module as it was built: it is compressed here
    /// and its length stated. THE CODE IS THE CODE AN INSTALL OF THE
    /// PACKAGE STORES, byte for byte ([`crate::compress_code`], as
    /// `install_code` and `install_accounts` make it), so that the same
    /// package installed again by the same tool stores nothing twice: the
    /// accounts already run that code. A module is compressed once for all
    /// of these steps ([`CodeOfModules`]).
    ///
    /// (A hash names the compressed bytes. Another build of this library,
    /// or another encoder, may make other bytes of the same module, and
    /// that is accepted: doc/consensus/claims.md, "Who compresses".)
    pub fn get_genesis(&mut self, services: &mut Vec<GenesisService>) -> Result<(), anyhow::Error> {
        for (account, index, info) in &self.services {
            let module = read(&mut self.archive.by_index(*index)?)?;
            let inflated_size = u32::try_from(module.len()).expect("a module is under 4 GiB");
            services.push(GenesisService::of_code(
                *account,
                translate_flags(&info.flags)?,
                crate::native_tables::DEFAULT_VM_VERSION,
                self.code.of(&module).clone(),
                inflated_size,
            ))
        }
        Ok(())
    }
    // This does the same work as get_genesis, for services that
    // don't need to be installed in the boot block.
    pub fn install_code(&mut self, actions: &mut Vec<Action>) -> Result<(), anyhow::Error> {
        // service accounts
        for (account, index, info) in &self.services {
            let module = read(&mut self.archive.by_index(*index)?)?;
            let code = self.code.of(&module).clone();
            actions.push(set_code_of(*account, &module, code));
            let flags = translate_flags(&info.flags)?;
            if flags != 0 {
                actions.push(setcode::Wrapper::pack().setFlags(*account, flags));
            }
        }
        Ok(())
    }
    pub fn set_schema(&mut self, actions: &mut Vec<Action>) -> Result<(), anyhow::Error> {
        for (account, _, info) in &self.services {
            if let Some(schema) = &info.schema {
                actions.push(packages::Wrapper::pack_from(*account).setSchema(schema.clone()))
            }
        }
        Ok(())
    }
    /// THE HASH A CLAIM NAMES THE CODE OF `service` BY, where this package
    /// holds the service: the hash of the code as it is stored, which is
    /// the stream `get_genesis` and `install_code` hand on for the service
    /// (the module is compressed once, and every step is handed the same
    /// bytes). A hash taken of the module itself, or of the module
    /// compressed another way, names no code of the chain
    /// (doc/consensus/claims-build.md, 5.5, "The boot has no chain to
    /// read"). `None`: the package has no such service.
    pub fn stored_code_hash(
        &mut self,
        service: AccountNumber,
    ) -> Result<Option<crate::Checksum256>, anyhow::Error> {
        for (account, index, _) in &self.services {
            if *account == service {
                let module = read(&mut self.archive.by_index(*index)?)?;
                return Ok(Some(Sha256::digest(self.code.of(&module)).into()));
            }
        }
        Ok(None)
    }
    pub fn has_service(&self, service: AccountNumber) -> bool {
        for (account, _, _) in &self.services {
            if *account == service {
                return true;
            }
        }
        false
    }
    pub fn store_data(
        &mut self,
        actions: &mut Vec<Action>,
        mut uploader: Option<&mut StagedUpload>,
        compression_level: u32,
    ) -> Result<(), anyhow::Error> {
        let data_re = Regex::new(r"^data/[-a-zA-Z0-9]*(/.*)$")?;
        for (sender, index) in &self.data {
            let mut file = self.archive.by_index(*index)?;
            let file_name = file.name()?.to_string();
            let path = data_re
                .captures(&file_name)
                .unwrap()
                .get(1)
                .unwrap()
                .as_str();

            if let Some(t) = mime_guess::from_path(path).first() {
                let content = read(&mut file)?;
                let (content, content_encoding) =
                    compress_content(&content, t.essence_str(), compression_level);

                if let Some(uploader) = &mut uploader {
                    let index = uploader.next_file_index();
                    let tmp_path = format!("/.staged/{:016X}/{}", uploader.id, index);
                    let tmp_sender = uploader.sender;
                    let content_hash: [u8; 32] = Sha256::digest(&content).into();

                    uploader.actions.push(
                        sites::Wrapper::pack_from_to(tmp_sender, sites::SERVICE).storeSys(
                            tmp_path.clone().into(),
                            t.essence_str().to_string(),
                            content_encoding.clone(),
                            content.into(),
                        ),
                    );
                    actions.push(
                        sites::Wrapper::pack_from_to(*sender, sites::SERVICE).hardlink(
                            path.to_string().into(),
                            t.essence_str().to_string(),
                            content_encoding,
                            content_hash.into(),
                        ),
                    );
                    actions.push(
                        sites::Wrapper::pack_from_to(tmp_sender, sites::SERVICE)
                            .remove(tmp_path.to_string().into()),
                    );
                } else {
                    actions.push(
                        sites::Wrapper::pack_from_to(*sender, sites::SERVICE).storeSys(
                            path.to_string().into(),
                            t.essence_str().to_string(),
                            content_encoding,
                            content.into(),
                        ),
                    );
                }
            } else {
                Err(Error::UnknownFileType {
                    path: file.name()?.to_string(),
                })?
            }
        }
        Ok(())
    }
    /// Whether the package keeps a site in Files (`site-store = "files"`).
    pub fn has_site(&self) -> bool {
        !self.site.is_empty()
    }
    /// The package's sites as they will be stored in Files, one for each
    /// account that has one: every chunk, file tree and folder, and the
    /// site folder's id. Nothing is sent.
    pub fn site_plans(&mut self) -> Result<Vec<SitePlan>, anyhow::Error> {
        let site_re = Regex::new(r"^site/[-a-zA-Z0-9]*(/.*)$")?;
        let mut by_account: Vec<(AccountNumber, Vec<(String, Vec<u8>)>)> = Vec::new();
        for (account, index) in &self.site {
            let mut file = self.archive.by_index(*index)?;
            let name = file.name()?.to_string();
            let path = site_re
                .captures(&name)
                .unwrap()
                .get(1)
                .unwrap()
                .as_str()
                .to_string();
            let content = read(&mut file)?;
            match by_account.iter_mut().find(|(a, _)| a == account) {
                Some((_, files)) => files.push((path, content)),
                None => by_account.push((*account, vec![(path, content)])),
            }
        }
        for (account, files) in &by_account {
            let names: Vec<&str> = files.iter().map(|(path, _)| path.as_str()).collect();
            if let Some((_, paths)) = files.iter().find(|(path, _)| path == "/_csp-paths") {
                if let Some(key) = csp_path_naming_nothing(paths, &names) {
                    Err(anyhow!(
                        "{}: the site of {} gives a policy to {} (in _csp-paths), which is no file of the site. \
                         A page that was renamed would be served under the site's general policy instead of its own.",
                        self.meta.name,
                        account,
                        key
                    ))?
                }
            }
            if let Some((_, routes)) = files.iter().find(|(path, _)| path == "/_routes") {
                if let Some(why) = routes_not_used(routes) {
                    Err(anyhow!(
                        "{}: the _routes of the site of {} would give it no routes at all (the node uses the file whole or not at all): {}.",
                        self.meta.name,
                        account,
                        why
                    ))?
                }
            }
            // (Carried compressed, by a tool that did not know the setting:
            // the node reads the file only as it is stored.)
            if names.contains(&"/_routes.br") {
                Err(anyhow!(
                    "{}: the _routes of the site of {} would give it no routes at all: it is carried compressed (_routes.br), and the node reads it only as it is stored.",
                    self.meta.name,
                    account
                ))?
            }
        }
        by_account
            .into_iter()
            .map(|(account, files)| SitePlan::new(account, files))
            .collect()
    }
    /// What the chain's file store already has of this package's sites
    /// (`files_stored` of the content ids of `site_plans`). An install
    /// uploads only the rest. Not told: everything is uploaded.
    pub fn set_stored(&mut self, stored: HashSet<crate::files_format::Cid>) {
        self.stored = stored;
    }
    /// The actions that put the package's sites in Files, in the GROUPS a
    /// transaction must not split (appended to `groups`, in order).
    ///
    /// With an `uploader` (an install on a running chain): the chunks the
    /// chain lacks go to `uploader.actions` (any order, any number of
    /// transactions), the file trees and folders it lacks to
    /// `uploader.structure` (in order, after the chunks), and `groups`
    /// gets only THE SWITCH of each site, one group a site
    /// ([`SitePlan::switch_actions`]: the path, the app's own code entry,
    /// the file store's follow): it belongs in the transaction that sets
    /// the package's code. Without one (a boot, a test chain): every
    /// chunk, file tree and folder is a group of its own, sent by the
    /// app's account, and the switch is one group after them.
    pub fn store_site(
        &mut self,
        groups: &mut Vec<Vec<Action>>,
        uploader: Option<&mut StagedUpload>,
    ) -> Result<(), anyhow::Error> {
        let plans = self.site_plans()?;
        match uploader {
            Some(uploader) => {
                for plan in &plans {
                    uploader
                        .actions
                        .append(&mut plan.chunk_actions(uploader.sender, &self.stored));
                    uploader
                        .structure
                        .append(&mut plan.structure_actions(uploader.sender, &self.stored));
                    groups.push(plan.switch_actions(uploader.sender));
                }
            }
            None => {
                for plan in &plans {
                    let stored = plan
                        .chunk_actions(plan.account, &self.stored)
                        .into_iter()
                        .chain(plan.structure_actions(plan.account, &self.stored));
                    groups.extend(stored.map(|action| vec![action]));
                    groups.push(plan.switch_actions(plan.account));
                }
            }
        }
        Ok(())
    }
    pub fn reg_server(&mut self, actions: &mut Vec<Action>) -> Result<(), anyhow::Error> {
        for (account, _, info) in &self.services {
            if let Some(server) = &info.server {
                actions.push(http_server::Wrapper::pack_from(*account).registerServer(*server))
            }
        }
        Ok(())
    }
    pub fn get_accounts(&self) -> &[AccountNumber] {
        &self.meta.accounts
    }

    pub fn account_name(&self, id: AccountNumber) -> AccountName {
        self.names.get(&id).copied().unwrap_or_else(|| id.into())
    }
    pub fn get_services(&self) -> &[AccountNumber] {
        &self.meta.services
    }
    pub fn read_postinstall(&mut self) -> Result<Vec<PrettyAction>, anyhow::Error> {
        Ok(self.postinstall.clone())
    }
    pub fn read_postboot(&mut self) -> Result<Vec<PrettyAction>, anyhow::Error> {
        Ok(self.postboot.clone())
    }
    /// The package's `script/postboot.json`: actions that run once, at the
    /// very end of a boot that includes the package, after every package is
    /// installed and the system accounts (the first producer, `root`) exist.
    /// What a network must have before it takes its first transaction, and
    /// that depends on everything else being in place, goes here. Installing
    /// the package on a running chain does not run them.
    pub fn postboot(
        &mut self,
        schemas: &SchemaMap,
        actions: &mut Vec<Action>,
    ) -> Result<(), anyhow::Error> {
        actions.append(
            &mut self
                .postboot
                .iter()
                .map(|act| act.to_action(schemas))
                .collect::<Result<Vec<Action>, anyhow::Error>>()
                .with_context(|| format!("Invalid postboot script for {}", self.meta.name))?,
        );
        Ok(())
    }
    pub fn postinstall(
        &mut self,
        schemas: &SchemaMap,
        actions: &mut Vec<Action>,
    ) -> Result<(), anyhow::Error> {
        actions.append(
            &mut self
                .postinstall
                .iter()
                .map(|act| act.to_action(schemas))
                .collect::<Result<Vec<Action>, anyhow::Error>>()
                .with_context(|| format!("Invalid postinstall script for {}", self.meta.name))?,
        );
        Ok(())
    }
    pub fn needs_ui(&mut self) -> bool {
        self.postinstall
            .iter()
            .any(|act| AccountNumber::from(act.service) == sites::SERVICE)
    }

    fn manifest_services(&self) -> HashMap<AccountNumber, ServiceInfo> {
        let mut result = HashMap::new();
        for (service, _, info) in &self.services {
            result.insert(*service, info.clone());
        }
        result
    }

    fn manifest_files(&self) -> Option<Vec<PackageDataFile>> {
        if self.site.is_empty() {
            return None;
        }
        let site_re = Regex::new(r"^site/[-a-zA-Z0-9]*(/.*)$").unwrap();
        let mut manifest = vec![];
        for (account, index) in &self.site {
            let file = self.archive.name_for_index(*index).unwrap().unwrap();
            let path = site_re.captures(&file).unwrap().get(1).unwrap().as_str();
            // A file the package carries compressed (`app.js.br`) is the
            // site's file `app.js`: the manifest names what a site serves.
            let path = path
                .strip_suffix(crate::files_format::BR_ENDING)
                .unwrap_or(path);
            manifest.push(PackageDataFile {
                account: *account,
                filename: path.to_string(),
            });
        }
        Some(manifest)
    }

    fn manifest_data(&self) -> Vec<PackageDataFile> {
        let mut manifest = vec![];
        let data_re = Regex::new(r"^data/[-a-zA-Z0-9]*(/.*)$").unwrap();
        for (sender, index) in &self.data {
            let file = self.archive.name_for_index(*index).unwrap().unwrap();
            let path = data_re.captures(&file).unwrap().get(1).unwrap().as_str();
            manifest.push(PackageDataFile {
                account: *sender,
                filename: path.to_string(),
            });
        }
        manifest
    }

    pub fn manifest(&self) -> PackageManifest {
        let services = self.manifest_services();
        let data = self.manifest_data();
        let files = self.manifest_files();
        PackageManifest {
            services,
            data,
            files,
        }
    }

    /// The record of the install, the last action of one: what the package
    /// is and the handle of its file ([`PackagedService::handle`]: the IPFS
    /// handle of the bytes this was read from, which is what a package
    /// index states as `ipfs`).
    pub fn commit_install(
        &mut self,
        sender: AccountNumber,
        actions: &mut Vec<Action>,
    ) -> Result<(), anyhow::Error> {
        let manifest = self.manifest();
        let mut manifest_encoder = GzEncoder::new(Vec::new(), flate2::Compression::default());
        std::io::Write::write_all(&mut manifest_encoder, psio::to_ijson(&manifest).as_bytes())?;
        actions.push(packages::Wrapper::pack_from(sender).postinstall(
            self.meta.clone(),
            self.handle,
            manifest_encoder.finish()?.into(),
        ));
        Ok(())
    }

    pub fn create_account(
        &self,
        account: AccountNumber,
        sender: AccountNumber,
        actions: &mut Vec<Action>,
    ) -> Result<(), anyhow::Error> {
        if let Some(preapprove) = preapprove_action(sender, account) {
            actions.push(preapprove)
        }
        actions.push(new_account_owned_action(
            sender,
            self.account_name(account),
            sender,
        ));
        Ok(())
    }

    pub fn install_account_group(
        &mut self,
        actions: &mut Vec<Vec<Action>>,
        mut uploader: &mut Option<&mut StagedUpload>,
        sender: AccountNumber,
        subaccounts: bool,
    ) -> Result<(), anyhow::Error> {
        // service accounts
        for (account, index, info) in &self.services {
            if account.is_subaccount() != subaccounts {
                continue;
            }
            let mut group = vec![];
            self.create_account(*account, sender, &mut group)?;
            let module = read(&mut self.archive.by_index(*index)?)?;
            if let Some(uploader) = &mut uploader {
                // A package holds the module as it was built: its code is
                // the one compressed copy this package keeps of it, and
                // its length is stated.
                let inflated_size = u32::try_from(module.len()).expect("a module is under 4 GiB");
                let code = self.code.of(&module).clone();
                // the hash code is known and staged by: of the compressed bytes
                let code_hash: [u8; 32] = Sha256::digest(&code).into();
                uploader
                    .actions
                    .push(setcode::Wrapper::pack_from(uploader.sender).stageCode(
                        *account,
                        uploader.id.clone(),
                        0,
                        0,
                        inflated_size,
                        code.into(),
                    ));
                let code_sender = crate::code_sender(*account);
                if code_sender != *account {
                    group.push(setcode::Wrapper::pack_from(code_sender).authCode(
                        *account,
                        code_hash.into(),
                        0,
                        0,
                    ));
                }
                group.push(setcode::Wrapper::pack_from(*account).setCodeStaged(
                    uploader.sender,
                    uploader.id.clone(),
                    0,
                    0,
                    code_hash.into(),
                ));
            } else {
                let code = self.code.of(&module).clone();
                group.push(set_code_of(*account, &module, code));
            }
            let flags = translate_flags(&info.flags)?;
            if flags != 0 {
                group.push(setcode::Wrapper::pack().setFlags(*account, flags));
            }
            if let Some(schema) = &info.schema {
                group.push(packages::Wrapper::pack_from(*account).setSchema(schema.clone()))
            }
            actions.push(group);
        }
        // extra accounts
        for account in self.get_accounts() {
            if account.is_subaccount() != subaccounts {
                continue;
            }
            if !self.has_service(*account) {
                let mut group = vec![];
                self.create_account(*account, sender, &mut group)?;
                actions.push(group);
            }
        }
        Ok(())
    }

    pub fn install_accounts(
        &mut self,
        actions: &mut Vec<Vec<Action>>,
        mut uploader: Option<&mut StagedUpload>,
        sender: AccountNumber,
    ) -> Result<(), anyhow::Error> {
        self.install_account_group(actions, &mut uploader, sender, false)?;
        self.install_account_group(actions, &mut uploader, sender, true)
    }

    // TODO: handle recovery from partial install
    /// What installs the package once its accounts and code are in place,
    /// appended to `groups` in order. Every action is a group of its own
    /// but the switch of a site kept in Files, which is one group
    /// (`store_site`).
    pub fn install(
        &mut self,
        groups: &mut Vec<Vec<Action>>,
        uploader: Option<&mut StagedUpload>,
        sender: AccountNumber,
        install_ui: bool,
        compression_level: u32,
        schemas: &SchemaMap,
        packages: &PackageList,
    ) -> Result<(), anyhow::Error> {
        self.install_but_site(
            groups,
            uploader,
            sender,
            install_ui,
            compression_level,
            schemas,
            packages,
            true,
        )
    }

    /// `install`; with `site` false the package's site is NOT stored: the
    /// caller stores it (`store_site`) once every package it installs
    /// with this one is in place (a test chain; see `order_services`).
    pub fn install_but_site(
        &mut self,
        groups: &mut Vec<Vec<Action>>,
        uploader: Option<&mut StagedUpload>,
        sender: AccountNumber,
        install_ui: bool,
        compression_level: u32,
        schemas: &SchemaMap,
        packages: &PackageList,
        site: bool,
    ) -> Result<(), anyhow::Error> {
        let mut uploader = uploader;
        let mut actions = Vec::new();
        if install_ui {
            self.reg_server(&mut actions)?;
            self.store_data(&mut actions, uploader.as_deref_mut(), compression_level)?;
            groups.extend(actions.drain(..).map(|action| vec![action]));
            if site {
                self.store_site(groups, uploader)?;
            }
        }

        self.link(packages, &mut actions)?;

        self.postinstall(schemas, &mut actions)?;
        self.commit_install(sender, &mut actions)?;
        groups.extend(actions.into_iter().map(|action| vec![action]));
        Ok(())
    }

    // Returns accounts that must be defined by either this package or its
    // immediate dependencies. The first group can be any account, the second
    // must be services
    pub fn get_required_accounts(
        &self,
        schemas: &SchemaMap,
    ) -> Result<(Vec<AccountNumber>, Vec<AccountNumber>), anyhow::Error> {
        self.required_accounts(schemas, true)
    }

    /// The services whose packages must be INSTALLED BEFORE this one: what
    /// `get_required_accounts` says, less the file store where it is
    /// needed only to hold this package's site.
    ///
    /// A SITE'S NEED FOR FILES ORDERS ONLY THE SITE STEP. Storing a site is
    /// the last thing an install does to a package, and nothing of the
    /// package waits for it. In a boot every package's site is stored
    /// after every package's code is set and every postinstall has run
    /// (boot.rs); a test chain does the same (tester.rs); on a running
    /// chain the file store is there before any package with a site is
    /// installed (`psibase install` refuses otherwise). So the file store
    /// need not be ordered before the package. If it were, a package that
    /// the file store itself needs (the service that sets code, the common
    /// api, an auth service) could not keep its site in Files: each would
    /// have to be installed before the other. The package still names
    /// `Ipfs` as a dependency (`get_required_accounts`).
    fn order_services(&self, schemas: &SchemaMap) -> Result<Vec<AccountNumber>, anyhow::Error> {
        Ok(self.required_accounts(schemas, false)?.1)
    }

    fn required_accounts(
        &self,
        schemas: &SchemaMap,
        site_step: bool,
    ) -> Result<(Vec<AccountNumber>, Vec<AccountNumber>), anyhow::Error> {
        let mut accounts = vec![];
        let mut services = vec![];

        let local = &self.meta.scope == "local";

        if !self.data.is_empty() {
            if !local {
                services.push(sites::SERVICE);
            } else {
                services.push(x_sites::SERVICE);
            }
        }

        // ONE STORE PER ACCOUNT. `sites` answers before the file store, so
        // a file of an account in `sites` would silently win, with the
        // policy `sites` has for it, over the same account's site in Files.
        if let Some(account) = account_in_both(
            &self.data.iter().map(|(a, _)| *a).collect::<Vec<_>>(),
            &self.site.iter().map(|(a, _)| *a).collect::<Vec<_>>(),
        ) {
            Err(anyhow!(
                "{}: the account {} has files for `sites` (data/) and a site in Files (site/). An account's site is in one of the two.",
                self.meta.name,
                account
            ))?
        }

        // A site kept in Files: the package must depend on the package
        // that defines the file store (`Ipfs`). That does not order the
        // file store before this package (`order_services`).
        if !self.site.is_empty() {
            if local {
                Err(Error::LocalSiteInFiles {
                    package: self.meta.name.clone(),
                })?
            }
            if site_step {
                services.push(ipfs::SERVICE);
            }
        }

        for (_, _, info) in &self.services {
            if let Some(_) = &info.server {
                if !local {
                    services.push(http_server::SERVICE)
                } else {
                    // x-http is always present
                }
            }
        }

        for account in &self.meta.accounts {
            if account.is_subaccount() {
                accounts.push(account.base());
            }
        }

        for act in &self.postinstall {
            act.get_required_accounts(&mut accounts, &mut services, schemas)?;
        }

        accounts.sort_unstable_by(|a, b| a.value.cmp(&b.value));
        accounts.dedup();

        services.sort_unstable_by(|a, b| a.value.cmp(&b.value));
        services.dedup();

        Ok((accounts, services))
    }

    // Gets schemas for services in this package.
    // Removes the accounts found from accounts.
    pub fn get_schemas(
        &self,
        accounts: &mut HashSet<AccountNumber>,
        schemas: &mut SchemaMap,
    ) -> Result<(), anyhow::Error> {
        for (account, _, info) in &self.services {
            if accounts.remove(account) {
                schemas.insert(
                    *account,
                    info.schema
                        .clone()
                        .ok_or_else(|| Error::MissingSchema { service: *account })?
                        .into(),
                );
            }
        }
        Ok(())
    }

    pub fn get_all_schemas(&self, schemas: &mut SchemaMap) {
        for (account, _, info) in &self.services {
            if !schemas.contains_key(account) {
                if let Some(schema) = info.schema.clone() {
                    schemas.insert(*account, schema.into());
                }
            }
        }
    }

    pub async fn load_schemas<F: SchemaFetcher>(
        &self,
        fetcher: &F,
        schemas: &mut SchemaMap,
    ) -> Result<(), anyhow::Error> {
        self.get_all_schemas(schemas);
        for act in self.postinstall.iter().chain(&self.postboot) {
            act.load_schemas(fetcher, schemas).await?
        }
        Ok(())
    }

    // Returns services in this package that should have
    // dependencies linked using dyn-ld
    fn linked_services(&self) -> Vec<AccountNumber> {
        let mut visited = HashSet::new();
        let mut services = Vec::new();

        for (service, _, _) in &self.services {
            if visited.insert(*service) {
                services.push(*service)
            }
        }
        for (service, _) in self.data.iter().chain(&self.site) {
            if visited.insert(*service) {
                services.push(*service)
            }
        }
        services
    }

    // packages must contain
    // - all packages being installed
    // - installed packages that are not being updated, and that
    //   the packages being installed depend on
    pub fn link<A: ActionSink>(
        &self,
        packages: &PackageList,
        actions: &mut A,
    ) -> Result<(), anyhow::Error> {
        let mut visited_imports = HashMap::new();
        let mut imports = Vec::new();
        for export in &self.meta.exports {
            imports.push(dyn_ld::DynDep {
                name: export.name.clone(),
                service: export.service.clone(),
            });
        }
        for dep in &self.meta.depends {
            let Some((meta, _)) = packages.get_by_ref(dep)? else {
                Err(anyhow!(
                    "Package list does not contain {}-{}",
                    dep.name,
                    dep.version
                ))?
            };
            for export in &meta.exports {
                if let Some(old) = visited_imports.insert(&export.name, export.service) {
                    if old != export.service {
                        Err(anyhow!("Ambiguous import for {}", export.name))?
                    }
                } else {
                    imports.push(dyn_ld::DynDep {
                        name: export.name.clone(),
                        service: export.service.clone(),
                    })
                }
            }
        }

        for service in self.linked_services() {
            actions.push_action(
                dyn_ld::Wrapper::pack_from(service).link(self.meta.name.clone(), imports.clone()),
            )?
        }
        Ok(())
    }

    #[cfg(not(target_family = "wasm"))]
    pub async fn install_local(
        &mut self,
        base_url: &reqwest::Url,
        client: &mut reqwest::Client,
        _compression_level: u32,
    ) -> Result<(), anyhow::Error> {
        for (account, index, info) in &self.services {
            if let Some(server) = &info.server {
                crate::as_text(
                    client
                        .post(x_http::SERVICE.url(base_url)?.join("/register_server")?)
                        .body(psio::to_ijson(&x_http::RegisterServerRequest {
                            service: *account,
                            server: *server,
                        }))
                        .header("Content-Type", "application/json"),
                )
                .await?;
            }
            crate::as_text(
                client
                    .put(x_admin::SERVICE.url(base_url)?.join(&format!(
                        "/services/{}{}",
                        account,
                        translate_local_flags(&info.flags)?
                    ))?)
                    .body(read(&mut self.archive.by_index(*index)?)?)
                    .header("Content-Type", "application/wasm"),
            )
            .await?;
        }

        let data_re = Regex::new(r"^data/[-a-zA-Z0-9]*(/.*)$")?;
        for (sender, index) in &self.data {
            let mut file = self.archive.by_index(*index)?;
            let file_name = file.name()?.to_string();
            let path = data_re
                .captures(&file_name)
                .unwrap()
                .get(1)
                .unwrap()
                .as_str();

            if let Some(t) = mime_guess::from_path(path).first() {
                let content = read(&mut file)?;
                // Don't encode the content, for now, because XSites doesn't
                // implement decoding.
                // let (content, content_encoding) =
                //    compress_content(&content, t.essence_str(), compression_level);
                let builder = client
                    .put(sender.url(base_url)?.join(path)?)
                    .header("Content-Type", t.essence_str().to_string())
                    .body(content);
                // if let Some(content_encoding) = content_encoding {
                //     builder = builder.header("Content-Encoding", content_encoding)
                // }
                crate::as_text(builder).await?;
            } else {
                Err(Error::UnknownFileType {
                    path: file.name()?.to_string(),
                })?
            }
        }
        Ok(())
    }
}

impl<R: Read + Seek> PackagedService<R> {
    pub fn services(&mut self) -> impl Iterator<Item = (&AccountNumber, &ServiceInfo, Vec<u8>)> {
        let archive = &mut self.archive;
        self.services.iter().map(|(account, index, info)| {
            let mut file = archive.by_index(*index).unwrap();
            (account, info, read(&mut file).unwrap())
        })
    }
    pub fn data(&mut self) -> impl Iterator<Item = (&AccountNumber, String, Vec<u8>)> {
        let archive = &mut self.archive;
        let data_re = Regex::new(r"^data/[-a-zA-Z0-9]*(/.*)$").unwrap();
        self.data.iter().map(move |(account, index)| {
            let mut file = archive.by_index(*index).unwrap();
            let file_name = file.name().unwrap().to_string();
            let path = data_re
                .captures(&file_name)
                .unwrap()
                .get(1)
                .unwrap()
                .as_str();
            (account, path.to_string(), read(&mut file).unwrap())
        })
    }
}

pub fn get_schemas<T: Read + Seek>(packages: &[PackagedService<T>]) -> SchemaMap {
    let mut schemas = HashMap::new();
    for package in &packages[..] {
        package.get_all_schemas(&mut schemas)
    }
    schemas
}

pub trait ActionGroup {
    fn append_to_tx(self, trx_actions: &mut Vec<Action>, size: &mut usize);
}

impl ActionGroup for Action {
    fn append_to_tx(self, trx_actions: &mut Vec<Action>, size: &mut usize) {
        *size += self.rawData.len();
        trx_actions.push(self);
    }
}

impl ActionGroup for Vec<Action> {
    fn append_to_tx(self, trx_actions: &mut Vec<Action>, size: &mut usize) {
        for act in self {
            act.append_to_tx(trx_actions, size);
        }
    }
}

pub trait ActionSink {
    fn push_action<T: ActionGroup>(&mut self, act: T) -> Result<(), anyhow::Error>;
}

impl ActionSink for Vec<Action> {
    fn push_action<T: ActionGroup>(&mut self, act: T) -> Result<(), anyhow::Error> {
        let mut size = 0;
        act.append_to_tx(self, &mut size);
        Ok(())
    }
}

/// Groups: what is pushed as one stays one group, which whoever sends the
/// groups does not split across transactions.
impl ActionSink for Vec<Vec<Action>> {
    fn push_action<T: ActionGroup>(&mut self, act: T) -> Result<(), anyhow::Error> {
        let (mut group, mut size) = (Vec::new(), 0);
        act.append_to_tx(&mut group, &mut size);
        self.push(group);
        Ok(())
    }
}

pub struct StagedUpload {
    pub id: u64,
    pub sender: AccountNumber,
    /// Uploads that depend on nothing: they may be sent in any number of
    /// transactions, in any order, at once.
    pub actions: Vec<Action>,
    /// Uploads that name what `actions` stored, and each other: the file
    /// trees and folders of a site kept in Files. Sent IN ORDER, after
    /// every transaction of `actions` was applied and before the
    /// transactions that install the packages.
    pub structure: Vec<Action>,
    file_index: u32,
}

impl StagedUpload {
    pub fn new(id: u64, sender: AccountNumber) -> Self {
        StagedUpload {
            id,
            sender,
            actions: Vec::new(),
            structure: Vec::new(),
            file_index: 0,
        }
    }
    fn next_file_index(&mut self) -> u32 {
        let result = self.file_index;
        self.file_index += 1;
        result
    }
}

impl PackageManifest {
    // This removes every part of self that is not overwritten by other
    pub fn upgrade<T: ActionSink>(
        &self,
        other: PackageManifest,
        package_name: &str,
        out: &mut T,
    ) -> Result<(), anyhow::Error> {
        let new_linked_services = other.linked_services_set();
        // A site kept in Files is replaced whole by the new package's
        // switch. It is taken down only where the new package has none
        // for that account: its entry, its path and the store's follow,
        // pushed as one group.
        let new_sites = other.site_accounts();
        for account in self.site_accounts() {
            if !new_sites.contains(&account) {
                out.push_action(remove_site_actions(account))?;
            }
        }
        let new_files: HashSet<_> = other.data.into_iter().collect();
        for file in &self.data {
            if !new_files.contains(file) {
                out.push_action(
                    sites::Wrapper::pack_from(file.account).remove(file.filename.clone().into()),
                )?;
            }
        }
        for (service, info) in &self.services {
            let other_info = other.services.get(service);
            if info.server.is_some() && other_info.map_or(true, |i| i.server.is_none()) {
                out.push_action(reg_server(*service, sites::SERVICE))?;
            }
            if !info.flags.is_empty() && other_info.map_or(true, |i| i.flags.is_empty()) {
                out.push_action(setcode::Wrapper::pack().setFlags(*service, 0))?;
            }
            if other_info.is_none() {
                out.push_action(remove_code_action(*service))?;
            }
        }
        for service in self.linked_services(new_linked_services) {
            out.push_action(dyn_ld::Wrapper::pack_from(service).unlink(package_name.to_string()))?;
        }
        Ok(())
    }
    pub fn remove<T: ActionSink>(
        &self,
        package_name: &str,
        out: &mut T,
    ) -> Result<(), anyhow::Error> {
        for file in &self.data {
            out.push_action(
                sites::Wrapper::pack_from(file.account).remove(file.filename.clone().into()),
            )?;
        }
        // (a site is taken down by three actions, pushed as one group)
        for account in self.site_accounts() {
            out.push_action(remove_site_actions(account))?;
        }
        for (service, info) in &self.services {
            if info.server.is_some() {
                out.push_action(reg_server(*service, sites::SERVICE))?;
            }
            if !info.flags.is_empty() {
                out.push_action(setcode::Wrapper::pack().setFlags(*service, 0))?;
            }
            out.push_action(remove_code_action(*service))?;
        }
        for service in self.linked_services(HashSet::new()) {
            out.push_action(dyn_ld::Wrapper::pack_from(service).unlink(package_name.to_string()))?;
        }
        Ok(())
    }
    /// The accounts whose site the package keeps in Files, each once, in
    /// the order of the manifest.
    pub fn site_accounts(&self) -> Vec<AccountNumber> {
        let mut out = Vec::new();
        for file in self.files.iter().flatten() {
            if !out.contains(&file.account) {
                out.push(file.account);
            }
        }
        out
    }
    fn linked_services_set(&self) -> HashSet<AccountNumber> {
        let mut visited = HashSet::new();
        for file in self.data.iter().chain(self.files.iter().flatten()) {
            visited.insert(file.account);
        }
        for (service, _) in &self.services {
            visited.insert(*service);
        }
        visited
    }
    fn linked_services(&self, mut visited: HashSet<AccountNumber>) -> Vec<AccountNumber> {
        let mut services = Vec::new();
        for file in self.data.iter().chain(self.files.iter().flatten()) {
            if visited.insert(file.account) {
                services.push(file.account)
            }
        }
        for (service, _) in &self.services {
            if visited.insert(*service) {
                services.push(*service)
            }
        }
        services
    }
}

/// The actions that install one package (`old`: the manifest and name of
/// the version it replaces), in the groups a transaction must not split.
///
/// A package that keeps a site in Files is ONE group: the removal of what
/// the old version had and the new one has not, each service's account,
/// code, flags and schema, the switch of the site (its path, the app's
/// code entry and the file store's follow: `SitePlan::switch_actions`),
/// the postinstall actions and the record of the install. So its pages
/// and its code change in one transaction, and a reader of any block sees
/// the old pages with the old code or the new pages with the new code.
/// What the site is made of is uploaded before, through `uploader`, and
/// is inert until that transaction names it.
///
/// Any other package is grouped as it always was, an account with its
/// code a group and every other action one of its own, but for two
/// groups no transaction may split: the switch of a site (a package
/// installed without an uploader has its site's content among these
/// actions, and only the switch is held together), and the three actions
/// that take down a site the new version no longer has.
pub fn package_actions<R: Read + Seek>(
    package: &mut PackagedService<R>,
    old: Option<(&PackageManifest, &str)>,
    mut uploader: Option<&mut StagedUpload>,
    sender: AccountNumber,
    compression_level: u32,
    schemas: &SchemaMap,
    packages: &PackageList,
) -> Result<Vec<Vec<Action>>, anyhow::Error> {
    // Without an uploader the site's content is among these actions (a
    // test chain installing in place): megabytes, which are not forced
    // into one transaction.
    let one_group = package.has_site() && uploader.is_some();
    let mut groups: Vec<Vec<Action>> = Vec::new();
    if let Some((manifest, name)) = old {
        manifest.upgrade(package.manifest(), name, &mut groups)?;
    }
    package.install_accounts(&mut groups, uploader.as_deref_mut(), sender)?;
    package.install(
        &mut groups,
        uploader,
        sender,
        true,
        compression_level,
        schemas,
        packages,
    )?;
    if one_group {
        groups = vec![groups.into_iter().flatten().collect()];
    }
    Ok(groups)
}

#[cfg(not(target_family = "wasm"))]
impl PackageManifest {
    // This removes every part of self that is not overwritten by other
    pub async fn upgrade_local(
        &self,
        base_url: &reqwest::Url,
        client: &mut reqwest::Client,
        other: PackageManifest,
    ) -> Result<(), anyhow::Error> {
        let new_files: HashSet<_> = other.data.into_iter().collect();
        for file in &self.data {
            if !new_files.contains(file) {
                crate::as_text(client.delete(file.account.url(base_url)?.join(&file.filename)?))
                    .await?;
            }
        }
        for (service, _info) in &self.services {
            let other_info = other.services.get(service);
            if other_info.is_none() {
                crate::as_text(
                    client.delete(
                        x_admin::SERVICE
                            .url(base_url)?
                            .join(&format!("/services/{}", service))?,
                    ),
                )
                .await?;
            }
        }
        Ok(())
    }
    pub async fn remove_local(
        &self,
        base_url: &reqwest::Url,
        client: &mut reqwest::Client,
    ) -> Result<(), anyhow::Error> {
        for file in &self.data {
            crate::as_text(client.delete(file.account.url(base_url)?.join(&file.filename)?))
                .await?;
        }
        for (service, _info) in &self.services {
            crate::as_text(
                client.delete(
                    x_admin::SERVICE
                        .url(base_url)?
                        .join(&format!("/services/{}", service))?,
                ),
            )
            .await?;
        }
        Ok(())
    }
}

// Two packages shall not create the same service or data file
// Services used in any way during installation must be part of the package or
// its direct dependencies
//
// AT BOOT ONLY (boot.rs). `psibase install` does not call this: there, "a
// site in Files names the package Ipfs" is not checked (the chain must have
// the file store), and "one account, one store" is met where the packages
// of the run are ordered (required_accounts, through order_services).
pub fn validate_dependencies<T: Read + Seek>(
    packages: &mut [PackagedService<T>],
    schemas: &SchemaMap,
) -> Result<(), anyhow::Error> {
    let mut accounts: HashMap<AccountNumber, HashSet<String>> = HashMap::new();
    let mut services: HashMap<AccountNumber, String> = HashMap::new();
    let mut files: HashMap<PackageDataFile, String> = HashMap::new();
    for p in &mut packages[..] {
        for account in p.get_accounts() {
            accounts
                .entry(*account)
                .or_insert_with(|| HashSet::new())
                .insert(p.meta.name.clone());
        }
        for (account, _, _) in &p.services {
            match services.entry(*account) {
                hash_map::Entry::Occupied(entry) => Err(Error::ServiceConflict {
                    name: *account,
                    old: entry.get().to_string(),
                    new: p.meta.name.clone(),
                })?,
                hash_map::Entry::Vacant(entry) => entry.insert(p.meta.name.clone()),
            };
        }
        for file in p.manifest_data() {
            match files.entry(file) {
                hash_map::Entry::Occupied(entry) => Err(Error::FileConflict {
                    name: entry.key().account,
                    filename: entry.key().filename.to_string(),
                    old: entry.get().to_string(),
                    new: p.meta.name.clone(),
                })?,
                hash_map::Entry::Vacant(entry) => entry.insert(p.meta.name.clone()),
            };
        }
    }
    for p in &mut packages[..] {
        let (required_accounts, required_services) = p.get_required_accounts(schemas)?;
        for account in required_accounts {
            if let Some(packages) = accounts.get(&account) {
                if !packages.contains(&p.meta.name)
                    && !p
                        .meta
                        .depends
                        .iter()
                        .any(|dep| packages.contains(&dep.name))
                {
                    Err(Error::MissingDepPackage {
                        name: p.meta.name.clone(),
                        dep: packages.iter().next().unwrap().clone(),
                    })?;
                }
            } else {
                Err(Error::MissingDepAccount {
                    name: account,
                    package: p.meta.name.clone(),
                })?
            }
        }
        for account in required_services {
            if let Some(package) = services.get(&account) {
                if &p.meta.name != package && !p.meta.depends.iter().any(|dep| &dep.name == package)
                {
                    Err(Error::MissingDepPackage {
                        name: p.meta.name.clone(),
                        dep: package.clone(),
                    })?;
                }
            } else {
                Err(Error::MissingDepAccount {
                    name: account,
                    package: p.meta.name.clone(),
                })?
            }
        }
    }
    Ok(())
}

pub enum PackageOpFull<R: Read + Seek> {
    Install(PackagedService<R>),
    Replace(Meta, PackagedService<R>),
    Remove(Meta),
}

impl<R: Read + Seek> PackageOpFull<R> {
    pub fn name(&self) -> &str {
        match self {
            PackageOpFull::Install(package) | PackageOpFull::Replace(_, package) => package.name(),
            PackageOpFull::Remove(meta) => &meta.name,
        }
    }
    pub fn old(&self) -> Option<&Meta> {
        match self {
            PackageOpFull::Install(_) => None,
            PackageOpFull::Replace(meta, _) | PackageOpFull::Remove(meta) => Some(meta),
        }
    }
    pub fn new(&mut self) -> Option<&mut PackagedService<R>> {
        match self {
            PackageOpFull::Install(package) | PackageOpFull::Replace(_, package) => Some(package),
            PackageOpFull::Remove(_) => None,
        }
    }
}

pub async fn fetch_all_schemas<R: Read + Seek, F: SchemaFetcher>(
    packages: &Vec<PackageOpFull<R>>,
    fetcher: &F,
    schemas: &mut SchemaMap,
) -> Result<(), anyhow::Error> {
    for op in packages {
        match op {
            PackageOpFull::Install(package) | PackageOpFull::Replace(_, package) => {
                package.get_all_schemas(schemas)
            }
            _ => {}
        }
    }
    for op in packages {
        match op {
            PackageOpFull::Install(package) | PackageOpFull::Replace(_, package) => {
                package.load_schemas(fetcher, schemas).await?
            }
            _ => {}
        }
    }
    Ok(())
}

pub async fn fetch_packages<R: PackageRegistry + ?Sized, F: SchemaFetcher>(
    reg: &R,
    ops: Vec<PackageOp>,
    existing: &PackageList,
    fetcher: &F,
    schemas: &mut SchemaMap,
    essential_services: &EssentialServices,
) -> Result<Vec<PackageOpFull<R::R>>, anyhow::Error> {
    let mut result = Vec::with_capacity(ops.len());
    for op in ops {
        result.push(match op {
            PackageOp::Install(info) => PackageOpFull::Install(reg.get_by_info(&info).await?),
            PackageOp::Replace(meta, info) => {
                PackageOpFull::Replace(meta, reg.get_by_info(&info).await?)
            }
            PackageOp::Remove(meta) => PackageOpFull::Remove(meta),
        })
    }
    fetch_all_schemas(&result, fetcher, schemas).await?;
    sort_package_ops(&mut result, existing, schemas, essential_services)?;
    Ok(result)
}

// Finds all packages reachable from package in deps.
// Packages that should not be considered should be excluded from deps.
fn get_transitive_services<'a>(
    package: &'a str,
    deps: &'a HashMap<String, Vec<&'a PackageRef>>,
    visited: &mut HashSet<&'a str>,
    out: &mut Vec<String>,
) -> Result<(), anyhow::Error> {
    if let Some(children) = deps.get(package) {
        if visited.insert(package) {
            out.push(package.to_string());
            for dep in children {
                get_transitive_services(&dep.name, deps, visited, out)?;
            }
        }
    }
    Ok(())
}

/// An account that is in both lists, if any.
fn account_in_both(data: &[AccountNumber], site: &[AccountNumber]) -> Option<AccountNumber> {
    data.iter().find(|a| site.contains(a)).copied()
}

/// The first key of a site's `_csp-paths` (JSON: path -> policy) that
/// names nothing of the site, if any. A key that ends with `/` names a
/// subtree: some file must be under it. Any other key names a file (as it
/// is carried: `<name>` or `<name>.br`) or a folder with an index.html.
/// A file that is not such JSON is left to the file store, which closes
/// the site for it.
pub fn csp_path_naming_nothing(paths: &[u8], files: &[&str]) -> Option<String> {
    let keys: serde_json::Map<String, serde_json::Value> = serde_json::from_slice(paths).ok()?;
    let has = |name: &str| {
        files
            .iter()
            .any(|f| *f == name || f.strip_suffix(".br") == Some(name))
    };
    keys.keys()
        .find(|key| {
            if key.ends_with('/') {
                !files.iter().any(|f| f.starts_with(key.as_str()))
            } else {
                !has(key) && !has(&format!("{key}/index.html"))
            }
        })
        .cloned()
}

/// Why the node would use NOTHING of a site's `_routes` (the paths of a
/// single-page site that are its app's to route whatever their ending:
/// packages/user/Ipfs/SITES.md, "Settings"), if it would not: over 4096
/// bytes, more than 32 prefixes, or the first line that is no prefix,
/// with its number. None: the file is good, and the node uses every line
/// of it. THE VERDICT IS THE NODE'S OWN READER'S
/// (`files_format::site_routes::read`, the very source the store's query
/// service is built from): the file is used whole or not at all there, so
/// what this accepts is exactly what the node uses.
pub fn routes_not_used(routes: &[u8]) -> Option<String> {
    crate::files_format::site_routes::read(routes)
        .err()
        .map(|fault| fault.to_string())
}

/// For every package that is on the chain already, is not part of this
/// run, and is one the file store's package needs: its record's edge to
/// the file store is dropped (see where this is called).
fn free_installed_from_files(
    service_deps: &mut HashMap<String, Vec<&PackageRef>>,
    needed_by_files: &HashSet<String>,
    files: &str,
    updated: &HashSet<&str>,
) {
    for name in needed_by_files {
        if name != files && !updated.contains(name.as_str()) {
            if let Some(deps) = service_deps.get_mut(name) {
                deps.retain(|dep| dep.name != files);
            }
        }
    }
}

/// The packages `root` needs: everything reachable from its dependencies
/// (not `root` itself, unless it is in a cycle of them).
fn packages_needed_by(root: &str, depends: &HashMap<String, Vec<String>>) -> HashSet<String> {
    let mut found = HashSet::new();
    let mut todo: Vec<&str> = depends
        .get(root)
        .into_iter()
        .flatten()
        .map(|s| s.as_str())
        .collect();
    while let Some(name) = todo.pop() {
        if found.insert(name.to_string()) {
            todo.extend(depends.get(name).into_iter().flatten().map(|s| s.as_str()));
        }
    }
    found
}

#[cfg(test)]
mod order_tests {
    use super::*;

    fn deps(list: &[(&str, &[&str])]) -> HashMap<String, Vec<String>> {
        list.iter()
            .map(|(name, d)| (name.to_string(), d.iter().map(|s| s.to_string()).collect()))
            .collect()
    }

    // The edge "after the file store" is dropped only for packages the file
    // store needs: SetCode and AuthNone here, never Relay or Home.
    #[test]
    fn only_what_the_file_store_needs_is_freed_from_waiting_for_it() {
        let d = deps(&[
            ("Ipfs", &["SetCode", "Transact"]),
            ("SetCode", &["Ipfs", "CommonApi"]),
            ("Transact", &["AuthNone"]),
            ("AuthNone", &["Ipfs"]),
            ("CommonApi", &["Ipfs"]),
            ("Relay", &["Ipfs", "Transact"]),
            ("Home", &["Ipfs"]),
        ]);
        let needed = packages_needed_by("Ipfs", &d);
        for name in ["SetCode", "Transact", "AuthNone", "CommonApi"] {
            assert!(needed.contains(name), "{name}");
        }
        for name in ["Relay", "Home", "Unknown"] {
            assert!(!needed.contains(name), "{name}");
        }
        // The file store is in the list only because what it needs names it back.
        assert!(needed.contains("Ipfs"));
        assert!(packages_needed_by("Home", &d).contains("AuthNone"));
        assert!(packages_needed_by("Nothing", &d).is_empty());
    }

    /// A package as the installer reads it: `files` are the archive's
    /// entries besides meta.json (`service/<account>.wasm`,
    /// `data/<account>/…`, `site/<account>/…`).
    fn packaged(
        name: &str,
        depends: &[&str],
        accounts: &[&str],
        files: &[&str],
    ) -> PackagedService<std::io::Cursor<Vec<u8>>> {
        packaged_with(name, depends, accounts, &[], files)
    }

    /// The same, with `services`: the accounts the package says it
    /// carries code for.
    fn packaged_with(
        name: &str,
        depends: &[&str],
        accounts: &[&str],
        services: &[&str],
        files: &[&str],
    ) -> PackagedService<std::io::Cursor<Vec<u8>>> {
        use std::io::Write;
        let accounts: Vec<AccountNumber> = accounts
            .iter()
            .map(|a| AccountNumber::from_str(a).unwrap())
            .collect();
        let meta = Meta {
            name: name.to_string(),
            version: "1.0.0".to_string(),
            scope: "network".to_string(),
            description: name.to_string(),
            depends: depends
                .iter()
                .map(|d| PackageRef {
                    name: d.to_string(),
                    version: "*".to_string(),
                })
                .collect(),
            accounts: accounts.clone(),
            services: services
                .iter()
                .map(|a| AccountNumber::from_str(a).unwrap())
                .collect(),
            exports: Vec::new(),
        };
        let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        out.start_file("meta.json", options).unwrap();
        out.write_all(psio::to_ijson(&meta).as_bytes()).unwrap();
        for file in files {
            out.start_file(*file, options).unwrap();
            out.write_all(b"x").unwrap();
        }
        PackagedService::new(std::io::Cursor::new(out.finish().unwrap().into_inner())).unwrap()
    }

    fn checked(
        packages: Vec<PackagedService<std::io::Cursor<Vec<u8>>>>,
    ) -> Result<(), anyhow::Error> {
        let mut packages = packages;
        validate_dependencies(&mut packages, &SchemaMap::new())
    }

    fn the_two_stores() -> Vec<PackagedService<std::io::Cursor<Vec<u8>>>> {
        vec![
            packaged("Sites", &[], &["sites"], &["service/sites.wasm"]),
            // The file store keeps its own site in its own files and
            // cannot name itself as a dependency.
            packaged(
                "Ipfs",
                &[],
                &["ipfs"],
                &["service/ipfs.wasm", "site/ipfs/index.html"],
            ),
        ]
    }

    // THROUGH THE INSTALLER (the check every boot runs): an account's
    // site is in one of the two stores, never both.
    #[test]
    fn a_package_with_one_accounts_files_for_both_stores_is_refused() {
        let with = |files: &[&str]| {
            let mut all = the_two_stores();
            all.push(packaged(
                "App",
                &["Sites", "Ipfs"],
                &["app", "other"],
                files,
            ));
            checked(all)
        };
        // One account in each store: fine.
        with(&["data/other/index.html", "site/app/index.html"]).unwrap();
        with(&["data/app/index.html", "data/app/a.js"]).unwrap();
        with(&["site/app/index.html", "site/other/index.html"]).unwrap();
        // The same account in both.
        let error = with(&[
            "data/other/index.html",
            "data/app/a.js",
            "site/app/index.html",
        ])
        .unwrap_err()
        .to_string();
        assert!(
            error.contains("App: the account app has files for `sites`"),
            "{error}"
        );

        // `psibase install` does not run that check (it is the boot's); it
        // orders the packages of the run, and the rule is met there too.
        let ordered = |files: &[&str]| {
            let mut all = the_two_stores();
            all.push(packaged(
                "App",
                &["Sites", "Ipfs"],
                &["app", "other"],
                files,
            ));
            let ops = all.into_iter().map(PackageOpFull::Install).collect();
            build_package_order_graph(&ops, &PackageList::new(), &SchemaMap::new()).map(|_| ())
        };
        ordered(&["data/other/index.html", "site/app/index.html"]).unwrap();
        let error = ordered(&["data/app/a.js", "site/app/index.html"])
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("App: the account app has files for `sites`"),
            "{error}"
        );
    }

    // A KEY TYPE'S STORE LISTING IS NOT ONE OF THE PACKAGES INSTALLED FIRST.
    // The verify service's package is (every verifier installed is in the
    // genesis block). A second package with the same account and no code
    // (VerifyP384Listing: the account's site and a script) was taken
    // first too, by its account, and brought the store and the file store
    // ahead of the required services: the genesis of DevDefault no longer
    // fitted the request a node takes (413).
    //
    // FAULT: `takes_first` asked of the accounts alone: KeyListing comes
    // before Core here.
    #[test]
    fn a_package_with_files_for_a_verifiers_account_and_no_code_is_not_installed_first() {
        let verifier = crate::KEY_TYPES
            .into_iter()
            .flat_map(|t| t.allowed_verifiers().iter().copied())
            .next()
            .unwrap()
            .to_string();
        let code = format!("service/{verifier}.wasm");
        let file = format!("site/{verifier}/signer.wasm");
        let mut all = vec![
            // (First in the list: the packages are walked in this order.)
            packaged(
                "KeyListing",
                &["KeyType", "Store", "Ipfs"],
                &[&verifier],
                &[&file],
            ),
            packaged_with(
                "Store",
                &["Ipfs"],
                &["appstore"],
                &["appstore"],
                &["service/appstore.wasm"],
            ),
        ];
        all.append(&mut the_two_stores());
        all.push(packaged_with(
            "KeyType",
            &[],
            &[&verifier],
            &[&verifier],
            &[&code],
        ));
        all.push(packaged_with(
            "Core",
            &[],
            &["transact", "producers", "setcode"],
            &["transact", "producers", "setcode"],
            &[
                "service/transact.wasm",
                "service/producers.wasm",
                "service/setcode.wasm",
            ],
        ));
        let names: Vec<String> = all.iter().map(|p| p.name().to_string()).collect();
        let ops = all.into_iter().map(PackageOpFull::Install).collect();
        let order = get_package_order(
            &ops,
            &PackageList::new(),
            &SchemaMap::new(),
            &EssentialServices::with_key(&None),
        )
        .unwrap();
        let at = |name: &str| order[names.iter().position(|n| n == name).unwrap()];
        let first = at("Core").max(at("KeyType"));
        for later in ["KeyListing", "Store", "Ipfs", "Sites"] {
            assert!(
                first < at(later),
                "{later} is installed before a required service or a verifier: {:?}",
                names
                    .iter()
                    .map(|n| (n.as_str(), at(n)))
                    .collect::<Vec<_>>()
            );
        }
    }

    // THROUGH THE INSTALLER: a site kept in Files needs the package that
    // carries the file store; that package itself does not.
    #[test]
    fn a_site_in_files_needs_the_file_store_named_which_the_file_store_itself_does_not() {
        // The file store alone, with its own site.
        checked(the_two_stores()).unwrap();
        let with = |depends: &[&str]| {
            let mut all = the_two_stores();
            all.push(packaged("App", depends, &["app"], &["site/app/index.html"]));
            checked(all)
        };
        with(&["Ipfs"]).unwrap();
        let error = with(&["Sites"]).unwrap_err().to_string();
        assert_eq!(error, "The package App uses Ipfs but does not depend on it");
        // No file store in the set at all.
        let error = checked(vec![packaged(
            "App",
            &[],
            &["app"],
            &["site/app/index.html"],
        )])
        .unwrap_err()
        .to_string();
        assert_eq!(
            error,
            "The account ipfs required by App is not defined by any package"
        );
    }

    // A chain that was upgraded: SetCode and AuthNone are installed with
    // their sites in Files, so the chain's record of each names Ipfs, and
    // Ipfs needs both. Installing Ipfs again must not have to wait for
    // itself ("Cycle in install dependencies for Ipfs"); Relay, which the
    // file store does not need, still waits for it.
    #[test]
    fn the_file_store_can_be_installed_again_on_a_chain_whose_packages_keep_sites_in_it() {
        let r = |name: &str| PackageRef {
            name: name.to_string(),
            version: "*".to_string(),
        };
        let refs = [
            r("Ipfs"),
            r("SetCode"),
            r("AuthNone"),
            r("Accounts"),
            r("Relay"),
        ];
        let (ipfs, setcode, authnone, accounts) = (&refs[0], &refs[1], &refs[2], &refs[3]);
        let graph = || -> HashMap<String, Vec<&PackageRef>> {
            HashMap::from([
                ("Ipfs".to_string(), vec![setcode, accounts]),
                ("SetCode".to_string(), vec![authnone, ipfs]),
                ("AuthNone".to_string(), vec![ipfs]),
                ("Accounts".to_string(), vec![]),
                ("Relay".to_string(), vec![ipfs]),
            ])
        };
        let reached = |deps: &HashMap<String, Vec<&PackageRef>>, from: &str| {
            let (mut visited, mut out) = (HashSet::new(), Vec::new());
            for dep in &deps[from] {
                get_transitive_services(&dep.name, deps, &mut visited, &mut out).unwrap();
            }
            out
        };
        // As it was: what Ipfs needs reaches Ipfs itself.
        assert!(reached(&graph(), "Ipfs").contains(&"Ipfs".to_string()));

        let names: HashMap<String, Vec<String>> = graph()
            .iter()
            .map(|(k, v)| (k.clone(), v.iter().map(|d| d.name.clone()).collect()))
            .collect();
        let needed = packages_needed_by("Ipfs", &names);
        // Only Ipfs is part of the run.
        let updated: HashSet<&str> = ["Ipfs"].into_iter().collect();
        let mut deps = graph();
        free_installed_from_files(&mut deps, &needed, "Ipfs", &updated);
        assert!(
            !reached(&deps, "Ipfs").contains(&"Ipfs".to_string()),
            "no cycle"
        );
        assert!(
            reached(&deps, "Ipfs").contains(&"AuthNone".to_string()),
            "what it needs is still reached"
        );
        assert_eq!(
            deps["Relay"].len(),
            1,
            "a package the file store does not need keeps waiting for it"
        );
        assert_eq!(
            deps["Ipfs"].len(),
            2,
            "the file store's own needs are untouched"
        );

        // A package that IS part of the run is not this function's: its
        // edge is decided where its site is known.
        let updated: HashSet<&str> = ["Ipfs", "SetCode"].into_iter().collect();
        let mut deps = graph();
        free_installed_from_files(&mut deps, &needed, "Ipfs", &updated);
        assert_eq!(deps["SetCode"].len(), 2);
        assert_eq!(deps["AuthNone"].len(), 0);
    }

    #[test]
    fn rows_in_sites_that_no_manifest_lists_are_found_and_a_move_is_refused_where_it_cannot_be_asked(
    ) {
        let a = "alice".parse::<AccountNumber>().unwrap();
        let b = "bob".parse::<AccountNumber>().unwrap();
        let file = |account, name: &str| PackageDataFile {
            account,
            filename: name.to_string(),
        };
        let old = PackageManifest {
            services: Default::default(),
            data: vec![
                file(a, "/index.html"),
                file(a, "/app.js"),
                file(b, "/hand.html"),
            ],
            files: None,
        };
        let on_chain = vec![
            "/app.js".to_string(),
            "/hand.html".to_string(),
            "/index.html".to_string(),
        ];
        // What the old package listed for the account is removed by the upgrade:
        // only the rest is left to win.
        assert_eq!(
            sites_rows_kept(a, &on_chain, Some(&old)),
            vec!["/hand.html".to_string()]
        );
        // Another account's row of the same name is not this account's.
        assert_eq!(
            sites_rows_kept(b, &on_chain[..1], Some(&old)),
            vec!["/app.js".to_string()]
        );
        // A first install removes nothing.
        assert_eq!(sites_rows_kept(a, &on_chain, None), on_chain);
        assert!(sites_rows_kept(a, &[], Some(&old)).is_empty());

        // The site of alice moves to Files, bob's stays in `sites`.
        let moved = PackageManifest {
            services: Default::default(),
            data: vec![file(b, "/hand.html")],
            files: Some(vec![file(a, "/index.html")]),
        };
        let words = site_move_refused("Demo", &old, &moved).unwrap();
        assert!(words.contains("alice") && !words.contains("bob"), "{words}");
        assert!(
            words.contains("psibase install --reinstall HttpServer Ipfs"),
            "{words}"
        );
        assert!(words.contains("Nothing was changed"), "{words}");
        // Nothing moves: not refused.
        assert_eq!(site_move_refused("Demo", &old, &old), None);
        assert_eq!(site_move_refused("Demo", &moved, &moved), None);
    }

    fn installed_row(name: &str, version: &str, file: u8) -> InstalledPackageInfo {
        InstalledPackageInfo {
            name: name.to_string(),
            version: version.to_string(),
            description: String::new(),
            depends: Vec::new(),
            accounts: Vec::new(),
            services: Vec::new(),
            exports: Vec::new(),
            owner: AccountNumber::default(),
            handle: [file; 36],
        }
    }

    fn offered(name: &str, version: &str, file: u8) -> PackageInfo {
        PackageInfo {
            name: name.to_string(),
            version: version.to_string(),
            scope: "network".to_string(),
            description: String::new(),
            depends: Vec::new(),
            accounts: Vec::new(),
            services: Vec::new(),
            exports: Vec::new(),
            handle: [file; 36],
            file: format!("{name}.psi"),
        }
    }

    fn upgrade_names(
        installed: &[InstalledPackageInfo],
        index: &[PackageInfo],
        asked: &[&str],
    ) -> Vec<String> {
        let mut list = PackageList::new();
        for row in installed {
            list.insert_installed(row.clone());
        }
        let asked: Vec<String> = asked.iter().map(|s| s.to_string()).collect();
        list.upgrade_ops(index.to_vec(), &asked, PackagePreference::Compatible, false)
            .unwrap()
            .into_iter()
            .map(|op| match op {
                PackageOp::Install(new) => format!("install {} {}", new.name, new.version),
                PackageOp::Replace(old, new) => format!(
                    "replace {} {} by {} {}",
                    old.name,
                    old.version,
                    new.version,
                    psio::to_hex(&new.handle[..1])
                ),
                PackageOp::Remove(old) => format!("remove {}", old.name),
            })
            .collect()
    }

    /// THE FAULT THIS HOLDS OFF: every build makes its packages at one
    /// version, and an upgrade that compares versions only leaves a
    /// package whose file changed as it is: "nothing to do" on a chain
    /// that is behind.
    #[test]
    fn an_upgrade_takes_a_package_whose_file_changed_at_the_version_installed() {
        let installed = [
            installed_row("A", "1.0.0", 1),
            installed_row("B", "1.0.0", 1),
        ];
        // The file installed: nothing to do.
        assert_eq!(
            upgrade_names(
                &installed,
                &[offered("A", "1.0.0", 1), offered("B", "1.0.0", 1)],
                &[]
            ),
            Vec::<String>::new()
        );
        // Another file of that version: an update, of that package only.
        assert_eq!(
            upgrade_names(
                &installed,
                &[offered("A", "1.0.0", 2), offered("B", "1.0.0", 1)],
                &[]
            ),
            ["replace A 1.0.0 by 1.0.0 02"]
        );
        // A LOWER version in another file is not an update.
        assert_eq!(
            upgrade_names(
                &installed,
                &[offered("A", "0.9.0", 2), offered("B", "1.0.0", 1)],
                &[]
            ),
            Vec::<String>::new()
        );
        // A higher version is one update, by its number.
        assert_eq!(
            upgrade_names(
                &installed,
                &[
                    offered("A", "1.0.0", 2),
                    offered("A", "1.1.0", 3),
                    offered("B", "1.0.0", 1)
                ],
                &[]
            ),
            ["replace A 1.0.0 by 1.1.0 03"]
        );
        // With packages named, only those are looked at.
        assert_eq!(
            upgrade_names(
                &installed,
                &[offered("A", "1.0.0", 2), offered("B", "1.0.0", 2)],
                &["B"]
            ),
            ["replace B 1.0.0 by 1.0.0 02"]
        );
        // Two sources with that version: the file installed is one of them.
        assert_eq!(
            upgrade_names(
                &installed[..1],
                &[offered("A", "1.0.0", 2), offered("A", "1.0.0", 1)],
                &[]
            ),
            Vec::<String>::new()
        );
    }

    /// THE FAULT THIS HOLDS OFF: `list --updates` and `upgrade` each state
    /// the rule for a changed file, and differ when two sources have the
    /// version installed: the list, keeping one file of a version, prints
    /// "(changed)" for a package that an upgrade then leaves as it is.
    #[test]
    fn with_two_sources_the_list_and_the_upgrade_agree() {
        let installed = [installed_row("A", "1.0.0", 1)];
        let listed = |index: &[PackageInfo]| {
            let mut reg = PackageList::new();
            for info in index {
                reg.insert_info(info.clone());
            }
            reg.has_changed("A", "1.0.0", &[1; 36])
        };
        // One source has the file installed, the other another file of
        // that version: neither listed nor replaced, in either order.
        for index in [
            [offered("A", "1.0.0", 2), offered("A", "1.0.0", 1)],
            [offered("A", "1.0.0", 1), offered("A", "1.0.0", 2)],
        ] {
            assert!(!listed(&index));
            assert_eq!(upgrade_names(&installed, &index, &[]), Vec::<String>::new());
        }
        // Neither source has the file installed: listed, and replaced.
        let index = [offered("A", "1.0.0", 2), offered("A", "1.0.0", 3)];
        assert!(listed(&index));
        assert_eq!(upgrade_names(&installed, &index, &[]).len(), 1);
    }

    /// The same comparison for `psibase list --updates`.
    #[test]
    fn a_registry_list_says_whether_the_version_installed_is_another_file() {
        let mut reg = PackageList::new();
        reg.insert_info(offered("A", "1.0.0", 2));
        reg.insert_info(offered("B", "0.9.0", 2));
        assert!(reg.has_changed("A", "1.0.0", &[1; 36]));
        assert!(!reg.has_changed("A", "1.0.0", &[2; 36]));
        // (A lower version in the registry, and a package it has not.)
        assert!(!reg.has_changed("B", "1.0.0", &[1; 36]));
        assert!(!reg.has_changed("C", "1.0.0", &[1; 36]));
        // A second source with that version in the file installed: not
        // changed, whichever of the two the list keeps for the version.
        reg.insert_info(offered("A", "1.0.0", 1));
        assert!(!reg.has_changed("A", "1.0.0", &[1; 36]));
        assert!(!reg.has_changed("A", "1.0.0", &[2; 36]));
        assert!(reg.has_changed("A", "1.0.0", &[3; 36]));
        let mut installed = PackageList::new();
        installed.insert_installed(installed_row("A", "1.0.0", 1));
        assert_eq!(installed.recorded_handle("A"), Some(&[1; 36]));
        assert_eq!(installed.recorded_handle("B"), None);
    }

    /// The record of an install carries the IPFS handle of the bytes the
    /// package was read from (the fault: a record that does not say which
    /// file was installed, or says it by another rule than the one a
    /// package index and the Files app name a file by).
    #[test]
    fn the_record_of_an_install_carries_the_handle_of_the_package_file() {
        use std::io::Write;
        let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        out.start_file("meta.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        out.write_all(br#"{"name":"A","version":"1.0.0","scope":"network","description":"","depends":[],"accounts":[],"services":[],"exports":[]}"#)
            .unwrap();
        let bytes = out.finish().unwrap().into_inner();
        let expected = crate::files_format::handle_of(&bytes).to_bytes();
        let mut package = PackagedService::new(std::io::Cursor::new(bytes)).unwrap();
        let mut actions = Vec::new();
        package
            .commit_install("alice".parse().unwrap(), &mut actions)
            .unwrap();
        assert_eq!(actions.len(), 1);
        let args =
            psio::from_pssz::<packages::action_structs::postinstall>(&actions[0].rawData).unwrap();
        assert_eq!(args.package.name, "A");
        assert_eq!(args.handle, expected);
    }

    #[test]
    fn a_policy_for_a_path_that_names_no_file_of_the_site_is_found() {
        let files = [
            "/index.html.br",
            "/host.html",
            "/docs/index.html.br",
            "/assets/a.js.br",
            "/_csp-paths",
        ];
        let ok = br#"{"/index.html":"a","/host.html":"b","/docs":"c","/assets/":"d"}"#;
        assert_eq!(csp_path_naming_nothing(ok, &files), None);
        // A page that was renamed, a subtree that is gone, a name that is only the start of another.
        for (paths, key) in [
            (
                &br#"{"/host.html":"b","/old-name.html":"x"}"#[..],
                "/old-name.html",
            ),
            (&br#"{"/gone/":"x"}"#[..], "/gone/"),
            (&br#"{"/host":"x"}"#[..], "/host"),
        ] {
            assert_eq!(csp_path_naming_nothing(paths, &files).as_deref(), Some(key));
        }
        // Not JSON of that shape: the file store's to refuse, not this check's.
        assert_eq!(csp_path_naming_nothing(b"nonsense", &files), None);
    }

    /// A site's `_routes` that the node would not use (it is used whole or
    /// not at all) is found, with the line and why; one the node uses is
    /// not. Both sides of each cap, and one bad line among good ones.
    #[test]
    fn a_routes_file_the_node_would_not_use_is_found_with_its_line_and_why() {
        let line = |bytes: usize| format!("/{}\n", "f".repeat(bytes - 2));
        // 32 prefixes in exactly 4096 bytes: used. So are the dock's one line, and a file of nothing.
        let full = format!("{}{}/@\n", line(132).repeat(30), line(133));
        assert_eq!((full.len(), full.lines().count()), (4096, 32));
        for good in [full.as_str(), "/@\n", "/@\r\n\n/docs/v1.2/\n", ""] {
            assert_eq!(routes_not_used(good.as_bytes()), None, "{good:?}");
        }
        for (bad, why) in [
            (
                format!("{}{}/@\n", line(132).repeat(30), line(134)),
                "it is 4097 bytes, and at most 4096 are read",
            ),
            (
                format!("/@\n{}", "/f\n".repeat(32)),
                "line 33 is one prefix more than the 32 it may list",
            ),
            (
                "/@\nassets\n/docs/\n".to_string(),
                "line 2 is no prefix: it does not begin with /",
            ),
            (
                "/@\n\n//docs\n".to_string(),
                "line 3 is no prefix: a name is 1 to 255 bytes",
            ),
        ] {
            assert_eq!(
                routes_not_used(bad.as_bytes()).as_deref(),
                Some(why),
                "{bad:?}"
            );
        }
    }

    /// The package of a site as an install reads it.
    fn package_of_a_site(files: &[(&str, &[u8])]) -> PackagedService<std::io::Cursor<Vec<u8>>> {
        use std::io::Write;
        let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        out.start_file("meta.json", options).unwrap();
        out.write_all(br#"{"name":"Dock","version":"1.0.0","scope":"network","description":"","depends":[],"accounts":["dock"],"services":[],"exports":[]}"#)
            .unwrap();
        for (name, bytes) in files {
            out.start_file(format!("site/dock/{name}"), options)
                .unwrap();
            out.write_all(bytes).unwrap();
        }
        PackagedService::new(std::io::Cursor::new(out.finish().unwrap().into_inner())).unwrap()
    }

    fn sent(actions: &[Action]) -> Vec<(AccountNumber, AccountNumber, MethodNumber)> {
        actions
            .iter()
            .map(|a| (a.sender, a.service, a.method))
            .collect()
    }

    /// The transactions a builder makes of `groups` when it cuts wherever
    /// it may: between any two groups, never inside one.
    fn cut_everywhere(groups: Vec<Vec<Action>>) -> Vec<Vec<Action>> {
        let mut builder = crate::TransactionBuilder::new(1, |actions| Ok(actions));
        builder.set_label("all".to_string());
        builder.push_all(groups).unwrap();
        builder
            .finish()
            .unwrap()
            .into_iter()
            .flat_map(|(_, transactions, _)| transactions)
            .collect()
    }

    /// THE SWITCH OF A PACKAGE'S SITE IS ONE GROUP wherever the installer
    /// hands out actions. Its path, the app's own code entry and the file
    /// store's follow publish nothing apart (the store serves an
    /// account's pages only while what it holds is what the entry names),
    /// so no transaction may be cut between them.
    #[test]
    fn the_switch_of_a_packages_site_is_one_group_with_an_uploader_and_without() {
        let page: (&str, &[u8]) = ("index.html", b"<p>the page</p>");
        let dock = AccountNumber::from_str("dock").unwrap();
        let root = AccountNumber::from_str("root").unwrap();
        let method = |name: &str| MethodNumber::from(name);
        let switch = [
            (dock, ipfs::SERVICE, method("setPath")),
            (dock, setcode::SERVICE, method("setEntry")),
            (dock, ipfs::SERVICE, method("followEntry")),
        ];
        let of_the_switch =
            |action: &Action| switch.contains(&(action.sender, action.service, action.method));

        // Without an uploader (a boot, a test chain): what the site is
        // made of, each action a group of its own, then the switch.
        let mut groups = Vec::new();
        package_of_a_site(&[page])
            .store_site(&mut groups, None)
            .unwrap();
        let (last, stored) = groups.split_last().unwrap();
        assert_eq!(sent(last), switch);
        assert!(!stored.is_empty());
        for group in stored {
            assert_eq!(group.len(), 1);
            assert!(!of_the_switch(&group[0]));
        }

        // With one (an install on a running chain): the switch alone,
        // the uploader's hold let go inside it; the content goes to the
        // uploader.
        let mut uploader = StagedUpload::new(1, root);
        let mut groups = Vec::new();
        package_of_a_site(&[page])
            .store_site(&mut groups, Some(&mut uploader))
            .unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(
            sent(&groups[0]),
            [
                (dock, ipfs::SERVICE, method("setPath")),
                (root, ipfs::SERVICE, method("unhold")),
                (dock, setcode::SERVICE, method("setEntry")),
                (dock, ipfs::SERVICE, method("followEntry")),
            ]
        );
        assert!(!uploader.actions.is_empty() && !uploader.structure.is_empty());
        assert!(!uploader
            .actions
            .iter()
            .chain(&uploader.structure)
            .any(of_the_switch));

        // THROUGH THE INSTALLER, a package installed in place: the switch
        // is one of its groups, whole, and sent through a builder that
        // cuts wherever it may the three are one transaction.
        let groups = package_actions(
            &mut package_of_a_site(&[page]),
            None,
            None,
            root,
            0,
            &SchemaMap::new(),
            &PackageList::new(),
        )
        .unwrap();
        assert_eq!(groups.iter().filter(|g| sent(g) == switch).count(), 1);
        let transactions = cut_everywhere(groups);
        assert!(transactions.len() > 1);
        assert_eq!(transactions.iter().filter(|t| sent(t) == switch).count(), 1);
        assert!(!transactions
            .iter()
            .filter(|t| sent(t) != switch)
            .flatten()
            .any(of_the_switch));
    }

    /// A SITE IS TAKEN DOWN BY THREE ACTIONS THAT STAY ONE GROUP: the
    /// entry removed, the folder out of the account's files, the file
    /// store's follow. Where a package is removed, and where its new
    /// version no longer has the site. (Cut apart, a block would have the
    /// entry gone and the folder still held as published, or the folder
    /// let go while the entry names it.)
    #[test]
    fn taking_a_packages_site_down_is_one_group_in_a_removal_and_in_an_upgrade() {
        let page: (&str, &[u8]) = ("index.html", b"<p>the page</p>");
        let dock = AccountNumber::from_str("dock").unwrap();
        let root = AccountNumber::from_str("root").unwrap();
        let method = |name: &str| MethodNumber::from(name);
        let down = [
            (dock, setcode::SERVICE, method("setEntry")),
            (dock, ipfs::SERVICE, method("unpin")),
            (dock, ipfs::SERVICE, method("followEntry")),
        ];
        let old = package_of_a_site(&[page]).manifest();
        assert_eq!(old.site_accounts(), [dock]);

        // A removal: one group, and one transaction of a builder that
        // cuts wherever it may.
        let mut groups: Vec<Vec<Action>> = Vec::new();
        old.remove("Dock", &mut groups).unwrap();
        assert_eq!(groups.iter().filter(|g| sent(g) == down).count(), 1);
        let transactions = cut_everywhere(groups);
        assert_eq!(transactions.iter().filter(|t| sent(t) == down).count(), 1);

        // An upgrade to a version with no site, through the installer.
        let upgrade = |new: &mut PackagedService<std::io::Cursor<Vec<u8>>>| {
            package_actions(
                new,
                Some((&old, "Dock")),
                None,
                root,
                0,
                &SchemaMap::new(),
                &PackageList::new(),
            )
            .unwrap()
        };
        let transactions = cut_everywhere(upgrade(&mut packaged("Dock", &[], &["dock"], &[])));
        assert_eq!(transactions.iter().filter(|t| sent(t) == down).count(), 1);
        assert!(!transactions
            .iter()
            .filter(|t| sent(t) != down)
            .flatten()
            .any(|a| down.contains(&(a.sender, a.service, a.method))));

        // An upgrade to a version that still has the site takes nothing
        // down: its switch replaces the folder and the entry.
        let groups = upgrade(&mut package_of_a_site(&[page]));
        assert!(groups.iter().flatten().all(|a| a.method != method("unpin")));
        assert_eq!(
            groups
                .iter()
                .flatten()
                .filter(|a| a.method == method("setEntry"))
                .count(),
            1
        );
    }

    /// AN INSTALL REFUSES A PACKAGE WHOSE SITE HAS A `_routes` THE NODE
    /// WOULD NOT USE, and says the package, the site, the line and why
    /// (the fault: the package is installed, and every address of the site
    /// that ends like a file is "Not found" with nobody told).
    #[test]
    fn an_install_refuses_a_site_whose_routes_the_node_would_not_use() {
        let page: (&str, &[u8]) = ("index.html", b"<p>the page</p>");
        let spa: (&str, &[u8]) = ("_spa", b"");
        // Good, and no such file: the site is planned.
        for site in [vec![page, spa, ("_routes", &b"/@\n"[..])], vec![page, spa]] {
            assert_eq!(package_of_a_site(&site).site_plans().unwrap().len(), 1);
        }
        let refusal = |site: &[(&str, &[u8])]| match package_of_a_site(site).site_plans() {
            Ok(_) => "(the site was planned)".to_string(),
            Err(e) => e.to_string(),
        };
        assert_eq!(
            refusal(&[page, spa, ("_routes", &b"/@\nassets\n"[..])]),
            "Dock: the _routes of the site of dock would give it no routes at all (the node uses the file whole or not at all): line 2 is no prefix: it does not begin with /."
        );
        let long = format!("/@\n{}", "/f\n".repeat(32));
        assert_eq!(
            refusal(&[page, ("_routes", long.as_bytes())]),
            "Dock: the _routes of the site of dock would give it no routes at all (the node uses the file whole or not at all): line 33 is one prefix more than the 32 it may list."
        );
        // Carried compressed (a package made by a tool that did not know the setting): the node does not decode it.
        assert_eq!(
            refusal(&[page, spa, ("_routes.br", &b"\x0b\x01\x80/@\n\x03"[..])]),
            "Dock: the _routes of the site of dock would give it no routes at all: it is carried compressed (_routes.br), and the node reads it only as it is stored."
        );
    }

    #[test]
    fn the_code_of_a_packages_sub_account_is_sent_or_consented_to_by_its_primary() {
        use crate::services::setcode::action_structs as args;
        let [app, query, root] =
            ["app", "app+1", "root"].map(|name| AccountNumber::from_str(name).unwrap());
        let package = || {
            packaged_with(
                "App",
                &[],
                &["app", "app+1"],
                &["app", "app+1"],
                &["service/app.wasm", "service/app/1.wasm"],
            )
        };
        let method = |name: &str| MethodNumber::from(name);
        let of_setcode = |actions: &[Action]| -> Vec<Action> {
            actions
                .iter()
                .filter(|action| action.service == setcode::SERVICE)
                .cloned()
                .collect()
        };
        let sets = |actions: &[Action]| -> Vec<(AccountNumber, MethodNumber, AccountNumber)> {
            of_setcode(actions)
                .iter()
                .map(|action| {
                    let set = psio::from_pssz::<args::setCode>(&action.rawData).unwrap();
                    (action.sender, action.method, set.service)
                })
                .collect()
        };
        let each_by_the_primary = [
            (app, method("setCode"), app),
            (app, method("setCode"), query),
        ];

        let mut groups = Vec::new();
        package().install_accounts(&mut groups, None, root).unwrap();
        assert_eq!(sets(&groups.concat()), each_by_the_primary);

        let mut actions = Vec::new();
        package().install_code(&mut actions).unwrap();
        assert_eq!(sets(&actions), each_by_the_primary);

        let mut upload = StagedUpload::new(7, root);
        let mut groups = Vec::new();
        package()
            .install_accounts(&mut groups, Some(&mut upload), root)
            .unwrap();
        let staged: Vec<(AccountNumber, MethodNumber, AccountNumber)> = of_setcode(&upload.actions)
            .iter()
            .map(|action| {
                let staged = psio::from_pssz::<args::stageCode>(&action.rawData).unwrap();
                (action.sender, action.method, staged.service)
            })
            .collect();
        assert_eq!(
            staged,
            [
                (root, method("stageCode"), app),
                (root, method("stageCode"), query)
            ]
        );
        let by_group: Vec<Vec<Action>> = groups
            .iter()
            .map(|group| of_setcode(group))
            .filter(|group| !group.is_empty())
            .collect();
        assert_eq!(
            by_group.iter().map(|group| sent(group)).collect::<Vec<_>>(),
            [
                vec![(app, setcode::SERVICE, method("setCodeStaged"))],
                vec![
                    (app, setcode::SERVICE, method("authCode")),
                    (query, setcode::SERVICE, method("setCodeStaged")),
                ],
            ]
        );
        let consent = psio::from_pssz::<args::authCode>(&by_group[1][0].rawData).unwrap();
        let taken = psio::from_pssz::<args::setCodeStaged>(&by_group[1][1].rawData).unwrap();
        assert_eq!((taken.from, taken.id), (root, 7));
        assert_eq!(
            (
                consent.service,
                consent.codeHash,
                consent.vmType,
                consent.vmVersion
            ),
            (query, taken.codeHash, taken.vmType, taken.vmVersion)
        );

        let removals = |actions: &[Action]| -> Vec<(AccountNumber, AccountNumber)> {
            let mut removals: Vec<(AccountNumber, AccountNumber)> = of_setcode(actions)
                .iter()
                .map(|action| {
                    let set = psio::from_pssz::<args::setCode>(&action.rawData).unwrap();
                    assert!(set.code.is_empty());
                    (action.sender, set.service)
                })
                .collect();
            removals.sort();
            removals
        };
        let mut actions: Vec<Action> = Vec::new();
        package().manifest().remove("App", &mut actions).unwrap();
        assert_eq!(removals(&actions), [(app, app), (app, query)]);

        let without_the_sub_account =
            packaged_with("App", &[], &["app"], &["app"], &["service/app.wasm"]);
        let mut actions: Vec<Action> = Vec::new();
        package()
            .manifest()
            .upgrade(without_the_sub_account.manifest(), "App", &mut actions)
            .unwrap();
        assert_eq!(removals(&actions), [(app, query)]);
    }
}

fn build_package_order_graph<R: Read + Seek>(
    packages: &Vec<PackageOpFull<R>>,
    existing: &PackageList,
    schemas: &SchemaMap,
) -> Result<HashMap<String, Vec<String>>, anyhow::Error> {
    let mut result: HashMap<String, Vec<String>> = HashMap::new();
    let mut provides_service: HashMap<AccountNumber, &Meta> = HashMap::new();
    let mut service_deps: HashMap<String, Vec<&PackageRef>> = HashMap::new();
    // Build the graph of service dependencies. Service dependencies
    // can be cyclic as long as nothing calls any of the services in
    // the cycle before all of them are installed.
    for package in packages {
        match package {
            PackageOpFull::Install(package) | PackageOpFull::Replace(_, package) => {
                // Create lookup table to find the package that contains
                // each service. Duplicates are an error.
                for (service, _, _) in &package.services {
                    if let Some(prev) = provides_service.insert(*service, package.meta()) {
                        Err(Error::ServiceConflict {
                            name: *service,
                            old: prev.name.clone(),
                            new: package.name().to_string(),
                        })?
                    }
                }
                if !package.services.is_empty() {
                    // If a package provides any services, direct dependents can
                    // assume they are installed. This transitively requires all
                    // services that this package might use to be installed.
                    service_deps.insert(
                        package.name().to_string(),
                        package.meta().depends.iter().collect(),
                    );
                }
            }
            PackageOpFull::Remove(_) => {}
        }
    }
    // Collect packages that are updated, so we can exclude them
    // when processing `existing`
    let mut updated_packages: HashSet<&str> = HashSet::new();
    for package in packages {
        match package {
            PackageOpFull::Install(package) => {
                updated_packages.insert(package.name());
            }
            PackageOpFull::Replace(meta, package) => {
                updated_packages.insert(&meta.name);
                updated_packages.insert(package.name());
            }
            PackageOpFull::Remove(meta) => {
                updated_packages.insert(&meta.name);
            }
        }
    }
    // Add existing packages that are unmodified to the graph
    for (name, versions) in &existing.packages {
        if !updated_packages.contains(&name.as_str()) {
            for (_version, (meta, _origin)) in versions {
                // Services provided by existing packages that are not
                // being updated are available to be called during installation
                for service in &meta.services {
                    if let Some(prev) = provides_service.insert(*service, meta) {
                        Err(Error::ServiceConflict {
                            name: *service,
                            old: name.clone(),
                            new: prev.name.clone(),
                        })?
                    }
                }
                // Transitive dependencies need to be in a consistent
                // state, when any services in this package are called
                if !meta.services.is_empty() {
                    service_deps.insert(name.clone(), meta.depends.iter().collect());
                }
            }
        }
    }
    // A site's need for Files orders only the site step (`order_services`):
    // a package that names the file store's package only to keep its site
    // there does not make its dependents wait for the file store either.
    //
    // WHICH packages: only those the file store's package itself needs
    // (the packages reachable from its own dependencies). For them the
    // edge cannot be kept: each would have to be installed before the
    // other. Every other package keeps it, site or not: whether its
    // SERVICE calls the file store at run time (a relay that keeps
    // messages there) cannot be read from a package, and a package the
    // file store does not need loses nothing by waiting for it.
    if let Some(files) = provides_service
        .get(&ipfs::SERVICE)
        .map(|meta| meta.name.clone())
    {
        let mut names: HashMap<String, Vec<String>> = HashMap::new();
        for (name, versions) in &existing.packages {
            for (_version, (meta, _origin)) in versions {
                names.insert(
                    name.clone(),
                    meta.depends.iter().map(|d| d.name.clone()).collect(),
                );
            }
        }
        for package in packages {
            if let PackageOpFull::Install(package) | PackageOpFull::Replace(_, package) = package {
                names.insert(
                    package.name().to_string(),
                    package
                        .meta()
                        .depends
                        .iter()
                        .map(|d| d.name.clone())
                        .collect(),
                );
            }
        }
        let needed_by_files = packages_needed_by(&files, &names);
        // ... and the same for a package ALREADY ON THE CHAIN that is not
        // part of this run. Once SetCode or AuthNone is installed with its
        // site in Files, the chain's own record of it names the file
        // store, and the file store's package needs it: without this the
        // file store could never be installed again on such a chain
        // ("Cycle in install dependencies for Ipfs", seen on a chain two
        // runs after its upgrade). What an installed package's site step
        // needed is in the past; nothing of it is run here.
        free_installed_from_files(
            &mut service_deps,
            &needed_by_files,
            &files,
            &updated_packages,
        );
        for package in packages {
            match package {
                PackageOpFull::Install(package) | PackageOpFull::Replace(_, package) => {
                    if !package.site.is_empty()
                        && needed_by_files.contains(package.name())
                        && !package.order_services(schemas)?.contains(&ipfs::SERVICE)
                    {
                        if let Some(deps) = service_deps.get_mut(package.name()) {
                            deps.retain(|dep| dep.name != files);
                        }
                    }
                }
                PackageOpFull::Remove(_) => {}
            }
        }
    }
    // Construct a graph describing constraints on install order
    // All services that might be run during installation must
    // be installed first.
    for package in packages {
        match package {
            PackageOpFull::Install(package) | PackageOpFull::Replace(_, package) => {
                let mut all_required_packages = Vec::new();
                let mut visited = HashSet::new();
                for service in package.order_services(schemas)? {
                    let Some(required_package) = provides_service.get(&service) else {
                        Err(Error::MissingDepAccount {
                            name: service,
                            package: package.name().to_string(),
                        })?
                    };
                    if &required_package.name != package.name() {
                        if visited.insert(required_package.name.as_str()) {
                            all_required_packages.push(required_package.name.clone());
                        }
                    }
                    for dep in service_deps
                        .get(&required_package.name)
                        .into_iter()
                        .flatten()
                    {
                        get_transitive_services(
                            &dep.name,
                            &service_deps,
                            &mut visited,
                            &mut all_required_packages,
                        )?;
                    }
                }
                // Drop packages that are not being modified
                all_required_packages.retain(|name| updated_packages.contains(&name.as_str()));
                result.insert(package.name().to_string(), all_required_packages);
            }
            PackageOpFull::Remove(_) => {
                // There is no postrm for now, so remove order doesn't matter
            }
        }
    }
    Ok(result)
}

fn topological_sort_impl(
    vertex: &str,
    graph: &HashMap<String, Vec<String>>,
    indexes: &HashMap<String, usize>,
    out: &mut Vec<usize>,
    mut i: usize,
) -> Result<usize, anyhow::Error> {
    const NEW: usize = usize::MAX;
    const ON_STACK: usize = NEW - 1;
    let index = *indexes.get(vertex).unwrap();
    if out[index] == ON_STACK {
        Err(Error::DependencyCycle {
            package: vertex.to_string(),
        })?
    } else if out[index] == NEW {
        out[index] = ON_STACK;
        let Some(edges) = graph.get(vertex) else {
            Err(anyhow!("Missing vertex {vertex}"))?
        };
        for edge in edges {
            i = topological_sort_impl(edge.as_str(), graph, indexes, out, i)
                .with_context(|| format!("Installing {vertex}"))?;
        }
        out[index] = i;
        i += 1;
    }
    Ok(i)
}

fn get_package_order<R: Read + Seek>(
    packages: &Vec<PackageOpFull<R>>,
    existing: &PackageList,
    schemas: &SchemaMap,
    essential_services: &EssentialServices,
) -> Result<Vec<usize>, anyhow::Error> {
    let mut permutation = vec![usize::MAX; packages.len()];
    let mut indexes = HashMap::new();
    for (i, package) in packages.iter().enumerate() {
        indexes.insert(package.name().to_string(), i);
    }
    let graph = build_package_order_graph(packages, existing, schemas)?;

    // Process packages containing essential services first
    let mut i = 0;
    for package in packages {
        match package {
            PackageOpFull::Install(package) | PackageOpFull::Replace(_, package) => {
                if essential_services
                    .takes_first(&package.meta().accounts, &package.meta().services)
                {
                    i = topological_sort_impl(
                        package.name(),
                        &graph,
                        &indexes,
                        &mut permutation,
                        i,
                    )?;
                }
            }
            PackageOpFull::Remove(_) => {}
        }
    }
    for package in packages {
        i = topological_sort_impl(package.name(), &graph, &indexes, &mut permutation, i)?;
    }
    Ok(permutation)
}

fn apply_permutation<T>(vec: &mut Vec<T>, permutation: &mut [usize]) {
    assert!(vec.len() == permutation.len());
    for i in 0..vec.len() {
        while permutation[i] != i {
            let pos = permutation[i];
            permutation.swap(i, pos);
            vec.swap(i, pos);
        }
    }
}

// existing should at least contain all packages that connect
// packages being updated and packages that are direct dependencies
// of packages being updated.
pub fn sort_package_ops<R: Read + Seek>(
    packages: &mut Vec<PackageOpFull<R>>,
    existing: &PackageList,
    schemas: &SchemaMap,
    essential_services: &EssentialServices,
) -> Result<(), anyhow::Error> {
    let mut order = get_package_order(packages, existing, schemas, essential_services)?;
    apply_permutation(packages, &mut order);
    Ok(())
}

pub fn make_refs(packages: &[String]) -> Result<Vec<PackageRef>, anyhow::Error> {
    let re = Regex::new(
        r"^(.*?)(?:-(\d+(?:\.\d+(?:\.\d+(?:-[0-9a-zA-Z-.]+)?(?:\+[0-9a-zA-Z-.]+)?)?)?))?$",
    )?;
    let mut refs = vec![];
    for package in packages {
        if let Some(captures) = re.captures(package) {
            let name = captures.get(1).unwrap().as_str();
            let version = captures
                .get(2)
                .map_or("*".to_string(), |m| "=".to_string() + m.as_str());
            refs.push(PackageRef {
                name: name.to_string(),
                version: version,
            });
        }
    }
    Ok(refs)
}

pub fn make_ref(package: &str) -> Result<PackageRef, anyhow::Error> {
    Ok(make_refs(&[package.to_string()])?.pop().unwrap())
}

// services that should be installed first
#[derive(Debug, Clone)]
pub struct EssentialServices {
    remaining: Vec<AccountNumber>,
    // Installed first as well, but only if a package provides them
    if_present: Vec<AccountNumber>,
}

impl EssentialServices {
    pub fn empty() -> Self {
        Self {
            remaining: Vec::new(),
            if_present: Vec::new(),
        }
    }
    pub fn with_key(block_signing_key: &Option<AnyPublicKey>) -> Self {
        let mut remaining = vec![transact::SERVICE, producers::SERVICE, setcode::SERVICE];
        if let Some(key) = block_signing_key {
            remaining.push(key.key.service)
        }
        // Every verifier that is being installed goes into the genesis
        // block. The set of verify services is part of the consensus state:
        // after genesis it changes one block at a time, and a change cannot
        // begin while another is pending, so verifiers installed by
        // separate transactions of a boot would be refused.
        let if_present = crate::KEY_TYPES
            .into_iter()
            .flat_map(|t| t.allowed_verifiers().iter().copied())
            .collect();
        Self {
            remaining,
            if_present,
        }
    }
    /// The services that have to be found among the packages whose
    /// services are `present`: the required ones and whichever of the
    /// optional ones a package provides.
    pub fn for_packages<'a>(&self, present: impl IntoIterator<Item = &'a AccountNumber>) -> Self {
        let mut result = Self {
            remaining: self.remaining.clone(),
            if_present: Vec::new(),
        };
        for account in present {
            if self.if_present.contains(account) && !result.remaining.contains(account) {
                result.remaining.push(*account);
            }
        }
        result
    }
    pub fn remove(&mut self, accounts: &[AccountNumber]) {
        for account in accounts {
            if let Some(idx) = self.remaining.iter().position(|a| a == account) {
                self.remaining.swap_remove(idx);
            }
        }
    }
    pub fn is_empty(&self) -> bool {
        self.remaining.is_empty()
    }
    /// The required services that are not among `present`, the services
    /// the packages of a set carry code for: what a boot of that set
    /// would need in the chain's first block and not have.
    pub fn missing_from<'a>(
        &self,
        present: impl IntoIterator<Item = &'a AccountNumber>,
    ) -> Vec<AccountNumber> {
        let mut missing = self.remaining.clone();
        for account in present {
            missing.retain(|service| service != account);
        }
        missing
    }
    /// Whether a package is one of those installed first: one of its
    /// `accounts` is a required service's, or it PROVIDES a verifier (one
    /// of its `services`, the accounts it carries code for, is one).
    ///
    /// A package that carries only files and scripts for a verifier's
    /// account (a key type's entry in the store, beside its verify
    /// service's package) is not one: taken first, it would bring every
    /// package it depends on (the store, the file store and theirs) ahead
    /// of the required services, and so into the request that carries
    /// the genesis block, which a node bounds.
    pub fn takes_first(&self, accounts: &[AccountNumber], services: &[AccountNumber]) -> bool {
        accounts
            .iter()
            .any(|account| self.remaining.contains(account))
            || services
                .iter()
                .any(|service| self.if_present.contains(service))
    }
}

#[async_trait(?Send)]
pub trait PackageRegistry {
    type R: Read + Seek;
    fn index(&self) -> Result<Vec<PackageInfo>, anyhow::Error>;
    async fn get_by_info(
        &self,
        info: &PackageInfo,
    ) -> Result<PackagedService<Self::R>, anyhow::Error>;
    // Returns a set of packages and all dependencies
    // The result is ordered by dependency so that if A depends on B, then B appears before A.
    async fn resolve(
        &self,
        packages: &[String],
        local: bool,
        essential_services: &EssentialServices,
    ) -> Result<Vec<PackagedService<Self::R>>, anyhow::Error> {
        let installed = PackageList::new();
        let packages = installed
            .resolve_changes(self, packages, false, local)
            .await?;
        let mut schemas = SchemaMap::new();
        Ok(fetch_packages(
            self,
            packages,
            &installed,
            &NullSchemaFetcher,
            &mut schemas,
            essential_services,
        )
        .await?
        .into_iter()
        .map(|op| {
            if let PackageOpFull::Install(package) = op {
                package
            } else {
                panic!("Only install is expected when there are no existing packages")
            }
        })
        .collect())
    }
}

pub struct DirectoryRegistry {
    dir: PathBuf,
    index: PathBuf,
}

impl DirectoryRegistry {
    pub fn new(path: PathBuf) -> Self {
        if path.is_dir() {
            let index = path.join("index.json");
            DirectoryRegistry { dir: path, index }
        } else {
            let dir = path.parent().unwrap().to_path_buf();
            DirectoryRegistry { dir, index: path }
        }
    }
}

#[async_trait(?Send)]
impl PackageRegistry for DirectoryRegistry {
    type R = BufReader<File>;
    fn index(&self) -> Result<Vec<PackageInfo>, anyhow::Error> {
        let f = File::open(&self.index)
            .with_context(|| format!("Cannot open {}", self.index.to_string_lossy()))?;
        let contents = std::io::read_to_string(f)?;
        let entries: Vec<PackageIndexEntry> = psio::from_ijson(&contents)?;
        Ok(read_package_index(entries)
            .with_context(|| self.index.to_string_lossy().to_string())?
            .0)
    }
    async fn get_by_info(
        &self,
        info: &PackageInfo,
    ) -> Result<PackagedService<Self::R>, anyhow::Error> {
        let path = self.dir.join(&info.file);
        let f =
            File::open(&path).with_context(|| format!("Cannot open {}", path.to_string_lossy()))?;
        PackagedService::new(BufReader::new(f))
    }
}

// A virtual registry that contains packages from a set of files
pub struct FileSetRegistry {
    info: Vec<PackageInfo>,
    by_handle: HashMap<PackageHandle, PathBuf>,
}

impl FileSetRegistry {
    // Splits string that are paths to existing files from ones that are package names
    pub fn from_files(
        packages: &[OsString],
    ) -> Result<(FileSetRegistry, Vec<String>), anyhow::Error> {
        let mut not_files = Vec::new();
        let mut result = FileSetRegistry {
            info: Vec::new(),
            by_handle: HashMap::new(),
        };
        for package in packages {
            let path: &Path = package.as_ref();
            if path.exists() {
                let mut f =
                    File::open(path).with_context(|| format!("Cannot open {}", path.display()))?;
                let handle = crate::package_handle_of(&mut f)?.to_bytes();
                f.rewind()?;
                let mut archive = ZipArchive::new(f)?;

                let meta_contents = std::io::read_to_string(archive.by_name("meta.json")?)?;
                let meta: Meta = psio::from_ijson(&meta_contents)?;
                not_files.push(format!("{}-{}", meta.name, meta.version));
                if result
                    .by_handle
                    .insert(handle, PathBuf::from(path))
                    .is_none()
                {
                    result
                        .info
                        .push(meta.info(handle, path.display().to_string()));
                }
            } else {
                not_files.push(
                    path.to_str()
                        .ok_or_else(|| anyhow!("{} is not valid UTF8", path.display()))?
                        .to_string(),
                );
            }
        }
        Ok((result, not_files))
    }
}

#[async_trait(?Send)]
impl PackageRegistry for FileSetRegistry {
    type R = BufReader<File>;
    fn index(&self) -> Result<Vec<PackageInfo>, anyhow::Error> {
        Ok(self.info.clone())
    }
    async fn get_by_info(
        &self,
        info: &PackageInfo,
    ) -> Result<PackagedService<Self::R>, anyhow::Error> {
        let path = self.by_handle.get(&info.handle).unwrap();
        let f = File::open(&path).with_context(|| format!("Cannot open {}", info.file))?;
        PackagedService::new(BufReader::new(f))
    }
}

#[cfg(not(target_family = "wasm"))]
pub struct HTTPRegistry {
    index_url: reqwest::Url,
    client: reqwest::Client,
    index: Vec<PackageInfo>,
    /// Of a source that is a package index: the SHA-256 the index states
    /// of each file, by the file's name. A check of a download; what
    /// names a file is its handle. (A chain's list of published packages
    /// states none.)
    stated_sha256: HashMap<String, Checksum256>,
}

#[cfg(not(target_family = "wasm"))]
impl HTTPRegistry {
    pub async fn new(
        url: reqwest::Url,
        client: reqwest::Client,
    ) -> Result<HTTPRegistry, anyhow::Error> {
        // Check if the URL points to an account on chain
        if let Some(domain) = url.domain() {
            if let Ok(rootdomain) =
                crate::as_json::<String>(client.get(url.join("/common/rootdomain")?)).await
            {
                let mut root_url = url.clone();
                root_url.set_host(Some(&rootdomain))?;
                let account = if domain == &rootdomain {
                    packages::SERVICE
                } else {
                    crate::as_json::<AccountNumber>(client.get(url.join("/common/thisservice")?))
                        .await?
                };
                return Self::with_account(&root_url, account, client).await;
            }
        }
        let mut index_url = url.clone();
        index_url
            .path_segments_mut()
            .unwrap()
            .pop_if_empty()
            .push("index.json");
        let entries =
            crate::as_json::<Vec<PackageIndexEntry>>(client.get(index_url.clone())).await?;
        let (index, stated_sha256) =
            read_package_index(entries).with_context(|| index_url.to_string())?;
        Ok(HTTPRegistry {
            index_url,
            client,
            index,
            stated_sha256,
        })
    }
    pub async fn with_account(
        url: &reqwest::Url,
        owner: AccountNumber,
        mut client: reqwest::Client,
    ) -> Result<HTTPRegistry, anyhow::Error> {
        let mut index = Vec::new();

        let mut end_cursor: Option<String> = None;
        loop {
            let data = crate::gql_query::<PackagesQuery>(
                url,
                &mut client,
                packages::SERVICE,
                format!(
                    "query {{ packages(owner: {}, first: 100, after: {}) {{ pageInfo {{ hasNextPage endCursor }} edges {{ node {{ name version scope description depends {{ name version }} accounts services exports {{ name service }} handle file }} }} }} }}",
                    serde_json::to_string(&owner)?,
                    serde_json::to_string(&end_cursor)?,
                ))
                .await.with_context(|| "Failed to list packages")?;
            for edge in data.packages.edges {
                index.push(edge.node);
            }
            if !data.packages.pageInfo.hasNextPage {
                break;
            }
            end_cursor = data.packages.pageInfo.endCursor;
        }
        Ok(HTTPRegistry {
            index_url: owner.url(url)?,
            client,
            index,
            stated_sha256: HashMap::new(),
        })
    }
    pub async fn with_source(
        base_url: &reqwest::Url,
        source: packages::PackageSource,
        client: reqwest::Client,
    ) -> Result<HTTPRegistry, anyhow::Error> {
        match (source.url, source.account) {
            (Some(url), Some(account)) => {
                Self::with_account(&reqwest::Url::parse(&url)?, account, client).await
            }
            (None, Some(account)) => Self::with_account(base_url, account, client).await,
            (Some(url), None) => Self::new(reqwest::Url::parse(&url)?, client).await,
            (None, None) => return Err(Error::InvalidPackageSource)?,
        }
    }
    async fn download(&self, filename: &str) -> Result<(File, Checksum256), anyhow::Error> {
        let url = self.index_url.join(filename)?;
        if url.origin() != self.index_url.origin() {
            Err(Error::CrossOriginFile {
                file: filename.to_string(),
            })?;
        }
        let mut response = self.client.get(url).send().await?.error_for_status()?;
        let mut hasher = Sha256::new();
        let mut f = tempfile()?;
        while let Some(chunk) = response.chunk().await? {
            f.write_all(&chunk)?;
            hasher.update(&chunk);
        }
        let hash: [u8; 32] = hasher.finalize().into();
        f.rewind()?;
        Ok((f, Checksum256::from(hash)))
    }
}

#[cfg(not(target_family = "wasm"))]
#[async_trait(?Send)]
impl PackageRegistry for HTTPRegistry {
    type R = BufReader<File>;
    fn index(&self) -> Result<Vec<PackageInfo>, anyhow::Error> {
        Ok(self.index.clone())
    }
    async fn get_by_info(
        &self,
        info: &PackageInfo,
    ) -> Result<PackagedService<Self::R>, anyhow::Error> {
        let (f, hash) = self.download(&info.file).await?;
        // The cheap check of a download from a package index.
        if self
            .stated_sha256
            .get(&info.file)
            .is_some_and(|stated| *stated != hash)
        {
            Err(Error::PackageDigestFailure {
                package: info.name.clone(),
            })?
        }
        let result = PackagedService::new(BufReader::new(f))?;
        // What names the file: it is the one the source offered.
        if *result.handle() != info.handle {
            Err(Error::PackageDigestFailure {
                package: info.name.clone(),
            })?
        }
        if result.meta != info.meta() {
            Err(Error::PackageMetaMismatch {
                package: info.name.clone(),
            })?
        }
        Ok(result)
    }
}

pub struct JointRegistry<T: Read + Seek> {
    sources: Vec<(PackageList, Box<dyn PackageRegistry<R = T>>)>,
}

impl<T: Read + Seek> JointRegistry<T> {
    pub fn new() -> Self {
        Self { sources: vec![] }
    }
    pub fn push<U: PackageRegistry<R = T> + 'static>(
        &mut self,
        source: U,
    ) -> Result<(), anyhow::Error> {
        let list = PackageList::from_registry(&source)?;
        self.sources.push((list, Box::new(source)));
        Ok(())
    }
}

#[async_trait(?Send)]
impl<T: Read + Seek> PackageRegistry for JointRegistry<T> {
    type R = T;
    fn index(&self) -> Result<Vec<PackageInfo>, anyhow::Error> {
        let mut result = Vec::new();
        let mut found = PackageList::new();
        for (_, reg) in &self.sources {
            for entry in reg.index()? {
                if !found.contains_version(&entry.name, &entry.version) {
                    found.insert_info(entry.clone());
                    result.push(entry);
                }
            }
        }
        Ok(result)
    }
    async fn get_by_info(
        &self,
        info: &PackageInfo,
    ) -> Result<PackagedService<Self::R>, anyhow::Error> {
        for (list, reg) in &self.sources {
            if list.contains_version(&info.name, &info.version) {
                return reg.get_by_info(info).await;
            }
        }
        Err(Error::PackageNotFound {
            package: info.name.to_string() + "-" + &info.version,
        })?
    }
}

pub struct FilteredRegistry<T: PackageRegistry> {
    source: T,
    local: bool,
}

impl<T: PackageRegistry> FilteredRegistry<T> {
    pub fn new(source: T, local: bool) -> Self {
        FilteredRegistry { source, local }
    }
}

#[async_trait(?Send)]
impl<T: PackageRegistry> PackageRegistry for FilteredRegistry<T> {
    type R = T::R;
    fn index(&self) -> Result<Vec<PackageInfo>, anyhow::Error> {
        let mut result = self.source.index()?;
        result.retain(|info| info.is_local() != Some(!self.local));
        Ok(result)
    }
    async fn get_by_info(
        &self,
        info: &PackageInfo,
    ) -> Result<PackagedService<Self::R>, anyhow::Error> {
        self.source.get_by_info(info).await
    }
}

pub enum PackageOrigin {
    Installed { owner: AccountNumber },
    Repo { handle: PackageHandle, file: String },
    Local { handle: PackageHandle },
}

#[derive(Default)]
pub struct PackageList {
    packages: HashMap<String, HashMap<String, (Meta, PackageOrigin)>>,
    /// Of a list of installed packages: the handle of the file each was
    /// installed from, by name.
    recorded: HashMap<String, PackageHandle>,
    /// Of a registry's list: every entry of its index, as it was given.
    /// `packages` keeps one file of a version; two sources may each have
    /// one.
    index: Vec<PackageInfo>,
}

/// The entry of `index` that an installed package (`name`, `version`,
/// installed from the file whose handle is `recorded`) is behind without
/// its version saying so: the index has that version, and none of its
/// files of that version is the one installed. Every build makes its
/// packages at one version, so this is how a changed package is told.
/// Another version in the index is not looked at here: a higher one is
/// an update by its number, and a lower one is never offered.
pub fn changed_at_same_version<'a>(
    index: &'a [PackageInfo],
    name: &str,
    version: &str,
    recorded: &PackageHandle,
) -> Option<&'a PackageInfo> {
    let mut same = index
        .iter()
        .filter(|info| info.name == name && info.version == version);
    let first = same.next()?;
    if first.handle == *recorded || same.any(|info| info.handle == *recorded) {
        None
    } else {
        Some(first)
    }
}

/// Adds to `ops` (what the versions alone ask for) a replacement of each
/// installed package that [`changed_at_same_version`] finds. `names`
/// limits it to the packages asked for (as `make_refs` reads them); when
/// it is empty every installed package is looked at.
pub fn add_changed_packages(
    ops: &mut Vec<PackageOp>,
    index: &[PackageInfo],
    installed: &[(Meta, PackageHandle)],
    names: &[String],
) -> Result<(), anyhow::Error> {
    fn name_of(op: &PackageOp) -> (u8, &str) {
        match op {
            PackageOp::Install(info) => (0, &info.name),
            PackageOp::Replace(_, info) => (1, &info.name),
            PackageOp::Remove(meta) => (2, &meta.name),
        }
    }
    let asked: HashSet<String> = make_refs(names)?.into_iter().map(|r| r.name).collect();
    for (meta, recorded) in installed {
        if !asked.is_empty() && !asked.contains(&meta.name) {
            continue;
        }
        if ops.iter().any(|op| name_of(op).1 == meta.name) {
            continue;
        }
        if let Some(info) = changed_at_same_version(index, &meta.name, &meta.version, recorded) {
            ops.push(PackageOp::Replace(meta.clone(), info.clone()));
        }
    }
    ops.sort_by(|a, b| name_of(a).cmp(&name_of(b)));
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct InstalledEdge {
    node: InstalledPackageInfo,
}

#[allow(non_snake_case)]
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct NextPageInfo {
    hasNextPage: bool,
    /// Null on a page without edges.
    endCursor: Option<String>,
}

#[allow(non_snake_case)]
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct InstalledConnection {
    pageInfo: NextPageInfo,
    edges: Vec<InstalledEdge>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct InstalledQuery {
    installed: InstalledConnection,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LocalPackageEdge {
    node: LocalPackageInfo,
}

#[allow(non_snake_case)]
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct LocalPackageConnection {
    pageInfo: NextPageInfo,
    edges: Vec<LocalPackageEdge>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct LocalPackageQuery {
    installed: LocalPackageConnection,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PackagesEdge {
    node: PackageInfo,
}

#[allow(non_snake_case)]
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct PackagesConnection {
    pageInfo: NextPageInfo,
    edges: Vec<PackagesEdge>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct PackagesQuery {
    packages: PackagesConnection,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct SourcesQuery {
    sources: Vec<packages::PackageSource>,
}

#[cfg(not(target_family = "wasm"))]
pub async fn get_package_sources(
    base_url: &reqwest::Url,
    client: &mut reqwest::Client,
    account: AccountNumber,
) -> Result<Vec<packages::PackageSource>, anyhow::Error> {
    let result: SourcesQuery = crate::gql_query(
        base_url,
        client,
        packages::SERVICE,
        format!(
            "query {{ sources(account: {}) {{ url account }} }}",
            serde_json::to_string(&account)?
        ),
    )
    .await?;
    Ok(result.sources)
}

impl PackageManifest {
    /// The accounts whose site this (installed) package keeps in `sites`
    /// and the package that replaces it does not: the site left `sites`
    /// (it is kept in Files now, or the package has none any more).
    pub fn accounts_leaving_sites(&self, new: &PackageManifest) -> Vec<AccountNumber> {
        let mut out = Vec::new();
        for file in &self.data {
            if !out.contains(&file.account)
                && !new.data.iter().any(|other| other.account == file.account)
            {
                out.push(file.account);
            }
        }
        out
    }
}

/// THE ONE WAY A SITE LEAVES `sites`: by `psibase install`, which asks the
/// chain first (that its http service and file store serve such a site,
/// what else the account has in `sites`) and resets the account's settings
/// there. An installer that cannot ask those questions (the Packages app's
/// plugin: it reaches its own service only) does not move a site: it
/// refuses the upgrade with these words. Upgrading CommonApi that way on a
/// chain whose http service is older took `/common/*` away from every
/// host, the Packages page included.
pub fn site_move_refused(
    name: &str,
    old: &PackageManifest,
    new: &PackageManifest,
) -> Option<String> {
    let leaving = old.accounts_leaving_sites(new);
    if leaving.is_empty() {
        return None;
    }
    let accounts = leaving
        .iter()
        .map(|a| a.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    Some(format!(
        "This upgrade of {name} moves the site of {accounts} out of `sites`. That step is made from the command line, which first asks the chain whether such a site will be served. Nothing was changed. Run:\n    psibase install --reinstall HttpServer Ipfs\n    psibase install --reinstall {name}"
    ))
}

/// What an account still has in `sites` that this install does not take
/// away: the paths `sites` holds for it that the package being replaced
/// does not list (a hand upload, a postinstall's `storeSys`, another
/// package's files). `sites` answers before the file store, so each would
/// go on being served, with `sites`' policy, over the same path of the
/// site in Files.
pub fn sites_rows_kept(
    account: AccountNumber,
    on_chain: &[String],
    old: Option<&PackageManifest>,
) -> Vec<String> {
    on_chain
        .iter()
        .filter(|path| {
            !old.is_some_and(|old| {
                old.data
                    .iter()
                    .any(|file| file.account == account && &file.filename == *path)
            })
        })
        .cloned()
        .collect()
}

/// ONE STORE PER ACCOUNT, ASKED OF THE CHAIN. For an account whose site a
/// package keeps in Files: what `sites` has for it now. Files that the
/// replaced package does not list, or a proxy, are refused: the installer
/// is not the account and cannot remove them, and left there they win.
///
/// Nothing is asked where `sites` is not on the chain.
#[cfg(not(target_family = "wasm"))]
pub async fn refuse_site_in_both(
    base_url: &reqwest::Url,
    client: &mut reqwest::Client,
    package: &str,
    account: AccountNumber,
    old: Option<&PackageManifest>,
) -> Result<(), anyhow::Error> {
    #[derive(serde::Deserialize)]
    struct Config {
        proxy: String,
    }
    #[derive(serde::Deserialize)]
    struct Node {
        path: String,
    }
    #[derive(serde::Deserialize)]
    struct Edge {
        node: Node,
    }
    #[derive(serde::Deserialize)]
    #[allow(non_snake_case)]
    struct PageInfo {
        hasNextPage: bool,
        // null where the account has no file there
        endCursor: Option<String>,
    }
    #[derive(serde::Deserialize)]
    #[allow(non_snake_case)]
    struct Content {
        pageInfo: PageInfo,
        edges: Vec<Edge>,
    }
    #[derive(serde::Deserialize)]
    #[allow(non_snake_case)]
    struct Answer {
        getConfig: Option<Config>,
        getContent: Content,
    }
    let mut paths = Vec::new();
    let mut after = String::new();
    loop {
        let answer: Answer = crate::gql_query(
            base_url,
            client,
            sites::SERVICE,
            format!(
                "query {{ getConfig(account: \"{account}\") {{ proxy }} getContent(account: \"{account}\", first: 100{after}) {{ pageInfo {{ hasNextPage endCursor }} edges {{ node {{ path }} }} }} }}"
            ),
        )
        .await
        .with_context(|| format!("Cannot ask `sites` what it has for {account}"))?;
        if let Some(config) = &answer.getConfig {
            if !config.proxy.is_empty() {
                Err(anyhow!(
                    "{package}: the account {account} has a proxy in `sites` ({}), and `sites` answers before the file store: its site in Files would not be the one served. Nothing was changed. The account clears it first (sites::clearProxy).",
                    config.proxy
                ))?
            }
        }
        paths.extend(
            answer
                .getContent
                .edges
                .into_iter()
                .map(|edge| edge.node.path),
        );
        let Some(cursor) = answer
            .getContent
            .pageInfo
            .endCursor
            .filter(|_| answer.getContent.pageInfo.hasNextPage)
        else {
            break;
        };
        after = format!(", after: \"{cursor}\"");
    }
    let kept = sites_rows_kept(account, &paths, old);
    if !kept.is_empty() {
        let shown = kept.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
        Err(anyhow!(
            "{package}: the account {account} has {} file(s) in `sites` that no package being replaced lists ({shown}{}), and `sites` answers before the file store: they would go on being served over the site in Files. Nothing was changed. The account removes them first (sites::remove, one per path).",
            kept.len(),
            if kept.len() > 5 { ", ..." } else { "" }
        ))?
    }
    Ok(())
}

/// THE SETTINGS A SITE LEAVES BEHIND IN `sites` when a package's site moves
/// out of it. `PackageManifest::upgrade` removes the old package's FILES
/// from `sites` (the account removes them, so the account is credited for
/// the storage). The account's settings row there (single-page mode, a
/// policy for every path, caching off) was written by the old package's
/// postinstall actions, which no manifest records: it is read here, and
/// what is not the default is put back to the default, from the account,
/// in the transaction that installs the new package. `sites` has no action
/// that deletes the row itself: a row of defaults is left, which answers
/// nothing, until `sites`' tables are retired. A proxy is not a package's
/// setting and is left alone.
///
/// Nothing is asked or done where `sites` is not on the chain.
#[cfg(not(target_family = "wasm"))]
pub async fn sites_settings_cleanup(
    base_url: &reqwest::Url,
    client: &mut reqwest::Client,
    old: &PackageManifest,
    new: &PackageManifest,
) -> Result<Vec<Action>, anyhow::Error> {
    #[derive(serde::Deserialize)]
    #[allow(non_snake_case)]
    struct Config {
        spa: bool,
        cache: bool,
        globalCsp: String,
    }
    #[derive(serde::Deserialize)]
    #[allow(non_snake_case)]
    struct Answer {
        getConfig: Option<Config>,
    }
    let mut out = Vec::new();
    for account in old.accounts_leaving_sites(new) {
        let answer: Answer = crate::gql_query(
            base_url,
            client,
            sites::SERVICE,
            format!("query {{ getConfig(account: \"{account}\") {{ spa cache globalCsp }} }}"),
        )
        .await?;
        let Some(config) = answer.getConfig else {
            continue;
        };
        if config.spa {
            out.push(sites::Wrapper::pack_from(account).enableSpa(false));
        }
        if !config.globalCsp.is_empty() {
            out.push(sites::Wrapper::pack_from(account).deleteCsp("*".to_string().into()));
        }
        if !config.cache {
            out.push(sites::Wrapper::pack_from(account).enableCache(true));
        }
    }
    Ok(out)
}

#[cfg(not(target_family = "wasm"))]
pub async fn get_installed_manifest(
    base_url: &reqwest::Url,
    client: &mut reqwest::Client,
    package: &str,
    owner: AccountNumber,
) -> Result<PackageManifest, anyhow::Error> {
    let url = packages::SERVICE
        .url(base_url)?
        .join(&manifest_path(package, owner))?;
    crate::as_json(client.get(url)).await
}

/// A value as it is written into a URL's query (`?key=value`): every byte
/// but a letter, a digit and `-`, `.`, `_`, `~` as `%XX`, which is what the
/// node's reader of a query undoes (libraries/psibase/common/src/Rpc.cpp,
/// `readQueryItem`). An account goes into a query through this: the `#` of
/// a hashed account's number begins a URL's FRAGMENT, which is never sent,
/// so the value would arrive empty.
pub fn query_value(text: &str) -> String {
    const WRITTEN_AS_IT_IS: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC
        .remove(b'-')
        .remove(b'.')
        .remove(b'_')
        .remove(b'~');
    percent_encoding::utf8_percent_encode(text, WRITTEN_AS_IT_IS).to_string()
}

/// Where `packages` serves the schema it holds for `service`.
pub fn schema_path(service: AccountNumber) -> String {
    format!("/schema?service={}", query_value(&service.to_string()))
}

/// Where `packages` serves the manifest of `owner`'s installed package `package`.
pub fn manifest_path(package: &str, owner: AccountNumber) -> String {
    format!(
        "/manifest?package={}&owner={}",
        query_value(package),
        query_value(&owner.to_string())
    )
}

#[cfg(test)]
mod query_tests {
    use super::*;

    /// A query as the C++ services' reader takes it apart
    /// (libraries/psibase/common/src/Rpc.cpp, `readQueryItem`): items at
    /// `&`, key and value at the first `=`, `%XX` undone and nothing else.
    fn read_as_cpp(query: &str) -> Vec<(String, String)> {
        let plain = |text: &str| {
            percent_encoding::percent_decode_str(text)
                .decode_utf8()
                .unwrap()
                .into_owned()
        };
        query
            .split('&')
            .map(|item| {
                let (key, value) = item.split_once('=').unwrap();
                (plain(key), plain(value))
            })
            .collect()
    }

    /// The same query as a Rust service's reader takes it apart
    /// ([`crate::HttpRequest::query`]: form fields, where `+` is a space).
    fn read_as_rust(path: &str, query: &str) -> Vec<(String, String)> {
        let request = crate::HttpRequest {
            target: format!("{path}?{query}").into(),
            ..Default::default()
        };
        let mut items: Vec<(String, String)> = request.query().into_iter().collect();
        items.sort();
        items
    }

    // An account written into the query of a request for a schema or a
    // manifest reaches the service as the account it is: also a hashed one
    // (`#...`, which unescaped begins the fragment, and a fragment is not
    // sent), also a numbered one (`+N`, a space to a reader of form fields).
    #[test]
    fn an_account_in_a_query_reaches_the_service_whole() {
        let base = url::Url::parse("https://packages.psibase.test/").unwrap();
        let hashed = AccountNumber::from_exact("tkbznonku").unwrap();
        assert_eq!(hashed.to_string(), "#lahl5g6q6hxia");
        assert!(!AccountNumber::from_exact("tkaghnhqw").unwrap().is_hashed());
        for name in [
            "tkaghnhqw",
            "tkbznonku",
            "tkbznonku+3",
            "abcdefghijklmnopqrstuvwx",
        ] {
            let account = AccountNumber::from_exact(name).unwrap();
            let text = account.to_string();

            let url = base.join(&schema_path(account)).unwrap();
            assert_eq!((url.path(), url.fragment()), ("/schema", None), "{name}");
            let query = url.query().unwrap();
            let sent = vec![("service".to_string(), text.clone())];
            assert_eq!(read_as_cpp(query), sent, "{name}");
            assert_eq!(read_as_rust("/schema", query), sent, "{name}");

            // A package's name is text: whatever it holds stays its own.
            for package in ["Tokens", "a b&owner=x#y+z%41"] {
                let url = base.join(&manifest_path(package, account)).unwrap();
                assert_eq!((url.path(), url.fragment()), ("/manifest", None), "{name}");
                let query = url.query().unwrap();
                assert_eq!(
                    read_as_cpp(query),
                    [
                        ("package".to_string(), package.to_string()),
                        ("owner".to_string(), text.clone())
                    ],
                    "{name} {package}"
                );
                assert_eq!(
                    read_as_rust("/manifest", query),
                    [
                        ("owner".to_string(), text.clone()),
                        ("package".to_string(), package.to_string())
                    ],
                    "{name} {package}"
                );
            }
        }
    }
}

/// Where `x-packages` keeps the manifest of the node-local package whose
/// file has this handle: the handle's text.
pub fn local_manifest_path(handle: &PackageHandle) -> String {
    format!("/manifest/{}", crate::package_handle_text(handle))
}

#[cfg(not(target_family = "wasm"))]
pub async fn get_local_manifest(
    base_url: &reqwest::Url,
    client: &mut reqwest::Client,
    handle: &PackageHandle,
) -> Result<PackageManifest, anyhow::Error> {
    let url = x_packages::SERVICE
        .url(base_url)?
        .join(&local_manifest_path(handle))?;
    crate::as_json(client.get(url)).await
}

#[cfg(not(target_family = "wasm"))]
pub async fn get_manifest<T: PackageRegistry + ?Sized>(
    reg: &T,
    base_url: &reqwest::Url,
    client: &mut reqwest::Client,
    package: &Meta,
    origin: &PackageOrigin,
) -> Result<PackageManifest, anyhow::Error> {
    match origin {
        PackageOrigin::Installed { owner } => {
            get_installed_manifest(base_url, client, &package.name, *owner).await
        }
        PackageOrigin::Repo { handle, file } => {
            let package = reg
                .get_by_info(&package.info(*handle, file.clone()))
                .await?;
            Ok(package.manifest())
        }
        PackageOrigin::Local { handle } => get_local_manifest(base_url, client, handle).await,
    }
}

fn max_version(versions: &HashMap<String, (Meta, PackageOrigin)>) -> Result<&str, anyhow::Error> {
    let mut iter = versions.keys();
    let mut result = iter.next().ok_or_else(|| anyhow!("No version"))?;
    for version in iter {
        if Version::new(&result)? < Version::new(&version)? {
            result = version
        }
    }
    Ok(&*result)
}

fn check_destination(packages: &Vec<PackageOp>, local: bool) -> Result<(), anyhow::Error> {
    for package in packages {
        match package {
            PackageOp::Install(info) | PackageOp::Replace(_, info) => {
                match (info.is_local(), local) {
                    (Some(true), false) => {
                        Err(anyhow!(
                            "The package you are installing, or one of its dependencies ({}), is a local package. Local packages must be installed with the `--local` flag.",
                            &info.name
                        ))?
                    }
                    (Some(false), true) => {
                        Err(anyhow!(
                            "The package you are installing, or one of its dependencies ({}), is not a local package. Remove the `--local` flag to install this package.",
                            &info.name
                        ))?
                    }
                    _ => {}
                }
            }
            PackageOp::Remove(_) => {}
        }
    }
    Ok(())
}

impl PackageList {
    pub fn new() -> PackageList {
        PackageList {
            packages: HashMap::new(),
            recorded: HashMap::new(),
            index: Vec::new(),
        }
    }
    #[cfg(not(target_family = "wasm"))]
    pub async fn installed(
        base_url: &reqwest::Url,
        client: &mut reqwest::Client,
    ) -> Result<Self, anyhow::Error> {
        let mut end_cursor: Option<String> = None;
        let mut result = PackageList::new();
        loop {
            let data = crate::gql_query::<InstalledQuery>(base_url, client, packages::SERVICE,
                                                          format!("query {{ installed(first: 100, after: {}) {{ pageInfo {{ hasNextPage endCursor }} edges {{ node {{ name version description depends {{ name version }}  accounts services exports {{ name service }} owner handle }} }} }} }}", serde_json::to_string(&end_cursor)?))
                .await.with_context(|| "Failed to list installed packages")?;
            for edge in data.installed.edges {
                result.insert_installed(edge.node);
            }
            if !data.installed.pageInfo.hasNextPage {
                break;
            }
            end_cursor = data.installed.pageInfo.endCursor;
        }
        Ok(result)
    }
    #[cfg(not(target_family = "wasm"))]
    pub async fn local_installed(
        base_url: &reqwest::Url,
        client: &mut reqwest::Client,
    ) -> Result<Self, anyhow::Error> {
        let mut end_cursor: Option<String> = None;
        let mut result = PackageList::new();
        loop {
            let data = crate::gql_query::<LocalPackageQuery>(base_url, client, x_packages::SERVICE,
                                                             format!("query {{ installed(first: 100, after: {}) {{ pageInfo {{ hasNextPage endCursor }} edges {{ node {{ name version description depends {{ name version }} accounts services exports {{ name service }} handle }} }} }} }}", serde_json::to_string(&end_cursor)?))
                .await.with_context(|| "Failed to list installed packages")?;
            for edge in data.installed.edges {
                result.insert_local(edge.node);
            }
            if !data.installed.pageInfo.hasNextPage {
                break;
            }
            end_cursor = data.installed.pageInfo.endCursor;
        }
        Ok(result)
    }
    pub fn from_registry<T: PackageRegistry + ?Sized>(reg: &T) -> Result<Self, anyhow::Error> {
        let mut result = PackageList::new();
        for package in reg.index()? {
            result.insert_info(package);
        }
        Ok(result)
    }
    pub fn insert(&mut self, meta: Meta, origin: PackageOrigin) {
        let name = meta.name.clone();
        let version = meta.version.clone();
        self.packages
            .entry(name)
            .or_insert(HashMap::new())
            .insert(version, (meta, origin));
    }
    pub fn insert_info(&mut self, info: PackageInfo) {
        self.index.push(info.clone());
        self.insert(
            info.meta(),
            PackageOrigin::Repo {
                handle: info.handle,
                file: info.file.clone(),
            },
        );
    }
    pub fn insert_installed(&mut self, info: InstalledPackageInfo) {
        self.recorded.insert(info.name.clone(), info.handle);
        self.insert(info.meta(), PackageOrigin::Installed { owner: info.owner });
    }
    /// Of a list of installed packages: the handle of the file `name` was
    /// installed from.
    pub fn recorded_handle(&self, name: &str) -> Option<&PackageHandle> {
        self.recorded.get(name)
    }
    fn with_recorded_handle(&self) -> Vec<(Meta, PackageHandle)> {
        let mut result = vec![];
        for (name, versions) in &self.packages {
            if let Some(handle) = self.recorded.get(name) {
                for (meta, _) in versions.values() {
                    result.push((meta.clone(), *handle));
                }
            }
        }
        result
    }
    pub fn insert_local(&mut self, info: LocalPackageInfo) {
        self.recorded.insert(info.name.clone(), info.handle);
        self.insert(
            info.meta(),
            PackageOrigin::Local {
                handle: info.handle,
            },
        )
    }
    pub fn remove_all_versions(&mut self, name: &str) {
        self.recorded.remove(name);
        self.packages.remove(name);
    }

    pub fn contains_package(&self, name: &str) -> bool {
        self.packages.get(name).is_some()
    }

    fn contains_version(&self, name: &str, version: &str) -> bool {
        if let Some(packages) = self.packages.get(name) {
            return packages.contains_key(version);
        }
        return false;
    }
    fn as_upgradable(&self) -> Vec<(Meta, PackageDisposition)> {
        let mut result = vec![];
        for (_, versions) in &self.packages {
            for (version, (meta, _)) in versions {
                result.push((meta.clone(), PackageDisposition::upgradable(version)));
            }
        }
        result
    }
    pub async fn resolve_changes<T: PackageRegistry + ?Sized>(
        &self,
        reg: &T,
        packages: &[String],
        reinstall: bool,
        local: bool,
    ) -> Result<Vec<PackageOp>, anyhow::Error> {
        let index = reg.index()?;
        let result = solve_dependencies(
            index,
            make_refs(packages)?,
            self.as_upgradable(),
            reinstall,
            PackagePreference::Latest,
            PackagePreference::Current,
        )?;
        check_destination(&result, local)?;
        Ok(result)
    }
    pub async fn resolve_upgrade<T: PackageRegistry + ?Sized>(
        &self,
        reg: &T,
        packages: &[String],
        pref: PackagePreference,
        local: bool,
    ) -> Result<Vec<PackageOp>, anyhow::Error> {
        self.upgrade_ops(reg.index()?, packages, pref, local)
    }
    /// What an upgrade does, given the packages offered (`index`).
    pub fn upgrade_ops(
        &self,
        index: Vec<PackageInfo>,
        packages: &[String],
        pref: PackagePreference,
        local: bool,
    ) -> Result<Vec<PackageOp>, anyhow::Error> {
        let mut result = solve_dependencies(
            index.clone(),
            make_refs(packages)?,
            self.as_upgradable(),
            false,
            pref,
            if packages.is_empty() {
                pref
            } else {
                PackagePreference::Current
            },
        )?;
        // A package at the version installed whose file is another one is
        // an update too: every build makes its packages at one version.
        add_changed_packages(&mut result, &index, &self.with_recorded_handle(), packages)?;
        check_destination(&result, local)?;
        Ok(result)
    }
    pub fn into_info(self) -> Vec<(Meta, PackageOrigin)> {
        let mut result = vec![];
        for (_, versions) in self.packages {
            for (_, item) in versions {
                result.push(item);
            }
        }
        result.sort_unstable_by(|lhs, rhs| {
            (&lhs.0.name, &lhs.0.version).cmp(&(&rhs.0.name, &rhs.0.version))
        });
        result
    }
    // If self is the current set of installed packages, returns the
    // set of installed packages after ops are applied.
    pub fn into_updated<R: Read + Seek>(
        mut self,
        ops: &Vec<PackageOpFull<R>>,
        owner: AccountNumber,
    ) -> Self {
        for op in ops {
            match op {
                PackageOpFull::Install(package) => {
                    self.recorded
                        .insert(package.name().to_string(), *package.handle());
                    self.insert(package.meta().clone(), PackageOrigin::Installed { owner });
                }
                PackageOpFull::Replace(old, package) => {
                    self.packages.remove(&old.name);
                    self.recorded.remove(&old.name);
                    self.recorded
                        .insert(package.name().to_string(), *package.handle());
                    self.insert(package.meta().clone(), PackageOrigin::Installed { owner });
                }
                PackageOpFull::Remove(meta) => {
                    self.packages.remove(&meta.name);
                    self.recorded.remove(&meta.name);
                }
            }
        }
        self
    }
    pub fn get_by_ref(
        &self,
        package: &PackageRef,
    ) -> Result<Option<&(Meta, PackageOrigin)>, anyhow::Error> {
        if let Some(versions) = self.packages.get(&package.name) {
            let mut found: Option<&(Meta, PackageOrigin)> = None;
            for (version, item) in versions {
                if version_match(&package.version, version)? {
                    if found.map_or(Ok::<bool, anyhow::Error>(true), |prev| {
                        Ok(Version::new(&prev.0.version)? < Version::new(version)?)
                    })? {
                        found = Some(item)
                    }
                }
            }
            Ok(found)
        } else {
            Ok(None)
        }
    }
    pub fn get_by_name(
        &self,
        package: &str,
    ) -> Result<Option<&(Meta, PackageOrigin)>, anyhow::Error> {
        self.get_by_ref(&make_ref(package)?)
    }
    pub fn max_versions(&self) -> Result<Vec<(&str, &str)>, anyhow::Error> {
        let mut result = Vec::new();
        for (name, versions) in &self.packages {
            result.push((name.as_str(), max_version(versions)?));
        }
        result.sort_unstable();
        Ok(result)
    }
    /// Of a registry's list: whether it has `package` at `version` in a
    /// file other than the one installed (`recorded`). This is
    /// [`changed_at_same_version`] over the registry's whole index, the
    /// rule `upgrade` replaces by: what is listed as changed is what an
    /// upgrade replaces.
    pub fn has_changed(&self, package: &str, version: &str, recorded: &PackageHandle) -> bool {
        changed_at_same_version(&self.index, package, version, recorded).is_some()
    }
    pub fn get_update(&self, package: &str, version: &str) -> Result<Option<&str>, anyhow::Error> {
        Ok(if let Some(versions) = self.packages.get(package) {
            let best = max_version(versions)?;
            if Version::new(version)? < Version::new(best)? {
                Some(best)
            } else {
                None
            }
        } else {
            None
        })
    }
}
