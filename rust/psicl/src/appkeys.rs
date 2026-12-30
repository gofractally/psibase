//! The user's key in an app, in a terminal: `host::app_decap` and
//! `host::app_sign` of `psibase_client_plugin`, answered by psicl.
//!
//! ```text
//!   a plugin ── app_decap / app_sign ──> the broker ── AppKeyCall ──> psicl ── Use ──> the vault process
//!   (names no app, no account)           stamps the app, holds the     (here)          (vault.wasm: the roots)
//!                                        bounds, hands it out once
//! ```
//!
//! The account's key roots AND ITS APP-KEYS MASTER are in the vault where
//! the user signed this terminal in through the browser (`crate::signin`,
//! `psibase_vault::roots`). What comes back to the plugin is what the
//! contract says and nothing else: a 32-byte secret for each box, a
//! 64-byte signature for each digest, or (`app_pub`, `app_xpub`) one
//! PUBLIC key. A vault that answers anything of another shape is not relayed.

use psibase::AccountNumber;
use psibase_app_keys as keys;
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
    // WHICH KEY is the plugin's to say (the app's own key under a label, a child of its extended key, its
    // first-contact child, or the key under the account's key root); WHOSE APP is not: that is the broker's
    // stamp. The vault process derives the key from the master it was handed, for this call, and answers a
    // box's secret or a public key: never the key (packages/user/KeyRoots/APP-KEYS-DESIGN.md, section 3).
    // What signs is the app's child of the `sig` root, and the plugin does not choose it.
    if call.sign && call.key != psibase_client_plugin::host::AppKey::root() {
        return Err(failure(
            kind::HOST,
            "what signs is not chosen by the plugin",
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
        kind: call.key.kind,
        label: call.key.label.clone(),
        child: call.key.child,
    })
}

/// Whether the vault said it does not hold the account's key roots: it
/// was not given them since its process started (they are in its memory
/// only, and no passphrase brings them back).
pub fn not_held(error: &str) -> bool {
    error.starts_with(fault::NOT_HELD)
}

/// The vault's refusal as the plugin is told it: one of the contract's kinds.
pub fn refusal(account: &str, error: &str) -> String {
    if not_held(error) {
        failure(kind::VAULT_LOCKED, format!("this terminal's vault does not hold the key roots of {account}: they are kept in its memory only, from a sign-in through the browser until the vault stops. Sign in through the browser again (`psicl`, then Sign in with the browser)"))
    } else if error.starts_with(fault::OTHER) {
        failure(kind::OTHER_PASSKEY, format!("the key roots this terminal was given are not the ones {account} has on the network now: they were made with another passkey, or replaced since. Sign in through the browser again"))
    } else {
        failure(kind::HOST, error)
    }
}

/// The plugin's answer (packed `Vec<Vec<u8>>`), from what the vault
/// said: one answer an item, each of the one size the contract gives it.
pub fn answer(call: &AppKeyCall, said: Vec<Vec<u8>>) -> Result<Vec<u8>, String> {
    let size = if call.sign { 64 } else { 32 };
    if said.len() != call.items.len() || said.iter().any(|one| one.len() != size) {
        return Err(failure(
            kind::HOST,
            "the vault answered what is not an answer to this request: nothing of it is passed on",
        ));
    }
    Ok(psio::to_pssz(&said))
}

/// The plugin's answer to `app_pub` / `app_xpub` (packed `Vec<u8>`): the
/// one PUBLIC key the vault said, of the size its kind has. Anything else
/// is not relayed.
pub fn public_answer(call: &AppKeyCall, said: Vec<u8>) -> Result<Vec<u8>, String> {
    use psibase_client_plugin::host::app_key;
    let size = match call.key.kind {
        app_key::PLAIN => 33,
        app_key::EXTENDED => keys::XPUB_LEN,
        _ => 0,
    };
    let is_key = match call.key.kind {
        app_key::PLAIN => keys::is_public_key(&said),
        _ => keys::Xpub::decode(&said).is_ok(),
    };
    if !call.public || size == 0 || said.len() != size || !is_key {
        return Err(failure(
            kind::HOST,
            "the vault answered what is not a public key of that kind: nothing of it is passed on",
        ));
    }
    Ok(psio::to_pssz(&said))
}

/// THE HOST CALLS THE CLI SUPERVISOR ANSWERS FROM THE VAULT PROCESS: every one of a view's or a plugin's
/// calls that comes near a key of the user. Beside these only a plugin's sealed run reaches the vault process
/// ([`crate::sealed_modules`]).
pub const OF_THE_VAULT: &[&str] = &[
    psibase_broker::broker::APP_DECAP,
    psibase_broker::broker::APP_SIGN,
    psibase_broker::broker::APP_PUB,
    psibase_broker::broker::APP_XPUB,
    psibase_broker::broker::APP_SEAL,
    psibase_broker::broker::APP_OPEN,
];

/// psicl IS THE CLI SUPERVISOR: a module (a view, a plugin) asks IT, never the vault. The broker says whose
/// app's module asked (its own stamp, handed out once); the vault process, which alone holds the account's
/// secrets, does the work; and what goes back to the module is what the work made: a box's secret, a
/// signature, a PUBLIC key, sealed or opened bytes. No key of the account goes into a module's wasm.
pub fn supervised(
    broker: &mut psibase_broker::broker::Broker,
    vault: &crate::vaultd::VaultClient,
    method: &str,
    id: u64,
) -> Result<Vec<u8>, String> {
    use psibase_broker::broker::{APP_OPEN, APP_SEAL};
    if method == APP_SEAL || method == APP_OPEN {
        let asked = broker
            .app_seals(id)
            .map_err(|why| failure(kind::HOST, why))?;
        let said = vault
            .app_sealed(&asked)
            .map_err(|error| refusal(&asked.user, &format!("{error:#}")))?;
        return Ok(psio::to_pssz(&said));
    }
    let asked = broker
        .app_keys(id)
        .map_err(|why| failure(kind::HOST, why))?;
    let of_the_vault = asked_of_the_vault(&asked)?;
    let refused = |error: anyhow::Error| refusal(&asked.user, &format!("{error:#}"));
    if asked.public {
        let said = vault
            .app_public(&asked.user, &of_the_vault)
            .map_err(refused)?;
        public_answer(&asked, said)
    } else {
        let said = vault
            .app_keys(&asked.user, asked.sign, &of_the_vault)
            .map_err(refused)?;
        answer(&asked, said)
    }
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
            secret: hex(&[p; 32]),
        };
        let mut vault = Vault::new();
        let taken = vault.handle(&Request {
            method: method::ROOTS_HOLD.into(),
            name: "alice".into(),
            text: record.roots_for_the_vault().unwrap().as_str().to_string(),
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

    /// psicl's whole part, with the module in the place of the vault process: the plugin's answer.
    fn served(broker: &mut Broker, vault: &mut Vault, id: u64) -> Result<Vec<Vec<u8>>, String> {
        let call = broker.app_keys(id)?;
        let asked = asked_of_the_vault(&call)?;
        let reply = vault.handle(&Request {
            method: if call.sign {
                method::APP_SIGN
            } else {
                method::APP_DECAP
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
            body: psio::to_pssz(&(psibase_client_plugin::host::AppKey::root(), expected, items)),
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
            not_held("the account's key roots are not held here: x")
                && error.contains("through the browser")
                && !error.contains("passphrase"),
            "{error}"
        );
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
            public: false,
            key: psibase_client_plugin::host::AppKey::root(),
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
        // The app's own keys: the plugin's selector goes to the vault as it is; what signs is not chosen.
        use psibase_client_plugin::host::{app_key, AppKey};
        assert!(asked_of_the_vault(&call).is_ok());
        for named in [
            AppKey::plain("enc"),
            AppKey::child("room", 5),
            AppKey::first_contact(),
        ] {
            let asked = asked_of_the_vault(&AppKeyCall {
                key: named.clone(),
                ..call.clone()
            })
            .unwrap();
            assert_eq!(
                (asked.kind, &asked.label, asked.child),
                (named.kind, &named.label, named.child)
            );
            assert!(asked_of_the_vault(&AppKeyCall {
                sign: true,
                key: named,
                ..call.clone()
            })
            .unwrap_err()
            .starts_with("host: what signs is not chosen"));
        }
        // A public key: one key of the size its kind has, or nothing is relayed.
        let public = |kind: u8| AppKeyCall {
            public: true,
            key: AppKey {
                kind,
                label: "enc".into(),
                child: 0,
            },
            items: vec![],
            ..call.clone()
        };
        let xpub = enc.public().unwrap().encode().to_vec();
        assert_eq!(
            public_answer(&public(app_key::PLAIN), key.to_vec()).unwrap(),
            psio::to_pssz(&key.to_vec())
        );
        assert_eq!(
            public_answer(&public(app_key::EXTENDED), xpub.clone()).unwrap(),
            psio::to_pssz(&xpub)
        );
        for (asked, said) in [
            (public(app_key::PLAIN), xpub.clone()),
            (public(app_key::EXTENDED), key.to_vec()),
            (public(app_key::PLAIN), vec![7; 33]),
            (public(app_key::PLAIN), vec![]),
            (public(app_key::FIRST_CONTACT), key.to_vec()),
            (
                AppKeyCall {
                    public: false,
                    ..public(app_key::PLAIN)
                },
                key.to_vec(),
            ),
        ] {
            assert!(public_answer(&asked, said)
                .unwrap_err()
                .starts_with("host: "));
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
