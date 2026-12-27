//! A command line over `psinode-prover` for the differential tests
//! (`capture/prover_check.py`): the Python harness drives C++ nodes and
//! calls this for everything the Rust code has to do. Not installed.
//!
//! ```text
//! prover-tool generate k1|r1 PRIVATE.pem PUBLIC.pem [--uncompressed]
//! prover-tool public KEYFILE                 hex of the SubjectPublicKeyInfo
//! prover-tool claim-key SERVICE KEYFILE      {"service":..,"rawData":".."} (SEC1, as the config file has it)
//! prover-tool sec1 KEYFILE | pkcs8 KEYFILE   hex of the private key in that form
//! prover-tool wif KEYFILE                    the WIF string (secp256k1)
//! prover-tool convert KEYFILE OUT.pem [--compressed|--uncompressed]
//! prover-tool sign SERVICE KEYFILE HEXDATA   hex signature of sha256(data), through SoftwareProver
//! prover-tool sign-digest KEYFILE HEXDIGEST  hex signature of the digest
//! prover-tool verify HEXSPKI HEXDATA HEXSIG  "valid" | the reason
//! prover-tool verify-digest HEXSPKI HEXDIGEST HEXSIG
//! prover-tool key-option VALUE               the key of a --key value, or the error
//! prover-tool der HEXKEY SERVICE             the key of a DER private key, or the error
//! prover-tool fingerprint HEXSPKI
//! prover-tool secrets-get FILE PASSPHRASE HEXKEY
//! prover-tool secrets-put FILE PASSPHRASE HEXKEY HEXVALUE
//! prover-tool secrets-list FILE PASSPHRASE
//! prover-tool token-key URI                  hex of the secrets key of a token
//! prover-tool unlock-row URI PIN             hex of pssz(UnlockKeyringRow)
//! prover-tool pkcs11 MODULE ...              (feature pkcs11) see below
//! ```
//!
//! KEYFILE is a path (PEM, DER or a line of WIF) or a WIF string.

use psibase::AccountNumber;
use psinode_prover::{PrivateKey, Prover, SoftwareProver};
use std::process::ExitCode;

type Res<T> = Result<T, Box<dyn std::error::Error>>;

fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Res<Vec<u8>> {
    if text.len() % 2 != 0 {
        return Err("odd number of hex digits".into());
    }
    (0..text.len() / 2)
        .map(|i| Ok(u8::from_str_radix(&text[2 * i..2 * i + 2], 16)?))
        .collect()
}

fn load_key(key: &str) -> Res<PrivateKey> {
    if psibase::looks_like_wif(key) {
        return Ok(PrivateKey::from_file_contents(key.as_bytes())?);
    }
    Ok(PrivateKey::from_file_contents(&std::fs::read(key)?)?)
}

fn service(name: &str) -> Res<AccountNumber> {
    Ok(AccountNumber::from_exact(name).map_err(|_| format!("not an account name: {name}"))?)
}

/// A claim for this public key. The tool has no chain, so the code it
/// names is no chain's: a prover signs for its key under any code.
fn claim_of(public_key: Vec<u8>) -> psibase::Claim {
    psibase::Claim {
        verifier: psibase::sha256(b"prover-tool: no chain, any code"),
        rawData: public_key,
    }
}

/// A key as a prover lists it: `{"service":..,"rawData":".."}` with the
/// public key. A key and no claim.
fn key_json(key: &psinode_prover::HeldKey) -> String {
    psio::json::encode::<psio::json::IJson, _>(key)
}

fn run(args: &[String]) -> Res<String> {
    let arg = |i: usize| -> Res<&str> {
        args.get(i)
            .map(String::as_str)
            .ok_or_else(|| "missing argument".into())
    };
    Ok(match arg(0)? {
        "generate" => {
            let key_type = match arg(1)? {
                "k1" => psibase::KeyType::Secp256k1,
                "r1" => psibase::KeyType::Secp256r1,
                other => return Err(format!("unknown key type {other}").into()),
            };
            let key = PrivateKey::generate(key_type)
                .with_compressed(!args.iter().any(|a| a == "--uncompressed"));
            std::fs::write(arg(2)?, key.to_pkcs8_pem())?;
            std::fs::write(arg(3)?, key.public_key_pem())?;
            hex(&key.public_key_der())
        }
        "public" => hex(&load_key(arg(1)?)?.public_key_der()),
        "claim-key" => {
            let prover = SoftwareProver::with_key(service(arg(1)?)?, load_key(arg(2)?)?)?;
            psio::json::encode::<psio::json::IJson, _>(&prover.claim_key())
        }
        "sec1" => hex(&load_key(arg(1)?)?.to_sec1_der()),
        "pkcs8" => hex(&load_key(arg(1)?)?.to_pkcs8_der()),
        "wif" => load_key(arg(1)?)?
            .to_wif()
            .ok_or("only secp256k1 keys have a WIF form")?,
        "convert" => {
            let mut key = load_key(arg(1)?)?;
            if args.iter().any(|a| a == "--compressed") {
                key = key.with_compressed(true);
            }
            if args.iter().any(|a| a == "--uncompressed") {
                key = key.with_compressed(false);
            }
            std::fs::write(arg(2)?, key.to_pkcs8_pem())?;
            hex(&key.public_key_der())
        }
        "sign" => {
            let prover = SoftwareProver::with_key(service(arg(1)?)?, load_key(arg(2)?)?)?;
            let signature = prover.prove(&unhex(arg(3)?)?, &claim_of(prover.key().rawData))?;
            hex(&signature)
        }
        "sign-digest" => {
            let digest: [u8; 32] = unhex(arg(2)?)?
                .try_into()
                .map_err(|_| "the digest must be 32 bytes")?;
            hex(&load_key(arg(1)?)?.sign_prehashed(&digest))
        }
        "verify" => {
            match psinode_prover::verify(&unhex(arg(1)?)?, &unhex(arg(2)?)?, &unhex(arg(3)?)?) {
                Ok(()) => "valid".into(),
                Err(e) => e.to_string(),
            }
        }
        "verify-digest" => {
            let digest: [u8; 32] = unhex(arg(2)?)?
                .try_into()
                .map_err(|_| "the digest must be 32 bytes")?;
            match psinode_prover::verify_prehashed(&unhex(arg(1)?)?, &digest, &unhex(arg(3)?)?) {
                Ok(()) => "valid".into(),
                Err(e) => e.to_string(),
            }
        }
        "key-option" => {
            let prover = psinode_prover::prover_from_key_option(arg(1)?)?;
            key_json(&prover.key())
        }
        "der" => {
            let prover = SoftwareProver::from_der(service(arg(2)?)?, &unhex(arg(1)?)?)?;
            key_json(&prover.key())
        }
        "fingerprint" => hex(&psinode_prover::fingerprint(&unhex(arg(1)?)?)),
        "secrets-get" => {
            let secrets =
                psinode_prover::Secrets::new(std::path::Path::new(arg(1)?), arg(2)?.as_bytes())?;
            match secrets.get(&unhex(arg(3)?)?) {
                Some(value) => hex(value),
                None => "absent".into(),
            }
        }
        "secrets-put" => {
            let mut secrets =
                psinode_prover::Secrets::new(std::path::Path::new(arg(1)?), arg(2)?.as_bytes())?;
            secrets.put(&unhex(arg(3)?)?, &unhex(arg(4)?)?)?;
            "ok".into()
        }
        "secrets-list" => {
            let secrets =
                psinode_prover::Secrets::new(std::path::Path::new(arg(1)?), arg(2)?.as_bytes())?;
            let lines: Vec<String> = secrets
                .keys()
                .map(|k| format!("{} {}", hex(k), hex(secrets.get(k).unwrap())))
                .collect();
            lines.join("\n")
        }
        "token-key" => hex(&psinode_prover::secrets::pkcs11_token_key(arg(1)?)),
        "unlock-row" => hex(&psio::to_pssz(&psinode_prover::secrets::UnlockKeyringRow {
            device: arg(1)?.to_string(),
            pin: arg(2)?.to_string(),
        })),
        "pkcs11" => pkcs11(&args[1..])?,
        other => return Err(format!("unknown command {other}").into()),
    })
}

/// ```text
/// prover-tool pkcs11 MODULE tokens                      one line per initialized token: its URI
/// prover-tool pkcs11 MODULE keys URI PIN                the node's keys on the token
/// prover-tool pkcs11 MODULE generate URI PIN SERVICE    a new key on the token
/// prover-tool pkcs11 MODULE import URI PIN SERVICE KEYFILE
/// prover-tool pkcs11 MODULE sign URI PIN HEXSPKI HEXDATA   hex signature by the token's key with this public key
/// ```
#[cfg(feature = "pkcs11")]
fn pkcs11(args: &[String]) -> Res<String> {
    use psinode_prover::pkcs11::*;
    use psinode_prover::pkcs11_uri;
    use psinode_prover::CompoundProver;
    use std::sync::Arc;
    let arg = |i: usize| -> Res<&str> {
        args.get(i)
            .map(String::as_str)
            .ok_or_else(|| "missing argument".into())
    };
    let lib = Pkcs11Library::load(arg(0)?)?;
    if arg(1)? == "tokens" {
        let mut lines = Vec::new();
        for slot in lib.slots(true)? {
            if lib.token_initialized(slot)? {
                lines.push(pkcs11_uri::make_uri(&lib.token_info(slot)?));
            }
        }
        return Ok(lines.join("\n"));
    }
    let uri = pkcs11_uri::Uri::parse(arg(2)?)?;
    let slot = lib.find_token(&uri)?.ok_or("No token matches URI")?;
    let session = Pkcs11Session::open(lib.clone(), slot)?;
    session.login(arg(3)?)?;
    Ok(match arg(1)? {
        "keys" => {
            let provers = CompoundProver::new();
            let warnings = load_pkcs11_keys(&session, &provers)?;
            let mut keys = Vec::new();
            provers.get_keys(&mut keys);
            let mut lines: Vec<String> = keys.iter().map(key_json).collect();
            lines.extend(warnings);
            lines.join("\n")
        }
        "generate" => key_json(&PKCS11Prover::generate(session, service(arg(4)?)?)?.key()),
        "import" => {
            let key = load_key(arg(5)?)?;
            key_json(&PKCS11Prover::import(session, service(arg(4)?)?, &key.to_pkcs8_der())?.key())
        }
        "sign" => {
            let provers = Arc::new(CompoundProver::new());
            load_pkcs11_keys(&session, &provers)?;
            let spki = unhex(arg(4)?)?;
            psibase::verifier_for(&spki).ok_or("unsupported public key")?;
            let signature = provers.prove(&unhex(arg(5)?)?, &claim_of(spki))?;
            if signature.is_empty() {
                return Err("the token has no such key".into());
            }
            hex(&signature)
        }
        other => return Err(format!("unknown pkcs11 command {other}").into()),
    })
}

#[cfg(not(feature = "pkcs11"))]
fn pkcs11(_args: &[String]) -> Res<String> {
    Err("built without the pkcs11 feature".into())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(output) => {
            println!("{output}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
