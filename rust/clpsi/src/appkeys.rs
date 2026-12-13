//! The user's key in an app, in a terminal: `host::app_decap`,
//! `host::app_sign` and `host::app_secret` of `psibase_client_plugin`,
//! answered by clpsi.
//!
//! ```text
//!   a plugin ── app_decap / app_sign ──> the broker ── AppKeyCall ──> clpsi ── Use ──> the vault process
//!   (names no app, no account)           stamps the app, holds the     (here)          (vault.wasm: the roots)
//!                                        bounds, hands it out once
//! ```
//!
//! The account's key roots are in the vault where the user signed this
//! terminal in through the browser (`crate::signin`, `psibase_vault::roots`).
//! What comes back to the plugin is what the contract says and nothing
//! else: a 32-byte secret for each box, or a 64-byte signature for each
//! digest. A vault that answers anything of another shape is not relayed.

use psibase::AccountNumber;
use psibase_broker::broker::AppKeyCall;
use psibase_client_plugin::{failure, kind};
use psibase_vault::roots::{fault, Item, Use};

/// What the vault is asked for a call the broker handed out.
pub fn asked_of_the_vault(call: &AppKeyCall) -> Result<Use, String> {
    let app = AccountNumber::from_exact(&call.app)
        .map(|app| app.value)
        .unwrap_or(0);
    if app == 0 {
        return Err(failure(
            kind::HOST,
            format!("`{}` is not an app's account", call.app),
        ));
    }
    Ok(Use {
        app,
        expected: call.expected.clone(),
        items: call
            .items
            .iter()
            .map(|(value, context)| Item {
                value: value.clone(),
                context: context.clone(),
            })
            .collect(),
    })
}

/// The vault process's operation (`vaultd`) for a call the broker handed out.
pub fn op(call: &AppKeyCall) -> &'static str {
    match (call.secret, call.sign) {
        (true, _) => "app_secret",
        (false, true) => "app_sign",
        (false, false) => "app_decap",
    }
}

/// Whether the vault said the roots are locked (the one refusal clpsi
/// answers by unlocking with a passphrase it was given, and asking again).
pub fn locked(error: &str) -> bool {
    error.starts_with(fault::LOCKED)
}

/// The vault's refusal as the plugin is told it: one of the contract's kinds.
pub fn refusal(account: &str, error: &str) -> String {
    if error.starts_with(crate::vaultd::NO_ROOTS) {
        failure(kind::VAULT_LOCKED, format!("this terminal was not given the key roots of {account}: sign in to it through the browser (`clpsi`, then Sign in with the browser), which hands them over with the account's key"))
    } else if locked(error) {
        failure(kind::VAULT_LOCKED, format!("the key of {account} is locked in this terminal's vault: unlock it with its passphrase (`clpsi key unlock {account}`, or CLPSI_PASSPHRASE)"))
    } else if error.starts_with(fault::OTHER) {
        failure(kind::OTHER_PASSKEY, format!("the key roots this terminal was given are not the ones {account} has on the network now: they were made with another passkey, or replaced since. Sign in through the browser again"))
    } else {
        failure(kind::HOST, error)
    }
}

/// The plugin's answer (packed `Vec<Vec<u8>>`; for `app_secret`, the one
/// packed `Vec<u8>`), from what the vault said: one answer an item, each
/// of the one size the contract gives it.
pub fn answer(call: &AppKeyCall, mut said: Vec<Vec<u8>>) -> Result<Vec<u8>, String> {
    let size = if call.sign { 64 } else { 32 };
    if said.len() != call.items.len() || said.iter().any(|one| one.len() != size) {
        return Err(failure(
            kind::HOST,
            "the vault answered what is not an answer to this request: nothing of it is passed on",
        ));
    }
    if call.secret {
        return Ok(psio::to_pssz(&said.remove(0)));
    }
    Ok(psio::to_pssz(&said))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::tests::Fake;
    use psibase_app_keys as keys;
    use psibase_broker::broker::{Broker, HostCall};
    use psibase_client_plugin::envelope::Envelope;
    use psibase_client_plugin::host::{DecapItem, SignItem};
    use psibase_vault::{method, Request, Vault};

    const CHAIN: [u8; 32] = [0xc4; 32];

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn number(name: &str) -> u64 {
        AccountNumber::from_exact(name).unwrap().value
    }

    /// alice's roots, and a vault module that was given them (as the vault process's is).
    fn a_vault(p: u8) -> (keys::Xprv, keys::Xprv, Vault) {
        let enc = keys::root_private(&[p; 32], &CHAIN, number("alice"), keys::KIND_ENC).unwrap();
        let sig = keys::root_private(&[p; 32], &CHAIN, number("alice"), keys::KIND_SIG).unwrap();
        let record = crate::handoff::Record {
            v: 1,
            chain: hex(&CHAIN).to_uppercase(),
            account: "alice".into(),
            key_type: "secp256k1".into(),
            private_key: String::new(),
            expires: 0,
            roots: Some(crate::handoff::Roots {
                enc: hex(&[enc.key, enc.chain_code].concat()),
                sig: hex(&[sig.key, sig.chain_code].concat()),
            }),
        };
        let mut vault = Vault::new();
        let taken = vault.handle(&Request {
            method: method::ROOTS_SEAL.into(),
            name: "alice".into(),
            passphrase: "p".into(),
            text: record.roots_for_the_vault().unwrap(),
            entropy: vec![7; 28],
            ..Request::default()
        });
        assert_eq!(taken.error, None);
        (enc, sig, vault)
    }

    /// The plugin of `app` asks the host; what the broker hands out for it.
    fn handed_out(broker: &mut Broker, app: &str, envelope: Envelope) -> HostCall {
        let plugin = Fake::default();
        assert!(broker.add_plugin(app, Box::new(plugin.clone())));
        assert!(broker.pump().is_empty());
        plugin.will_say(Envelope {
            instance: plugin.instance(),
            ..envelope
        });
        broker.notify(app, "poke", vec![]);
        let mut calls = broker.pump();
        assert_eq!(calls.len(), 1);
        calls.remove(0)
    }

    /// clpsi's whole part, with the module in the place of the vault process: the plugin's answer.
    fn served(broker: &mut Broker, vault: &mut Vault, id: u64) -> Result<Vec<Vec<u8>>, String> {
        let call = broker.app_keys(id)?;
        let asked = asked_of_the_vault(&call)?;
        let reply = vault.handle(&Request {
            method: match op(&call) {
                "app_secret" => method::APP_SECRET,
                "app_sign" => method::APP_SIGN,
                _ => method::APP_DECAP,
            }
            .into(),
            name: call.user.clone(),
            bytes: psio::to_pssz(&asked),
            ..Request::default()
        });
        match reply.error {
            Some(error) => Err(refusal(&call.user, &error)),
            None => Ok(
                psio::from_pssz(&answer(&call, psio::from_pssz(&reply.bytes).unwrap())?).unwrap(),
            ),
        }
    }

    fn decap(expected: Vec<u8>, items: Vec<DecapItem>) -> Envelope {
        Envelope {
            to: "host".into(),
            method: "app_decap".into(),
            request: 1,
            body: psio::to_pssz(&(expected, items)),
            ..Envelope::default()
        }
    }

    #[test]
    fn a_box_sealed_to_the_users_key_in_an_app_is_opened_for_that_apps_plugin_and_for_no_other() {
        let (enc, sig, mut vault) = a_vault(1);
        let scope = |app: &str| keys::Scope {
            chain_id: CHAIN,
            account: number("alice"),
            app: number(app),
        };
        // Somebody seals a note to alice's key in `notes-x`, from her PUBLIC root alone.
        let key = keys::app_public(&enc.public().unwrap(), number("notes-x")).unwrap();
        let sealed =
            keys::seal_to(&key, &scope("notes-x"), b"note/1", b"for alice", &[5; 32]).unwrap();
        let (eph, sealed_box) = keys::split_sealed(&sealed).unwrap();
        let item = DecapItem {
            eph: eph.to_vec(),
            context: b"note/1".to_vec(),
        };

        // The plugin of notes-x: the secret that opens it.
        let mut broker = Broker::new("alice", &hex(&CHAIN));
        let call = handed_out(
            &mut broker,
            "notes-x",
            decap(key.to_vec(), vec![item.clone()]),
        );
        let secrets = served(&mut broker, &mut vault, call.id).unwrap();
        assert_eq!(
            keys::box_open(secrets[0][..].try_into().unwrap(), b"note/1", sealed_box).unwrap(),
            b"for alice"
        );
        // Once: the same call again is not served.
        assert!(served(&mut broker, &mut vault, call.id).is_err());

        // The plugin of notes-y sends the very same bytes, and says it is notes-x: the app is the
        // broker's stamp, so what it gets is of ITS app, and opens nothing.
        let mut broker = Broker::new("alice", &hex(&CHAIN));
        let mut lie = decap(vec![], vec![item.clone()]);
        lie.from = "notes-x".into();
        lie.origin = Some("notes-x".into());
        let call = handed_out(&mut broker, "notes-y", lie);
        let theirs = served(&mut broker, &mut vault, call.id).unwrap();
        assert_ne!(theirs, secrets);
        assert!(keys::box_open(theirs[0][..].try_into().unwrap(), b"note/1", sealed_box).is_err());
        // And with the key of notes-x as the one it expects, it is told the key is not its.
        let mut broker = Broker::new("alice", &hex(&CHAIN));
        let call = handed_out(
            &mut broker,
            "notes-y",
            decap(key.to_vec(), vec![item.clone()]),
        );
        assert!(served(&mut broker, &mut vault, call.id)
            .unwrap_err()
            .starts_with("other-passkey: "));

        // A signature: under her key in the app whose plugin asked.
        let digest = keys::sha256(b"I was here");
        let mut broker = Broker::new("alice", &hex(&CHAIN));
        let sign = Envelope {
            to: "host".into(),
            method: "app_sign".into(),
            request: 2,
            body: psio::to_pssz(&(
                Vec::<u8>::new(),
                vec![SignItem {
                    digest: digest.to_vec(),
                    context: b"signed-text/1".to_vec(),
                }],
            )),
            ..Envelope::default()
        };
        let call = handed_out(&mut broker, "notes-x", sign);
        let signed = served(&mut broker, &mut vault, call.id).unwrap();
        let verifying = |app: &str| keys::app_public(&sig.public().unwrap(), number(app)).unwrap();
        assert!(keys::verify_for(
            &verifying("notes-x"),
            &scope("notes-x"),
            b"signed-text/1",
            &digest,
            &signed[0]
        ));
        assert!(!keys::verify_for(
            &verifying("notes-y"),
            &scope("notes-y"),
            b"signed-text/1",
            &digest,
            &signed[0]
        ));

        // Nothing that was answered is a private key: not a root, not her key in either app.
        let never: Vec<Vec<u8>> = [&enc, &sig]
            .iter()
            .flat_map(|root| {
                [
                    root.key.to_vec(),
                    keys::app_private(root, number("notes-x")).unwrap().to_vec(),
                    keys::app_private(root, number("notes-y")).unwrap().to_vec(),
                ]
            })
            .collect();
        for said in [&secrets, &theirs, &signed] {
            let all = psio::to_pssz(said);
            assert!(never
                .iter()
                .all(|secret| !all.windows(32).any(|w| w == &secret[..])));
        }
    }

    /// `served`, for `app_secret`: the plugin's answer is the one secret.
    fn served_secret(
        vault: &mut Vault,
        app: &str,
        expected: Vec<u8>,
        context: &[u8],
    ) -> Result<Vec<u8>, String> {
        let mut broker = Broker::new("alice", &hex(&CHAIN));
        let asked = Envelope {
            to: "host".into(),
            method: "app_secret".into(),
            request: 1,
            body: psio::to_pssz(&(expected, context.to_vec())),
            ..Envelope::default()
        };
        let id = handed_out(&mut broker, app, asked).id;
        let call = broker.app_keys(id)?;
        assert!(call.secret && !call.sign);
        let reply = vault.handle(&Request {
            method: method::APP_SECRET.into(),
            name: call.user.clone(),
            bytes: psio::to_pssz(&asked_of_the_vault(&call)?),
            ..Request::default()
        });
        match reply.error {
            Some(error) => Err(refusal(&call.user, &error)),
            None => Ok(
                psio::from_pssz(&answer(&call, psio::from_pssz(&reply.bytes).unwrap())?).unwrap(),
            ),
        }
    }

    #[test]
    fn an_apps_own_secret_is_the_one_every_vault_of_the_passkey_makes_for_that_apps_plugin_and_no_other(
    ) {
        let (enc, sig, mut vault) = a_vault(1);
        let scope = |app: &str| keys::Scope {
            chain_id: CHAIN,
            account: number("alice"),
            app: number(app),
        };
        let key = |app: &str| {
            keys::app_public(&enc.public().unwrap(), number(app))
                .unwrap()
                .to_vec()
        };
        let secret = served_secret(&mut vault, "notes-x", key("notes-x"), b"store/1").unwrap();
        // What `psibase_app_keys` makes from the root (and so what the browser's vault makes: the shared vectors).
        assert_eq!(
            secret,
            keys::app_secret(&enc, &scope("notes-x"), b"store/1").unwrap()
        );
        // Another terminal handed the same roots: the same. Another context, another app: another.
        assert_eq!(
            served_secret(&mut a_vault(1).2, "notes-x", vec![], b"store/1").unwrap(),
            secret
        );
        assert_ne!(
            served_secret(&mut vault, "notes-x", vec![], b"store/2").unwrap(),
            secret
        );
        let theirs = served_secret(&mut vault, "notes-y", vec![], b"store/1").unwrap();
        assert_ne!(theirs, secret);
        assert_eq!(
            theirs,
            keys::app_secret(&enc, &scope("notes-y"), b"store/1").unwrap()
        );
        // notes-y, expecting the key of notes-x, is told the key is not its; a vault of another passkey likewise.
        assert!(
            served_secret(&mut vault, "notes-y", key("notes-x"), b"store/1")
                .unwrap_err()
                .starts_with("other-passkey: ")
        );
        assert!(
            served_secret(&mut a_vault(2).2, "notes-x", key("notes-x"), b"store/1")
                .unwrap_err()
                .starts_with("other-passkey: ")
        );
        // Locked: nothing unlocked in this start of the vault.
        assert!(
            served_secret(&mut Vault::new(), "notes-x", vec![], b"store/1")
                .unwrap_err()
                .starts_with("vault-locked: ")
        );
        // It is no key, and not what opening a box for the same context answers, for the app's own key as the box's.
        for never in [
            enc.key,
            sig.key,
            keys::app_private(&enc, number("notes-x")).unwrap(),
        ] {
            assert_ne!(secret, never);
        }
        let mut broker = Broker::new("alice", &hex(&CHAIN));
        let call = handed_out(
            &mut broker,
            "notes-x",
            decap(
                vec![],
                vec![DecapItem {
                    eph: key("notes-x"),
                    context: b"store/1".to_vec(),
                }],
            ),
        );
        assert_ne!(served(&mut broker, &mut vault, call.id).unwrap()[0], secret);
        // The module itself holds the bounds: more than the one item, a value with it, an empty context.
        let ask = |vault: &mut Vault, items: Vec<Item>| {
            vault
                .handle(&Request {
                    method: method::APP_SECRET.into(),
                    name: "alice".into(),
                    bytes: psio::to_pssz(&Use {
                        app: number("notes-x"),
                        expected: vec![],
                        items,
                    }),
                    ..Request::default()
                })
                .error
        };
        let item = |value: Vec<u8>, context: &[u8]| Item {
            value,
            context: context.to_vec(),
        };
        assert!(ask(&mut vault, vec![item(vec![], b"a")]).is_none());
        assert!(ask(&mut vault, vec![]).is_some());
        assert!(ask(&mut vault, vec![item(vec![], b"a"), item(vec![], b"b")]).is_some());
        assert!(ask(&mut vault, vec![item(vec![2; 33], b"a")]).is_some());
        assert!(ask(&mut vault, vec![item(vec![], b"")]).is_some());
        assert!(ask(&mut vault, vec![item(vec![], &[1; 257])]).is_some());
    }

    #[test]
    fn a_refusal_is_one_of_the_contracts_kinds_and_a_vault_that_answers_another_shape_is_not_relayed(
    ) {
        let (enc, _, mut vault) = a_vault(1);
        let key = keys::app_public(&enc.public().unwrap(), number("notes-x")).unwrap();
        let item = DecapItem {
            eph: key.to_vec(),
            context: b"note/1".to_vec(),
        };
        let kind_of = |error: String| psibase_client_plugin::Error::new(error).kind().to_string();
        // Locked (another start of the vault process: nothing is unlocked).
        let mut broker = Broker::new("alice", &hex(&CHAIN));
        let call = handed_out(&mut broker, "notes-x", decap(vec![], vec![item.clone()]));
        let error = served(&mut broker, &mut Vault::new(), call.id).unwrap_err();
        assert!(
            locked("the account's key roots are locked here: x")
                && error.contains("clpsi key unlock alice"),
            "{error}"
        );
        assert_eq!(kind_of(error), kind::VAULT_LOCKED);
        // No roots in this terminal at all (signed in from a key file): said as that, with the way on.
        let error = refusal("alice", crate::vaultd::NO_ROOTS);
        assert!(error.contains("through the browser"), "{error}");
        assert_eq!(kind_of(error), kind::VAULT_LOCKED);
        // Roots of another passkey than the chain's.
        let (other, _, _) = a_vault(2);
        let theirs = keys::app_public(&other.public().unwrap(), number("notes-x")).unwrap();
        let mut broker = Broker::new("alice", &hex(&CHAIN));
        let call = handed_out(
            &mut broker,
            "notes-x",
            decap(theirs.to_vec(), vec![item.clone()]),
        );
        assert_eq!(
            kind_of(served(&mut broker, &mut vault, call.id).unwrap_err()),
            kind::OTHER_PASSKEY
        );
        // One item that is no point of the curve among good ones: the whole request, and no secret for the good ones.
        let mut broker = Broker::new("alice", &hex(&CHAIN));
        let call = handed_out(
            &mut broker,
            "notes-x",
            decap(
                vec![],
                vec![
                    item.clone(),
                    DecapItem {
                        eph: vec![0; 33],
                        context: b"note/1".to_vec(),
                    },
                    item.clone(),
                ],
            ),
        );
        let error = served(&mut broker, &mut vault, call.id).unwrap_err();
        assert!(error.starts_with("host: not a use of a key"), "{error}");
        // A vault's answer of another shape (a count, a size) is never the plugin's answer.
        let call = AppKeyCall {
            call: 1,
            user: "alice".into(),
            app: "notes-x".into(),
            sign: false,
            secret: false,
            expected: vec![],
            items: vec![(key.to_vec(), b"note/1".to_vec())],
        };
        assert!(answer(&call, vec![vec![7; 32]]).is_ok());
        for said in [
            vec![],
            vec![vec![7; 32], vec![7; 32]],
            vec![vec![7; 64]],
            vec![vec![7; 31]],
        ] {
            assert!(answer(&call, said).unwrap_err().starts_with("host: "));
        }
        assert!(answer(
            &AppKeyCall {
                sign: true,
                ..call.clone()
            },
            vec![vec![7; 32]]
        )
        .is_err());
        assert!(answer(&AppKeyCall { sign: true, ..call }, vec![vec![7; 64]]).is_ok());
    }
}
