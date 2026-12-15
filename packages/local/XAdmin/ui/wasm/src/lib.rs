#[allow(warnings)]
mod bindings;
use std::{io::Cursor, str::FromStr};

use bindings::*;

use exports::psibase::x_admin::boot::{Guest as Boot, *};
use exports::psibase::x_admin::packages::Guest as Packages;
use exports::psibase::x_admin::transactions::{AccountKey, Guest as Transactions, Head};
use exports::psibase::x_admin::util::Guest as Util;

use psibase::*;

const DEBUG_PRINT: bool = false;

fn parse_public_key_pem(public_key_pem: Option<String>) -> Result<Option<AnyPublicKey>, String> {
    public_key_pem
        .map(|k| -> Result<AnyPublicKey, String> {
            let data = pem::parse(k.trim()).map_err(|e| e.to_string())?;

            if data.tag() != "PUBLIC KEY" {
                return Err("Invalid public key".to_string());
            }

            spki::SubjectPublicKeyInfoRef::try_from(data.contents())
                .map_err(|e| format!("Invalid SPKI format: {}", e))?;

            AnyPublicKey::from_spki(data.contents().to_vec()).map_err(|e| e.to_string())
        })
        .transpose()
}

struct XAdminPlugin;

impl Boot for XAdminPlugin {
    fn boot_transactions(
        producer: String,
        js_packages: Vec<PackageContents>,
        block_signing_key: Option<Pem>,
        producer_account_key: Option<Pem>,
        compression_level: u32,
    ) -> Result<(Tx, Vec<(Tx, u32, u32)>, Vec<String>), String> {
        let initial_key = parse_public_key_pem(block_signing_key)?;
        let tx_key = parse_public_key_pem(producer_account_key)?;

        let mut ops = Vec::new();
        for s in js_packages {
            ops.push(PackageOpFull::Install(
                PackagedService::new(Cursor::new(s)).map_err(|e| e.to_string())?,
            ));
        }
        let mut schemas = SchemaMap::new();
        for op in &mut ops {
            op.new().unwrap().get_all_schemas(&mut schemas);
        }
        let essential = EssentialServices::with_key(&initial_key);
        sort_package_ops(&mut ops, &PackageList::new(), &schemas, &essential)
            .map_err(|e| e.to_string())?;

        let mut packages: Vec<_> = ops
            .into_iter()
            .map(|op| {
                if let PackageOpFull::Install(package) = op {
                    package
                } else {
                    panic!("Only install is expected when there are no existing packages")
                }
            })
            .collect();

        // ONE EXPIRATION FOR ALL OF THEM, FAR AHEAD. The first block names
        // the hash of every transaction after it (`startBoot`), so none of
        // them can be built again later with a fresh expiration: its hash
        // would be another, and the chain would refuse it. The chain does
        // not hold a boot's transactions to the short window of ordinary
        // ones (Transact, `check_tapos`: "their expiration is not held to
        // the hash window"); it only refuses one whose time has passed. Two
        // minutes was outrun by an install over a slow connection, which
        // left a chain that could not be finished. A day leaves room for
        // the slowest upload and for somebody to read a failure and press
        // "Try again" (ui/src/lib/boot-run.ts).
        let far_ahead = chrono::Utc::now() + chrono::Duration::hours(24);
        let expiration = TimePointSec::from_chrono_floor(far_ahead).unwrap();
        let prod = AccountNumber::from_exact(&producer).map_err(|e| e.to_string())?;

        // THE PRODUCER'S ACCOUNT IS HELD BY THE NODE: with a key given
        // (the vault's `node.account.producer`), the account is left on
        // auth-delegate, owned by the account `fndrkey`, which is on
        // auth-sig with that key (`ProducerAccount::HeldByNode`). The
        // person later moves the account to a key of their own with one
        // transaction signed by that key. With no key: anybody acts as it
        // (auth-any), a chain for tests.
        let producer_account = match &tx_key {
            Some(key) => ProducerAccount::HeldByNode(key),
            None => ProducerAccount::Open,
        };
        let (boot_transactions, groups) = create_boot_transactions_as(
            &initial_key,
            producer_account,
            prod.into(),
            true,
            expiration,
            &mut packages[..],
            &essential,
            compression_level,
        )
        .map_err(|e| e.to_string())?;

        if DEBUG_PRINT {
            let mut tx_sizes: Vec<String> = Vec::new();
            for (_, transactions, _) in &groups {
                for tx in transactions {
                    tx_sizes.push(format!("{:?} kb", psio::to_pssz(&tx).len() / 1024));
                }
            }
            println!("{:?}", tx_sizes);
        }

        let boot_transactions = psio::to_pssz(&boot_transactions);

        let mut labels = Vec::new();
        let mut transactions = Vec::new();
        let mut completed: u32 = 0;
        let mut idx: u32 = 0;
        for (label, group, carry) in groups {
            labels.push(label);
            if !carry {
                completed = idx;
            }
            for tx in group {
                transactions.push((Tx::from(psio::to_pssz(&tx)), completed, idx + 1));
                completed = idx;
            }
            idx += 1;
        }

        Ok((boot_transactions, transactions, labels))
    }
}

fn account(name: &str) -> Result<AccountNumber, String> {
    AccountNumber::from_exact(name).map_err(|e| format!("{name}: {e}"))
}

fn public_key(pem: String) -> Result<AnyPublicKey, String> {
    parse_public_key_pem(Some(pem))?.ok_or_else(|| "no key".to_string())
}

/// A key as auth-sig keeps it. Refused unless its bytes are a key of a
/// kind the chain verifies (the verifier is the default one of its type).
fn key_spec(key: AccountKey, which: &str) -> Result<services::auth_sig::KeySpec, String> {
    AnyPublicKey::from_spki(key.key.clone())
        .map_err(|e| format!("the {which} key is not one this network takes: {e}"))?;
    Ok(services::auth_sig::KeySpec {
        key: services::auth_sig::SubjectPublicKeyInfo(key.key),
        seq: key.seq,
        verifier: None,
    })
}

/// A sequenced transaction of `sender` (the sender of its first action)
/// with one claim, the sender's key.
fn sequenced(
    sender: AccountNumber,
    key: &AnyPublicKey,
    actions: Vec<Action>,
    at: &Head,
) -> Vec<u8> {
    let transaction = Transaction {
        tapos: Tapos::sequenced(
            next_sequence(sender, TimePointSec::from_ticks(at.time_seconds as i64)),
            at.ref_block_index,
            at.ref_block_suffix,
        ),
        actions,
        claims: vec![key.key.clone()],
    };
    psio::to_pssz(&transaction)
}

fn payment(
    from: AccountNumber,
    to: services::tokens::Address,
    token: u32,
    amount: u64,
    memo: &str,
) -> Result<Action, String> {
    Ok(services::tokens::Wrapper::pack_from(from).transfer(
        token,
        services::tokens::Address::own(from),
        to,
        services::token_types::Quantity::new(amount),
        Memo::new(memo.to_string()).map_err(|e| e.to_string())?,
        Vec::new(),
        0,
        0,
    ))
}

impl Transactions for XAdminPlugin {
    fn make_signup_account(
        producer: String,
        producer_key: String,
        new_account: String,
        account_key: String,
        token: u32,
        fuel: u64,
        at: Head,
    ) -> Result<Vec<u8>, String> {
        let producer = account(&producer)?;
        let new_account = account(&new_account)?;
        let actions = vec![
            new_account_key_action(producer, new_account, &public_key(account_key)?),
            payment(
                producer,
                services::virtual_server::fuel_address(new_account, None),
                token,
                fuel,
                "fuel for the sign-up account",
            )?,
        ];
        Ok(sequenced(
            producer,
            &public_key(producer_key)?,
            actions,
            &at,
        ))
    }

    fn pay(
        producer: String,
        producer_key: String,
        to: String,
        token: u32,
        amount: u64,
        memo: String,
        at: Head,
    ) -> Result<Vec<u8>, String> {
        let producer = account(&producer)?;
        let to = account(&to)?;
        let actions = vec![payment(
            producer,
            services::tokens::Address::own(to),
            token,
            amount,
            &memo,
        )?];
        Ok(sequenced(
            producer,
            &public_key(producer_key)?,
            actions,
            &at,
        ))
    }

    fn hand_over(
        producer: String,
        producer_key: String,
        owner: AccountKey,
        active: AccountKey,
        at: Head,
    ) -> Result<Vec<u8>, String> {
        let producer = account(&producer)?;
        let actions = vec![
            services::auth_sig::Wrapper::pack_from(producer)
                .setKeys(key_spec(owner, "owner")?, key_spec(active, "active")?),
            set_auth_service_action(producer, services::auth_sig::SERVICE),
            // The account that holds the node's key for the producer's
            // account owns nothing that is read once the producer's
            // account is on auth-sig: it is left able to do nothing.
            set_auth_service_action(FOUNDER_KEY_ACCOUNT, services::auth_none::SERVICE),
        ];
        Ok(sequenced(
            producer,
            &public_key(producer_key)?,
            actions,
            &at,
        ))
    }

    fn signed(transaction: Vec<u8>, proofs: Vec<Vec<u8>>) -> Result<Vec<u8>, String> {
        // (Read back first: bytes that are no transaction are not sent.)
        psio::from_pssz::<Transaction>(&transaction).map_err(|e| e.to_string())?;
        Ok(psio::to_pssz(&SignedTransaction {
            transaction: psio::pssz::Nested::unchecked(transaction),
            proofs,
            subjectiveData: None,
        }))
    }
}

impl Util for XAdminPlugin {
    fn deserialize_trace(buffer: Vec<u8>) -> Result<String, String> {
        let trace = psio::from_pssz::<TransactionTrace>(&buffer).map_err(|e| e.to_string())?;
        Ok(serde_json::to_string(&trace).map_err(|e| e.to_string())?)
    }
}

impl Packages for XAdminPlugin {
    fn resolve_packages(index_json_str: String, packages: Vec<String>) -> Result<String, String> {
        let index = serde_json::from_str(&index_json_str).map_err(|e| e.to_string())?;
        let pinned: Vec<(Meta, PackageDisposition)> = vec![];
        let refs = make_refs(&packages).map_err(|e| e.to_string())?;

        let solved = solve_dependencies(
            index,
            refs,
            pinned,
            false,
            PackagePreference::Latest,
            PackagePreference::Latest,
        )
        .map_err(|e| e.to_string())?;

        Ok(serde_json::to_string(&solved).map_err(|e| e.to_string())?)
    }
}

bindings::export!(XAdminPlugin with_types_in bindings);
