#[allow(warnings)]
mod bindings;
use std::{io::Cursor, str::FromStr};

use bindings::*;

use exports::psibase::x_admin::boot::{Guest as Boot, *};
use exports::psibase::x_admin::crypto::Guest as Crypto;
use exports::psibase::x_admin::packages::Guest as Packages;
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
        compression_level: u32,
    ) -> Result<(Tx, Vec<(Tx, u32, u32)>, Vec<String>), String> {
        let initial_key = parse_public_key_pem(block_signing_key)?;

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

        // The producer's account gets no key here: it is left on
        // auth-delegate, owned by root, and its person claims it after the
        // boot with the keys their passkey makes in the chain's Vault
        // (gofractally/psibase#2529). Always: the wizard has no key to give.
        let (boot_transactions, groups) = create_boot_transactions_for(
            &initial_key,
            &ProducerAccount::Unclaimed,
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

impl Crypto for XAdminPlugin {
    fn generate_keypair() -> Result<(String, String), String> {
        let (public_key, private_key) = psibase::generate_keypair().map_err(|e| e.to_string())?;
        Ok((public_key, private_key))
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
