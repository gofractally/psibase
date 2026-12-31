use crate as psibase;
use crate::services::{accounts, auth_any, auth_delegate, auth_sig, producers, transact};
use crate::{
    account, get_schemas, method_raw, set_auth_service_action, set_key_action,
    validate_dependencies, AccountName, AccountNumber, Action, AnyPublicKey, Claim,
    EssentialServices, GenesisActionData, MethodNumber, PackageList, PackageOrigin,
    PackagedService, Producer, SchemaMap, ServiceWrapper, SignedTransaction, Tapos, TimePointSec,
    Transaction, TransactionBuilder,
};

use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::io::{Read, Seek};

macro_rules! method {
    ($name:expr) => {
        MethodNumber::new(method_raw!($name))
    };
}

/// The account that holds the node's key for the producer's account
/// until the person's own key takes the account over (seven characters:
/// no account made later can have the name).
pub const FOUNDER_KEY_ACCOUNT: AccountNumber = account!("fndrkey");

/// How the first producer's account is authorized when the chain starts.
#[derive(Clone, Copy)]
pub enum ProducerAccount<'a> {
    /// Anybody acts as it (auth-any): a chain for tests.
    Open,
    /// It is on auth-sig with this key.
    Key(&'a AnyPublicKey),
    /// A node holds this key for it: the account is on auth-delegate,
    /// owned by [`FOUNDER_KEY_ACCOUNT`], which is on auth-sig with the
    /// key. The person then moves the account to a key of their own in one
    /// transaction sent as the account and signed with this key: auth-sig's
    /// `setKeys`, then accounts' `setAuthServ` to auth-sig. Nothing waits
    /// (the account was never on auth-sig), and afterwards this key
    /// authorizes nothing of the account.
    HeldByNode(&'a AnyPublicKey),
}

impl<'a> ProducerAccount<'a> {
    pub fn of_key(key: &'a Option<AnyPublicKey>) -> Self {
        match key {
            Some(key) => Self::Key(key),
            None => Self::Open,
        }
    }
}

/// What a boot sends to leave `producer` held by a node's key
/// ([`ProducerAccount::HeldByNode`]), in its order, after the account
/// itself was made on auth-delegate: [`FOUNDER_KEY_ACCOUNT`] is made, given
/// `key` and put on auth-sig; then it is made the owner of `producer`,
/// which is put on auth-delegate. The one statement of it: the boot pushes
/// these, and a test that needs such a chain boots it with these.
pub fn held_by_node_actions(producer: AccountNumber, key: &AnyPublicKey) -> Vec<Action> {
    vec![
        // (made by accounts itself, as the system's accounts are: a name
        // this short is nobody else's to make; and with an auth service
        // that is not auth-sig, whose setKeys is for an account that does
        // not use it yet)
        accounts::Wrapper::pack().newAccount(
            FOUNDER_KEY_ACCOUNT,
            auth_delegate::SERVICE,
            accounts::NewAccountMode::RequireNew,
        ),
        set_key_action(FOUNDER_KEY_ACCOUNT, key),
        set_auth_service_action(FOUNDER_KEY_ACCOUNT, auth_sig::SERVICE),
        auth_delegate::Wrapper::pack_from(producer).setOwner(FOUNDER_KEY_ACCOUNT),
        set_auth_service_action(producer, auth_delegate::SERVICE),
    ]
}

/// The host's own account: what a host's node sends for the host itself (a
/// new account for a person, say) it sends as this account. It is on
/// auth-any with host data that holds no password
/// ([`HOST_DATA_WITH_NO_PASSWORD`]): no sign-in is its own, so a node's
/// gateway takes nothing as it, and it sends only where no gateway asks.
/// (Seven characters: no account made later can have the name.)
pub const HOST_ACCOUNT: AccountNumber = account!("hosting");

/// The host data of [`HOST_ACCOUNT`]: that of a password account with no password
/// (`psibase_signin::HostData`, version 1: a header of two bytes, the width its cap
/// of 2,048 bytes gives, then the version). So the account has host data, and
/// nothing opens it. WRITTEN HERE AS BYTES, not made by that crate. A feature can
/// keep the crate's stretch (scrypt) out of a service's build, but this file is part
/// of every service's WASM build, and that crate in the library changes the bytes of
/// every stored module, and so every key checker's hash. A test below holds the
/// bytes to that crate's vectors. When every module is made again for another
/// reason, the two records of host data move to a crate of their own that both take.
pub const HOST_DATA_WITH_NO_PASSWORD: [u8; 3] = [1, 0, 1];

/// What a boot sends to make [`HOST_ACCOUNT`], as ONE GROUP, so that the
/// account is open in no transaction: it is made by accounts itself, as
/// [`FOUNDER_KEY_ACCOUNT`] is (a name this short is nobody else's to make,
/// auth-any's `newAccount` included), and then sets its own host data.
pub fn host_account_actions() -> Vec<Action> {
    vec![
        accounts::Wrapper::pack().newAccount(
            HOST_ACCOUNT,
            auth_any::SERVICE,
            accounts::NewAccountMode::RequireNew,
        ),
        auth_any::Wrapper::pack_from(HOST_ACCOUNT).setHost(HOST_DATA_WITH_NO_PASSWORD.to_vec()),
    ]
}

fn set_producers_action(name: AccountNumber, key: Claim) -> Action {
    producers::Wrapper::pack().setProducers(vec![Producer {
        name: name,
        auth: key,
        finality: None,
    }])
}

/// What the boot refuses a block signing key with whose checker is in no
/// package of the boot: its claim would name no code of the new chain.
fn no_checker_in_the_boot(checker: AccountNumber) -> anyhow::Error {
    anyhow::anyhow!(
        "the block signing key is checked by `{checker}`, which no package of this boot holds: \
         the first producer's claim names that code by the hash the boot stores it under"
    )
}

/// THE CLAIM OF A FIRST PRODUCER'S KEY. The boot has no chain to read
/// (doc/consensus/claims-build.md, 5.5): it names the key's checker by the
/// hash of the code the boot itself stores for the checker's account
/// (`key.key.service`), the hash of those very bytes
/// ([`PackagedService::stored_code_hash`]). Refused where no package of
/// the boot holds that account's code.
fn to_claim<R: Read + Seek>(
    key: &AnyPublicKey,
    service_packages: &mut [PackagedService<R>],
) -> Result<Claim, anyhow::Error> {
    for package in service_packages {
        if let Some(code_hash) = package.stored_code_hash(key.key.service)? {
            return Ok(crate::key_claim(&code_hash, &key.key.rawData));
        }
    }
    Err(no_checker_in_the_boot(key.key.service))
}

fn without_tapos(actions: Vec<Action>, expiration: TimePointSec) -> Transaction {
    Transaction {
        tapos: Tapos {
            expiration,
            flags: 0,
            refBlockIndex: 0,
            claimBudget: 0,
        },
        actions,
        claims: vec![],
    }
}

fn genesis_transaction<R: Read + Seek>(
    expiration: TimePointSec,
    service_packages: &mut [PackagedService<R>],
    essential_services: &EssentialServices,
) -> Result<SignedTransaction, anyhow::Error> {
    let mut services = vec![];
    let mut essential = essential_services.for_packages(
        service_packages
            .iter()
            .flat_map(|s| s.get_services().iter()),
    );
    for s in service_packages {
        s.get_genesis(&mut services)?;
        // Only install the transact service and its dependencies
        essential.remove(s.get_services());
        if essential.is_empty() {
            break;
        }
    }

    let genesis_action_data = GenesisActionData {
        memo: "".to_string(),
        services,
        // A debug chain, until the packages have release builds (services
        // that do not import writeConsole): host-api.md, section 6.
        debug: Some(true),
    };

    let actions = vec![Action {
        // TODO: set sender,service,method in a way that's helpful to block explorers
        sender: AccountNumber { value: 0 },
        service: AccountNumber { value: 0 },
        method: method!("boot"),
        rawData: psio::to_pssz(&genesis_action_data).into(),
    }];

    Ok(SignedTransaction {
        transaction: psio::pssz::Nested::new(&without_tapos(actions, expiration)).unwrap(),
        proofs: vec![],
        subjectiveData: None,
    })
}

/// genesis_block_actions
///
/// This returns all actions that need to be packed into the boot block.
fn genesis_block_actions<R: Read + Seek>(
    block_signing_key: &Option<AnyPublicKey>,
    initial_producer: AccountNumber,
    service_packages: &mut [PackagedService<R>],
    schemas: &SchemaMap,
) -> Result<Vec<Action>, anyhow::Error> {
    let mut actions = Vec::new();

    for s in &mut service_packages[..] {
        if s.get_services().contains(&transact::SERVICE) {
            s.reg_server(&mut actions)?;
            s.postinstall(schemas, &mut actions)?;
        }
    }

    // Set the producers. With no key the claim names no code.
    let claim = match block_signing_key {
        Some(key) => to_claim(key, service_packages)?,
        None => Claim::default(),
    };
    actions.push(set_producers_action(initial_producer, claim));

    Ok(actions)
}

/// Get initial actions
///
/// This returns all actions that need to be packed into the transactions pushed after the
/// boot block.
pub fn get_initial_actions<
    R: Read + Seek,
    F: Fn(Vec<Action>) -> Result<SignedTransaction, anyhow::Error>,
>(
    producer_account: ProducerAccount,
    producer_name: impl Into<AccountName>,
    install_ui: bool,
    service_packages: &mut [PackagedService<R>],
    essential_services: &EssentialServices,
    compression_level: u32,
    builder: &mut TransactionBuilder<SignedTransaction, F>,
    schemas: &SchemaMap,
    opening: Vec<Action>,
) -> Result<(), anyhow::Error> {
    let has_packages = true;
    let producer_name = producer_name.into();
    let initial_producer = producer_name.number();
    if initial_producer.is_hashed()
        && !initial_producer.is_subaccount()
        && producer_name.registration_spelling().is_none()
    {
        return Err(anyhow::anyhow!(
            "boot requires the producer's full account name"
        ));
    }

    let mut essential = essential_services.for_packages(
        service_packages
            .iter()
            .flat_map(|s| s.get_services().iter()),
    );
    for s in &mut service_packages[..] {
        if essential.is_empty() {
            builder.set_label(format!("Installing code for {}", s.name()));
            let mut actions = Vec::new();
            s.install_code(&mut actions)?;
            for act in actions {
                builder.push(act)?;
            }
        } else {
            essential.remove(s.get_services());
        }
    }

    // If a package sets an auth service for an account, we should not override it
    let mut accounts_with_auth = HashSet::new();
    let mut installed_packages = PackageList::new();

    for s in &mut service_packages[..] {
        let mut actions = Vec::new();
        s.set_schema(&mut actions)?;
        for act in actions {
            builder.push(act)?;
        }
        installed_packages.insert(
            s.meta().clone(),
            PackageOrigin::Installed {
                owner: producers::ROOT,
            },
        );
    }

    for s in &mut service_packages[..] {
        builder.set_label(format!("Installing {}", s.name()));
        for account in s.get_accounts() {
            if !s.has_service(*account) {
                builder.push(crate::create_account_action(
                    accounts::SERVICE,
                    s.account_name(*account),
                    auth_delegate::SERVICE,
                    accounts::NewAccountMode::MatchExisting,
                ))?
            }
        }

        let mut actions = Vec::new();
        s.reg_server(&mut actions)?;

        if install_ui || s.needs_ui() {
            s.store_data(&mut actions, None, compression_level)?;
        }

        s.link(&installed_packages, &mut actions)?;

        s.postinstall(schemas, &mut actions)?;
        for act in &actions {
            if act.service == accounts::SERVICE && act.method == method!("setAuthServ") {
                accounts_with_auth.insert(act.sender);
            }
        }
        for act in actions {
            builder.push(act)?;
        }
    }

    // THE SITES KEPT IN FILES, after every package's code is set and every
    // postinstall has run: the file store, and what it calls when a site
    // is named (the event of the site, its proof), are in place whatever
    // the order of the packages was. A site's need for the file store
    // orders only this step (PackagedService::order_services). Each is
    // its chunks, file trees, folders and THE SWITCH that makes it the
    // account's pages (its path, the app's own code entry, the file
    // store's follow: SitePlan::switch_actions), from the app's account.
    // The switch is pushed as ONE GROUP: the builder cuts a transaction
    // between groups and never inside one, and the three publish nothing
    // apart.
    for s in &mut service_packages[..] {
        if (install_ui || s.needs_ui()) && s.has_site() {
            builder.set_label(format!("Storing the site of {}", s.name()));
            let mut groups = Vec::new();
            s.store_site(&mut groups, None)?;
            for group in groups {
                builder.push(group)?;
            }
        }
    }

    builder.set_label("Creating system accounts".to_string());

    // Producers::init may already create this account. Preserve it when
    // present, and create it when booting a package set that does not. It
    // is made with the auth service it is left with, so that a boot with a
    // key names nothing of auth-any: that package need not be in the set.
    let producer_auth = match producer_account {
        ProducerAccount::Open => auth_any::SERVICE,
        ProducerAccount::Key(_) => auth_sig::SERVICE,
        ProducerAccount::HeldByNode(_) => auth_delegate::SERVICE,
    };
    builder.push(crate::create_account_action(
        accounts::SERVICE,
        producer_name,
        producer_auth,
        if initial_producer.is_hashed() {
            accounts::NewAccountMode::RequireNew
        } else {
            accounts::NewAccountMode::KeepExisting
        },
    ))?;

    match producer_account {
        ProducerAccount::Open => {
            builder.push(set_auth_service_action(initial_producer, auth_any::SERVICE))?;
        }
        ProducerAccount::Key(key) => {
            builder.push(set_key_action(initial_producer, key))?;
            builder.push(set_auth_service_action(initial_producer, auth_sig::SERVICE))?;
        }
        ProducerAccount::HeldByNode(key) => {
            if initial_producer == FOUNDER_KEY_ACCOUNT {
                return Err(anyhow::anyhow!(
                    "{FOUNDER_KEY_ACCOUNT} holds the node's key for the producer's account: the producer needs another name"
                ));
            }
            // A package's accounts must be the producers' when it is
            // installed (packages::postinstall); these two are not. A set
            // that lists either would stop part-way through its boot, so
            // it is refused here, before anything is sent.
            for s in &service_packages[..] {
                for name in [initial_producer, FOUNDER_KEY_ACCOUNT] {
                    if s.get_accounts().contains(&name) {
                        return Err(anyhow::anyhow!(
                            "the package {} reserves the name {name}: a producer's account that a node holds the key of cannot have it; choose another name for the producer",
                            s.name()
                        ));
                    }
                }
            }
            for action in held_by_node_actions(initial_producer, key) {
                builder.push(action)?;
            }
        }
    }

    builder.push(accounts::Wrapper::pack().newAccount(
        producers::ROOT,
        auth_delegate::SERVICE,
        accounts::NewAccountMode::RequireNew,
    ))?;
    builder.push(
        auth_delegate::Wrapper::pack_from(producers::ROOT)
            .setOwner(producers::PRODUCER_ACCOUNT_STRONG),
    )?;

    // THE HOST'S ACCOUNT, where the set holds auth-any: its two actions
    // as one group. A set without auth-any (a boot with a key need not
    // hold it) has no host accounts and gets none.
    if service_packages
        .iter()
        .any(|s| s.has_service(auth_any::SERVICE))
    {
        // (The account is made as a new one: a producer or a package's
        // account of that name would stop the boot part-way.)
        if initial_producer == HOST_ACCOUNT {
            return Err(anyhow::anyhow!(
                "{HOST_ACCOUNT} is the host's own account: the producer needs another name"
            ));
        }
        for s in &service_packages[..] {
            if s.get_accounts().contains(&HOST_ACCOUNT) {
                return Err(anyhow::anyhow!(
                    "the package {} reserves the name {HOST_ACCOUNT}, \
                     which is the host's own account",
                    s.name()
                ));
            }
        }
        builder.push(host_account_actions())?;
    }

    // The accounts the packages list are the producers' (root's), but not
    // the producer's own account, whichever package lists its name (a
    // package of reserved names does), nor the account that holds its key:
    // their authority was set above, and root as the owner of a producer's
    // account would end the producers' authority at the producers.
    for s in &service_packages[..] {
        for account in s.get_accounts() {
            if *account == initial_producer
                || (matches!(producer_account, ProducerAccount::HeldByNode(_))
                    && *account == FOUNDER_KEY_ACCOUNT)
            {
                continue;
            }
            if !accounts_with_auth.contains(account) {
                builder
                    .push(auth_delegate::Wrapper::pack_from(*account).setOwner(producers::ROOT))?;
            }
        }
    }

    builder.set_label("Finalizing installation".to_string());

    let mut actions = Vec::new();
    if has_packages {
        for s in &mut service_packages[..] {
            s.commit_install(producers::ROOT, &mut actions)?;
        }
    }
    for act in actions {
        builder.push(act)?;
    }

    // What a package must do once everything is installed and the system
    // accounts exist (its `script/postboot.json`). Still part of the boot:
    // the actions are sent as whoever they name, with no authorization.
    builder.set_label("Starting the network".to_string());
    let mut actions = Vec::new();
    for s in &mut service_packages[..] {
        s.postboot(schemas, &mut actions)?;
    }
    for act in actions {
        builder.push(act)?;
    }

    // THE OPENING: what whoever makes the chain wants done on it from its
    // first moment (an account made on a key of theirs and paid, say),
    // which no package can carry because it differs from chain to chain.
    // After every package's postboot, so it may rely on all of them, and
    // before the boot is finished: sent as whoever each action names, with
    // no authorization, as postboot is. Pushed to the one builder like the
    // rest, so the ids `startBoot` is given cover it. One that fails
    // leaves a chain that cannot be finished: the caller's to get right.
    // ONE GROUP, so one transaction: its actions may rely on one another
    // within it (an account approved by `accounts` and then made).
    if !opening.is_empty() {
        builder.set_label("Opening the network".to_string());
        builder.push(opening)?;
    }

    builder.push(transact::Wrapper::pack().finishBoot())?;

    Ok(())
}

/// Create boot transactions
///
/// This returns two sets of transactions which boot a blockchain.
/// The first set MUST be pushed as a group using push_boot and
/// will be included in the first block. The remaining transactions
/// MUST be pushed in order, but are not required to be in the first
/// block. If any of these transactions fail, the chain will be unusable.
///
/// The first transaction, the genesis transaction, installs
/// a set of service WASMs. The remainder initialize the services
/// and install apps and documentation.
///
/// The two keys are apart, and each does one thing
/// (gofractally/psibase#2536):
///
/// - `tx_signing_key` is the key of the producer's ACCOUNT: with it the
///   account is on `auth-sig` with that key; without it the account is
///   on `auth-any`. What is the producers' (`root`, and the accounts
///   `root` owns) is authorized by the producers' accounts, so by this
///   key, or, without it, by anybody: a chain booted without it is a
///   chain for tests, whatever `block_signing_key` is.
///   ([`create_boot_transactions_as`] has the third form, a key a node
///   holds for the account.)
/// - `block_signing_key` is the key the producer signs blocks with;
///   without it the producer's blocks are not signed. It authorizes no
///   transaction.
pub fn create_boot_transactions<R: Read + Seek>(
    block_signing_key: &Option<AnyPublicKey>,
    tx_signing_key: &Option<AnyPublicKey>,
    initial_producer: AccountNumber,
    install_ui: bool,
    expiration: TimePointSec,
    service_packages: &mut [PackagedService<R>],
    essential_services: &EssentialServices,
    compression_level: u32,
) -> Result<
    (
        Vec<SignedTransaction>,
        Vec<(String, Vec<SignedTransaction>, bool)>,
    ),
    anyhow::Error,
> {
    create_boot_transactions_as(
        block_signing_key,
        ProducerAccount::of_key(tx_signing_key),
        initial_producer,
        install_ui,
        expiration,
        service_packages,
        essential_services,
        compression_level,
    )
}

/// [`create_boot_transactions`] with the producer's account as
/// `producer_account` says: also held by a node's key
/// ([`ProducerAccount::HeldByNode`]).
pub fn create_boot_transactions_as<R: Read + Seek>(
    block_signing_key: &Option<AnyPublicKey>,
    producer_account: ProducerAccount,
    initial_producer: impl Into<AccountName>,
    install_ui: bool,
    expiration: TimePointSec,
    service_packages: &mut [PackagedService<R>],
    essential_services: &EssentialServices,
    compression_level: u32,
) -> Result<
    (
        Vec<SignedTransaction>,
        Vec<(String, Vec<SignedTransaction>, bool)>,
    ),
    anyhow::Error,
> {
    create_boot_transactions_with(
        block_signing_key,
        producer_account,
        initial_producer,
        install_ui,
        expiration,
        service_packages,
        essential_services,
        compression_level,
        Vec::new(),
    )
}

/// [`create_boot_transactions_as`] with an OPENING: actions that are the
/// boot's last before it is finished ([`get_initial_actions`]). An opening
/// action that fails leaves a chain that cannot be finished, and it must
/// not rely on a signature: a boot's actions carry none. The opening is
/// one transaction, and is refused if its actions' data add up to more
/// than the size at which the builder cuts between groups (1 MiB): that
/// size is where a boot is cut, not a cap, and a larger group would be
/// neither refused nor cut here and would fail only at the node.
#[allow(clippy::too_many_arguments)]
pub fn create_boot_transactions_with<R: Read + Seek>(
    block_signing_key: &Option<AnyPublicKey>,
    producer_account: ProducerAccount,
    initial_producer: impl Into<AccountName>,
    install_ui: bool,
    expiration: TimePointSec,
    service_packages: &mut [PackagedService<R>],
    essential_services: &EssentialServices,
    compression_level: u32,
    opening: Vec<Action>,
) -> Result<
    (
        Vec<SignedTransaction>,
        Vec<(String, Vec<SignedTransaction>, bool)>,
    ),
    anyhow::Error,
> {
    // A node's own services (scope "local": x-admin, x-http, ...) are
    // installed on a node, not booted into a chain: the node refuses
    // their code in a transaction (they import what only node-local code
    // may, the vault for one), and a boot that has such a step can never
    // be finished. Refused here, before there is a first block.
    if let Some(local) = service_packages
        .iter()
        .find(|package| package.meta().scope == "local")
    {
        return Err(anyhow::anyhow!(
            "{} is a node service, not a chain package: it is installed on a node (psibase install --local) and cannot be part of a chain's boot",
            local.name()
        ));
    }
    // A SET WITHOUT A SERVICE THE CHAIN NEEDS FROM ITS FIRST BLOCK, refused
    // here as well, before there is a first block. `essential_services`
    // says which those are: for a caller that boots a chain
    // (`EssentialServices::with_key`), transact, the service that is sent
    // the chain's first producers (`genesis_block_actions`), the one that
    // sets the code of the packages after the first block, and the verify
    // service of a key that signs blocks. A set that lacked one was made
    // into transactions all the same and failed at the node, when its
    // first block was pushed ("unknown service account: producers").
    let missing = essential_services.missing_from(
        service_packages
            .iter()
            .flat_map(|package| package.get_services().iter()),
    );
    if !missing.is_empty() {
        let names: Vec<String> = missing.iter().map(|service| service.to_string()).collect();
        return Err(anyhow::anyhow!(
            "this set of packages cannot boot a chain: no package in it has {} {}, which a chain needs from its first block",
            if names.len() == 1 { "the service" } else { "the services" },
            names.join(", ")
        ));
    }
    let schemas = get_schemas(&mut service_packages[..]);
    validate_dependencies(service_packages, &schemas)?;
    let mut boot_transactions = vec![genesis_transaction(
        expiration,
        service_packages,
        essential_services,
    )?];

    const TARGET_SIZE: usize = 1024 * 1024;
    anyhow::ensure!(
        opening.iter().map(|act| act.rawData.len()).sum::<usize>() <= TARGET_SIZE,
        "the opening is too large for one transaction"
    );
    let mut builder = TransactionBuilder::new(TARGET_SIZE, |actions| {
        Ok(SignedTransaction {
            transaction: psio::pssz::Nested::new(&without_tapos(actions, expiration)).unwrap(),
            proofs: vec![],
            subjectiveData: None,
        })
    });
    let initial_producer: AccountName = initial_producer.into();
    get_initial_actions(
        producer_account,
        initial_producer,
        install_ui,
        service_packages,
        essential_services,
        compression_level,
        &mut builder,
        &schemas,
        opening,
    )?;

    let transaction_groups = builder.finish()?;

    boot_transactions.push(SignedTransaction {
        transaction: psio::pssz::Nested::new(&without_tapos(
            genesis_block_actions(
                block_signing_key,
                initial_producer.number(),
                service_packages,
                &schemas,
            )?,
            expiration,
        ))
        .unwrap(),
        proofs: vec![],
        subjectiveData: None,
    });

    let mut transaction_ids: Vec<crate::Checksum256> = Vec::new();
    for (_, transactions, _) in &transaction_groups {
        for trx in transactions {
            transaction_ids.push(crate::Checksum256::from(<[u8; 32]>::from(Sha256::digest(
                trx.transaction.bytes(),
            ))))
        }
    }
    boot_transactions.push(SignedTransaction {
        transaction: psio::pssz::Nested::new(&without_tapos(
            vec![transact::Wrapper::pack().startBoot(transaction_ids)],
            expiration,
        ))
        .unwrap(),
        proofs: vec![],
        subjectiveData: None,
    });
    Ok((boot_transactions, transaction_groups))
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::{EssentialServices, PackagedService};
    use std::io::{Cursor, Write};
    use zip::write::{SimpleFileOptions, ZipWriter};

    fn package(name: &str, scope: &str) -> PackagedService<Cursor<Vec<u8>>> {
        let mut out = ZipWriter::new(Cursor::new(Vec::new()));
        out.start_file("meta.json", SimpleFileOptions::DEFAULT)
            .unwrap();
        write!(
            out,
            r#"{{"name":"{name}","version":"1.0.0","scope":"{scope}","description":"","depends":[],"accounts":[],"services":[],"exports":[]}}"#
        )
        .unwrap();
        PackagedService::new(out.finish().unwrap()).unwrap()
    }

    fn package_of_accounts(name: &str, accounts: &[&str]) -> PackagedService<Cursor<Vec<u8>>> {
        let mut out = ZipWriter::new(Cursor::new(Vec::new()));
        out.start_file("meta.json", SimpleFileOptions::DEFAULT)
            .unwrap();
        let accounts = accounts
            .iter()
            .map(|a| format!("\"{a}\""))
            .collect::<Vec<_>>()
            .join(",");
        write!(
            out,
            r#"{{"name":"{name}","version":"1.0.0","scope":"network","description":"","depends":[],"accounts":[{accounts}],"services":[],"exports":[]}}"#
        )
        .unwrap();
        PackagedService::new(out.finish().unwrap()).unwrap()
    }

    /// Bytes that stand for the module of the checker of the tests' keys
    /// (`verify-r1`): long enough that the two compressors give other
    /// bytes of them, so that a hash of anything but the stored stream is
    /// another hash.
    fn checker_module() -> Vec<u8> {
        (0..8_000usize)
            .map(|i| ((i * 7) ^ (i / 251) ^ (i >> 9)) as u8)
            .collect()
    }

    /// The package that holds the checker of the tests' keys. A boot with
    /// a block signing key finds in it the code its first producer's claim
    /// names.
    fn checker_package() -> PackagedService<Cursor<Vec<u8>>> {
        package_of_services("VerifyR1", &[("verify-r1", &checker_module()[..])])
    }

    #[test]
    fn boot_and_install_keep_hash_backed_names() {
        let producer = "abcdefghijklmnopqrstuvwx".parse::<AccountName>().unwrap();
        let reserved = "0ff1ciai".parse::<AccountName>().unwrap();
        let mut packages = [
            package("Accounts", "network"),
            package_of_accounts("ReservedNames", &["0ff1ciai"]),
        ];
        let mut install = vec![];
        packages[1]
            .create_account(reserved.number(), producers::ROOT, &mut install)
            .unwrap();
        assert_eq!(
            install.first(),
            Some(&accounts::Wrapper::pack_from(accounts::SERVICE).preapproveAcc(reserved.number()))
        );
        assert_eq!(
            install.last(),
            Some(
                &auth_delegate::Wrapper::pack_from(producers::ROOT).newNamed(
                    "0ff1ciai".into(),
                    producers::ROOT,
                    accounts::NewAccountMode::MatchExisting
                )
            )
        );
        let mut boot = |producer: AccountName| {
            create_boot_transactions_as(
                &None,
                ProducerAccount::Open,
                producer,
                false,
                TimePointSec::default(),
                &mut packages,
                &EssentialServices::empty(),
                0,
            )
        };
        assert!(boot(producer.number().into()).is_err());
        let (_, groups) = boot(producer).unwrap();
        let actions: Vec<Action> = groups
            .iter()
            .flat_map(|(_, txs, _)| txs)
            .flat_map(|tx| {
                psio::from_pssz::<Transaction>(tx.transaction.bytes())
                    .unwrap()
                    .actions
            })
            .collect();
        assert!(actions.contains(&accounts::Wrapper::pack().newNamed(
            "0ff1ciai".into(),
            auth_delegate::SERVICE,
            accounts::NewAccountMode::MatchExisting,
        )));
        let created = actions
            .iter()
            .position(|a| {
                *a == accounts::Wrapper::pack().newNamed(
                    producer.to_string(),
                    auth_any::SERVICE,
                    accounts::NewAccountMode::RequireNew,
                )
            })
            .unwrap();
        assert!(actions[..created]
            .iter()
            .all(|a| a.sender != producer.number()));
    }

    /// THE SWITCH OF A SITE KEPT IN FILES IS ONE TRANSACTION OF A BOOT.
    /// Its path, the app's own code entry and the file store's follow
    /// publish nothing apart, so the boot pushes them as one group, and
    /// the builder, which cuts between groups where the size says, never
    /// cuts inside one. Shown with a builder that cuts at every group.
    #[test]
    fn a_boot_keeps_the_switch_of_a_site_in_one_transaction() {
        use crate::services::{ipfs, setcode};
        use crate::MethodNumber;
        let mut out = ZipWriter::new(Cursor::new(Vec::new()));
        out.start_file("meta.json", SimpleFileOptions::DEFAULT)
            .unwrap();
        out.write_all(br#"{"name":"Dock","version":"1.0.0","scope":"network","description":"","depends":[],"accounts":["dock"],"services":[],"exports":[]}"#)
            .unwrap();
        out.start_file("site/dock/index.html", SimpleFileOptions::DEFAULT)
            .unwrap();
        out.write_all(b"<p>the page</p>").unwrap();
        let mut packages = [PackagedService::new(out.finish().unwrap()).unwrap()];

        let mut builder = TransactionBuilder::new(1, |actions| {
            Ok(SignedTransaction {
                transaction: psio::pssz::Nested::new(&without_tapos(
                    actions,
                    TimePointSec::default(),
                ))
                .unwrap(),
                proofs: vec![],
                subjectiveData: None,
            })
        });
        get_initial_actions(
            ProducerAccount::Open,
            "prod".parse::<AccountName>().unwrap(),
            true,
            &mut packages,
            &EssentialServices::empty(),
            0,
            &mut builder,
            &SchemaMap::new(),
            Vec::new(),
        )
        .unwrap();
        let transactions: Vec<Vec<(AccountNumber, AccountNumber, MethodNumber)>> = builder
            .finish()
            .unwrap()
            .iter()
            .flat_map(|(_, transactions, _)| transactions)
            .map(|trx| {
                psio::from_pssz::<Transaction>(trx.transaction.bytes())
                    .unwrap()
                    .actions
                    .iter()
                    .map(|a| (a.sender, a.service, a.method))
                    .collect()
            })
            .collect();

        let dock: AccountNumber = "dock".parse().unwrap();
        let method = |name: &str| MethodNumber::from(name);
        let switch = [
            (dock, ipfs::SERVICE, method("setPath")),
            (dock, setcode::SERVICE, method("setEntry")),
            (dock, ipfs::SERVICE, method("followEntry")),
        ];
        assert_eq!(
            transactions.iter().filter(|t| t[..] == switch).count(),
            1,
            "{transactions:?}"
        );
        assert!(
            !transactions
                .iter()
                .filter(|t| t[..] != switch)
                .flatten()
                .any(|sent| switch.contains(sent)),
            "{transactions:?}"
        );
    }

    /// A package may list the producer's name among its accounts (one of
    /// reserved names does). The accounts a package lists become the
    /// producers', but the producer's own account does not, in any form of
    /// the boot, and neither does the account that holds its key: a
    /// producer's account a node holds stays owned by that account.
    #[test]
    fn a_package_that_lists_the_producer_does_not_make_it_the_producers() {
        let producer: AccountNumber = "prod".parse().unwrap();
        let other: AccountNumber = "reserved".parse().unwrap();
        let key = AnyPublicKey {
            key: crate::ClaimKey {
                service: crate::KeyType::Secp256r1.verifier(),
                rawData: vec![1, 2, 3].into(),
            },
        };
        let boot = |form: ProducerAccount, listed: &[&str]| {
            let mut packages = [
                package("Accounts", "network"),
                package_of_accounts("ReservedNames", listed),
            ];
            create_boot_transactions_as(
                &None,
                form,
                producer,
                false,
                TimePointSec::default(),
                &mut packages,
                &EssentialServices::empty(),
                0,
            )
        };
        let all = ["prod", "fndrkey", "reserved"];
        let owners =
            |form: ProducerAccount, listed: &[&str], of: AccountNumber| -> Vec<AccountNumber> {
                let (_, groups) = boot(form, listed).unwrap();
                let set_owner = auth_delegate::Wrapper::pack_from(of).setOwner(producers::ROOT);
                groups
                    .iter()
                    .flat_map(|(_, transactions, _)| transactions)
                    .flat_map(|trx| {
                        psio::from_pssz::<Transaction>(trx.transaction.bytes())
                            .unwrap()
                            .actions
                    })
                    .filter(|a| {
                        (a.sender, a.service, a.method)
                            == (set_owner.sender, set_owner.service, set_owner.method)
                    })
                    .map(|a| psio::from_pssz::<(AccountNumber,)>(&a.rawData).unwrap().0)
                    .collect()
            };
        // held by a node: the producer's account is the key holder's and
        // nobody else's; the key holder is on its key
        let held = || ProducerAccount::HeldByNode(&key);
        assert_eq!(
            owners(held(), &["reserved"], producer),
            vec![FOUNDER_KEY_ACCOUNT]
        );
        assert_eq!(owners(held(), &["reserved"], FOUNDER_KEY_ACCOUNT), vec![]);
        assert_eq!(owners(held(), &["reserved"], other), vec![producers::ROOT]);
        // ... and a set that lists either name is refused before anything
        // is sent: its package could not be installed
        for (listed, name) in [("prod", "prod"), ("fndrkey", "fndrkey")] {
            assert_eq!(
                boot(held(), &["reserved", listed]).err().unwrap().to_string(),
                format!("the package ReservedNames reserves the name {name}: a producer's account that a node holds the key of cannot have it; choose another name for the producer")
            );
        }
        // on a key of its own, or open: no owner is set for it
        assert_eq!(owners(ProducerAccount::Key(&key), &all, producer), vec![]);
        assert_eq!(owners(ProducerAccount::Open, &all, producer), vec![]);
        assert_eq!(
            owners(ProducerAccount::Open, &all, other),
            vec![producers::ROOT]
        );
    }

    /// WHO MAY ACT AS `transact` ON A BOOTED CHAIN: THE PRODUCERS, AND
    /// NOBODY ELSE. Transact takes its settings from its own account alone
    /// (which service bills, `setBillingService`, is one: a chain starts
    /// with none, "until producers set it"). This holds whose account that
    /// is once the boot is over, by the boot's own actions:
    ///
    /// * the account `transact` is given the owner `root`;
    /// * `root` is made on auth-delegate and given the owner `producers+3`
    ///   (`producers::PRODUCER_ACCOUNT_STRONG`). That account is no person's:
    ///   it stands for THE PRODUCERS' STRONG THRESHOLD, and the producers'
    ///   service answers for it when enough producers authorize, each by
    ///   its own account: more than two thirds of them where the chain
    ///   runs BFT, more than half where it runs CFT.
    /// * no action of the boot gives either of the two another owner or
    ///   another auth service.
    ///
    /// In every form of the producer's own account. The rule is not a
    /// set's: the boot gives `root` every account a package lists, by one
    /// loop over the packages it was handed, and names no set of packages.
    ///
    /// What this does not read: a set's real packages (the package here
    /// lists the account as the Transact package does, and has no
    /// service), and that the account is on auth-delegate where it holds a
    /// service: the accounts service puts every service's account there
    /// when it starts (`init`), not the boot.
    /// FAULTS this fails from: `transact` left with no owner, or given
    /// another; `root` given the weak threshold, a producer's own account
    /// or no owner; the boot setting another auth service for either.
    #[test]
    fn transact_answers_to_root_and_root_to_the_producers_strong_threshold() {
        let producer: AccountNumber = "prod".parse().unwrap();
        let key = AnyPublicKey {
            key: crate::ClaimKey {
                service: crate::KeyType::Secp256r1.verifier(),
                rawData: vec![1, 2, 3].into(),
            },
        };
        // (the name the comment above gives it)
        assert_eq!(
            "producers+3".parse::<AccountNumber>().unwrap(),
            producers::PRODUCER_ACCOUNT_STRONG
        );
        let forms = [
            ProducerAccount::Open,
            ProducerAccount::Key(&key),
            ProducerAccount::HeldByNode(&key),
        ];
        for form in forms {
            let mut packages = [
                package("Accounts", "network"),
                package_of_accounts("Transact", &["transact"]),
            ];
            let (_, groups) = create_boot_transactions_as(
                &None,
                form,
                producer,
                false,
                TimePointSec::default(),
                &mut packages,
                &EssentialServices::empty(),
                0,
            )
            .unwrap();
            let actions: Vec<Action> = groups
                .iter()
                .flat_map(|(_, transactions, _)| transactions)
                .flat_map(|trx| {
                    psio::from_pssz::<Transaction>(trx.transaction.bytes())
                        .unwrap()
                        .actions
                })
                .collect();
            // Every owner the boot gives an account, in order
            let owners = |of: AccountNumber| -> Vec<AccountNumber> {
                let set_owner = auth_delegate::Wrapper::pack_from(of).setOwner(of);
                actions
                    .iter()
                    .filter(|a| {
                        (a.sender, a.service, a.method)
                            == (set_owner.sender, set_owner.service, set_owner.method)
                    })
                    .map(|a| psio::from_pssz::<(AccountNumber,)>(&a.rawData).unwrap().0)
                    .collect()
            };
            assert_eq!(owners(transact::SERVICE), vec![producers::ROOT]);
            assert_eq!(
                owners(producers::ROOT),
                vec![producers::PRODUCER_ACCOUNT_STRONG]
            );
            // `root` is made on auth-delegate, once
            let made = accounts::Wrapper::pack().newAccount(
                producers::ROOT,
                auth_delegate::SERVICE,
                accounts::NewAccountMode::RequireNew,
            );
            let made_so = actions
                .iter()
                .filter(|a| {
                    (a.sender, a.service, a.method, &a.rawData)
                        == (made.sender, made.service, made.method, &made.rawData)
                })
                .count();
            assert_eq!(made_so, 1);
            // and neither is put on another auth service by the boot
            for of in [transact::SERVICE, producers::ROOT] {
                assert!(!actions.iter().any(|a| {
                    a.sender == of
                        && a.service == accounts::SERVICE
                        && a.method == method!("setAuthServ")
                }));
            }
        }
    }

    /// A node's own services are no part of a chain's boot: the node would
    /// refuse their code in a transaction, part-way through a boot that
    /// can then never be finished. The boot is refused before its first
    /// block is made, and the package is named.
    #[test]
    fn a_node_service_is_refused_in_a_boot() {
        let mut packages = [package("Accounts", "network"), package("XAdmin", "local")];
        let refused = create_boot_transactions(
            &None,
            &None,
            "prod".parse().unwrap(),
            false,
            TimePointSec::default(),
            &mut packages,
            &EssentialServices::empty(),
            0,
        )
        .err()
        .expect("a boot with a node service is refused");
        assert_eq!(
            refused.to_string(),
            "XAdmin is a node service, not a chain package: it is installed on a node (psibase install --local) and cannot be part of a chain's boot"
        );
    }

    /// A SET WITHOUT A SERVICE A CHAIN NEEDS FROM ITS FIRST BLOCK IS REFUSED
    /// BEFORE THERE IS A FIRST BLOCK, and each such service is named: one
    /// of the three every boot requires (`EssentialServices::with_key`),
    /// or the verify service of the key that signs blocks. A caller that
    /// requires none (`EssentialServices::empty`) is asked for none.
    ///
    /// The fault: such a set was made into transactions all the same. A
    /// boot's first block sends the chain's first producers to
    /// `producers` whatever the set holds, so a set without that service
    /// failed at the node, when its first block was pushed ("unknown
    /// service account: producers").
    #[test]
    fn a_set_without_a_required_service_is_refused_before_the_first_block() {
        let module: Vec<u8> = (0..2_000usize).map(|i| (i ^ (i >> 5)) as u8).collect();
        let boot =
            |essential: &EssentialServices, block_key: &Option<AnyPublicKey>, services: &[&str]| {
                let mut packages: Vec<_> = services
                    .iter()
                    .enumerate()
                    .map(|(n, service)| {
                        package_of_services(&format!("Package{n}"), &[(*service, &module[..])])
                    })
                    .collect();
                create_boot_transactions(
                    block_key,
                    &None,
                    "prod".parse().unwrap(),
                    false,
                    TimePointSec::default(),
                    &mut packages,
                    essential,
                    0,
                )
                .map(|_| ())
                .map_err(|refusal| refusal.to_string())
            };
        let refusal = |which: &str| -> Result<(), String> {
            Err(format!(
                "this set of packages cannot boot a chain: no package in it has {which}, which a chain needs from its first block"
            ))
        };

        let required = EssentialServices::with_key(&None);
        let whole = ["transact", "producers", "setcode", "app"];
        assert_eq!(boot(&required, &None, &whole), Ok(()));
        // Without the service that is sent the chain's first producers:
        assert_eq!(
            boot(&required, &None, &["transact", "setcode", "app"]),
            refusal("the service producers")
        );
        // Each one that is missing is named.
        assert_eq!(
            boot(&required, &None, &["producers", "app"]),
            refusal("the services transact, setcode")
        );

        // With a key that signs blocks, its verify service is required too.
        let verifier = crate::KeyType::Secp256r1.verifier();
        let key = Some(AnyPublicKey {
            key: crate::ClaimKey {
                service: verifier,
                rawData: vec![1, 2, 3, 4].into(),
            },
        });
        let with_key = EssentialServices::with_key(&key);
        assert_eq!(
            boot(&with_key, &key, &whole),
            refusal(&format!("the service {verifier}"))
        );
        let verifier_name = verifier.to_string();
        let with_verifier = ["transact", "producers", "setcode", verifier_name.as_str()];
        assert_eq!(boot(&with_key, &key, &with_verifier), Ok(()));

        // A caller that requires nothing is asked for nothing.
        assert_eq!(boot(&EssentialServices::empty(), &None, &["app"]), Ok(()));
    }

    /// A boot with a key leaves the producer on auth-sig, and it is with
    /// auth-sig that its account is made: nothing in such a boot names
    /// auth-any, so a set of packages without AuthAny can be booted.
    #[test]
    fn a_boot_with_a_key_does_not_name_auth_any() {
        let producer: AccountNumber = "prod".parse().unwrap();
        let made_with = |auth| {
            accounts::Wrapper::pack()
                .newAccount(producer, auth, accounts::NewAccountMode::KeepExisting)
                .rawData
        };
        let names = |key: &Option<AnyPublicKey>, auth| {
            let mut packages = [package("Accounts", "network"), checker_package()];
            let (_, groups) = create_boot_transactions(
                key,
                key,
                producer,
                false,
                TimePointSec::default(),
                &mut packages,
                &EssentialServices::empty(),
                0,
            )
            .unwrap();
            let wanted = made_with(auth);
            groups.iter().any(|(_, transactions, _)| {
                transactions.iter().any(|trx| {
                    trx.transaction
                        .bytes()
                        .windows(wanted.len())
                        .any(|part| part == &wanted[..])
                })
            })
        };
        let key = Some(AnyPublicKey {
            key: crate::ClaimKey {
                service: crate::KeyType::Secp256r1.verifier(),
                rawData: vec![1, 2, 3].into(),
            },
        });
        assert!(names(&key, auth_sig::SERVICE));
        assert!(!names(&key, auth_any::SERVICE));
        assert!(names(&None, auth_any::SERVICE));
    }

    /// THE HOST'S ACCOUNT. Where the booted set holds auth-any, the boot
    /// makes [`HOST_ACCOUNT`] on auth-any and has it set host data with no
    /// password: two actions next to each other in one transaction, the
    /// account first. So the account is open at no time, and nothing opens
    /// it afterwards. A set without auth-any (a boot with a key) names
    /// neither the account nor auth-any.
    /// (The fault: the account made and its host data not set. That is an
    /// open account, which anybody is at any node's gateway.)
    #[test]
    fn a_boot_makes_the_hosts_account_where_the_set_holds_auth_any() {
        let producer: AccountNumber = "prod".parse().unwrap();
        // (bytes that stand for auth-any's module)
        let module: Vec<u8> = (0..4_000usize)
            .map(|i| ((i * 7) ^ (i >> 5)) as u8)
            .collect();
        // Each transaction of the boot after its first block, as its actions
        let transactions = |key: &Option<AnyPublicKey>, auth_any: bool| -> Vec<Vec<Action>> {
            let mut packages = vec![package("Accounts", "network"), checker_package()];
            if auth_any {
                packages.push(package_of_services("AuthAny", &[("auth-any", &module[..])]));
            }
            let (_, groups) = create_boot_transactions(
                key,
                key,
                producer,
                false,
                TimePointSec::default(),
                &mut packages,
                &EssentialServices::empty(),
                0,
            )
            .unwrap();
            groups
                .iter()
                .flat_map(|(_, transactions, _)| transactions)
                .map(|trx| {
                    psio::from_pssz::<Transaction>(trx.transaction.bytes())
                        .unwrap()
                        .actions
                })
                .collect()
        };
        let same = |a: &Action, b: &Action| {
            (a.sender, a.service, a.method) == (b.sender, b.service, b.method)
                && a.rawData == b.rawData
        };
        // (sent as the account, or its number among the arguments)
        let number = HOST_ACCOUNT.value.to_le_bytes();
        let names_the_host = |a: &Action| {
            a.sender == HOST_ACCOUNT || a.rawData.windows(8).any(|part| part == number)
        };

        // THE HOST DATA is that of a password account with no password, as
        // the vectors of the sign-in rules have it (their maker builds the
        // bytes by the format's rule, with no Rust type): bytes, so the
        // account has host data, and no record in them. The action the
        // boot is held to below is built from the vectors' bytes.
        let vectors: serde_json::Value =
            serde_json::from_str(include_str!("../../psibase_signin/vectors/sign-in.json"))
                .unwrap();
        let text = vectors["host_data_with_no_password"].as_str().unwrap();
        let host_data: Vec<u8> = (0..text.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
            .collect();
        assert!(!host_data.is_empty());
        assert_eq!(HOST_DATA_WITH_NO_PASSWORD.to_vec(), host_data);

        // The two actions as they are to be
        let made = accounts::Wrapper::pack().newAccount(
            HOST_ACCOUNT,
            auth_any::SERVICE,
            accounts::NewAccountMode::RequireNew,
        );
        assert_eq!(made.sender, accounts::SERVICE);
        let left = auth_any::Wrapper::pack_from(HOST_ACCOUNT).setHost(host_data);

        let key = Some(AnyPublicKey {
            key: crate::ClaimKey {
                service: crate::KeyType::Secp256r1.verifier(),
                rawData: vec![1, 2, 3].into(),
            },
        });
        for key in [&None, &key] {
            let boot = transactions(key, true);
            // one transaction names the account, with these two actions
            // and no other that names it
            let naming: Vec<&Vec<Action>> = boot
                .iter()
                .filter(|actions| actions.iter().any(names_the_host))
                .collect();
            assert_eq!(naming.len(), 1, "transactions that name the account");
            let named: Vec<&Action> = naming[0].iter().filter(|a| names_the_host(a)).collect();
            assert_eq!(named.len(), 2, "actions that name the account");
            assert!(same(named[0], &made), "the account is made on auth-any");
            assert!(same(named[1], &left), "it sets its host data");
            // ... with nothing between them
            let at = naming[0].iter().position(|a| same(a, &made)).unwrap();
            assert!(same(&naming[0][at + 1], &left));
        }

        // A set without auth-any, booted with a key: no host's account,
        // and nothing of auth-any
        let boot = transactions(&key, false);
        assert!(!boot.iter().flatten().any(names_the_host));
        assert!(!boot
            .iter()
            .flatten()
            .any(|a| a.sender == auth_any::SERVICE || a.service == auth_any::SERVICE));
    }

    /// THE HOST'S NAME IS NOBODY ELSE'S IN SUCH A BOOT. The boot makes
    /// [`HOST_ACCOUNT`] as a new account, so a producer of that name, or
    /// a package that lists the name among its accounts, would stop the
    /// boot part-way and leave a chain that cannot be finished. Each is
    /// refused before anything is sent. A set without auth-any makes no
    /// host's account, and there the name is like any other.
    #[test]
    fn a_boot_refuses_the_hosts_name_to_a_producer_and_to_a_package() {
        let producer: AccountNumber = "prod".parse().unwrap();
        let module: Vec<u8> = (0..4_000usize)
            .map(|i| ((i * 7) ^ (i >> 5)) as u8)
            .collect();
        let boot = |producer: AccountNumber, auth_any: bool, listed: &[&str]| {
            let mut packages = vec![package("Accounts", "network")];
            if auth_any {
                packages.push(package_of_services("AuthAny", &[("auth-any", &module[..])]));
            }
            if !listed.is_empty() {
                packages.push(package_of_accounts("Names", listed));
            }
            create_boot_transactions(
                &None,
                &None,
                producer,
                false,
                TimePointSec::default(),
                &mut packages,
                &EssentialServices::empty(),
                0,
            )
            .map(|_| ())
            .map_err(|refused| refused.to_string())
        };
        assert_eq!(
            boot(HOST_ACCOUNT, true, &[]),
            Err("hosting is the host's own account: the producer needs another name".to_string())
        );
        assert_eq!(
            boot(producer, true, &["hostings", "hosting"]),
            Err(
                "the package Names reserves the name hosting, which is the host's own account"
                    .to_string()
            )
        );
        // (a name that only begins like it is no matter)
        assert_eq!(boot(producer, true, &["hostings"]), Ok(()));
        // without auth-any in the set
        assert_eq!(boot(HOST_ACCOUNT, false, &[]), Ok(()));
        assert_eq!(boot(producer, false, &["hosting"]), Ok(()));
    }

    /// THE OPENING is the boot's last before it is finished: after every
    /// action the packages bring, immediately before `finishBoot`, under a
    /// label of its own; and the ids `startBoot` is given are those of the
    /// transactions as they are, the opening in them. Without one the boot
    /// is as it was.
    /// (The faults: an opening after `finishBoot`, where it would need an
    /// authorization it has not; one added to a transaction after its id
    /// was taken, or to no id at all: a boot that cannot be finished.)
    #[test]
    fn an_opening_is_the_boots_last_actions_and_startboot_names_them() {
        let producer: AccountNumber = "prod".parse().unwrap();
        let opening = vec![
            Action {
                sender: producer,
                service: "tokens".parse().unwrap(),
                method: "first-of-opening".into(),
                rawData: vec![7, 7, 7].into(),
            },
            Action {
                sender: "signupsvc".parse().unwrap(),
                service: "tokens".parse().unwrap(),
                method: "last-of-opening".into(),
                rawData: vec![9, 9].into(),
            },
        ];
        let boot = |opening: Vec<Action>| {
            let mut packages = [package("Accounts", "network")];
            create_boot_transactions_with(
                &None,
                ProducerAccount::Open,
                producer,
                false,
                TimePointSec::default(),
                &mut packages,
                &EssentialServices::empty(),
                0,
                opening,
            )
            .unwrap()
        };
        let actions_of = |groups: &[(String, Vec<SignedTransaction>, bool)]| -> Vec<Action> {
            groups
                .iter()
                .flat_map(|(_, transactions, _)| transactions.iter())
                .flat_map(|trx| {
                    psio::from_pssz::<Transaction>(trx.transaction.bytes())
                        .unwrap()
                        .actions
                })
                .collect()
        };
        let finish = transact::Wrapper::pack().finishBoot();

        let (first_block, groups) = boot(opening.clone());
        let actions = actions_of(&groups);
        let n = actions.len();
        assert!(n > 3);
        assert_eq!(actions[n - 1].method, finish.method);
        assert_eq!(actions[n - 1].service, finish.service);
        assert_eq!(actions[n - 3].method, opening[0].method);
        assert_eq!(actions[n - 3].sender, opening[0].sender);
        assert_eq!(actions[n - 3].rawData, opening[0].rawData);
        assert_eq!(actions[n - 2].method, opening[1].method);
        assert_eq!(actions[n - 2].sender, opening[1].sender);
        assert_eq!(
            actions
                .iter()
                .filter(|a| a.method == finish.method && a.service == finish.service)
                .count(),
            1
        );
        assert!(groups
            .iter()
            .any(|(label, _, _)| label == "Opening the network"));

        // The opening is one group: its actions are in one transaction.
        let holds = |method: &crate::MethodNumber| {
            groups
                .iter()
                .flat_map(|(_, transactions, _)| transactions.iter())
                .position(|trx| {
                    psio::from_pssz::<Transaction>(trx.transaction.bytes())
                        .unwrap()
                        .actions
                        .iter()
                        .any(|a| a.method == *method)
                })
                .unwrap()
        };
        assert_eq!(holds(&opening[0].method), holds(&opening[1].method));

        // What `startBoot` names is every later transaction, as it is.
        let ids: Vec<crate::Checksum256> = groups
            .iter()
            .flat_map(|(_, transactions, _)| transactions.iter())
            .map(|trx| {
                crate::Checksum256::from(<[u8; 32]>::from(Sha256::digest(trx.transaction.bytes())))
            })
            .collect();
        let start = psio::from_pssz::<Transaction>(first_block.last().unwrap().transaction.bytes())
            .unwrap();
        assert_eq!(start.actions.len(), 1);
        assert_eq!(
            start.actions[0].rawData,
            transact::Wrapper::pack().startBoot(ids).rawData
        );

        // With no opening: the same boot without those two actions, and no such label.
        let (_, plain) = boot(Vec::new());
        let without = actions_of(&plain);
        assert_eq!(without.len(), n - 2);
        assert!(!plain
            .iter()
            .any(|(label, _, _)| label == "Opening the network"));
        let (_, as_before) = {
            let mut packages = [package("Accounts", "network")];
            create_boot_transactions_as(
                &None,
                ProducerAccount::Open,
                producer,
                false,
                TimePointSec::default(),
                &mut packages,
                &EssentialServices::empty(),
                0,
            )
            .unwrap()
        };
        // (Byte for byte: the same packed transactions, in the same groups.)
        let packed =
            |groups: &[(String, Vec<SignedTransaction>, bool)]| -> Vec<(String, Vec<Vec<u8>>)> {
                groups
                    .iter()
                    .map(|(label, transactions, _)| {
                        (
                            label.clone(),
                            transactions
                                .iter()
                                .map(|trx| trx.transaction.bytes().to_vec())
                                .collect(),
                        )
                    })
                    .collect()
            };
        assert_eq!(packed(&as_before), packed(&plain));
    }

    /// A boot records each package with the IPFS handle of the bytes the boot
    /// was handed for it: what a package index states of the file, so that
    /// a chain just made compares equal to the directory it was made from.
    /// (The fault: a record that does not say which file was installed; a
    /// package changed without a new version then reads as up to date.)
    #[test]
    fn a_boot_records_each_package_with_the_handle_of_the_bytes_it_was_handed() {
        use crate::services::packages;
        let bytes_of = |name: &str| {
            let mut out = ZipWriter::new(Cursor::new(Vec::new()));
            out.start_file("meta.json", SimpleFileOptions::DEFAULT)
                .unwrap();
            write!(
                out,
                r#"{{"name":"{name}","version":"1.0.0","scope":"network","description":"","depends":[],"accounts":[],"services":[],"exports":[]}}"#
            )
            .unwrap();
            out.finish().unwrap().into_inner()
        };
        let handed = [bytes_of("Accounts"), bytes_of("Other")];
        let mut read: Vec<_> = handed
            .iter()
            .map(|bytes| PackagedService::new(Cursor::new(bytes.clone())).unwrap())
            .collect();
        let (_, groups) = create_boot_transactions_with(
            &None,
            ProducerAccount::Open,
            "prod".parse::<AccountName>().unwrap(),
            false,
            TimePointSec::default(),
            &mut read,
            &EssentialServices::empty(),
            0,
            Vec::new(),
        )
        .unwrap();
        let mut recorded: Vec<(String, [u8; 36])> = groups
            .iter()
            .flat_map(|(_, transactions, _)| transactions.iter())
            .flat_map(|trx| {
                psio::from_pssz::<Transaction>(trx.transaction.bytes())
                    .unwrap()
                    .actions
            })
            .filter(|a| a.service == packages::SERVICE && a.method == "postinstall".into())
            .map(|a| {
                let args =
                    psio::from_pssz::<packages::action_structs::postinstall>(&a.rawData).unwrap();
                (args.package.name, args.handle)
            })
            .collect();
        recorded.sort();
        let expected: Vec<(String, [u8; 36])> = [("Accounts", &handed[0]), ("Other", &handed[1])]
            .into_iter()
            .map(|(name, bytes)| {
                (
                    name.to_string(),
                    crate::files_format::handle_of(bytes).to_bytes(),
                )
            })
            .collect();
        assert_eq!(recorded, expected);
        assert_ne!(expected[0].1, expected[1].1);
    }

    /// An opening too large for one transaction is refused when the boot is
    /// built, in words; one that just fits is not.
    #[test]
    fn an_opening_too_large_for_one_transaction_is_refused() {
        let producer: AccountNumber = "prod".parse().unwrap();
        let of = |bytes: usize| {
            let mut packages = [package("Accounts", "network")];
            create_boot_transactions_with(
                &None,
                ProducerAccount::Open,
                producer,
                false,
                TimePointSec::default(),
                &mut packages,
                &EssentialServices::empty(),
                0,
                vec![Action {
                    sender: producer,
                    service: "tokens".parse().unwrap(),
                    method: "big".into(),
                    rawData: vec![0u8; bytes].into(),
                }],
            )
        };
        assert!(of(1024 * 1024).is_ok());
        let refused = of(1024 * 1024 + 1)
            .err()
            .expect("an opening over the limit was taken");
        assert_eq!(
            refused.to_string(),
            "the opening is too large for one transaction"
        );
    }

    /// A producer's account a node holds the key of: the account is on
    /// auth-delegate, owned by the account that is on auth-sig with that
    /// key; the producer's account has no record in auth-sig, so that its
    /// own key is set later at once.
    #[test]
    fn a_producer_account_held_by_a_node_is_delegated_to_the_key() {
        let producer: AccountNumber = "prod".parse().unwrap();
        let key = AnyPublicKey {
            key: crate::ClaimKey {
                service: crate::KeyType::Secp256r1.verifier(),
                rawData: vec![1, 2, 3].into(),
            },
        };
        let boot = |name: AccountNumber| {
            let mut packages = [package("Accounts", "network")];
            create_boot_transactions_as(
                &None,
                ProducerAccount::HeldByNode(&key),
                name,
                false,
                TimePointSec::default(),
                &mut packages,
                &EssentialServices::empty(),
                0,
            )
        };
        let (_, groups) = boot(producer).unwrap();
        let actions: Vec<Action> = groups
            .iter()
            .flat_map(|(_, transactions, _)| transactions)
            .flat_map(|trx| {
                psio::from_pssz::<Transaction>(trx.transaction.bytes())
                    .unwrap()
                    .actions
            })
            .collect();
        let at = |wanted: &Action| {
            actions
                .iter()
                .position(|a| {
                    (a.sender, a.service, a.method)
                        == (wanted.sender, wanted.service, wanted.method)
                        && a.rawData == wanted.rawData
                })
                .unwrap_or_else(|| {
                    panic!("{} {} is not in the boot", wanted.service, wanted.method)
                })
        };
        let made = at(&accounts::Wrapper::pack().newAccount(
            producer,
            auth_delegate::SERVICE,
            accounts::NewAccountMode::KeepExisting,
        ));
        let holder = at(&accounts::Wrapper::pack().newAccount(
            FOUNDER_KEY_ACCOUNT,
            auth_delegate::SERVICE,
            accounts::NewAccountMode::RequireNew,
        ));
        let keyed = at(&set_key_action(FOUNDER_KEY_ACCOUNT, &key));
        let holder_auth = at(&set_auth_service_action(
            FOUNDER_KEY_ACCOUNT,
            auth_sig::SERVICE,
        ));
        assert!(holder < keyed && keyed < holder_auth);
        let holder = holder_auth;
        let owned = at(&auth_delegate::Wrapper::pack_from(producer).setOwner(FOUNDER_KEY_ACCOUNT));
        let delegated = at(&set_auth_service_action(producer, auth_delegate::SERVICE));
        assert!(made < holder && holder < owned && owned < delegated);
        // Nothing of auth-sig is sent as the producer, and it is on no
        // other auth service at any point
        assert!(!actions
            .iter()
            .any(|a| a.sender == producer && a.service == auth_sig::SERVICE));
        for other in [auth_sig::SERVICE, auth_any::SERVICE] {
            assert!(!actions.iter().any(|a| a.rawData
                == set_auth_service_action(producer, other).rawData
                && a.sender == producer));
        }
        // The holder's name is not a producer's
        assert_eq!(
            boot(FOUNDER_KEY_ACCOUNT).err().unwrap().to_string(),
            "fndrkey holds the node's key for the producer's account: the producer needs another name"
        );
    }

    /// The producer's account is on the key given for it (-k) and on
    /// nothing else: the key that signs blocks (--block-key) is the
    /// producer's claim in the consensus and no key of its account. With
    /// a block key alone the account is on auth-any, as with no key at
    /// all: the form for tests, where the producer's account takes
    /// anything, and with it what is the producers'.
    #[test]
    fn the_producers_account_is_on_the_account_key_and_never_on_the_block_key() {
        let producer: AccountNumber = "prod".parse().unwrap();
        let key = |bytes: &[u8]| {
            Some(AnyPublicKey {
                key: crate::ClaimKey {
                    service: crate::KeyType::Secp256r1.verifier(),
                    rawData: bytes.to_vec().into(),
                },
            })
        };
        let account_key = key(&[1, 2, 3, 4, 5, 6, 7, 8]);
        let block_key = key(&[9, 10, 11, 12, 13, 14, 15, 16]);
        let boot = |block: &Option<AnyPublicKey>, account: &Option<AnyPublicKey>| {
            let mut packages = [package("Accounts", "network"), checker_package()];
            let (first, groups) = create_boot_transactions(
                block,
                account,
                producer,
                false,
                TimePointSec::default(),
                &mut packages,
                &EssentialServices::empty(),
                0,
            )
            .unwrap();
            // (All of the boot's transactions, the first block's and the
            // later ones, as one run of bytes.)
            first
                .iter()
                .chain(
                    groups
                        .iter()
                        .flat_map(|(_, transactions, _)| transactions.iter()),
                )
                .flat_map(|trx| trx.transaction.bytes().to_vec())
                .collect::<Vec<u8>>()
        };
        let has = |bytes: &[u8], wanted: &[u8]| bytes.windows(wanted.len()).any(|w| w == wanted);
        let made_with = |auth| {
            accounts::Wrapper::pack()
                .newAccount(producer, auth, accounts::NewAccountMode::KeepExisting)
                .rawData
        };
        let set_key =
            |key: &Option<AnyPublicKey>| set_key_action(producer, key.as_ref().unwrap()).rawData;
        // (the claim of a block key names the code the boot stores for
        // the key's checker: the hash of the stored stream)
        let checker: crate::Checksum256 =
            Sha256::digest(crate::compress_code(&checker_module())).into();
        let producers_set = |key: &Option<AnyPublicKey>| {
            let claim = key.as_ref().map_or_else(Claim::default, |key| {
                crate::key_claim(&checker, &key.key.rawData)
            });
            set_producers_action(producer, claim).rawData
        };

        // -k and --block-key: the account on the account's key, the
        // producer's claim the block key
        let all = boot(&block_key, &account_key);
        assert!(has(&all, &producers_set(&block_key)));
        assert!(has(&all, &made_with(auth_sig::SERVICE)));
        assert!(has(&all, &set_key(&account_key)));
        assert!(!has(&all, &set_key(&block_key)));
        assert!(!has(&all, &made_with(auth_any::SERVICE)));

        // --block-key alone: the blocks are signed, the account is on
        // auth-any and has no key
        let all = boot(&block_key, &None);
        assert!(has(&all, &producers_set(&block_key)));
        assert!(has(&all, &made_with(auth_any::SERVICE)));
        assert!(!has(&all, &set_key(&block_key)));
        assert!(!has(&all, &made_with(auth_sig::SERVICE)));

        // -k alone: the account on its key, no block key
        let all = boot(&None, &account_key);
        assert!(has(&all, &producers_set(&None)));
        assert!(has(&all, &made_with(auth_sig::SERVICE)));
        assert!(has(&all, &set_key(&account_key)));

        // neither: auth-any, no block key
        let all = boot(&None, &None);
        assert!(has(&all, &producers_set(&None)));
        assert!(has(&all, &made_with(auth_any::SERVICE)));
        assert!(!has(&all, &made_with(auth_sig::SERVICE)));
    }

    /// THE FIRST PRODUCER'S CLAIM NAMES THE CODE THE FIRST BLOCK STORES. A
    /// boot has no chain to ask which code checks a key: the claim of its
    /// block signing key carries the hash of the very bytes the first
    /// block stores for the account of the key's checker. And a boot whose
    /// packages hold no code for that account is refused: its claim would
    /// name code the new chain never had.
    /// (The faults: the hash of the module where the stored stream's is
    /// meant; the checker's account in the claim's first bytes; a claim
    /// that names no code where the checker is missing.)
    #[test]
    fn the_first_producers_claim_names_the_code_the_first_block_stores() {
        let producer: AccountNumber = "prod".parse().unwrap();
        let checker_account = crate::KeyType::Secp256r1.verifier();
        let block_key = Some(AnyPublicKey {
            key: crate::ClaimKey {
                service: checker_account,
                rawData: vec![9, 10, 11, 12, 13, 14, 15, 16].into(),
            },
        });
        let boot = |essential: &EssentialServices,
                    packages: &mut [PackagedService<Cursor<Vec<u8>>>]| {
            create_boot_transactions(
                &block_key,
                &None,
                producer,
                false,
                TimePointSec::default(),
                packages,
                essential,
                0,
            )
        };

        // A boot as a chain is started: the three services every chain
        // needs from its first block, and the checker of the key.
        let required = EssentialServices::with_key(&block_key);
        let mut packages = [
            package("Accounts", "network"),
            package_of_services(
                "Core",
                &[
                    ("transact", &b"transact"[..]),
                    ("producers", &b"producers"[..]),
                    ("setcode", &b"setcode"[..]),
                ],
            ),
            checker_package(),
        ];
        let (first, _) = boot(&required, &mut packages).unwrap();
        // What the first block stores for the checker's account.
        let genesis = psio::from_pssz::<Transaction>(first[0].transaction.bytes()).unwrap();
        let data = psio::from_pssz::<GenesisActionData>(&genesis.actions[0].rawData).unwrap();
        let stored = data
            .services
            .iter()
            .find(|service| service.service == checker_account)
            .expect("the first block stores the code of the key's checker");
        let stored_hash: crate::Checksum256 = Sha256::digest(&stored.code[..]).into();
        assert_ne!(
            stored_hash,
            <[u8; 32]>::from(Sha256::digest(checker_module())),
            "the two hashes of this test's module differ, or it tells nothing"
        );
        // The producers the boot sets: one, whose claim names that hash.
        let set: Vec<Action> = first
            .iter()
            .flat_map(|signed| {
                psio::from_pssz::<Transaction>(signed.transaction.bytes())
                    .unwrap()
                    .actions
            })
            .filter(|action| {
                action.service == producers::SERVICE
                    && action.method == MethodNumber::from("setProducers")
            })
            .collect();
        assert_eq!(set.len(), 1);
        let claim = crate::key_claim(&stored_hash, &[9, 10, 11, 12, 13, 14, 15, 16]);
        assert_eq!(claim.verifier, stored_hash);
        assert_eq!(
            set[0].rawData,
            set_producers_action(producer, claim).rawData,
            "the first producer's claim is not of the hash the first block stores"
        );

        // No package of the boot holds the checker's code. A caller that
        // requires the checker is refused before this, by the list of what
        // it requires (the test of the required services, above); one that
        // requires nothing is refused here, where the claim is formed.
        let mut packages = [package("Accounts", "network")];
        let refused = boot(&EssentialServices::empty(), &mut packages)
            .err()
            .map(|e| e.to_string());
        assert_eq!(
            refused,
            Some(no_checker_in_the_boot(checker_account).to_string())
        );
    }

    /// A package that carries code: each account with the module built for
    /// it.
    fn package_of_services(
        name: &str,
        services: &[(&str, &[u8])],
    ) -> PackagedService<Cursor<Vec<u8>>> {
        let mut out = ZipWriter::new(Cursor::new(Vec::new()));
        out.start_file("meta.json", SimpleFileOptions::DEFAULT)
            .unwrap();
        let accounts = services
            .iter()
            .map(|(account, _)| format!("\"{account}\""))
            .collect::<Vec<_>>()
            .join(",");
        write!(
            out,
            r#"{{"name":"{name}","version":"1.0.0","scope":"network","description":"","depends":[],"accounts":[{accounts}],"services":[{accounts}],"exports":[]}}"#
        )
        .unwrap();
        for (account, module) in services {
            out.start_file(
                format!("service/{account}.wasm"),
                SimpleFileOptions::DEFAULT,
            )
            .unwrap();
            out.write_all(module).unwrap();
        }
        PackagedService::new(out.finish().unwrap()).unwrap()
    }

    /// A BOOT'S FIRST BLOCK STORES THE CODE AN INSTALL STORES. The code a
    /// chain's first block stores for an account is, byte for byte, the
    /// code an install of the same package by the same tool stores for it:
    /// with the upload staged first, without, and in the boot's own step
    /// for the packages after the first block. So the same package
    /// installed again by the same tool stores nothing twice.
    /// (The fault: the first block's code made by the quick compressor and
    /// an install's by the one for published code. The first install of a
    /// first-block package on the running chain then stored each of its
    /// modules a second time, as other bytes.)
    #[test]
    fn the_first_block_and_an_install_store_the_same_code_for_a_module() {
        use crate::services::setcode;
        type Stored = (AccountNumber, [u8; 32], u32);

        let producer: AccountNumber = "prod".parse().unwrap();
        let names = ["transact", "producers", "setcode", "verify-k1", "app"];
        // Bytes that stand for modules, each its own.
        let modules: Vec<Vec<u8>> = (0..names.len())
            .map(|n| {
                (0..8_000usize)
                    .map(|i| ((i * (n + 3)) ^ (i / 251) ^ (i >> 9)) as u8)
                    .collect()
            })
            .collect();
        // Only where the two compressors give other bytes can this test
        // fail from the fault it names.
        for module in &modules {
            assert_ne!(
                crate::compress_code(module),
                crate::compress_code_quick(module)
            );
        }
        let account = |name: &str| name.parse::<AccountNumber>().unwrap();
        let packages = || {
            [
                package_of_services(
                    "Core",
                    &[
                        (names[0], &modules[0][..]),
                        (names[1], &modules[1][..]),
                        (names[2], &modules[2][..]),
                    ],
                ),
                package_of_services("KeyType", &[(names[3], &modules[3][..])]),
                package_of_services("App", &[(names[4], &modules[4][..])]),
            ]
        };
        let boot = |essential: &EssentialServices,
                    packages: &mut [PackagedService<Cursor<Vec<u8>>>]| {
            create_boot_transactions(
                &None,
                &None,
                producer,
                false,
                TimePointSec::default(),
                packages,
                essential,
                0,
            )
            .unwrap()
        };
        // What the first block stores: each service's account, the hash
        // of its code and the size stated for it.
        let first_block = |boot: &[SignedTransaction]| -> Vec<Stored> {
            let genesis = psio::from_pssz::<Transaction>(boot[0].transaction.bytes()).unwrap();
            let data = psio::from_pssz::<GenesisActionData>(&genesis.actions[0].rawData).unwrap();
            data.services
                .iter()
                .map(|service| {
                    // (it is code as a chain stores it, and holds the module)
                    let module = &modules[names
                        .iter()
                        .position(|name| account(name) == service.service)
                        .unwrap()];
                    assert_eq!(
                        crate::stored_module(&service.code, service.inflatedSize).as_ref(),
                        Ok(module)
                    );
                    (
                        service.service,
                        Sha256::digest(&service.code[..]).into(),
                        service.inflatedSize,
                    )
                })
                .collect()
        };
        // What `setCode` actions store, and what `stageCode` actions do.
        let set = |actions: &[Action]| -> Vec<Stored> {
            actions
                .iter()
                .filter(|a| a.service == setcode::SERVICE && a.method == method!("setCode"))
                .map(|a| {
                    let args =
                        psio::from_pssz::<setcode::action_structs::setCode>(&a.rawData).unwrap();
                    assert_eq!(a.sender, args.service);
                    (
                        args.service,
                        Sha256::digest(&args.code[..]).into(),
                        args.inflatedSize,
                    )
                })
                .collect()
        };
        let staged = |actions: &[Action]| -> Vec<Stored> {
            actions
                .iter()
                .filter(|a| a.service == setcode::SERVICE && a.method == method!("stageCode"))
                .map(|a| {
                    let args =
                        psio::from_pssz::<setcode::action_structs::stageCode>(&a.rawData).unwrap();
                    (
                        args.service,
                        Sha256::digest(&args.code[..]).into(),
                        args.inflatedSize,
                    )
                })
                .collect()
        };
        let later = |groups: &[(String, Vec<SignedTransaction>, bool)]| -> Vec<Action> {
            groups
                .iter()
                .flat_map(|(_, transactions, _)| transactions)
                .flat_map(|trx| {
                    psio::from_pssz::<Transaction>(trx.transaction.bytes())
                        .unwrap()
                        .actions
                })
                .collect()
        };
        let accounts_of =
            |stored: &[Stored]| -> Vec<AccountNumber> { stored.iter().map(|s| s.0).collect() };

        // A boot as a chain is started: the required services and every
        // verifier are in the first block, the other packages' code is set
        // after it.
        let mut set_of_packages = packages();
        let (first, groups) = boot(&EssentialServices::with_key(&None), &mut set_of_packages);
        let first = first_block(&first);
        assert_eq!(
            accounts_of(&first),
            names[..4]
                .iter()
                .map(|name| account(name))
                .collect::<Vec<_>>()
        );
        let after = set(&later(&groups));
        assert_eq!(accounts_of(&after), vec![account("app")]);

        // AN INSTALL OF THE SAME PACKAGES, each of the three ways code is
        // set from a package.
        let mut installs: Vec<(&str, Vec<Stored>)> = Vec::new();
        let (mut by_upload, mut named, mut by_action, mut by_boot_step) =
            (vec![], vec![], vec![], vec![]);
        for package in &mut set_of_packages {
            // with the code staged first, as `psibase install` sends it:
            // the code that is staged, and the hash the account then names
            let mut upload = crate::StagedUpload::new(7, producers::ROOT);
            let mut account_groups = vec![];
            package
                .install_accounts(&mut account_groups, Some(&mut upload), producers::ROOT)
                .unwrap();
            by_upload.extend(staged(&upload.actions));
            for action in account_groups.iter().flatten() {
                if action.service == setcode::SERVICE && action.method == method!("setCodeStaged") {
                    let args =
                        psio::from_pssz::<setcode::action_structs::setCodeStaged>(&action.rawData)
                            .unwrap();
                    assert_eq!((args.from, args.id), (producers::ROOT, 7));
                    named.push((action.sender, args.codeHash));
                }
            }
            // with the code in the transaction that installs
            let mut account_groups = vec![];
            package
                .install_accounts(&mut account_groups, None, producers::ROOT)
                .unwrap();
            by_action.extend(set(&account_groups.concat()));
            // and by the boot's own step
            let mut actions = vec![];
            package.install_code(&mut actions).unwrap();
            by_boot_step.extend(set(&actions));
        }
        assert_eq!(
            named,
            by_upload
                .iter()
                .map(|(account, hash, _)| (*account, *hash))
                .collect::<Vec<_>>()
        );
        installs.push(("staged, then set by its hash", by_upload));
        installs.push(("set in the installing transaction", by_action));
        installs.push(("set by the boot's step for later packages", by_boot_step));
        for (how, install) in &installs {
            assert_eq!(accounts_of(install).len(), names.len(), "{how}");
            for stored in &first {
                let again = install.iter().find(|s| s.0 == stored.0).unwrap();
                assert_eq!(
                    stored, again,
                    "{}: the first block's code is not the code an install stores ({how})",
                    stored.0
                );
            }
            // (and a package after the first block is stored alike by all)
            assert_eq!(
                install.iter().find(|s| s.0 == account("app")),
                after.first(),
                "{how}"
            );
        }

        // A boot whose first block is its first package alone sets that
        // package's code again in the same boot: the same code, so the
        // second is no change.
        let mut set_of_packages = packages();
        let (first, groups) = boot(&EssentialServices::empty(), &mut set_of_packages);
        let first = first_block(&first);
        assert_eq!(first.len(), 3);
        let after = set(&later(&groups));
        assert_eq!(accounts_of(&after).len(), names.len());
        for stored in &first {
            assert_eq!(after.iter().find(|s| s.0 == stored.0), Some(stored));
        }
    }

    thread_local! {
        /// How often `counted` ran on this test's thread.
        static COMPRESSED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    /// A compressor of the tests' own. It counts its calls, and what it
    /// makes is the module kept as it is ([`crate::code_not_compressed`]).
    /// OF A MODULE THAT COMPRESSES those are other bytes than either
    /// compressor of the library makes, so code that a step made for
    /// itself, and not from the package's one copy, is seen as other
    /// bytes. Of a module that does not compress they CAN BE the same
    /// bytes: the library's compressors keep such a module as it is too,
    /// and for a module of up to 65,520 bytes they state the window this
    /// form states (2^16). A test of `psibase_code` holds that they are
    /// the same for bytes of a generator of numbers, at the six sizes it
    /// tries from 1 to 65,520 bytes.
    /// The test's modules are that small, so it holds first that they
    /// compress.
    fn counted(module: &[u8]) -> Vec<u8> {
        COMPRESSED.with(|count| count.set(count.get() + 1));
        crate::code_not_compressed(module)
    }

    /// A PACKAGE COMPRESSES EACH OF ITS MODULES ONCE, however many steps
    /// store the module's code and however many of its accounts are given
    /// the module: the first block, the boot's step for later packages and
    /// an install, staged or not, are handed the one copy made the first
    /// time. (Compressing at the published setting is what a boot costs,
    /// most of all in a browser, where this library runs as wasm.)
    /// (The fault: a step that compresses the module it was handed again.)
    #[test]
    fn a_package_compresses_each_of_its_modules_once() {
        use crate::services::setcode;
        let compressed = || COMPRESSED.with(|count| count.get());
        let a: Vec<u8> = (0..5_000usize).map(|i| (i * 7 + i / 300) as u8).collect();
        let b: Vec<u8> = (0..4_000usize).map(|i| (i * 11 + i / 90) as u8).collect();
        // Only where the library's compressors give other bytes than
        // `counted` does can a step that compressed for itself be seen.
        // (What this holds off: a module here that does not compress.
        // Seen with 5,000 bytes of a generator of numbers in place of
        // `a`: both compressors gave the very bytes `counted` gives.)
        for module in [&a, &b] {
            let kept = crate::code_not_compressed(module);
            assert_ne!(
                crate::compress_code(module),
                kept,
                "the published compressor kept a module of this test as it is"
            );
            assert_ne!(
                crate::compress_code_quick(module),
                kept,
                "the quick compressor kept a module of this test as it is"
            );
        }
        // Three accounts, two modules: `setcode` is given the module of
        // `transact`.
        let services = [
            ("transact", &a[..]),
            ("producers", &b[..]),
            ("setcode", &a[..]),
        ];
        let made = |name: &str| {
            let module = services.iter().find(|(n, _)| *n == name).unwrap().1;
            (name.parse::<AccountNumber>().unwrap(), counted(module))
        };
        let expected: Vec<(AccountNumber, Vec<u8>)> =
            services.iter().map(|(name, _)| made(name)).collect();
        let before = compressed();
        // The code each kind of action carries, by the account it is for.
        let carried = |actions: &[Action],
                       method: crate::MethodNumber|
         -> Vec<(AccountNumber, Vec<u8>)> {
            actions
                .iter()
                .filter(|action| action.service == setcode::SERVICE && action.method == method)
                .map(|action| {
                    if method == method!("stageCode") {
                        let args =
                            psio::from_pssz::<setcode::action_structs::stageCode>(&action.rawData)
                                .unwrap();
                        (args.service, args.code[..].to_vec())
                    } else {
                        let args =
                            psio::from_pssz::<setcode::action_structs::setCode>(&action.rawData)
                                .unwrap();
                        (args.service, args.code[..].to_vec())
                    }
                })
                .collect()
        };

        // The four steps on one package, one after another.
        let mut package = package_of_services("Core", &services);
        package.compress_with(counted);
        let mut first = vec![];
        package.get_genesis(&mut first).unwrap();
        assert_eq!(
            first
                .iter()
                .map(|service| (service.service, service.code[..].to_vec()))
                .collect::<Vec<_>>(),
            expected
        );
        assert_eq!(compressed() - before, 2, "three accounts hold two modules");

        let mut actions = vec![];
        package.install_code(&mut actions).unwrap();
        assert_eq!(carried(&actions, method!("setCode")), expected);

        let mut upload = crate::StagedUpload::new(7, producers::ROOT);
        let mut groups = vec![];
        package
            .install_accounts(&mut groups, Some(&mut upload), producers::ROOT)
            .unwrap();
        assert_eq!(carried(&upload.actions, method!("stageCode")), expected);

        let mut groups = vec![];
        package
            .install_accounts(&mut groups, None, producers::ROOT)
            .unwrap();
        assert_eq!(carried(&groups.concat(), method!("setCode")), expected);
        assert_eq!(
            compressed() - before,
            2,
            "a later step compressed a module that was compressed already"
        );

        // A boot whose first package is in both of its steps (an empty
        // essential set: the first block is the first package alone, and
        // the step after it sets every package's code).
        let before = compressed();
        let mut packages = [package_of_services("Core", &services)];
        packages[0].compress_with(counted);
        let producer: AccountNumber = "prod".parse().unwrap();
        let (boot, groups) = create_boot_transactions(
            &None,
            &None,
            producer,
            false,
            TimePointSec::default(),
            &mut packages,
            &EssentialServices::empty(),
            0,
        )
        .unwrap();
        let genesis = psio::from_pssz::<Transaction>(boot[0].transaction.bytes()).unwrap();
        let data = psio::from_pssz::<GenesisActionData>(&genesis.actions[0].rawData).unwrap();
        assert_eq!(
            data.services
                .iter()
                .map(|service| (service.service, service.code[..].to_vec()))
                .collect::<Vec<_>>(),
            expected
        );
        let later: Vec<Action> = groups
            .iter()
            .flat_map(|(_, transactions, _)| transactions)
            .flat_map(|trx| {
                psio::from_pssz::<Transaction>(trx.transaction.bytes())
                    .unwrap()
                    .actions
            })
            .collect();
        assert_eq!(carried(&later, method!("setCode")), expected);
        assert_eq!(
            compressed() - before,
            2,
            "the boot compressed a module twice"
        );
    }

    /// A BOOT THAT KEEPS ITS CODE IN A STORE MAKES THE TRANSACTIONS OF A
    /// BOOT THAT DOES NOT, from an empty store, from a full one and from
    /// one whose files were all cut short; the full store alone saves the
    /// compression.
    /// (The faults: a store's code that is not the compressor's; a
    /// damaged file handed to the chain.)
    #[test]
    fn a_boot_from_a_code_store_makes_the_same_transactions() {
        fn counted_published(module: &[u8]) -> Vec<u8> {
            COMPRESSED.with(|count| count.set(count.get() + 1));
            crate::compress_code(module)
        }
        let a: Vec<u8> = (0..5_000usize).map(|i| (i * 7 + i / 300) as u8).collect();
        let b: Vec<u8> = (0..4_000usize).map(|i| (i * 11 + i / 90) as u8).collect();
        let services = [
            ("transact", &a[..]),
            ("producers", &b[..]),
            ("setcode", &a[..]),
        ];
        // The boot's transactions, and how often it compressed.
        let boot = |store: Option<&std::path::Path>| -> (Vec<Vec<u8>>, usize) {
            let before = COMPRESSED.with(|count| count.get());
            let mut packages = [package_of_services("Core", &services)];
            packages[0].compress_with(counted_published);
            if let Some(folder) = store {
                packages[0].keep_code_in(crate::code_store::CodeStore::new(folder.to_path_buf()));
            }
            let (first, groups) = create_boot_transactions(
                &None,
                &None,
                "prod".parse().unwrap(),
                false,
                TimePointSec::default(),
                &mut packages,
                &EssentialServices::empty(),
                0,
            )
            .unwrap();
            let transactions = first
                .iter()
                .chain(groups.iter().flat_map(|(_, transactions, _)| transactions))
                .map(|trx| trx.transaction.bytes().to_vec())
                .collect();
            (transactions, COMPRESSED.with(|count| count.get()) - before)
        };

        let (plain, compressed) = boot(None);
        assert_eq!(compressed, 2);
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(boot(Some(folder.path())), (plain.clone(), 2));
        assert_eq!(boot(Some(folder.path())), (plain.clone(), 0));
        let kept: Vec<_> = std::fs::read_dir(folder.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        assert_eq!(kept.len(), 2);
        for file in &kept {
            let code = std::fs::read(file).unwrap();
            std::fs::write(file, &code[..code.len() / 2]).unwrap();
        }
        assert_eq!(boot(Some(folder.path())), (plain.clone(), 2));
        assert_eq!(boot(Some(folder.path())), (plain, 0));
    }
}
