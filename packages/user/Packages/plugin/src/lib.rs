use psibase_plugin_workspace_hack as _;

#[allow(warnings)]
mod bindings;
use bindings::*;

mod errors;
use errors::ErrorType;

use serde::{Deserialize, Serialize};

use host::client::api as Client;
use host::http::api as Server;
use host::types::types as HostTypes;

use crate::bindings::transact::plugin::api::{add_action_to_transaction, propose};
use crate::packages::plugin::types;
use bindings::host::accounts::api as HostAccounts;
use exports::packages::plugin::private_api::Guest as PrivateApi;
use exports::packages::plugin::queries::Guest as Queries;
use setcode::plugin::api as SetCode;
use sites::plugin::api as Sites;

use psibase::services::packages::PackageSource;
use psibase::{
    fetch_all_schemas, make_refs, method, solve_dependencies, AccountNumber, Action,
    EssentialServices, InstalledPackageInfo, PackageDisposition, PackageList, PackageManifest,
    PackagedService, SchemaFetcher, SchemaMap, ServiceSchema, ServiceWrapper, StagedUpload,
    TransactionBuilder,
};

use psibase::services::{
    ipfs as FilesService, packages as PackagesService, setcode as SetCodeService,
    sites as SitesService,
};

use async_trait::async_trait;
use futures::executor::block_on;
use std::cell::Cell;
use std::io::Cursor;

impl From<types::PackageRef> for psibase::PackageRef {
    fn from(value: types::PackageRef) -> psibase::PackageRef {
        psibase::PackageRef {
            name: value.name,
            version: value.version,
        }
    }
}

impl From<psibase::PackageRef> for types::PackageRef {
    fn from(value: psibase::PackageRef) -> types::PackageRef {
        types::PackageRef {
            name: value.name,
            version: value.version,
        }
    }
}

impl From<types::PackageExport> for psibase::PackageExport {
    fn from(value: types::PackageExport) -> psibase::PackageExport {
        psibase::PackageExport {
            name: value.name,
            service: value.service.parse().unwrap(),
        }
    }
}

impl From<psibase::PackageExport> for types::PackageExport {
    fn from(value: psibase::PackageExport) -> types::PackageExport {
        types::PackageExport {
            name: value.name,
            service: value.service.to_string(),
        }
    }
}

impl From<types::PackageInfo> for psibase::PackageInfo {
    fn from(value: types::PackageInfo) -> Self {
        psibase::PackageInfo {
            name: value.name,
            version: value.version,
            scope: value.scope,
            description: value.description,
            depends: value.depends.into_iter().map(|d| d.into()).collect(),
            accounts: value
                .accounts
                .into_iter()
                .map(|a| a.parse().unwrap())
                .collect(),
            services: value
                .services
                .into_iter()
                .map(|a| a.parse().unwrap())
                .collect(),
            exports: value.exports.into_iter().map(|e| e.into()).collect(),
            handle: value
                .handle
                .try_into()
                .expect("the handle of a package file is 36 bytes"),
            file: value.file,
        }
    }
}

impl From<psibase::PackageInfo> for types::PackageInfo {
    fn from(value: psibase::PackageInfo) -> Self {
        types::PackageInfo {
            name: value.name,
            version: value.version,
            scope: value.scope,
            description: value.description,
            depends: value.depends.into_iter().map(|d| d.into()).collect(),
            accounts: value.accounts.into_iter().map(|a| a.to_string()).collect(),
            services: value.services.into_iter().map(|a| a.to_string()).collect(),
            exports: value.exports.into_iter().map(|e| e.into()).collect(),
            handle: value.handle.to_vec(),
            file: value.file,
        }
    }
}

impl From<types::PackagePreference> for psibase::PackagePreference {
    fn from(value: types::PackagePreference) -> Self {
        match value {
            types::PackagePreference::Best => psibase::PackagePreference::Latest,
            types::PackagePreference::Compatible => psibase::PackagePreference::Compatible,
            types::PackagePreference::Current => psibase::PackagePreference::Current,
        }
    }
}

impl From<psibase::Meta> for types::Meta {
    fn from(value: psibase::Meta) -> Self {
        types::Meta {
            name: value.name,
            version: value.version,
            scope: value.scope,
            description: value.description,
            depends: value.depends.into_iter().map(|d| d.into()).collect(),
            accounts: value.accounts.into_iter().map(|a| a.to_string()).collect(),
            services: value.services.into_iter().map(|a| a.to_string()).collect(),
            exports: value.exports.into_iter().map(|e| e.into()).collect(),
        }
    }
}

impl From<types::Meta> for psibase::Meta {
    fn from(value: types::Meta) -> Self {
        psibase::Meta {
            name: value.name,
            version: value.version,
            scope: value.scope,
            description: value.description,
            depends: value.depends.into_iter().map(|d| d.into()).collect(),
            accounts: value
                .accounts
                .into_iter()
                .map(|a| a.parse().unwrap())
                .collect(),
            services: value
                .services
                .into_iter()
                .map(|a| a.parse().unwrap())
                .collect(),
            exports: value.exports.into_iter().map(|e| e.into()).collect(),
        }
    }
}

impl From<psibase::PackageOp> for types::PackageOpInfo {
    fn from(value: psibase::PackageOp) -> Self {
        match value {
            psibase::PackageOp::Install(new) => types::PackageOpInfo {
                old: None,
                new: Some(new.into()),
            },
            psibase::PackageOp::Replace(old, new) => types::PackageOpInfo {
                old: Some(old.into()),
                new: Some(new.into()),
            },
            psibase::PackageOp::Remove(old) => types::PackageOpInfo {
                old: Some(old.into()),
                new: None,
            },
        }
    }
}

impl TryFrom<types::PackageOpFull> for psibase::PackageOpFull<Cursor<Vec<u8>>> {
    type Error = HostTypes::Error;
    fn try_from(value: types::PackageOpFull) -> Result<Self, Self::Error> {
        let new = value
            .new
            .map(|package| PackagedService::new(Cursor::new(package)))
            .transpose()
            .map_err(|e| ErrorType::PackageFormatError(e.to_string()))?;
        match (value.old, new) {
            (None, Some(new)) => Ok(psibase::PackageOpFull::Install(new)),
            (Some(old), Some(new)) => Ok(psibase::PackageOpFull::Replace(old.into(), new)),
            (Some(old), None) => Ok(psibase::PackageOpFull::Remove(old.into())),
            (None, None) => Err(ErrorType::PackageFormatError(format!("Empty install op")))?,
        }
    }
}

struct PackagesPlugin;

fn assert_caller_config_or_self(context: &str) {
    assert!(
        Client::get_sender() == "config" || Client::get_sender() == Client::get_receiver(),
        "{} can only be called by config",
        context
    );
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct QueryRoot<T> {
    data: T,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct SourcesQuery {
    sources: Vec<types::PackageSource>,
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

type InstalledRoot = QueryRoot<InstalledQuery>;

fn get_installed_packages() -> Result<Vec<psibase::InstalledPackageInfo>, HostTypes::Error> {
    let mut end_cursor: Option<String> = None;
    let mut result = Vec::new();
    loop {
        let json = Server::post_graphql_get_json(
            &format!("query {{ installed(first: 100, after: {}) {{ pageInfo {{ hasNextPage endCursor }} edges {{ node {{ name version description depends {{ name version }}  accounts services exports {{ name service }}  owner handle }} }} }} }}", serde_json::to_string(&end_cursor).unwrap())).map_err(|e| ErrorType::QueryError(e.message))?;
        let root: InstalledRoot =
            serde_json::from_str(&json).map_err(|e| ErrorType::QueryError(e.to_string()))?;
        for edge in root.data.installed.edges {
            result.push(edge.node);
        }
        if !root.data.installed.pageInfo.hasNextPage {
            break;
        }
        end_cursor = root.data.installed.pageInfo.endCursor;
    }
    Ok(result)
}

fn as_upgradable(
    packages: &[psibase::InstalledPackageInfo],
) -> Vec<(psibase::Meta, PackageDisposition)> {
    packages
        .iter()
        .map(|package| {
            (
                package.meta(),
                PackageDisposition::upgradable(&package.version),
            )
        })
        .collect()
}

fn get_installed_manifest(
    package: &str,
    owner: AccountNumber,
) -> Result<PackageManifest, HostTypes::Error> {
    let json = Server::get_json(&format!("/manifest?package={}&owner={}", package, owner))?;
    Ok(serde_json::from_str(&json).map_err(|e| ErrorType::JsonError(e.to_string()))?)
}

struct PluginSchemaFetcher;

#[async_trait(?Send)]
impl SchemaFetcher for PluginSchemaFetcher {
    async fn fetch_schema(&self, service: AccountNumber) -> Result<ServiceSchema, anyhow::Error> {
        Ok(serde_json::from_str(&Server::get_json(&format!(
            "/schema?service={service}"
        ))?)?)
    }
}

#[allow(non_snake_case)]
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct NewAccountsQuery {
    newAccounts: Vec<AccountNumber>,
}

fn get_package_accounts(
    ops: &[types::PackageOpFull],
) -> Result<Vec<AccountNumber>, HostTypes::Error> {
    let mut result = Vec::new();
    for op in ops {
        if let Some(new) = &op.new {
            let package = PackagedService::new(Cursor::new(&new[..]))
                .map_err(|e| ErrorType::PackageFormatError(e.to_string()))?;
            result.extend_from_slice(package.get_accounts());
        }
    }
    Ok(result)
}

fn get_accounts_to_create(
    accounts: &[AccountNumber],
    sender: AccountNumber,
) -> Result<Vec<AccountNumber>, HostTypes::Error> {
    let json = Server::post_graphql_get_json(&format!(
        "query {{ newAccounts(accounts: {}, owner: {}) }}",
        serde_json::to_string(accounts).unwrap(),
        serde_json::to_string(&sender).unwrap(),
    ))?;
    let result: QueryRoot<NewAccountsQuery> =
        serde_json::from_str(&json).map_err(|e| ErrorType::JsonError(e.to_string()))?;
    Ok(result.data.newAccounts)
}

fn apply_packages<
    R,
    F: Fn(Vec<Action>) -> Result<R, anyhow::Error>,
    G: Fn(Vec<Action>) -> Result<R, anyhow::Error>,
>(
    ops: Vec<psibase::PackageOpFull<Cursor<Vec<u8>>>>,
    mut uploader: StagedUpload,
    out: &mut TransactionBuilder<R, F>,
    files: &mut TransactionBuilder<R, G>,
    sender: AccountNumber,
    compression_level: u32,
    installed: PackageList,
    schemas: SchemaMap,
) -> Result<(), HostTypes::Error> {
    let updated_packages = installed.into_updated(&ops, sender);
    for mut op in ops {
        let mut old_manifest = None;
        match &op {
            psibase::PackageOpFull::Install(package) => {
                out.set_label(format!(
                    "Installing {}-{}",
                    package.name(),
                    package.version()
                ));
            }
            psibase::PackageOpFull::Replace(old, package) => {
                out.set_label(format!(
                    "Updating {}-{} -> {}-{}",
                    &old.name,
                    &old.version,
                    package.name(),
                    package.version()
                ));
                let installed = get_installed_manifest(&old.name, sender)?;
                // A site leaves `sites` by the command line and no other
                // way (psibase::site_move_refused): this plugin reaches its
                // own service only, and cannot ask the chain what that
                // installer asks first.
                if let Some(words) =
                    psibase::site_move_refused(package.name(), &installed, &package.manifest())
                {
                    return Err(ErrorType::PackageResolutionError(words).into());
                }
                old_manifest = Some((installed, old.name.clone()));
            }
            psibase::PackageOpFull::Remove(old) => {
                out.set_label(format!("Removing {}", old.name));
                let old_manifest = get_installed_manifest(&old.name, sender)?;
                old_manifest.remove(&old.name, out).unwrap();
            }
        }
        if let Some(package) = op.new() {
            files.set_label(format!(
                "Uploading files for {}-{}",
                package.name(),
                package.version()
            ));
            // The chain is not asked here what Files already has of a
            // package's site: all of it is uploaded (what is there
            // already is not stored again).
            let groups = psibase::package_actions(
                package,
                old_manifest
                    .as_ref()
                    .map(|(manifest, name)| (manifest, name.as_str())),
                Some(&mut uploader),
                sender,
                compression_level,
                &schemas,
                &updated_packages,
            )
            .map_err(|e| ErrorType::PackageFormatError(e.to_string()))?;
            files
                .push_all(std::mem::take(&mut uploader.actions))
                .unwrap();
            // The file trees and folders of a site kept in Files name the
            // uploaded chunks and each other: in order, before the
            // package's own transaction.
            out.push_all(std::mem::take(&mut uploader.structure))
                .unwrap();
            out.push_all(groups).unwrap();
        }
    }
    Ok(())
}

impl Queries for PackagesPlugin {
    fn get_installed_packages() -> Result<Vec<types::Meta>, HostTypes::Error> {
        Ok(get_installed_packages()?
            .into_iter()
            .map(|p| p.meta().into())
            .collect())
    }
    fn get_sources(owner: String) -> Result<Vec<types::PackageSource>, HostTypes::Error> {
        let owner: AccountNumber = owner.parse().unwrap();
        let json = Server::post_graphql_get_json(&format!(
            "query {{ sources(account: {}) {{ url account }} }}",
            serde_json::to_string(&owner).unwrap(),
        ))?;
        let result: QueryRoot<SourcesQuery> =
            serde_json::from_str(&json).map_err(|e| ErrorType::JsonError(e.to_string()))?;
        Ok(result.data.sources)
    }
    fn get_installed() -> Result<Vec<types::InstalledPackage>, HostTypes::Error> {
        Ok(get_installed_packages()?
            .into_iter()
            .map(|p| types::InstalledPackage {
                meta: p.meta().into(),
                owner: p.owner.to_string(),
                handle: p.handle.to_vec(),
            })
            .collect())
    }
    fn get_schema(service: String) -> Result<Option<String>, HostTypes::Error> {
        let service =
            AccountNumber::from_exact(&service).map_err(|e| ErrorType::JsonError(e.to_string()))?;
        Ok(Server::get_json(&format!("/schema?service={service}")).ok())
    }
}

impl PrivateApi for PackagesPlugin {
    fn resolve_packages(
        index: Vec<types::PackageInfo>,
        packages: Vec<String>,
        request_pref: types::PackagePreference,
        non_request_pref: types::PackagePreference,
    ) -> Result<Vec<types::PackageOpInfo>, HostTypes::Error> {
        assert_caller_config_or_self("resolve_packages");

        let index: Vec<psibase::PackageInfo> = index.into_iter().map(|p| p.into()).collect();
        let installed = get_installed_packages()?;
        let mut ops = solve_dependencies(
            index.clone(),
            make_refs(&packages).unwrap(),
            as_upgradable(&installed),
            false,
            request_pref.into(),
            non_request_pref.into(),
        )
        .map_err(|e| ErrorType::PackageResolutionError(e.to_string()))?;
        // A package asked for that is installed at the version offered, from
        // another file than the one offered, is installed again: every build
        // makes its packages at one version (psibase::changed_at_same_version,
        // the comparison `psibase upgrade` makes).
        if !packages.is_empty() {
            let recorded: Vec<_> = installed.iter().map(|p| (p.meta(), p.handle)).collect();
            psibase::add_changed_packages(&mut ops, &index, &recorded, &packages)
                .map_err(|e| ErrorType::PackageResolutionError(e.to_string()))?;
        }
        Ok(ops.into_iter().map(|op| op.into()).collect())
    }
    fn build_transactions(
        owner: String,
        packages: Vec<types::PackageOpFull>,
        compression_level: u8,
    ) -> Result<(Vec<Vec<u8>>, Vec<Vec<u8>>), HostTypes::Error> {
        assert_caller_config_or_self("build_transactions");
        let id = getrandom::u64().unwrap();

        let index_cell = Cell::new(0);

        let mut installed = PackageList::new();
        for package in get_installed_packages()? {
            installed.insert_installed(package)
        }

        let sender: AccountNumber = owner.parse().unwrap();

        // TODO: Use the list that we fetched in resolve
        let mut installed = PackageList::new();
        for package in get_installed_packages()? {
            installed.insert_installed(package);
        }

        let build_transaction = |mut actions: Vec<Action>| -> Result<Vec<u8>, anyhow::Error> {
            let index = index_cell.get();
            index_cell.set(index + 1);
            actions.insert(
                0,
                PackagesService::Wrapper::pack_from(sender).checkOrder(id.clone(), index),
            );
            Ok(psio::to_pssz(&actions))
        };

        let action_limit: usize = 1024 * 1024;

        let mut trx_builder = TransactionBuilder::new(action_limit, build_transaction);

        // We don't need to create the accounts first anymore,
        // but the query checks that any accounts that already
        // exist have the right owner.
        get_accounts_to_create(&get_package_accounts(&packages)?, sender)?;

        let user = HostAccounts::get_current_user().ok_or(ErrorType::NoLoggedInUser)?;
        let uploader = StagedUpload::new(id, user.parse().unwrap());

        let mut upload_builder = TransactionBuilder::new(
            action_limit,
            |actions: Vec<Action>| -> Result<Vec<u8>, anyhow::Error> {
                Ok(psio::to_pssz(&actions))
            },
        );
        let mut packages = packages
            .into_iter()
            .map(|op| op.try_into())
            .collect::<Result<Vec<_>, _>>()?;
        let mut schemas = SchemaMap::new();
        block_on(fetch_all_schemas(
            &packages,
            &PluginSchemaFetcher,
            &mut schemas,
        ))
        .map_err(|e| ErrorType::JsonError(e.to_string()))?;
        psibase::sort_package_ops(
            &mut packages,
            &installed,
            &schemas,
            &EssentialServices::empty(),
        )
        .map_err(|e| ErrorType::PackageResolutionError(e.to_string()))?;
        apply_packages(
            packages,
            uploader,
            &mut trx_builder,
            &mut upload_builder,
            sender,
            compression_level.into(),
            installed,
            schemas,
        )?;

        if trx_builder.num_transactions() != 0 {
            trx_builder
                .push(PackagesService::Wrapper::pack_from(sender).removeOrder(id.clone()))
                .unwrap();
        }

        let mut upload_transactions = Vec::new();
        for (_label, group, _carry) in upload_builder.finish().unwrap() {
            for tx in group {
                upload_transactions.push(tx)
            }
        }
        let mut install_transactions = Vec::new();
        for (_label, group, _carry) in trx_builder.finish().unwrap() {
            for tx in group {
                install_transactions.push(tx)
            }
        }
        Ok((upload_transactions, install_transactions))
    }
    // Only callable by the UI.
    //
    // One transaction of a package's data, sent AS THE PERSON SIGNED IN,
    // before the install is proposed: a file for `sites`, a service's code
    // to stage, the chunks of a site kept in Files (`ipfs::putChunks`). The
    // chunks are held by that person until the install's file trees and
    // folders name them, exactly as `psibase install` uploads them as its
    // proposer. An action this does not know how to send is REFUSED: a
    // step left out here leaves an install that names what was never sent.
    fn push_data(tx: Vec<u8>) -> Result<(), HostTypes::Error> {
        assert_caller_config_or_self("push_data");

        let user = HostAccounts::get_current_user().ok_or(ErrorType::NoLoggedInUser)?;
        // The person BY NUMBER: an action's sender is a number, and the
        // text of a hashed account's number (`#...`) is not its name.
        let user = AccountNumber::from_exact(&user)
            .ok()
            .filter(|user| user.value != 0)
            .ok_or(ErrorType::NoLoggedInUser)?;
        let tx = psio::from_pssz::<Vec<Action>>(&tx).unwrap();
        let mut chunks: Vec<Action> = Vec::new();
        for action in tx {
            if action.service == SitesService::SERVICE && action.method == method!("storeSys") {
                let data =
                    psio::from_pssz::<SitesService::action_structs::storeSys>(&action.rawData)
                        .unwrap();
                let file = Sites::File {
                    path: data.path.to_string_lossy().into_owned(),
                    content_type: data.contentType,
                    content: data.content,
                };
                if let Some(encoding) = data.contentEncoding {
                    Sites::upload_encoded(&file, &encoding)?
                } else {
                    Sites::upload(&file, 0)?
                }
            } else if action.service == SetCodeService::SERVICE
                && action.method == method!("stageCode")
            {
                let data =
                    psio::from_pssz::<SetCodeService::action_structs::stageCode>(&action.rawData)
                        .unwrap();
                assert!(data.vmType == 0);
                assert!(data.vmVersion == 0);
                // The staged code is the stream the package tool made,
                // with the size it stated for it: handed on as they are.
                SetCode::stage_service_code(
                    &data.service.to_string(),
                    data.id,
                    data.inflatedSize,
                    &data.code,
                )
            } else if action.service == FilesService::SERVICE
                && action.method == method!("putChunks")
                && action.sender == user
            {
                chunks.push(action);
            } else {
                return Err(ErrorType::UnknownUpload(format!(
                    "{}::{} from {}",
                    action.service, action.method, action.sender
                ))
                .into());
            }
        }
        if !chunks.is_empty() {
            // The Files service has no plugin of this kind to hand chunks
            // to, and a plugin adds actions for its own service only. The
            // one way this plugin has to send another service's action as
            // the person is a proposal of theirs that runs at once: every
            // action in it is their own, so their proposing it is all the
            // approval it needs, and it runs in the transaction that
            // proposes it.
            propose(
                &chunks.into_iter().map(|a| a.into()).collect::<Vec<_>>(),
                true,
            )?;
        }
        Ok(())
    }
    fn propose_install(tx: Vec<u8>) -> Result<(), HostTypes::Error> {
        assert_caller_config_or_self("propose_install");

        let tx = psio::from_pssz::<Vec<Action>>(&tx).unwrap();
        propose(&tx.into_iter().map(|a| a.into()).collect::<Vec<_>>(), true)
    }

    fn set_account_sources(accounts: Vec<String>) -> Result<(), HostTypes::Error> {
        assert_caller_config_or_self("set_account_sources");

        let packed_args = psio::to_pssz(&psibase::services::packages::action_structs::setSources {
            sources: accounts
                .into_iter()
                .map(|account| PackageSource {
                    account: Some(account.parse().unwrap()),
                    url: None,
                })
                .collect(),
        });

        add_action_to_transaction(
            <psibase::services::packages::action_structs::setSources as psio::interface::Method>::NAME,
            &packed_args,
        )?;
        Ok(())
    }
}

impl From<Action> for transact::plugin::types::Action {
    fn from(action: Action) -> Self {
        transact::plugin::types::Action {
            sender: action.sender.to_string(),
            service: action.service.to_string(),
            method: action.method.to_string(),
            raw_data: action.rawData,
        }
    }
}

bindings::export!(PackagesPlugin with_types_in bindings);
